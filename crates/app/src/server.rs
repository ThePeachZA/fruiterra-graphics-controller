//! Overlay server lifecycle for the Dioxus UI.
//!
//! The controller owns the [`ServerHandle`] in a signal, polls its status for
//! display, and projects domain state into broadcast frames. Starting the
//! server happens on a blocking task because [`ServerHandle::start`] waits for
//! the listener to bind.

use std::net::{IpAddr, Ipv4Addr, UdpSocket};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use dioxus::dioxus_core::spawn_forever;
use dioxus::prelude::*;
use fgc_core::{AppState, Asset, AssetCategory, AssetOrigin, Match, MatchStatus, Scoring};
use fgc_protocol::{
    AssetCatalog, DataUrlResolver, Projector, SectionCache, ServedAssetResolver, downtime_chrome,
    downtime_overlay, ending_overlay_with_media, schedule_overlay_for_state, theme_message,
};
use fgc_server::{
    AssetMode, ControlAction, Outbound, ServerConfig, ServerError, ServerHandle, ServerStatus,
};
use serde_json::json;
use tokio::sync::mpsc;
use tracing::{debug, warn};

/// How often the UI refreshes the displayed server status.
const STATUS_POLL: Duration = Duration::from_millis(500);

/// The default port, re-exported for the views.
pub use fgc_protocol::DEFAULT_PORT;

/// Owns the overlay server handle and the signals the UI renders.
#[derive(Clone, Copy)]
pub struct ServerController {
    handle: Signal<Option<ServerHandle>>,
    status: Signal<ServerStatus>,
    base_url: Signal<String>,
    asset_mode: Signal<AssetMode>,
    busy: Signal<bool>,
    blob_dir: Signal<Option<PathBuf>>,
    differ: Signal<ProjectionDiffer>,
    last_broadcast: Signal<Option<Instant>>,
    control_token: Signal<String>,
    control_error: Signal<Option<String>>,
}

impl ServerController {
    /// Creates the controller and starts the status-polling task.
    ///
    /// Must be called from a component hook.
    pub fn use_controller() -> Self {
        let handle = use_signal(|| None::<ServerHandle>);
        let status = use_signal(|| ServerStatus::Stopped);
        let base_url = use_signal(|| base_url_for(false, DEFAULT_PORT));
        let asset_mode = use_signal(|| AssetMode::Served);
        let busy = use_signal(|| false);
        let blob_dir = use_signal(|| fgc_core::assets_root().ok());
        let differ = use_signal(ProjectionDiffer::new);
        let last_broadcast = use_signal(|| None::<Instant>);
        let token_result = use_hook(crate::control::load_or_create_token);
        let control_token = use_signal(|| match &token_result {
            Ok(token) => token.clone(),
            Err(_) => String::new(),
        });
        let control_error = use_signal(|| match &token_result {
            Ok(_) => None,
            Err(error) => Some(error.clone()),
        });

        use_future(move || async move {
            let mut status = status;
            loop {
                tokio::time::sleep(STATUS_POLL).await;
                let next = handle.peek().as_ref().map(ServerHandle::status);
                if let Some(next) = next
                    && *status.peek() != next
                {
                    status.set(next);
                }
            }
        });

        Self {
            handle,
            status,
            base_url,
            asset_mode,
            busy,
            blob_dir,
            differ,
            last_broadcast,
            control_token,
            control_error,
        }
    }

    /// Builds a controller for unit tests without starting the status task.
    #[cfg(test)]
    pub(crate) fn test_controller() -> Self {
        Self {
            handle: Signal::new(None::<ServerHandle>),
            status: Signal::new(ServerStatus::Stopped),
            base_url: Signal::new(base_url_for(false, DEFAULT_PORT)),
            asset_mode: Signal::new(AssetMode::Served),
            busy: Signal::new(false),
            blob_dir: Signal::new(None::<PathBuf>),
            differ: Signal::new(ProjectionDiffer::new()),
            last_broadcast: Signal::new(None::<Instant>),
            control_token: Signal::new(String::new()),
            control_error: Signal::new(None::<String>),
        }
    }

    /// Current lifecycle state.
    #[must_use]
    pub fn status(&self) -> ServerStatus {
        self.status.cloned()
    }

    /// Base URL used by served asset URLs and the Overlay view.
    #[must_use]
    pub fn base_url(&self) -> String {
        self.base_url.cloned()
    }

    /// The loopback URL an asset's bytes are served from while the listener runs.
    ///
    /// The server binds loopback when LAN access is off and every interface
    /// when it is on, so the loopback address always reaches it. The port is
    /// the one the listener actually bound, which differs from the configured
    /// port when port `0` was requested.
    #[must_use]
    pub fn local_asset_url(&self, hash: &str, ext: &str) -> Option<String> {
        let ServerStatus::Running { port, .. } = self.status.read().clone() else {
            return None;
        };
        Some(format!("http://127.0.0.1:{port}/assets/{hash}.{ext}"))
    }

    /// Current asset URL mode.
    #[must_use]
    pub fn asset_mode(&self) -> AssetMode {
        *self.asset_mode.read()
    }

    /// Token accepted by the loopback control endpoint.
    #[must_use]
    pub fn control_token(&self) -> String {
        self.control_token.cloned()
    }

    /// Last token persistence error, if one occurred during startup.
    #[must_use]
    pub fn control_error(&self) -> Option<String> {
        self.control_error.cloned()
    }

    /// Replaces the active control token.
    pub fn set_control_token(&self, token: impl Into<String>) {
        let mut control_token = self.control_token;
        control_token.set(token.into());
    }

    /// Records a control token error for display in settings.
    pub fn set_control_error(&self, error: impl Into<String>) {
        let mut control_error = self.control_error;
        control_error.set(Some(error.into()));
    }

    /// Clears the displayed control token error.
    pub fn clear_control_error(&self) {
        let mut control_error = self.control_error;
        control_error.set(None);
    }

    /// True while a start or stop transition is in flight.
    #[must_use]
    pub fn busy(&self) -> bool {
        *self.busy.read()
    }

    /// True when the listener is accepting connections.
    #[must_use]
    pub fn is_running(&self) -> bool {
        matches!(*self.status.peek(), ServerStatus::Running { .. })
    }

    /// Time of the most recent frame actually broadcast to overlay clients.
    #[must_use]
    pub fn last_broadcast(&self) -> Option<Instant> {
        *self.last_broadcast.read()
    }

    fn note_broadcast(&self) {
        let mut last_broadcast = self.last_broadcast;
        last_broadcast.set(Some(Instant::now()));
    }

    fn clear_last_broadcast(&self) {
        let mut last_broadcast = self.last_broadcast;
        last_broadcast.set(None);
    }

    /// Replaces the displayed base URL, for example after a settings edit
    /// while the server is stopped.
    pub fn set_base_url(&self, url: impl Into<String>) {
        let mut base_url = self.base_url;
        base_url.set(url.into());
    }

    /// Changes the asset URL mode. The caller must reproject afterwards.
    pub fn set_asset_mode(&self, mode: AssetMode) {
        let mut asset_mode = self.asset_mode;
        asset_mode.set(mode);
    }

    /// Starts the listener. Ignored when already running or busy.
    #[allow(clippy::too_many_arguments)]
    pub fn start(
        &self,
        config: ServerConfig,
        base_url: String,
        initial: Vec<Outbound>,
        control_token: String,
        remote_control_enabled: bool,
        remote_data: String,
        on_control: impl FnOnce(mpsc::UnboundedReceiver<ControlAction>) + 'static,
    ) {
        if self.busy() || self.is_running() {
            return;
        }
        let mut differ = self.differ;
        differ.write().seed(&initial);
        self.clear_last_broadcast();
        let mut busy = self.busy;
        let mut status = self.status;
        busy.set(true);
        status.set(ServerStatus::Starting);
        self.set_base_url(base_url.clone());

        let mut handle_signal = self.handle;
        let mut status_signal = self.status;
        let mut busy_signal = self.busy;
        let mut last_broadcast_signal = self.last_broadcast;

        spawn_forever(async move {
            let started = tokio::task::spawn_blocking(move || ServerHandle::start(config)).await;
            match started {
                Ok(Ok(handle)) => {
                    handle.set_remote_data(remote_data);
                    let sent_initial = !initial.is_empty();
                    for message in initial {
                        handle.broadcast(message);
                    }
                    if sent_initial {
                        last_broadcast_signal.set(Some(Instant::now()));
                    }
                    if control_token.trim().is_empty() {
                        warn!("local control token unavailable; control endpoint disabled");
                    } else {
                        let (actions, receiver) = mpsc::unbounded_channel();
                        handle.set_control(&control_token, actions, remote_control_enabled);
                        on_control(receiver);
                    }
                    debug!(port = ?handle.port(), "overlay server started");
                    status_signal.set(handle.status());
                    handle_signal.set(Some(handle));
                }
                Ok(Err(error)) => {
                    warn!(%error, "overlay server failed to start");
                    status_signal.set(ServerStatus::Failed(start_failure_text(&error)));
                }
                Err(error) => {
                    warn!(%error, "overlay server start task failed");
                    status_signal.set(ServerStatus::Failed(format!("server task failed: {error}")));
                }
            }
            busy_signal.set(false);
        });
    }

    /// Stops the listener. Ignored when already stopped or busy.
    pub fn stop(&self) {
        if self.busy() {
            return;
        }
        self.clear_last_broadcast();
        let mut handle_signal = self.handle;
        let handle = handle_signal.write().take();
        let mut status = self.status;
        let Some(handle) = handle else {
            status.set(ServerStatus::Stopped);
            return;
        };
        let mut differ = self.differ;
        differ.write().reset();

        let mut busy = self.busy;
        busy.set(true);
        status.set(ServerStatus::Stopping);
        let mut status_signal = self.status;
        let mut busy_signal = self.busy;

        spawn_forever(async move {
            match handle.stop().await {
                Ok(()) => {
                    debug!("overlay server stopped");
                    status_signal.set(ServerStatus::Stopped);
                }
                Err(error) => {
                    warn!(%error, "overlay server failed to stop cleanly");
                    status_signal.set(ServerStatus::Failed(error.to_string()));
                }
            }
            busy_signal.set(false);
        });
    }

    /// Stops any current listener and starts a new one with `config`.
    #[allow(clippy::too_many_arguments)]
    pub fn restart(
        &self,
        config: ServerConfig,
        base_url: String,
        initial: Vec<Outbound>,
        control_token: String,
        remote_control_enabled: bool,
        remote_data: String,
        on_control: impl FnOnce(mpsc::UnboundedReceiver<ControlAction>) + 'static,
    ) {
        if self.busy() {
            return;
        }
        self.clear_last_broadcast();
        let mut differ = self.differ;
        differ.write().seed(&initial);
        let mut handle_signal = self.handle;
        let previous = handle_signal.write().take();
        let mut busy = self.busy;
        let mut status = self.status;
        busy.set(true);
        status.set(ServerStatus::Starting);
        self.set_base_url(base_url.clone());

        let mut status_signal = self.status;
        let mut busy_signal = self.busy;
        let mut last_broadcast_signal = self.last_broadcast;

        spawn_forever(async move {
            if let Some(previous) = previous
                && let Err(error) = previous.stop().await
            {
                warn!(%error, "overlay server failed to stop before restart");
            }

            let started = tokio::task::spawn_blocking(move || ServerHandle::start(config)).await;
            match started {
                Ok(Ok(handle)) => {
                    handle.set_remote_data(remote_data);
                    let sent_initial = !initial.is_empty();
                    for message in initial {
                        handle.broadcast(message);
                    }
                    if sent_initial {
                        last_broadcast_signal.set(Some(Instant::now()));
                    }
                    if control_token.trim().is_empty() {
                        warn!("local control token unavailable; control endpoint disabled");
                    } else {
                        let (actions, receiver) = mpsc::unbounded_channel();
                        handle.set_control(&control_token, actions, remote_control_enabled);
                        on_control(receiver);
                    }
                    debug!(port = ?handle.port(), "overlay server restarted");
                    status_signal.set(handle.status());
                    handle_signal.set(Some(handle));
                }
                Ok(Err(error)) => {
                    warn!(%error, "overlay server failed to restart");
                    status_signal.set(ServerStatus::Failed(start_failure_text(&error)));
                }
                Err(error) => {
                    warn!(%error, "overlay server restart task failed");
                    status_signal.set(ServerStatus::Failed(format!("server task failed: {error}")));
                }
            }
            busy_signal.set(false);
        });
    }

    /// Sends every projected section to the running server.
    ///
    /// In served mode this performs no I/O. In data-URL mode the resolver reads
    /// bundled bytes from the binary and user blobs from the asset store.
    pub fn project(&self, state: &AppState, catalog: &AssetCatalog) {
        self.project_with(state, catalog, false);
    }

    /// Resends every projected section, even when it is unchanged.
    pub fn project_force(&self, state: &AppState, catalog: &AssetCatalog) {
        self.project_with(state, catalog, true);
    }

    /// Replaces the JSON snapshot served to the remote control page.
    pub fn set_remote_data(&self, remote_data: String) {
        let handle = self.handle.peek().as_ref().cloned();
        if let Some(handle) = handle {
            handle.set_remote_data(remote_data);
        }
    }

    /// Sends one outbound frame without touching the projection cache.
    pub fn broadcast(&self, message: Outbound) {
        let handle = self.handle.peek().as_ref().cloned();
        if let Some(handle) = handle {
            handle.broadcast(message);
            self.note_broadcast();
        }
    }

    fn project_with(&self, state: &AppState, catalog: &AssetCatalog, force: bool) {
        let handle = self.handle.peek().as_ref().cloned();
        let Some(handle) = handle else {
            return;
        };

        let downtime = &state.settings.display.downtime;
        handle.set_media_roots(
            advert_directory(&downtime.starting.advert_source),
            advert_directory(&downtime.intermission.advert_source),
            replay_media_root(&state.settings.display.ending_replay_source),
        );
        let blob_dir = self.blob_dir.cloned();
        let outbound = project_outbound(
            state,
            catalog,
            &self.base_url(),
            self.asset_mode(),
            blob_dir.as_deref(),
        );

        let mut differ = self.differ;
        let frames = differ.write().take(outbound, force);
        let sent = !frames.is_empty();
        for message in frames {
            handle.broadcast(message);
        }
        if sent {
            self.note_broadcast();
        }
    }
}

/// Filters projected frames down to sections whose content changed.
///
/// The server always caches and sends every frame it receives, so the UI layer
/// owns content deduplication. Seeding records what the server already has
/// without emitting anything; `take` then returns only changed sections unless
/// a forced update was requested.
#[derive(Clone, Debug, Default)]
pub struct ProjectionDiffer {
    cache: SectionCache,
}

impl ProjectionDiffer {
    /// Creates an empty differ.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Forgets every previously projected section.
    pub fn reset(&mut self) {
        self.cache.clear();
    }

    /// Records frames that were sent without passing through the differ.
    pub fn seed(&mut self, outbound: &[Outbound]) {
        for frame in outbound {
            if let Outbound::Message { kind, data } = frame {
                self.cache.set_value(kind, data.clone());
            }
        }
    }

    /// Returns the frames that should be sent and records their content.
    ///
    /// `show` frames always pass through because they are not cached by the
    /// server. When `force` is true every frame passes through.
    pub fn take(&mut self, outbound: Vec<Outbound>, force: bool) -> Vec<Outbound> {
        let mut frames = Vec::with_capacity(outbound.len());
        for frame in outbound {
            match frame {
                Outbound::Message { kind, data } => {
                    if !force && self.cache.get(&kind) == Some(&data) {
                        continue;
                    }
                    self.cache.set_value(&kind, data.clone());
                    frames.push(Outbound::Message { kind, data });
                }
                Outbound::Show { visible } => frames.push(Outbound::Show { visible }),
            }
        }
        frames
    }
}

/// Builds the server configuration for the current settings.
#[must_use]
pub fn server_config(port: u16, allow_lan: bool, asset_mode: AssetMode) -> ServerConfig {
    ServerConfig::new(port.clamp(1, u16::MAX))
        .with_lan(allow_lan)
        .with_asset_mode(asset_mode)
}

/// Builds the read-only snapshot served to the authenticated remote page.
///
/// The snapshot carries the lists and current-match values the browser needs to
/// render controls that mirror the desktop Match Controller. It is separate
/// from `/state` and the WebSocket protocol so overlays keep their v1 shape.
#[must_use]
pub(crate) fn remote_data_json(
    state: &AppState,
    catalog: &AssetCatalog,
    included: &[String],
    active: Option<&str>,
) -> String {
    let mut map_names: Vec<String> = catalog
        .in_category(AssetCategory::Map)
        .map(|asset| asset.name.clone())
        .collect();
    map_names.sort();
    map_names.dedup();
    let mut mode_names: Vec<String> = catalog
        .in_category(AssetCategory::GameMode)
        .map(|asset| asset.name.clone())
        .collect();
    mode_names.sort();
    mode_names.dedup();
    let mut heroes: Vec<String> = catalog
        .in_category(AssetCategory::Hero)
        .filter(|asset| catalog.is_selectable_hero(asset))
        .map(|asset| asset.name.clone())
        .collect();
    heroes.sort();
    heroes.dedup();

    let teams: Vec<serde_json::Value> = state
        .teams
        .iter()
        .map(|team| {
            json!({
                "id": team.id.as_str(),
                "tag": team.tag,
                "name": team.name,
            })
        })
        .collect();
    let scenes: Vec<serde_json::Value> = SCENE_OVERLAY_FILES
        .iter()
        .map(|file| json!({ "file": file, "label": scene_label(file) }))
        .collect();

    let current = state.current_match.as_ref().map(|current| {
        let (derived_a, derived_b) = fgc_core::derived_scores(current);
        let (score_a, score_b) = match &current.scoring {
            Scoring::Manual { a, b } => (*a, *b),
            Scoring::Derived => (derived_a, derived_b),
        };
        let maps: Vec<serde_json::Value> = current
            .maps
            .iter()
            .enumerate()
            .map(|(index, map)| {
                let bans = current.hero_bans.get(index);
                json!({
                    "index": index,
                    "name": map.name,
                    "mode": map.game_mode_name,
                    "completed": map.completed,
                    "scoreA": map.score_a,
                    "scoreB": map.score_b,
                    "chosenBy": map.chosen_by.map(team_side_code).unwrap_or(""),
                    "firstBanTeam": bans
                        .and_then(|bans| bans.first_ban_team)
                        .map(team_side_code)
                        .unwrap_or(""),
                    "banA": bans
                        .and_then(|bans| bans.team_a.first())
                        .map(String::as_str)
                        .unwrap_or(""),
                    "banB": bans
                        .and_then(|bans| bans.team_b.first())
                        .map(String::as_str)
                        .unwrap_or(""),
                })
            })
            .collect();
        json!({
            "title": current.title,
            "subtitle": current.subtitle,
            "scheduledAt": current.scheduled_at.as_deref().unwrap_or(""),
            "firstTo": current.first_to,
            "status": match current.status {
                MatchStatus::Pre => "pre",
                MatchStatus::Live => "live",
                MatchStatus::Post => "post",
            },
            "side": current.side.as_u8(),
            "teamA": current.team_a.as_ref().map(fgc_core::TeamId::as_str).unwrap_or(""),
            "teamB": current.team_b.as_ref().map(fgc_core::TeamId::as_str).unwrap_or(""),
            "teamARecord": current.team_a_record.as_deref().unwrap_or(""),
            "teamBRecord": current.team_b_record.as_deref().unwrap_or(""),
            "swapSides": current.swap_sides,
            "loserPicks": current.loser_picks,
            "manualScoring": matches!(current.scoring, Scoring::Manual { .. }),
            "scoreA": score_a,
            "scoreB": score_b,
            "currentMap": current.current_map,
            "maps": maps,
        })
    });

    json!({
        "teams": teams,
        "mapNames": map_names,
        "modeNames": mode_names,
        "heroes": heroes,
        "showHeroBans": state.settings.display.show_hero_bans,
        "scenes": scenes,
        "includedScenes": included,
        "activeScene": active,
        "match": current,
    })
    .to_string()
}

fn team_side_code(side: fgc_core::TeamSide) -> &'static str {
    match side {
        fgc_core::TeamSide::A => "A",
        fgc_core::TeamSide::B => "B",
    }
}

fn scene_label(file: &str) -> String {
    let stem = file.strip_suffix(".html").unwrap_or(file);
    stem.split('-')
        .filter(|part| !part.is_empty())
        .map(|part| {
            let mut chars = part.chars();
            chars.next().map_or_else(String::new, |first| {
                first.to_uppercase().collect::<String>() + chars.as_str()
            })
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// Builds the base URL used by overlays and served asset URLs.
#[must_use]
pub fn base_url_for(allow_lan: bool, port: u16) -> String {
    let host = if allow_lan {
        lan_ipv4().unwrap_or(Ipv4Addr::LOCALHOST)
    } else {
        Ipv4Addr::LOCALHOST
    };
    base_url_for_host(host, port)
}

/// Builds a base URL for an explicit host. Kept pure for tests.
#[must_use]
pub fn base_url_for_host(host: Ipv4Addr, port: u16) -> String {
    format!("http://{host}:{port}")
}

/// The overlay files served by the embedded router, in display order.
pub const OVERLAY_FILES: [&str; 15] = [
    "background.html",
    "game-overlay.html",
    "map-select.html",
    "hero-bans.html",
    "map-pool.html",
    "team-roster-home.html",
    "team-roster-away.html",
    "row-casters.html",
    "row-hosts.html",
    "row-interviews.html",
    "timer.html",
    "ending.html",
    "schedule.html",
    "starting.html",
    "intermission.html",
];

/// Mutually exclusive scenes hosted by the auto overlay.
///
/// The background is a persistent source beneath these scenes, so it keeps its
/// own Browser Source URL without joining the scene selection or its hotkeys.
pub const SCENE_OVERLAY_FILES: [&str; 10] = [
    "game-overlay.html",
    "map-select.html",
    "hero-bans.html",
    "map-pool.html",
    "team-roster-home.html",
    "team-roster-away.html",
    "row-casters.html",
    "row-hosts.html",
    "row-interviews.html",
    "ending.html",
];

/// The post-v1 Browser Source that switches between bundled overlays.
pub const AUTO_OVERLAY_FILE: &str = "auto.html";

/// Every Browser Source file shown in the Overlay view, auto page first.
pub fn overlay_source_files() -> impl Iterator<Item = &'static str> {
    std::iter::once(AUTO_OVERLAY_FILE).chain(OVERLAY_FILES)
}

/// Sources that understand the shared background-mode query parameter.
///
/// The timer and game overlay deliberately have no background treatment, so
/// their URLs stay clean. The auto page forwards the mode to its scene frames.
pub const BACKGROUND_MODE_FILES: [&str; 14] = [
    AUTO_OVERLAY_FILE,
    "background.html",
    "ending.html",
    "hero-bans.html",
    "intermission.html",
    "map-pool.html",
    "map-select.html",
    "row-casters.html",
    "row-hosts.html",
    "row-interviews.html",
    "schedule.html",
    "starting.html",
    "team-roster-away.html",
    "team-roster-home.html",
];

/// Builds the full Browser Source URL for one overlay file.
#[must_use]
pub fn overlay_url(base_url: &str, file: &str) -> String {
    format!("{}/overlays/{file}", base_url.trim_end_matches('/'))
}

/// Builds a Browser Source URL with the chosen background mode.
///
/// Opaque mode paints a theme-coloured plate under the hexagon lattice;
/// transparent mode shows the lattice without the plate. Files without a
/// background treatment are left unchanged.
#[must_use]
pub fn overlay_url_with_background(base_url: &str, file: &str, opaque: bool) -> String {
    let url = overlay_url(base_url, file);
    if !BACKGROUND_MODE_FILES.contains(&file) {
        return url;
    }
    let mode = if opaque { "opaque" } else { "transparent" };
    format!("{url}?bg={mode}")
}

/// Returns the local folder supplying adverts for one downtime slot.
#[must_use]
pub fn advert_directory(source: &str) -> Option<PathBuf> {
    let trimmed = source.trim();
    if trimmed.is_empty() || trimmed.starts_with("http://") || trimmed.starts_with("https://") {
        return None;
    }
    let path = PathBuf::from(trimmed);
    path.is_dir().then_some(path)
}

const REPLAY_EXTENSIONS: [&str; 2] = ["mp4", "webm"];

/// Returns the local folder or single video file supplying ending replays.
#[must_use]
pub fn replay_media_root(source: &str) -> Option<PathBuf> {
    let trimmed = source.trim();
    if trimmed.is_empty() || trimmed.starts_with("http://") || trimmed.starts_with("https://") {
        return None;
    }
    let path = PathBuf::from(trimmed);
    if path.is_dir() {
        return Some(path);
    }
    let ext = path
        .extension()
        .and_then(|ext| ext.to_str())
        .map(str::to_ascii_lowercase);
    (path.is_file() && ext.is_some_and(|ext| REPLAY_EXTENSIONS.contains(&ext.as_str())))
        .then_some(path)
}

/// Resolves one replay source into URLs usable by the ending overlay.
#[must_use]
pub fn resolve_replays(source: &str, slot: &str, base_url: &str) -> Vec<String> {
    let trimmed = source.trim();
    if trimmed.is_empty() {
        return Vec::new();
    }
    if trimmed.starts_with("http://") || trimmed.starts_with("https://") {
        return vec![trimmed.to_owned()];
    }
    let path = PathBuf::from(trimmed);
    if path.is_file() {
        let Some(name) = path.file_name().and_then(|name| name.to_str()) else {
            return Vec::new();
        };
        let ext = name
            .rsplit_once('.')
            .map(|(_, ext)| ext.to_ascii_lowercase());
        if ext.is_some_and(|ext| REPLAY_EXTENSIONS.contains(&ext.as_str())) {
            return vec![format!(
                "{base_url}/media/{slot}/{}",
                encode_uri_component(name)
            )];
        }
        return Vec::new();
    }
    let Ok(entries) = std::fs::read_dir(&path) else {
        return Vec::new();
    };
    let mut names: Vec<String> = entries
        .filter_map(Result::ok)
        .filter_map(|entry| {
            let name = entry.file_name().to_str()?.to_owned();
            let ext = name
                .rsplit_once('.')
                .map(|(_, ext)| ext.to_ascii_lowercase())?;
            if REPLAY_EXTENSIONS.contains(&ext.as_str()) {
                Some(name)
            } else {
                None
            }
        })
        .collect();
    names.sort_by_key(|name| name.to_ascii_lowercase());
    names.dedup();
    names
        .into_iter()
        .map(|name| format!("{base_url}/media/{slot}/{}", encode_uri_component(&name)))
        .collect()
}

/// Resolves one advert source into URLs usable by the downtime overlays.
#[must_use]
pub fn resolve_adverts(source: &str, slot: &str, base_url: &str) -> Vec<String> {
    let trimmed = source.trim();
    if trimmed.is_empty() {
        return Vec::new();
    }
    if trimmed.starts_with("http://") || trimmed.starts_with("https://") {
        return vec![trimmed.to_owned()];
    }
    let Ok(entries) = std::fs::read_dir(trimmed) else {
        return Vec::new();
    };
    let mut names: Vec<String> = entries
        .filter_map(Result::ok)
        .filter_map(|entry| {
            let name = entry.file_name().to_str()?.to_owned();
            let ext = name.rsplit_once('.').map(|(_, ext)| ext)?;
            if ADVERT_EXTENSIONS.contains(&ext.to_ascii_lowercase().as_str()) {
                Some(name)
            } else {
                None
            }
        })
        .collect();
    names.sort();
    names.dedup();
    let base = base_url.trim_end_matches('/');
    names
        .into_iter()
        .map(|name| format!("{base}/media/{slot}/{}", encode_uri_component(&name)))
        .collect()
}

const ADVERT_EXTENSIONS: [&str; 7] = ["png", "jpg", "jpeg", "webp", "gif", "mp4", "webm"];

fn encode_uri_component(value: &str) -> String {
    let mut encoded = String::with_capacity(value.len());
    for byte in value.as_bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b'~') {
            encoded.push(char::from(*byte));
        } else {
            encoded.push_str(&format!("%{byte:02X}"));
        }
    }
    encoded
}

/// Projects every overlay section into broadcast frames.
///
/// Served mode is pure. Data-URL mode reads bytes through the same loader used
/// by the running server, so a missing blob yields `null` URLs instead of an
/// error.
#[must_use]
pub fn project_outbound(
    state: &AppState,
    catalog: &AssetCatalog,
    base_url: &str,
    mode: AssetMode,
    blob_root: Option<&Path>,
) -> Vec<Outbound> {
    let mut outbound = Vec::with_capacity(8);
    let resolver: Box<dyn fgc_protocol::AssetUrlResolver> = match mode {
        AssetMode::Served => Box::new(ServedAssetResolver::new(base_url)),
        AssetMode::DataUrl => {
            let blob_root = blob_root.map(Path::to_path_buf);
            Box::new(DataUrlResolver::new(move |asset: &Asset| {
                load_asset_bytes(asset, blob_root.as_deref())
            }))
        }
    };

    // Display settings and the schedule are projected even when no match is
    // loaded. The schedule reads only the selected schedule source: manual rows
    // or selected tournament brackets, never the current or saved matches.
    let display = &state.settings.display;
    push(
        &mut outbound,
        Outbound::from_message(&theme_message(display)),
    );
    push(
        &mut outbound,
        Outbound::from_message(&ending_overlay_with_media(
            &display.ending_text,
            display.ending_show_credits,
            &display.ending_credits,
            display.ending_show_replays,
            resolve_replays(&display.ending_replay_source, "ending", base_url),
            display.ending_replay_audio,
        )),
    );
    push(
        &mut outbound,
        Outbound::from_message(&schedule_overlay_for_state(
            state,
            catalog,
            resolver.as_ref(),
        )),
    );
    let downtime = &state.settings.display.downtime;
    push(
        &mut outbound,
        Outbound::from_message(&downtime_overlay(
            downtime,
            resolve_adverts(&downtime.starting.advert_source, "starting", base_url),
            resolve_adverts(
                &downtime.intermission.advert_source,
                "intermission",
                base_url,
            ),
        )),
    );
    push(
        &mut outbound,
        Outbound::from_message(&downtime_chrome(state, catalog, resolver.as_ref())),
    );

    let Some(match_state) = state.current_match.as_ref() else {
        return outbound;
    };
    collect(
        &mut outbound,
        &Projector::new(state, catalog, resolver.as_ref()),
        match_state,
    );
    outbound
}

fn collect(outbound: &mut Vec<Outbound>, projector: &Projector<'_>, match_state: &Match) {
    for message in projector.scoreboard_messages(match_state) {
        push(outbound, Outbound::from_message(&message));
    }
    push(
        outbound,
        Outbound::from_message(&projector.casters_message(match_state)),
    );
}

fn push(outbound: &mut Vec<Outbound>, message: Result<Outbound, fgc_protocol::ProtocolError>) {
    match message {
        Ok(message) => outbound.push(message),
        Err(error) => warn!(%error, "failed to project an overlay message"),
    }
}

fn load_asset_bytes(asset: &Asset, blob_root: Option<&Path>) -> Option<Vec<u8>> {
    match asset.origin {
        AssetOrigin::Bundled => fgc_server::bundled_asset_bytes_by_hash(&asset.hash, &asset.ext)
            .map(std::borrow::Cow::into_owned),
        AssetOrigin::User => {
            let root = blob_root?;
            let path = fgc_core::blob_path(root, &asset.hash, &asset.ext).ok()?;
            std::fs::read(path).ok()
        }
    }
}

/// Best-effort LAN IPv4 address using a UDP route lookup.
///
/// The socket is never connected to a peer; connecting only asks the operating
/// system which local interface would be used. Offline machines fall back to
/// loopback in [`base_url_for`].
pub(crate) fn lan_ipv4() -> Option<Ipv4Addr> {
    let socket = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0)).ok()?;
    socket.connect((Ipv4Addr::new(8, 8, 8, 8), 80)).ok()?;
    match socket.local_addr().ok()?.ip() {
        IpAddr::V4(address) if !address.is_loopback() => Some(address),
        _ => None,
    }
}

/// Turns a start failure into a message the status bar can act on.
///
/// A port conflict is the common failure when an older copy of the app is
/// still running. The raw bind error names the socket but not the fix, so the
/// status bar would otherwise only show "address already in use".
fn start_failure_text(error: &ServerError) -> String {
    match error {
        ServerError::Bind { address, source } if source.kind() == std::io::ErrorKind::AddrInUse => {
            format!(
                "{address} is already in use. Close the other copy of the app, or choose a different port."
            )
        }
        other => other.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bind_conflict_explains_how_to_recover() {
        let error = ServerError::Bind {
            address: "0.0.0.0:3001".to_owned(),
            source: std::io::Error::new(std::io::ErrorKind::AddrInUse, "in use"),
        };
        let text = start_failure_text(&error);
        assert!(text.contains("0.0.0.0:3001"));
        assert!(text.contains("already in use"));
        assert!(text.contains("Close the other copy"));
    }

    #[test]
    fn other_start_errors_keep_the_original_text() {
        let error = ServerError::StartTimeout;
        assert_eq!(start_failure_text(&error), error.to_string());
    }

    #[test]
    fn base_url_uses_loopback_by_default() {
        assert_eq!(
            base_url_for_host(Ipv4Addr::LOCALHOST, 3001),
            "http://127.0.0.1:3001"
        );
    }

    #[test]
    fn base_url_uses_the_supplied_host() {
        assert_eq!(
            base_url_for_host(Ipv4Addr::new(192, 168, 1, 20), 4000),
            "http://192.168.1.20:4000"
        );
    }

    #[test]
    fn overlay_urls_are_absolute() {
        assert_eq!(
            overlay_url("http://127.0.0.1:3001/", "game-overlay.html"),
            "http://127.0.0.1:3001/overlays/game-overlay.html"
        );
    }

    #[test]
    fn background_mode_url_is_added_only_to_sources_that_use_it() {
        assert_eq!(
            overlay_url_with_background("http://127.0.0.1:3001/", "hero-bans.html", true),
            "http://127.0.0.1:3001/overlays/hero-bans.html?bg=opaque"
        );
        assert_eq!(
            overlay_url_with_background("http://127.0.0.1:3001/", "background.html", false),
            "http://127.0.0.1:3001/overlays/background.html?bg=transparent"
        );
        assert_eq!(
            overlay_url_with_background("http://127.0.0.1:3001/", "auto.html", true),
            "http://127.0.0.1:3001/overlays/auto.html?bg=opaque"
        );
        for file in [
            "ending.html",
            "intermission.html",
            "schedule.html",
            "starting.html",
        ] {
            assert_eq!(
                overlay_url_with_background("http://127.0.0.1:3001/", file, true),
                format!("http://127.0.0.1:3001/overlays/{file}?bg=opaque")
            );
            assert_eq!(
                overlay_url_with_background("http://127.0.0.1:3001/", file, false),
                format!("http://127.0.0.1:3001/overlays/{file}?bg=transparent")
            );
        }
        assert_eq!(
            overlay_url_with_background("http://127.0.0.1:3001/", "game-overlay.html", true),
            "http://127.0.0.1:3001/overlays/game-overlay.html"
        );
        assert_eq!(
            overlay_url_with_background("http://127.0.0.1:3001/", "timer.html", true),
            "http://127.0.0.1:3001/overlays/timer.html"
        );
    }

    #[test]
    fn server_config_carries_network_and_asset_settings() {
        let config = server_config(3001, true, AssetMode::DataUrl);
        assert_eq!(config.port, 3001);
        assert!(config.allow_lan);
        assert_eq!(config.asset_mode, AssetMode::DataUrl);
    }

    #[test]
    fn server_config_clamps_zero_to_a_valid_port() {
        assert_eq!(server_config(0, false, AssetMode::Served).port, 1);
    }

    #[test]
    fn projection_differ_sends_only_changed_sections() {
        let mut differ = ProjectionDiffer::new();
        let first = vec![
            Outbound::section("scoreboard", &serde_json::json!({ "a": 0 })).unwrap(),
            Outbound::section("casters", &serde_json::json!({ "casters": [] })).unwrap(),
        ];
        assert_eq!(differ.take(first.clone(), false).len(), 2);

        assert!(differ.take(first.clone(), false).is_empty());

        let changed = vec![
            Outbound::section("scoreboard", &serde_json::json!({ "a": 1 })).unwrap(),
            Outbound::section("casters", &serde_json::json!({ "casters": [] })).unwrap(),
        ];
        let frames = differ.take(changed, false);
        assert_eq!(frames.len(), 1);
        assert!(matches!(
            &frames[0],
            Outbound::Message { kind, .. } if kind == "scoreboard"
        ));
    }

    #[test]
    fn projection_differ_force_resends_unchanged_sections() {
        let mut differ = ProjectionDiffer::new();
        let frames = vec![
            Outbound::section("scoreboard", &serde_json::json!({ "a": 0 })).unwrap(),
            Outbound::section("casters", &serde_json::json!({ "casters": [] })).unwrap(),
        ];
        assert_eq!(differ.take(frames.clone(), false).len(), 2);
        assert_eq!(differ.take(frames, true).len(), 2);
    }

    #[test]
    fn projection_differ_seed_suppresses_the_initial_rebroadcast() {
        let mut differ = ProjectionDiffer::new();
        let frames = vec![
            Outbound::section("scoreboard", &serde_json::json!({ "a": 0 })).unwrap(),
            Outbound::section("casters", &serde_json::json!({ "casters": [] })).unwrap(),
        ];
        differ.seed(&frames);
        assert!(differ.take(frames, false).is_empty());
    }

    #[test]
    fn projection_differ_reset_forces_everything_through_again() {
        let mut differ = ProjectionDiffer::new();
        let frames = vec![Outbound::section("scoreboard", &serde_json::json!({ "a": 0 })).unwrap()];
        assert_eq!(differ.take(frames.clone(), false).len(), 1);
        differ.reset();
        assert_eq!(differ.take(frames, false).len(), 1);
    }

    #[test]
    fn projection_differ_always_passes_show_frames() {
        let mut differ = ProjectionDiffer::new();
        let frames = vec![Outbound::show(true), Outbound::show(true)];
        assert_eq!(differ.take(frames, false).len(), 2);
    }

    #[test]
    fn last_broadcast_tracks_noted_activity_and_can_be_cleared() {
        fn scenario() -> Element {
            let controller = ServerController::test_controller();
            assert_eq!(controller.last_broadcast(), None);

            let before = Instant::now();
            controller.note_broadcast();
            let after = Instant::now();
            let last = controller
                .last_broadcast()
                .expect("a noted broadcast should have a timestamp");
            assert!(last >= before && last <= after);

            controller.clear_last_broadcast();
            assert_eq!(controller.last_broadcast(), None);
            VNode::empty()
        }

        let mut dom = VirtualDom::new(scenario);
        dom.rebuild_in_place();
    }

    #[test]
    fn broadcast_without_a_running_server_is_not_activity() {
        fn scenario() -> Element {
            let controller = ServerController::test_controller();
            controller.broadcast(Outbound::show(true));
            assert_eq!(controller.last_broadcast(), None);
            VNode::empty()
        }

        let mut dom = VirtualDom::new(scenario);
        dom.rebuild_in_place();
    }

    #[test]
    fn stopping_clears_broadcast_activity() {
        fn scenario() -> Element {
            let controller = ServerController::test_controller();
            controller.note_broadcast();
            controller.stop();
            assert_eq!(controller.last_broadcast(), None);
            VNode::empty()
        }

        let mut dom = VirtualDom::new(scenario);
        dom.rebuild_in_place();
    }
}
