//! Application state ownership, persistence and mutation entry points.
//!
//! Every UI edit goes through [`AppStore`], which validates the domain model,
//! rebuilds the asset catalogue, marks the state dirty and projects the new
//! payloads to the overlay server. The saver loop persists dirty state every
//! 500 ms and once more when the root component is dropped.
//!
//! Asset imports, exports and garbage collection run on blocking tasks so
//! hashing and disk I/O never stall the UI thread.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use dioxus::dioxus_core::spawn_forever;
use dioxus::prelude::*;
use fgc_core::{
    AppState, Asset as CoreAsset, AssetAttachment, AssetAttachmentKind, AssetCategory, AssetId,
    AssetOrigin, AssetStore, BracketFormat, BracketMatchStatus, BracketSection, BracketSlot,
    DEFAULT_TIEBREAKERS, GroupId, IntervieweeRef, JsonStore, LinkError, LinkKind, MapSlot, Match,
    MatchId, MatchLink, MatchStatus, MemoryStore, Player, PlayerId, Position, RemoteAccessMode,
    Role, Scoring, Side, SlotError, Store, Talent, TalentId, TalentType, Team, TeamId,
    TeamImportImageTarget, TeamImportMode, TeamImportPlan, TeamReference, TeamSide, ThemePreset,
    Tiebreaker, TimerAlignment, TimerMode, TimerSettings, Tournament, TournamentId,
    TournamentStage, UnusedAssets, add_entrant as core_add_entrant,
    add_group_fixture as core_add_group_fixture, add_match as core_add_match,
    add_round as core_add_round, clear_player_references, clear_talent_references, derived_scores,
    entrants_in_seed_order as core_entrants_in_seed_order, insert_map, match_mut as core_match_mut,
    move_map as move_map_slot, new_match, new_tournament, recalculate_loser_picks,
    referenced_hashes, refresh as core_refresh_tournament, remove_entrant as core_remove_entrant,
    remove_group as core_remove_group, remove_group_fixture as core_remove_group_fixture,
    remove_map, remove_match as core_remove_match, remove_round as core_remove_round,
    remove_team_references, rename_group as core_rename_group, rename_round as core_rename_round,
    reset_bracket_match as core_reset_bracket_match, reset_hero_bans, reset_maps,
    reset_stage as core_reset_stage, resize_maps_for_first_to,
    set_bracket_result as core_set_bracket_result, set_bracket_winner as core_set_bracket_winner,
    set_entrants as core_set_entrants, set_first_ban_team,
    set_group_first_to as core_set_group_first_to, set_group_result as core_set_group_result,
    set_group_teams as core_set_group_teams, set_group_winner as core_set_group_winner,
    set_hero_ban, set_link as core_set_link, set_map_mode, set_map_name, set_map_scores,
    set_slot as core_set_slot, toggle_map_pool, validate_and_repair,
};
use fgc_protocol::{AssetCatalog, auto_overlay, data_url_for, parse_theme_json};
use fgc_server::{
    AssetMode, ControlAction, ControlMapOutcome, ControlMatchSide, ControlMatchStatus,
    ControlOptionalTeam, ControlTeamSide, ControlTimerAlignment, ControlTimerCommand,
    ControlTimerMode, MediaRoots, Outbound, ServerConfig,
};
use tokio::sync::mpsc;
use tracing::{debug, info, warn};

use crate::assets_io::format_bytes;
use crate::remote_access;
use crate::server::{
    SCENE_OVERLAY_FILES, ServerController, advert_directory, project_outbound, remote_data_json,
    replay_media_root, server_config,
};
use crate::tailscale::{ServeState, TailscaleState, TailscaleStatus};
use crate::updates::detect::{self, InstallKind};
use crate::updates::handoff::{AttemptMarker, Reconciliation, STALE_ATTEMPT_MIN_AGE, UpdateResult};
use crate::updates::{
    CancelFlag, LATEST_RELEASE_URL, ReleaseInfo, UpdateAttempt, UpdateError, UpdateStatus,
    check_latest_release, compare_to_current, launch_prepared_update, parse_tag,
    prepare_update_with_kind,
};

/// How often dirty state is written to disk.
const SAVE_INTERVAL: Duration = Duration::from_millis(500);

/// Single-use remote undo entries expire after five minutes.
const UNDO_TTL: Duration = Duration::from_secs(300);
const UNDO_CACHE_LIMIT: usize = 128;

/// How many inlined thumbnails are kept in memory at once.
///
/// The cache exists to spare a repeated read of the same bytes. A large
/// library would otherwise keep every image in the app process as base64
/// text, so it is dropped rather than grown without bound.
const THUMB_URL_CACHE_LIMIT: usize = 64;

/// Notice shown when cleanup is refused because state cannot be trusted.
const CLEANUP_PAUSED_NOTICE: &str = "Asset cleanup is paused because the saved state could not be read. Restore app.json or import a project before cleaning up.";

fn auto_overlay_outbound(included: &[String], active: Option<&str>) -> Option<Outbound> {
    let message = auto_overlay(included.to_vec(), active.map(str::to_owned));
    match Outbound::from_message(&message) {
        Ok(frame) => Some(frame),
        Err(error) => {
            warn!(%error, "failed to project the auto-overlay selection");
            None
        }
    }
}

fn background_outbound(opaque: bool) -> Outbound {
    let payload = serde_json::json!({ "opaque": opaque });
    Outbound::section("background", &payload).expect("serialise background mode")
}

fn default_auto_overlay() -> (Vec<String>, Option<String>) {
    let first = SCENE_OVERLAY_FILES[0].to_owned();
    (vec![first.clone()], Some(first))
}

/// Canonicalises a scene selection and clears an inactive active scene.
fn canonical_auto_overlay(
    included: Vec<String>,
    active: Option<String>,
) -> (Vec<String>, Option<String>) {
    let requested: BTreeSet<String> = included
        .into_iter()
        .filter(|file| SCENE_OVERLAY_FILES.contains(&file.as_str()))
        .collect();
    let included: Vec<String> = SCENE_OVERLAY_FILES
        .iter()
        .copied()
        .filter(|file| requested.contains(*file))
        .map(str::to_owned)
        .collect();
    let active = active.filter(|file| included.contains(file));
    (included, active)
}

/// Steps of an in-flight content-pack import, shown to the operator.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PackImportStage {
    /// The archive is being fetched from a URL.
    Downloading,
    /// The archive is being checked and unpacked.
    Unpacking,
    /// The artwork is being added to the project.
    Installing,
}

impl PackImportStage {
    /// Short heading for the progress dialog.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Downloading => "Downloading the content pack",
            Self::Unpacking => "Unpacking the content pack",
            Self::Installing => "Importing artwork",
        }
    }

    /// One sentence explaining what is happening and that nothing is replaced.
    #[must_use]
    pub const fn detail(self) -> &'static str {
        match self {
            Self::Downloading => {
                "Fetching the archive. Large packs can take a few minutes on a slow connection."
            }
            Self::Unpacking => "Checking the archive and preparing its images.",
            Self::Installing => {
                "Adding the images to this project. Teams, settings and the running match are left untouched."
            }
        }
    }
}

/// Exact message shown for a failed update check.
pub const UPDATE_CHECK_FAILED_MESSAGE: &str =
    "Could not check for updates. Check your internet connection or try again later.";

/// Stage of a failed update operation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UpdateFailureStage {
    /// Reading/parsing the latest release and comparing versions.
    Check,
    /// Network acquisition, timeout/stall, incomplete transfer, local write.
    Download,
    /// Asset selection, manifest/digest, expected-size, or hash mismatch.
    Verify,
    /// Handoff creation/launch, installer result, or next-launch install result.
    Install,
}

impl UpdateFailureStage {
    /// Exact `Failed stage` value shown in Settings.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Check => "Check",
            Self::Download => "Download",
            Self::Verify => "Verify",
            Self::Install => "Install",
        }
    }
}

/// State of the current install attempt, kept separate from the release check.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum UpdateAttemptState {
    /// No attempt in progress or displayed.
    Idle,
    /// Confirmation dialog open for a version.
    Confirming {
        /// Version waiting for confirmation.
        version: String,
    },
    /// Downloading the verified installer.
    Downloading {
        /// Version being downloaded.
        version: String,
        /// Bytes received so far.
        received: u64,
        /// Expected total bytes when known.
        total: Option<u64>,
    },
    /// Download finished and hash-verified; ready for launch.
    Verified {
        /// Version downloaded.
        version: String,
        /// Verified staged installer path.
        installer_path: PathBuf,
    },
    /// Handoff launched; the app is about to close.
    Installing {
        /// Version being installed.
        version: String,
    },
    /// Persistent failure state.
    Failed {
        /// Failing stage.
        stage: UpdateFailureStage,
        /// Version being attempted (empty for a check failure).
        version: String,
        /// Exact user-facing message.
        message: String,
        /// Verified staged installer when a recovery path is available.
        installer_path: Option<PathBuf>,
        /// Release URL when known.
        release_url: Option<String>,
    },
    /// Attempt marker exists without a consuming result.
    DidNotComplete {
        /// Version the stalled attempt targeted.
        version: String,
        /// Age of the marker at reconciliation.
        marker_age: Duration,
        /// Verified staged installer when one remains.
        installer_path: Option<PathBuf>,
    },
    /// Download cancelled before launch.
    Cancelled {
        /// Version whose download was cancelled.
        version: String,
    },
}

impl UpdateAttemptState {
    /// True while an attempt is active and blocks a second attempt.
    #[must_use]
    pub const fn is_active(&self) -> bool {
        matches!(
            self,
            Self::Downloading { .. } | Self::Verified { .. } | Self::Installing { .. }
        )
    }

    /// True while an install entry point must be unavailable.
    #[must_use]
    pub const fn blocks_install(&self) -> bool {
        matches!(
            self,
            Self::Confirming { .. }
                | Self::Downloading { .. }
                | Self::Verified { .. }
                | Self::Installing { .. }
                | Self::DidNotComplete { .. }
        )
    }
}

/// Which surface opened the update confirmation dialog.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UpdatePromptOrigin {
    /// Expanded sidebar notice or collapsed rail icon.
    Sidebar,
    /// Settings -> Updates panel.
    Settings,
}

/// Selected Settings tab, hoisted so update deep links can open Updates.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SettingsTab {
    /// Remote access and control settings.
    #[default]
    Access,
    /// Project folder and backup settings.
    Project,
    /// Update settings and active update attempt.
    Updates,
}

impl SettingsTab {
    /// Every tab in display order.
    pub const ALL: [Self; 3] = [Self::Access, Self::Project, Self::Updates];

    /// Visible tab label.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Access => "Access & control",
            Self::Project => "Project",
            Self::Updates => "Updates",
        }
    }
}

/// Download percentage (0–100, floor, 100 only at/after total).
#[must_use]
pub fn update_progress_percent(received: u64, total: Option<u64>) -> u64 {
    let Some(total) = total else {
        return 0;
    };
    if total == 0 {
        return 0;
    }
    if received >= total {
        return 100;
    }
    received.saturating_mul(100) / total
}

/// Exact `Install type` value shown in Settings.
#[must_use]
pub const fn install_type_value(kind: &InstallKind) -> &'static str {
    match kind {
        InstallKind::PerUserInstalled { .. } => {
            "Installer build (per-user) — auto-install available"
        }
        InstallKind::PerMachineInstalled => {
            "Installer build (per-machine) — auto-install unavailable"
        }
        InstallKind::Portable => "Portable build — auto-install unavailable",
        InstallKind::Unknown { .. } => "Install type unknown — auto-install unavailable",
        InstallKind::DevelopmentBuild => "Development build — auto-install unavailable",
    }
}

/// Short explanation in the notification-only sidebar notice.
#[must_use]
pub const fn install_type_short(kind: &InstallKind) -> &'static str {
    match kind {
        InstallKind::PerUserInstalled { .. } => "",
        InstallKind::PerMachineInstalled => {
            "Per-machine install. Use View release to download the installer."
        }
        InstallKind::Portable => "Portable build. Use View release to download the update.",
        InstallKind::Unknown { .. } => {
            "Install type unknown. Use View release to download the update."
        }
        InstallKind::DevelopmentBuild => "Development build. Auto-install is unavailable.",
    }
}

/// Full explanation in Settings for a notification-only install.
#[must_use]
pub const fn install_type_full(kind: &InstallKind) -> &'static str {
    match kind {
        InstallKind::PerUserInstalled { .. } => "",
        InstallKind::PerMachineInstalled => {
            "This copy was installed for everyone on this PC. Auto-install is only available for per-user installs. Download the new installer from the release page."
        }
        InstallKind::Portable => {
            "This portable copy cannot update itself. Download the new version from the release page."
        }
        InstallKind::Unknown { .. } => {
            "The app cannot confirm how this copy was installed, so it cannot update itself safely. Download the new version from the release page."
        }
        InstallKind::DevelopmentBuild => {
            "Auto-install is turned off in development builds. Download the new version from the release page."
        }
    }
}

/// Result of mapping a reconciled on-disk state into UI state.
#[derive(Clone, Debug, PartialEq, Eq)]
struct ReconciledAttempt {
    state: UpdateAttemptState,
    success_message: Option<String>,
    keep_installer: Option<PathBuf>,
    release_url: Option<String>,
}

fn version_is_newer_than_running(latest: &str) -> bool {
    match (parse_tag(latest), parse_tag(fgc_core::VERSION)) {
        (Some(latest), Some(current)) => latest > current,
        _ => false,
    }
}

fn staged_installer_path(directory: &Path, version: &str) -> Option<PathBuf> {
    let path = directory.join(crate::updates::download::setup_asset_name(version));
    path.is_file().then_some(path)
}

fn initial_download_total(release: &ReleaseInfo, version: &str) -> Option<u64> {
    crate::updates::download::select_setup_asset(&release.assets, version)
        .ok()
        .map(|asset| asset.size)
}

fn download_failure_message(version: &str) -> String {
    format!("Could not download v{version}. Check your internet connection or try again later.")
}

fn verify_failure_message() -> String {
    "The downloaded file was not the expected file. Nothing was installed. Try downloading it again."
        .to_owned()
}

fn install_failure_message(has_installer: bool) -> String {
    if has_installer {
        "The installer did not finish. The update was not completed.".to_owned()
    } else {
        "The installer did not finish. Try again or use View release to download it.".to_owned()
    }
}

fn marker_age(marker: &AttemptMarker) -> Duration {
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_secs())
        .unwrap_or(0);
    let timestamp = marker.timestamp.parse::<u64>().unwrap_or(now);
    Duration::from_secs(now.saturating_sub(timestamp))
}

fn map_reconciliation(
    reconciliation: &Reconciliation,
    running_version: &str,
    directory: &Path,
) -> ReconciledAttempt {
    match reconciliation {
        Reconciliation::ResultOk { result } => {
            if result.ok && result.attempted_version == running_version {
                ReconciledAttempt {
                    state: UpdateAttemptState::Idle,
                    success_message: Some(format!("Updated to v{}", result.attempted_version)),
                    keep_installer: None,
                    release_url: None,
                }
            } else {
                result_failure(result, directory)
            }
        }
        Reconciliation::ResultFailed { result } => result_failure(result, directory),
        Reconciliation::AttemptWithoutResult { marker } => {
            let staged = staged_installer_path(directory, &marker.attempted_version);
            ReconciledAttempt {
                state: UpdateAttemptState::DidNotComplete {
                    version: marker.attempted_version.clone(),
                    marker_age: marker_age(marker),
                    installer_path: staged.clone(),
                },
                success_message: None,
                keep_installer: staged,
                release_url: Some(LATEST_RELEASE_URL.to_owned()),
            }
        }
        Reconciliation::None => ReconciledAttempt {
            state: UpdateAttemptState::Idle,
            success_message: None,
            keep_installer: None,
            release_url: None,
        },
    }
}

fn result_failure(result: &UpdateResult, directory: &Path) -> ReconciledAttempt {
    let staged = staged_installer_path(directory, &result.attempted_version);
    let release_url = Some(LATEST_RELEASE_URL.to_owned());
    ReconciledAttempt {
        state: UpdateAttemptState::Failed {
            stage: UpdateFailureStage::Install,
            version: result.attempted_version.clone(),
            message: install_failure_message(staged.is_some()),
            installer_path: staged.clone(),
            release_url: release_url.clone(),
        },
        success_message: None,
        keep_installer: staged,
        release_url,
    }
}

/// One in-memory inverse captured for a remote write.
struct UndoEntry {
    issued: Instant,
    restore: Box<dyn FnOnce()>,
}

fn control_team(side: ControlTeamSide) -> TeamSide {
    match side {
        ControlTeamSide::A => TeamSide::A,
        ControlTeamSide::B => TeamSide::B,
    }
}

fn control_optional_team(side: ControlOptionalTeam) -> Option<TeamSide> {
    match side {
        ControlOptionalTeam::A => Some(TeamSide::A),
        ControlOptionalTeam::B => Some(TeamSide::B),
        ControlOptionalTeam::None => None,
    }
}

/// UI-facing owner of the domain state and the overlay server.
#[derive(Clone, Copy)]
pub struct AppStore {
    state: Signal<AppState>,
    catalog: Signal<AssetCatalog>,
    store: Signal<Arc<dyn Store>>,
    asset_store: Signal<Option<AssetStore>>,
    dirty: Signal<bool>,
    saving: Signal<bool>,
    asset_busy: Signal<bool>,
    /// Stage of an in-flight content-pack import, or `None`.
    pack_stage: Signal<Option<PackImportStage>>,
    cleanup_allowed: Signal<bool>,
    unused: Signal<UnusedAssets>,
    last_error: Signal<Option<String>>,
    notice: Signal<Option<String>>,
    /// Cached Tailscale client detection; `None` before the first result.
    tailscale: Signal<Option<TailscaleStatus>>,
    /// State of this app's Tailscale Serve `/fgc` handler.
    serve: Signal<ServeState>,
    /// Result of the most recent update check.
    update_status: Signal<UpdateStatus>,
    /// True when the most recent check failed (kept separate so an existing
    /// Available notice can remain visible while Settings shows the failure).
    update_check_failed: Signal<bool>,
    /// Last Available status snapshot, restored after a failed check.
    last_available_status: Signal<Option<UpdateStatus>>,
    /// Install-type detection computed once at startup.
    install_kind: Signal<InstallKind>,
    /// Separate install attempt state for the update UI.
    update_attempt: Signal<UpdateAttemptState>,
    /// Release URL associated with the current attempt or failure.
    update_attempt_release_url: Signal<Option<String>>,
    /// Last release URL known from a successful check.
    last_release_url: Signal<Option<String>>,
    /// Full release payload from the last successful check (for assets).
    release_info: Signal<Option<ReleaseInfo>>,
    /// Cancellation flag for an in-flight download.
    update_cancel: Signal<Option<CancelFlag>>,
    /// Monotonic attempt-generation counter; incremented when a task starts.
    update_generation: Signal<u64>,
    /// Generation of the currently in-flight prepare/launch task, if any.
    update_in_flight: Signal<Option<u64>>,
    /// Exact dry-run command line shown in Settings when rehearsing.
    dry_run_command: Signal<Option<String>>,
    /// Surface that opened the confirmation dialog, for focus restoration.
    update_prompt_origin: Signal<Option<UpdatePromptOrigin>>,
    /// Selected Settings tab (hoisted for update deep links).
    settings_tab: Signal<SettingsTab>,
    /// Ephemeral UI state for revealing Browser Source URLs.
    reveal_urls: Signal<bool>,
    /// Ephemeral live visibility state broadcast to connected overlays.
    overlay_visible: Signal<bool>,
    /// Session-only choice of opaque or transparent Browser Source backgrounds.
    background_opaque: Signal<bool>,
    /// Session-only bundled overlays included in the auto-overlay switcher.
    auto_overlay_included: Signal<Vec<String>>,
    /// Session-only active scene in the auto-overlay switcher.
    auto_overlay_active: Signal<Option<String>>,
    /// Cached data URLs for thumbnails, keyed by `hash:ext`.
    thumb_urls: Signal<HashMap<String, String>>,
    /// Single-use inverses for accepted remote writes, keyed by undo token.
    undo: Signal<HashMap<String, UndoEntry>>,
    /// Channel registered by the root component for timer run commands.
    timer_control: Signal<Option<mpsc::UnboundedSender<(ControlTimerCommand, String)>>>,
    server: ServerController,
}

#[derive(Clone)]
struct Bootstrap {
    state: AppState,
    store: Arc<dyn Store>,
    asset_store: Option<AssetStore>,
    loaded: bool,
    error: Option<String>,
}

/// Clears the in-flight marker when an update task ends.
///
/// The task clears the marker itself on every normal path. This guard also
/// covers a task that unwinds because of a panic, so a failed attempt can
/// never leave the install entry points blocked until the app restarts.
struct UpdateTaskGuard {
    app: AppStore,
    generation: u64,
}

impl Drop for UpdateTaskGuard {
    fn drop(&mut self) {
        self.app.finish_update_task(self.generation);
    }
}

impl AppStore {
    /// Creates the store, loads persisted state and starts the background
    /// saver, garbage collector and server-status tasks.
    ///
    /// Must be called from a component hook.
    pub fn use_store() -> Self {
        let server = ServerController::use_controller();
        let Bootstrap {
            state: initial_state,
            store,
            asset_store,
            loaded,
            error,
        } = use_hook(bootstrap);

        let state = use_signal(|| initial_state.clone());
        let catalog = use_signal(|| build_catalog(&initial_state));
        let store = use_signal(|| store);
        let asset_store = use_signal(|| asset_store);
        let dirty = use_signal(|| false);
        let saving = use_signal(|| false);
        let asset_busy = use_signal(|| false);
        let pack_stage = use_signal(|| None::<PackImportStage>);
        let cleanup_allowed = use_signal(|| loaded);
        let unused = use_signal(UnusedAssets::default);
        let last_error = use_signal(|| error);
        let notice = use_signal(|| None::<String>);
        let tailscale = use_signal(|| None);
        let serve = use_signal(ServeState::default);
        let update_status = use_signal(UpdateStatus::default);
        let update_check_failed = use_signal(|| false);
        let last_available_status = use_signal(|| None::<UpdateStatus>);
        let install_kind = use_signal(detect::detect_install);
        let update_attempt = use_signal(|| UpdateAttemptState::Idle);
        let update_attempt_release_url = use_signal(|| None::<String>);
        let last_release_url = use_signal(|| None::<String>);
        let release_info = use_signal(|| None::<ReleaseInfo>);
        let update_cancel = use_signal(|| None::<CancelFlag>);
        let update_generation = use_signal(|| 0u64);
        let update_in_flight = use_signal(|| None::<u64>);
        let dry_run_command = use_signal(|| None::<String>);
        let update_prompt_origin = use_signal(|| None::<UpdatePromptOrigin>);
        let settings_tab = use_signal(SettingsTab::default);
        let reveal_urls = use_signal(|| false);
        let overlay_visible = use_signal(|| true);
        let background_opaque = use_signal(|| true);
        let (auto_included, auto_active) = default_auto_overlay();
        let auto_overlay_included = use_signal(|| auto_included);
        let auto_overlay_active = use_signal(|| auto_active);
        let thumb_urls = use_signal(HashMap::<String, String>::new);
        let undo = use_signal(HashMap::<String, UndoEntry>::new);
        let timer_control = use_signal(|| None);

        let app = Self {
            state,
            catalog,
            store,
            asset_store,
            dirty,
            saving,
            asset_busy,
            pack_stage,
            cleanup_allowed,
            unused,
            last_error,
            notice,
            tailscale,
            serve,
            update_status,
            update_check_failed,
            last_available_status,
            install_kind,
            update_attempt,
            update_attempt_release_url,
            last_release_url,
            release_info,
            update_cancel,
            update_generation,
            update_in_flight,
            dry_run_command,
            update_prompt_origin,
            settings_tab,
            reveal_urls,
            overlay_visible,
            background_opaque,
            auto_overlay_included,
            auto_overlay_active,
            thumb_urls,
            undo,
            timer_control,
            server,
        };
        app.spawn_saver();
        if loaded {
            app.spawn_startup_gc();
        }
        app.refresh_unused();
        app.refresh_tailscale();
        app.reconcile_updates_on_startup();
        if app.state.peek().settings.updates.check_on_startup {
            app.refresh_update();
        }
        if app.state.peek().settings.overlay.auto_start
            && !app.server.is_running()
            && !app.needs_tailscale_address()
        {
            app.start_server();
        }
        app
    }

    /// Builds a store for unit tests without starting background tasks.
    #[cfg(test)]
    pub(crate) fn test_store(initial: AppState) -> Self {
        let catalog = build_catalog(&initial);
        let store: Arc<dyn Store> = Arc::new(MemoryStore::new(AppState::default()));
        let (auto_included, auto_active) = default_auto_overlay();
        Self {
            state: Signal::new(initial),
            catalog: Signal::new(catalog),
            store: Signal::new(store),
            asset_store: Signal::new(None),
            dirty: Signal::new(false),
            saving: Signal::new(false),
            asset_busy: Signal::new(false),
            pack_stage: Signal::new(None),
            cleanup_allowed: Signal::new(true),
            unused: Signal::new(UnusedAssets::default()),
            last_error: Signal::new(None),
            notice: Signal::new(None),
            tailscale: Signal::new(None),
            serve: Signal::new(ServeState::Off),
            update_status: Signal::new(UpdateStatus::Idle),
            update_check_failed: Signal::new(false),
            last_available_status: Signal::new(None),
            install_kind: Signal::new(InstallKind::PerUserInstalled {
                install_dir: PathBuf::from(r"C:\Fake\Fruiterra Graphics Controller"),
            }),
            update_attempt: Signal::new(UpdateAttemptState::Idle),
            update_attempt_release_url: Signal::new(None),
            last_release_url: Signal::new(None),
            release_info: Signal::new(None),
            update_cancel: Signal::new(None),
            update_generation: Signal::new(0),
            update_in_flight: Signal::new(None),
            dry_run_command: Signal::new(None),
            update_prompt_origin: Signal::new(None),
            settings_tab: Signal::new(SettingsTab::default()),
            reveal_urls: Signal::new(false),
            overlay_visible: Signal::new(true),
            background_opaque: Signal::new(true),
            auto_overlay_included: Signal::new(auto_included),
            auto_overlay_active: Signal::new(auto_active),
            thumb_urls: Signal::new(HashMap::new()),
            undo: Signal::new(HashMap::new()),
            timer_control: Signal::new(None),
            server: ServerController::test_controller(),
        }
    }

    /// The current domain state as a signal for rendering.
    #[must_use]
    pub fn state(&self) -> Signal<AppState> {
        self.state
    }

    /// The overlay server controller.
    #[must_use]
    pub fn server(&self) -> ServerController {
        self.server
    }

    /// True when there are unsaved changes.
    #[must_use]
    #[allow(dead_code)]
    pub fn is_dirty(&self) -> bool {
        *self.dirty.read()
    }

    /// True while a save is in flight.
    #[must_use]
    #[allow(dead_code)]
    pub fn is_saving(&self) -> bool {
        *self.saving.read()
    }

    /// True while an asset import, export or cleanup is in flight.
    #[must_use]
    pub fn asset_busy(&self) -> bool {
        *self.asset_busy.read()
    }

    /// Current step of a content-pack import, or `None` when idle.
    #[must_use]
    pub fn pack_stage(&self) -> Option<PackImportStage> {
        *self.pack_stage.read()
    }

    /// True while saved state is trustworthy enough to delete unused blobs.
    #[must_use]
    pub fn cleanup_allowed(&self) -> bool {
        *self.cleanup_allowed.read()
    }

    /// Totals for blobs that no current asset metadata references.
    #[must_use]
    pub fn unused(&self) -> UnusedAssets {
        *self.unused.read()
    }

    /// The last user-facing error, if any.
    #[must_use]
    pub fn last_error(&self) -> Option<String> {
        self.last_error.cloned()
    }

    /// The last success message, if any.
    #[must_use]
    pub fn notice(&self) -> Option<String> {
        self.notice.cloned()
    }

    /// Cached Tailscale detection; `None` while the first check is in flight.
    #[must_use]
    pub fn tailscale_status(&self) -> Option<TailscaleStatus> {
        self.tailscale.cloned()
    }

    /// State of this app's Tailscale Serve handler.
    #[must_use]
    pub fn serve_state(&self) -> ServeState {
        self.serve.cloned()
    }

    /// Result of the most recent update check.
    #[must_use]
    pub fn update_status(&self) -> UpdateStatus {
        self.update_status.read().clone()
    }

    /// True when the most recent update check failed.
    #[must_use]
    pub fn update_check_failed(&self) -> bool {
        *self.update_check_failed.read()
    }

    /// Detected install kind, computed once at startup.
    #[must_use]
    pub fn install_kind(&self) -> InstallKind {
        self.install_kind.read().clone()
    }

    /// Current install attempt state.
    #[must_use]
    pub fn update_attempt(&self) -> UpdateAttemptState {
        self.update_attempt.read().clone()
    }

    /// Release URL associated with the current attempt or failure.
    #[must_use]
    pub fn current_update_release_url(&self) -> Option<String> {
        if let UpdateAttemptState::Failed {
            release_url: Some(url),
            ..
        } = self.update_attempt()
        {
            return Some(url);
        }
        if let Some(url) = self.update_attempt_release_url.read().clone() {
            return Some(url);
        }
        if let UpdateStatus::Available { url, .. } = self.update_status() {
            return Some(url);
        }
        self.last_release_url.read().clone()
    }

    /// Exact dry-run command line to show in Settings, when rehearsing.
    #[must_use]
    pub fn dry_run_command(&self) -> Option<String> {
        self.dry_run_command.read().clone()
    }

    /// Surface that opened the confirmation dialog.
    #[must_use]
    pub fn update_prompt_origin(&self) -> Option<UpdatePromptOrigin> {
        *self.update_prompt_origin.read()
    }

    /// Selected Settings tab.
    #[must_use]
    pub fn settings_tab(&self) -> SettingsTab {
        *self.settings_tab.read()
    }

    /// Selects a Settings tab.
    pub fn set_settings_tab(&self, tab: SettingsTab) {
        let mut slot = self.settings_tab;
        slot.set(tab);
    }

    /// Deep-links to Settings -> Updates.
    pub fn open_update_settings(&self) {
        self.set_settings_tab(SettingsTab::Updates);
    }

    /// Available release version and page URL when a newer version is known.
    #[must_use]
    pub fn available_release(&self) -> Option<(String, String)> {
        let UpdateStatus::Available { latest, url, .. } = self.update_status() else {
            return None;
        };
        version_is_newer_than_running(&latest).then_some((latest, url))
    }

    /// True when the update check should be disabled.
    #[must_use]
    pub fn check_now_disabled(&self) -> bool {
        matches!(self.update_status(), UpdateStatus::Checking) || self.update_attempt().is_active()
    }

    fn set_attempt(&self, state: UpdateAttemptState) {
        let mut slot = self.update_attempt;
        slot.set(state);
    }

    /// Current attempt generation (incremented whenever a task starts).
    #[must_use]
    #[allow(dead_code)]
    pub fn update_generation(&self) -> u64 {
        *self.update_generation.read()
    }

    /// True while a prepare/launch task has not finished (including after a
    /// UI cancel), so a second task can never share the staging files.
    #[must_use]
    pub fn update_task_in_flight(&self) -> bool {
        self.update_in_flight.read().is_some()
    }

    fn is_current_update_generation(&self, generation: u64) -> bool {
        *self.update_generation.peek() == generation
    }

    fn begin_update_task(&self) -> u64 {
        let next = self.update_generation.peek().saturating_add(1);
        {
            let mut slot = self.update_generation;
            slot.set(next);
        }
        {
            let mut slot = self.update_in_flight;
            slot.set(Some(next));
        }
        next
    }

    fn finish_update_task(&self, generation: u64) {
        let mut slot = self.update_in_flight;
        if *slot.peek() == Some(generation) {
            slot.set(None);
        }
    }

    fn set_attempt_if_current(&self, generation: u64, state: UpdateAttemptState) -> bool {
        if !self.is_current_update_generation(generation) {
            return false;
        }
        self.set_attempt(state);
        true
    }

    fn clear_update_cancel_if_current(&self, generation: u64) {
        if self.is_current_update_generation(generation) {
            let mut slot = self.update_cancel;
            slot.set(None);
        }
    }

    fn set_attempt_release_url_if_current(&self, generation: u64, url: String) {
        if self.is_current_update_generation(generation) {
            let mut slot = self.update_attempt_release_url;
            slot.set(Some(url));
        }
    }

    fn set_dry_run_command_if_current(&self, generation: u64, command: String) {
        if self.is_current_update_generation(generation) {
            let mut slot = self.dry_run_command;
            slot.set(Some(command));
        }
    }

    fn set_cancelled_if_current(&self, generation: u64, version: &str) {
        if !self.is_current_update_generation(generation) {
            return;
        }
        let matches_current = match self.update_attempt() {
            UpdateAttemptState::Downloading {
                version: current, ..
            }
            | UpdateAttemptState::Cancelled { version: current } => current == version,
            _ => false,
        };
        if matches_current {
            self.set_attempt(UpdateAttemptState::Cancelled {
                version: version.to_owned(),
            });
        }
    }

    /// Reports streamed download progress for one generation only.
    fn report_download_progress(&self, generation: u64, version: &str, received: u64, total: u64) {
        if !self.is_current_update_generation(generation) {
            return;
        }
        let current = self.update_attempt();
        if let UpdateAttemptState::Downloading {
            version: current_version,
            ..
        } = current
            && current_version == version
        {
            self.set_attempt(UpdateAttemptState::Downloading {
                version: current_version,
                received,
                total: Some(total),
            });
        }
    }

    /// Opens the shared confirmation dialog for an available installable
    /// release (explicit owner action only).
    pub fn request_update_from(&self, origin: UpdatePromptOrigin) {
        if !self.install_kind().is_installable() {
            return;
        }
        if self.update_attempt().blocks_install() || self.update_task_in_flight() {
            return;
        }
        let Some((version, url)) = self.available_release() else {
            return;
        };
        {
            let mut origin_slot = self.update_prompt_origin;
            origin_slot.set(Some(origin));
        }
        let mut url_slot = self.update_attempt_release_url;
        url_slot.set(Some(url));
        let mut dry = self.dry_run_command;
        dry.set(None);
        self.set_attempt(UpdateAttemptState::Confirming { version });
    }

    /// Opens the confirmation dialog from the sidebar by default.
    #[allow(dead_code)]
    pub fn request_update(&self) {
        self.request_update_from(UpdatePromptOrigin::Sidebar);
    }

    /// Closes the confirmation dialog without starting an attempt.
    pub fn dismiss_confirmation(&self) {
        if matches!(self.update_attempt(), UpdateAttemptState::Confirming { .. }) {
            self.set_attempt(UpdateAttemptState::Idle);
        }
    }

    /// Refuses a confirmation defensively: closes the dialog and surfaces an
    /// honest check failure instead of leaving an inert dialog open.
    fn reject_confirmation(&self, version: &str, reason: &str) {
        warn!(%version, reason, "update confirmation could not start");
        let release_url = self.current_update_release_url();
        self.set_attempt(UpdateAttemptState::Idle);
        self.set_attempt(UpdateAttemptState::Failed {
            stage: UpdateFailureStage::Check,
            version: String::new(),
            message: UPDATE_CHECK_FAILED_MESSAGE.to_owned(),
            installer_path: None,
            release_url,
        });
    }

    fn handle_prepare_result(
        &self,
        generation: u64,
        version: &str,
        result: Result<crate::updates::PreparedUpdate, UpdateError>,
        cancel: &CancelFlag,
    ) {
        if !self.is_current_update_generation(generation) {
            return;
        }
        match result {
            Ok(prepared) => {
                if cancel.is_cancelled() {
                    let _ = std::fs::remove_file(&prepared.installer_path);
                    self.clear_update_cancel_if_current(generation);
                    self.set_cancelled_if_current(generation, version);
                    return;
                }
                if !self.set_attempt_if_current(
                    generation,
                    UpdateAttemptState::Verified {
                        version: prepared.attempted_version.clone(),
                        installer_path: prepared.installer_path.clone(),
                    },
                ) {
                    return;
                }
                self.set_attempt_release_url_if_current(generation, prepared.release_url.clone());
                match launch_prepared_update(&prepared) {
                    Ok(UpdateAttempt::Launched { .. }) => {
                        self.clear_update_cancel_if_current(generation);
                        if self.set_attempt_if_current(
                            generation,
                            UpdateAttemptState::Installing {
                                version: prepared.attempted_version.clone(),
                            },
                        ) {
                            let app_for_shutdown = *self;
                            spawn(async move {
                                app_for_shutdown.stop_server();
                                tokio::time::sleep(Duration::from_secs(2)).await;
                                app_for_shutdown.shutdown_after_update().await;
                            });
                        }
                    }
                    Ok(UpdateAttempt::DryRun { command_line }) => {
                        self.clear_update_cancel_if_current(generation);
                        self.set_dry_run_command_if_current(generation, command_line);
                        let _ = self.set_attempt_if_current(generation, UpdateAttemptState::Idle);
                    }
                    Ok(UpdateAttempt::NotificationOnly { .. }) => {
                        self.clear_update_cancel_if_current(generation);
                        let _ = self.set_attempt_if_current(generation, UpdateAttemptState::Idle);
                    }
                    Err(error) => {
                        self.clear_update_cancel_if_current(generation);
                        self.apply_install_error(generation, &prepared, error);
                    }
                }
            }
            Err(UpdateError::Cancelled) => {
                self.clear_update_cancel_if_current(generation);
                self.set_cancelled_if_current(generation, version);
            }
            Err(error) => {
                self.clear_update_cancel_if_current(generation);
                if cancel.is_cancelled() {
                    self.set_cancelled_if_current(generation, version);
                } else {
                    self.apply_prepare_error(generation, version, error);
                }
            }
        }
    }

    /// Confirms the dialog: closes it and starts the download attempt.
    pub fn confirm_update(&self) {
        let UpdateAttemptState::Confirming { version } = self.update_attempt() else {
            return;
        };
        if !self.install_kind().is_installable() {
            self.dismiss_confirmation();
            return;
        }
        if self.update_task_in_flight() {
            self.reject_confirmation(&version, "another update task is still in flight");
            return;
        }
        let Some(release) = self.release_info.read().clone() else {
            self.reject_confirmation(&version, "no release payload is ready to install");
            return;
        };
        let release_version = release.version.as_ref().map(ToString::to_string);
        if release_version.as_deref() != Some(version.as_str()) {
            self.reject_confirmation(&version, "release version does not match the confirmation");
            return;
        }
        if !version_is_newer_than_running(&version) {
            self.reject_confirmation(&version, "release is not newer than the running version");
            return;
        }
        let initial_total = initial_download_total(&release, &version);

        let mut dry = self.dry_run_command;
        dry.set(None);
        let cancel = CancelFlag::new();
        {
            let mut cancel_slot = self.update_cancel;
            cancel_slot.set(Some(cancel.clone()));
        }
        {
            let mut url_slot = self.update_attempt_release_url;
            url_slot.set(Some(release.url.clone()));
        }
        let generation = self.begin_update_task();
        self.set_attempt(UpdateAttemptState::Downloading {
            version: version.clone(),
            received: 0,
            total: initial_total,
        });

        let app = *self;
        let install_kind = self.install_kind();
        spawn(async move {
            let _task_guard = UpdateTaskGuard { app, generation };
            let progress_version = version.clone();
            let mut progress = move |received: u64, total: u64| {
                app.report_download_progress(generation, &progress_version, received, total);
            };
            let result =
                prepare_update_with_kind(&release, install_kind, &cancel, &mut progress).await;
            drop(progress);
            app.handle_prepare_result(generation, &version, result, &cancel);
        });
    }

    /// Cancels an in-flight download and returns to Available.
    pub fn cancel_download(&self) {
        let UpdateAttemptState::Downloading { version, .. } = self.update_attempt() else {
            return;
        };
        let flag = self.update_cancel.read().clone();
        if let Some(flag) = flag {
            flag.cancel();
        }
        let mut cancel_slot = self.update_cancel;
        cancel_slot.set(None);
        self.set_attempt(UpdateAttemptState::Cancelled { version });
    }

    fn apply_prepare_error(&self, generation: u64, version: &str, error: UpdateError) {
        if !self.is_current_update_generation(generation) {
            return;
        }
        let release_url = self.update_attempt_release_url.read().clone();
        let (stage, message) = match error {
            UpdateError::Cancelled => {
                self.set_cancelled_if_current(generation, version);
                return;
            }
            UpdateError::Refused(message) => {
                warn!(%message, "update attempt refused");
                self.set_attempt(UpdateAttemptState::Idle);
                return;
            }
            UpdateError::Download(message) => {
                warn!(%message, "update download failed");
                (
                    UpdateFailureStage::Download,
                    download_failure_message(version),
                )
            }
            UpdateError::Verify(message) => {
                warn!(%message, "update verification failed");
                (UpdateFailureStage::Verify, verify_failure_message())
            }
            UpdateError::Install(message) => {
                warn!(%message, "update install failed");
                (UpdateFailureStage::Install, install_failure_message(false))
            }
        };
        self.set_attempt(UpdateAttemptState::Failed {
            stage,
            version: version.to_owned(),
            message,
            installer_path: None,
            release_url,
        });
    }

    fn apply_install_error(
        &self,
        generation: u64,
        prepared: &crate::updates::PreparedUpdate,
        error: UpdateError,
    ) {
        if !self.is_current_update_generation(generation) {
            return;
        }
        warn!(error = %error, "update handoff launch failed");
        let installer_path = prepared
            .installer_path
            .is_file()
            .then(|| prepared.installer_path.clone());
        let release_url = Some(prepared.release_url.clone());
        {
            let mut url_slot = self.update_attempt_release_url;
            url_slot.set(release_url.clone());
        }
        self.set_attempt(UpdateAttemptState::Failed {
            stage: UpdateFailureStage::Install,
            version: prepared.attempted_version.clone(),
            message: install_failure_message(installer_path.is_some()),
            installer_path,
            release_url,
        });
    }

    /// Retries a stalled attempt after clearing a stale marker (30-minute bound).
    pub fn retry_stalled_attempt_from(&self, origin: UpdatePromptOrigin) {
        let Ok(directory) = crate::updates::handoff::updates_dir() else {
            warn!("could not resolve the update staging folder for retry");
            return;
        };
        self.retry_stalled_attempt_in(&directory, origin);
    }

    /// Retries a stalled attempt from the sidebar by default.
    #[allow(dead_code)]
    pub fn retry_stalled_attempt(&self) {
        self.retry_stalled_attempt_from(UpdatePromptOrigin::Sidebar);
    }

    /// Refreshes the stored age of a stalled marker (so Try again becomes
    /// available once 30 minutes pass without requiring a relaunch).
    pub(crate) fn refresh_stalled_marker_age(&self) {
        let UpdateAttemptState::DidNotComplete {
            version,
            installer_path,
            ..
        } = self.update_attempt()
        else {
            return;
        };
        let Ok(directory) = crate::updates::handoff::updates_dir() else {
            return;
        };
        let Ok(Some(marker)) = crate::updates::handoff::read_attempt_marker(
            &crate::updates::handoff::attempt_marker_path(&directory),
        ) else {
            return;
        };
        self.set_attempt(UpdateAttemptState::DidNotComplete {
            version,
            marker_age: marker_age(&marker),
            installer_path,
        });
    }

    pub(crate) fn retry_stalled_attempt_in(&self, directory: &Path, origin: UpdatePromptOrigin) {
        let UpdateAttemptState::DidNotComplete { marker_age, .. } = self.update_attempt() else {
            return;
        };
        if marker_age < STALE_ATTEMPT_MIN_AGE {
            return;
        }
        match crate::updates::handoff::clear_stale_attempt_marker(directory, STALE_ATTEMPT_MIN_AGE)
        {
            Ok(true) => {
                if let Some((version, url)) = self.available_release() {
                    {
                        let mut origin_slot = self.update_prompt_origin;
                        origin_slot.set(Some(origin));
                    }
                    let mut url_slot = self.update_attempt_release_url;
                    url_slot.set(Some(url));
                    self.set_attempt(UpdateAttemptState::Confirming { version });
                } else {
                    self.set_attempt(UpdateAttemptState::Idle);
                }
            }
            Ok(false) => debug!("stalled update marker is not clearable yet"),
            Err(error) => warn!(%error, "could not clear the stalled update marker"),
        }
    }

    fn reconcile_updates_on_startup(&self) {
        let Ok(directory) = crate::updates::handoff::updates_dir() else {
            warn!("could not resolve the update staging folder for startup reconciliation");
            return;
        };
        match crate::updates::handoff::reconcile_update_state(&directory) {
            Ok(reconciliation) => self.apply_reconciliation(&reconciliation, &directory),
            Err(error) => warn!(%error, "could not reconcile the previous update attempt"),
        }
    }

    pub(crate) fn apply_reconciliation(&self, reconciliation: &Reconciliation, directory: &Path) {
        let mapped = map_reconciliation(reconciliation, fgc_core::VERSION, directory);
        self.set_attempt(mapped.state.clone());
        {
            let mut url_slot = self.update_attempt_release_url;
            url_slot.set(mapped.release_url.clone());
        }
        if let Some(message) = mapped.success_message {
            self.notify(message);
        }
        if matches!(
            reconciliation,
            Reconciliation::ResultOk { .. }
                | Reconciliation::ResultFailed { .. }
                | Reconciliation::None
        ) {
            let report = crate::updates::handoff::clean_stale_staged_files(
                directory,
                mapped.keep_installer.as_deref(),
            );
            debug!(
                removed = report.removed.len(),
                skipped = report.skipped.len(),
                "cleaned stale update staging files"
            );
        }
    }

    /// MagicDNS name of this device, once Tailscale detection has returned.
    #[must_use]
    pub fn tailscale_dns_name(&self) -> Option<String> {
        match self.tailscale_status()?.state {
            TailscaleState::Ready { dns_name, .. } if !dns_name.trim().is_empty() => {
                Some(dns_name.trim().to_owned())
            }
            _ => None,
        }
    }

    /// Base URL for the selected scope, including the Tailscale prefix.
    fn current_base_url(&self) -> String {
        let dns_name = self.tailscale_dns_name();
        remote_access::base_url(&self.state.peek(), dns_name.as_deref())
    }

    /// True while Tailscale-only auto-start is waiting for the first address.
    fn needs_tailscale_address(&self) -> bool {
        let (tailscale, local) = {
            let state = self.state.peek();
            (
                remote_access::is_tailscale_enabled(&state),
                remote_access::is_local_enabled(&state),
            )
        };
        tailscale && !local && self.tailscale_status().is_none()
    }

    /// True when a Tailscale auto-start can run now that detection has returned.
    fn should_start_after_detection(&self) -> bool {
        let state = self.state.peek();
        let overlay = &state.settings.overlay;
        overlay.auto_start
            && remote_access::is_tailscale_enabled(&state)
            && !self.server.is_running()
            && !self.server.busy()
    }

    /// Rebuilds projected asset URLs after a Tailscale address becomes known.
    fn refresh_base_url(&self) {
        let base_url = self.current_base_url();
        if self.server.base_url() != base_url {
            self.server.set_base_url(base_url);
            if self.server.is_running() {
                self.server
                    .project_force(&self.state.peek(), &self.catalog.peek());
            }
        }
    }

    /// Reads the installed Tailscale client off the UI thread.
    ///
    /// The last known result stays visible while a refresh runs, so revisiting
    /// Settings does not briefly hide the generated URLs.
    pub fn refresh_tailscale(&self) {
        let app = *self;
        let mut slot = self.tailscale;
        spawn(async move {
            let detected = tokio::task::spawn_blocking(crate::tailscale::detect).await;
            let status = detected.unwrap_or_else(|error| TailscaleStatus {
                executable: None,
                version: None,
                state: TailscaleState::Unavailable {
                    reason: format!("detection task failed: {error}"),
                },
            });
            slot.set(Some(status));
            app.refresh_base_url();
            if app.should_start_after_detection() {
                app.start_server();
            }
        });
    }

    /// Checks GitHub for a newer release without blocking the UI.
    ///
    /// A second check is ignored while one is already in flight. The release
    /// check is kept separate from the active attempt state so it can never
    /// overwrite a download, verification or install in progress.
    pub fn refresh_update(&self) {
        let mut status = self.update_status;
        if matches!(*status.peek(), UpdateStatus::Checking) {
            return;
        }
        status.set(UpdateStatus::Checking);
        {
            let mut failed = self.update_check_failed;
            failed.set(false);
        }
        let app = *self;
        spawn(async move {
            let failed = match check_latest_release().await {
                Ok(info) => {
                    {
                        let mut url_slot = app.last_release_url;
                        url_slot.set(Some(info.url.clone()));
                    }
                    {
                        let mut info_slot = app.release_info;
                        info_slot.set(Some(info.clone()));
                    }
                    let next = compare_to_current(info);
                    if next.is_available() {
                        let mut snapshot = app.last_available_status;
                        snapshot.set(Some(next.clone()));
                    } else {
                        let mut snapshot = app.last_available_status;
                        snapshot.set(None);
                    }
                    Some(next)
                }
                Err(message) => {
                    warn!(%message, "update check failed");
                    None
                }
            };
            if let Some(next) = failed {
                if matches!(
                    app.update_attempt(),
                    UpdateAttemptState::Failed {
                        stage: UpdateFailureStage::Check,
                        ..
                    }
                ) {
                    app.set_attempt(UpdateAttemptState::Idle);
                }
                {
                    let mut failed_slot = app.update_check_failed;
                    failed_slot.set(false);
                }
                if let UpdateStatus::Available { latest, .. } = &next {
                    app.on_available_release(latest);
                }
                let mut slot = app.update_status;
                slot.set(next);
            } else {
                {
                    let mut failed_slot = app.update_check_failed;
                    failed_slot.set(true);
                }
                let restored = app.last_available_status.read().clone();
                let next = restored.unwrap_or_else(|| UpdateStatus::Failed {
                    message: UPDATE_CHECK_FAILED_MESSAGE.to_owned(),
                });
                let mut slot = app.update_status;
                slot.set(next);
            }
        });
    }

    fn on_available_release(&self, latest: &str) {
        let old_version = match self.update_attempt() {
            UpdateAttemptState::Failed { version, .. }
            | UpdateAttemptState::Cancelled { version }
                if !version.is_empty() =>
            {
                Some(version)
            }
            _ => None,
        };
        if let Some(old) = old_version
            && old != latest
        {
            self.set_attempt(UpdateAttemptState::Idle);
            let mut url_slot = self.update_attempt_release_url;
            url_slot.set(None);
        }
    }

    /// Whether Browser Source URLs are currently revealed in the UI.
    #[must_use]
    pub fn urls_visible(&self) -> bool {
        *self.reveal_urls.read()
    }

    /// Shows or hides Browser Source URLs across the app.
    pub fn set_urls_visible(&self, visible: bool) {
        let mut reveal_urls = self.reveal_urls;
        reveal_urls.set(visible);
    }

    /// Whether connected overlays are currently visible.
    #[must_use]
    pub fn overlays_visible(&self) -> bool {
        *self.overlay_visible.read()
    }

    /// Shows or hides every connected overlay with the existing `show` message.
    pub fn set_overlays_visible(&self, visible: bool) {
        let mut overlay_visible = self.overlay_visible;
        overlay_visible.set(visible);
        self.server.broadcast(Outbound::Show { visible });
    }

    /// Whether new Browser Source URLs should request an opaque background.
    #[must_use]
    pub fn background_opaque(&self) -> bool {
        *self.background_opaque.read()
    }

    /// Chooses opaque or transparent backgrounds for every connected overlay.
    ///
    /// This is session-only. The generated Browser Source URLs carry the mode
    /// for new sources, and a cached `background` section updates sources that
    /// are already connected.
    pub fn set_background_opaque(&self, opaque: bool) {
        let mut background_opaque = self.background_opaque;
        background_opaque.set(opaque);
        self.server.broadcast(background_outbound(opaque));
    }

    /// Bundled overlays currently included in the auto scene switcher.
    #[must_use]
    pub fn auto_overlay_included(&self) -> Vec<String> {
        self.auto_overlay_included.read().clone()
    }

    /// Included overlay currently shown by the auto scene switcher.
    #[must_use]
    pub fn auto_overlay_active(&self) -> Option<String> {
        self.auto_overlay_active.read().clone()
    }

    /// Includes or removes one bundled overlay from the scene switcher.
    pub fn set_auto_overlay_included(&self, file: &str, include: bool) {
        if !SCENE_OVERLAY_FILES.contains(&file) {
            return;
        }

        let mut included = self.auto_overlay_included();
        if include {
            if !included.iter().any(|item| item == file) {
                included.push(file.to_owned());
            }
        } else {
            included.retain(|item| item != file);
        }

        let active = self
            .auto_overlay_active()
            .filter(|active| included.contains(active))
            .or_else(|| included.first().cloned());
        self.update_auto_overlay(included, active);
    }

    /// Makes an included overlay the active scene.
    pub fn set_auto_overlay_active(&self, file: &str) {
        let included = self.auto_overlay_included();
        if included.iter().any(|item| item == file) {
            self.update_auto_overlay(included, Some(file.to_owned()));
        }
    }

    /// Activates the fixed bundled-overlay position for controller key `1`–`9`
    /// and `0` (tenth scene). Scenes past the tenth have no number key.
    pub fn activate_auto_overlay_number(&self, number: u8) {
        let index = if number == 0 {
            9
        } else {
            usize::from(number - 1)
        };
        let Some(file) = SCENE_OVERLAY_FILES.get(index) else {
            return;
        };
        self.set_auto_overlay_active(file);
    }

    /// Cycles through the included scenes by one position.
    pub fn cycle_auto_overlay(&self, direction: i8) {
        let included = self.auto_overlay_included();
        if included.is_empty() {
            return;
        }

        let current = self.auto_overlay_active();
        let index = current
            .as_deref()
            .and_then(|active| included.iter().position(|file| file == active))
            .unwrap_or(0);
        let len = i64::try_from(included.len()).unwrap_or(i64::MAX);
        let next = (index as i64 + i64::from(direction)).rem_euclid(len) as usize;
        self.set_auto_overlay_active(&included[next]);
    }

    /// Registers the root component's channel for timer run commands.
    pub(crate) fn set_timer_control_channel(
        &self,
        sender: mpsc::UnboundedSender<(ControlTimerCommand, String)>,
    ) {
        let mut channel = self.timer_control;
        channel.set(Some(sender));
    }

    /// Stores the inverse of one accepted remote write.
    pub(crate) fn record_undo(&self, token: String, restore: impl FnOnce() + 'static) {
        let mut undo = self.undo;
        let mut entries = undo.write();
        let now = Instant::now();
        entries.retain(|_, entry| now.duration_since(entry.issued) < UNDO_TTL);
        let oldest = (entries.len() >= UNDO_CACHE_LIMIT && !entries.contains_key(&token))
            .then(|| {
                entries
                    .iter()
                    .min_by_key(|(_, entry)| entry.issued)
                    .map(|(token, _)| token.clone())
            })
            .flatten();
        if let Some(oldest) = oldest {
            entries.remove(&oldest);
        }
        entries.insert(
            token,
            UndoEntry {
                issued: now,
                restore: Box::new(restore),
            },
        );
    }

    fn match_snapshot(&self) -> (Option<Match>, Vec<Match>) {
        let state = self.state.peek();
        (state.current_match.clone(), state.matches.clone())
    }

    fn restore_match_snapshot(&self, snapshot: (Option<Match>, Vec<Match>)) {
        self.mutate(move |state| {
            state.current_match = snapshot.0;
            state.matches = snapshot.1;
        });
    }

    fn timer_snapshot(&self) -> TimerSettings {
        self.state.peek().settings.timer.clone()
    }

    fn restore_timer_snapshot(&self, settings: TimerSettings) {
        self.mutate(move |state| state.settings.timer = settings);
    }

    fn with_match_undo(&self, token: &str, apply: impl FnOnce()) {
        let snapshot = self.match_snapshot();
        let store = *self;
        apply();
        store.record_undo(token.to_owned(), move || {
            store.restore_match_snapshot(snapshot)
        });
    }

    fn with_timer_undo(&self, token: &str, apply: impl FnOnce()) {
        let settings = self.timer_snapshot();
        let store = *self;
        apply();
        store.record_undo(token.to_owned(), move || {
            store.restore_timer_snapshot(settings)
        });
    }

    /// Applies one validated hardware-controller action on the UI task.
    pub fn apply_control_action(&self, action: ControlAction) {
        match action {
            ControlAction::Show => self.set_overlays_visible(true),
            ControlAction::Hide => self.set_overlays_visible(false),
            ControlAction::ForceUpdate => self.force_update(),
            ControlAction::SetScene(file) => {
                if SCENE_OVERLAY_FILES.contains(&file.as_str()) {
                    self.set_auto_overlay_included(&file, true);
                    self.set_auto_overlay_active(&file);
                }
            }
            ControlAction::NextScene => self.cycle_auto_overlay(1),
            ControlAction::PreviousScene => self.cycle_auto_overlay(-1),
            ControlAction::Undo(token) => {
                let mut undo = self.undo;
                let entry = undo.write().remove(&token);
                if let Some(entry) = entry {
                    (entry.restore)();
                }
            }
            ControlAction::WithUndo { action, undo } => match *action {
                ControlAction::Timer(command) => {
                    let sender = self.timer_control.peek().clone();
                    if let Some(sender) = sender {
                        let _ = sender.send((command, undo));
                    }
                }
                action => self.apply_match_write(action, &undo),
            },
            action => self.apply_match_write(action, ""),
        }
    }

    fn apply_match_write(&self, action: ControlAction, undo: &str) {
        match action {
            ControlAction::SetMatchTitle { value } => self.with_match_undo(undo, move || {
                self.update_match(move |current| current.title = value);
            }),
            ControlAction::SetMatchSubtitle { value } => self.with_match_undo(undo, move || {
                self.update_match(move |current| current.subtitle = value);
            }),
            ControlAction::SetMatchScheduledAt { value } => {
                self.with_match_undo(undo, move || self.set_match_scheduled_at(value));
            }
            ControlAction::SetMatchFirstTo { value } => {
                self.with_match_undo(undo, move || self.set_match_first_to(value));
            }
            ControlAction::SetMatchStatus { status } => {
                let status = match status {
                    ControlMatchStatus::Pre => MatchStatus::Pre,
                    ControlMatchStatus::Live => MatchStatus::Live,
                    ControlMatchStatus::Post => MatchStatus::Post,
                };
                self.with_match_undo(undo, move || self.set_match_status(status));
            }
            ControlAction::SetMatchSide { side } => {
                let side = match side {
                    ControlMatchSide::Neutral => Side::Neutral,
                    ControlMatchSide::HomeAttacks => Side::HomeAttacks,
                    ControlMatchSide::HomeDefends => Side::HomeDefends,
                };
                self.with_match_undo(undo, move || self.set_match_side(side));
            }
            ControlAction::SetMatchTournament { value } => {
                self.with_match_undo(undo, move || {
                    self.update_match(move |current| {
                        current.tournament_id = value.map(TournamentId::from_raw);
                    });
                });
            }
            ControlAction::SetMatchTeam { team, value } => {
                let team = control_team(team);
                self.with_match_undo(undo, move || {
                    self.set_match_team(team, value.map(TeamId::from_raw));
                });
            }
            ControlAction::SetMatchRecord { team, value } => {
                self.with_match_undo(undo, move || {
                    self.update_match(move |current| match control_team(team) {
                        TeamSide::A => current.team_a_record = value,
                        TeamSide::B => current.team_b_record = value,
                    });
                });
            }
            ControlAction::SetSwapSides { enabled } => {
                self.with_match_undo(undo, move || {
                    self.update_match(move |current| current.swap_sides = enabled);
                });
            }
            ControlAction::SetManualScoring { enabled } => {
                self.with_match_undo(undo, move || self.set_manual_scoring(enabled));
            }
            ControlAction::SetManualScore { team, score } => {
                let team = control_team(team);
                self.with_match_undo(undo, move || self.set_manual_score(team, score));
            }
            ControlAction::ScoreAdjust { team, delta } => {
                let team = control_team(team);
                self.with_match_undo(undo, move || {
                    let current = self.state.peek().current_match.clone();
                    let Some(current) = current else { return };
                    let (a, b) = match &current.scoring {
                        Scoring::Manual { a, b } => (*a, *b),
                        Scoring::Derived => derived_scores(&current),
                    };
                    let score = if team == TeamSide::A { a } else { b };
                    let next = if delta > 0 {
                        score.saturating_add(1)
                    } else {
                        score.saturating_sub(1)
                    };
                    self.set_manual_scoring(true);
                    self.set_manual_score(team, next);
                });
            }
            ControlAction::SaveCurrentMatch => {
                self.with_match_undo(undo, move || self.save_current_match());
            }
            ControlAction::LoadSavedMatch { id } => {
                self.with_match_undo(undo, move || {
                    self.load_saved_match(MatchId::from_raw(id));
                });
            }
            ControlAction::DeleteSavedMatch { id } => {
                self.with_match_undo(undo, move || {
                    self.delete_saved_match(MatchId::from_raw(id));
                });
            }
            ControlAction::CreateMatch => {
                self.with_match_undo(undo, move || self.create_match());
            }
            ControlAction::Timer(_) => {}
            ControlAction::SetTimerMode { mode } => {
                let mode = match mode {
                    ControlTimerMode::CountUp => TimerMode::CountUp,
                    ControlTimerMode::CountDown => TimerMode::CountDown,
                    ControlTimerMode::Target => TimerMode::Target,
                    ControlTimerMode::Scheduled => TimerMode::Scheduled,
                };
                self.with_timer_undo(undo, move || self.set_timer_mode(mode));
            }
            ControlAction::SetTimerAlignment { alignment } => {
                let alignment = match alignment {
                    ControlTimerAlignment::Left => TimerAlignment::Left,
                    ControlTimerAlignment::Center => TimerAlignment::Center,
                    ControlTimerAlignment::Right => TimerAlignment::Right,
                };
                self.with_timer_undo(undo, move || self.set_timer_alignment(alignment));
            }
            ControlAction::SetTimerLeadingZeroes { enabled } => {
                self.with_timer_undo(undo, move || self.set_timer_leading_zeroes(enabled));
            }
            ControlAction::SetTimerShowHours { enabled } => {
                self.with_timer_undo(undo, move || self.set_timer_show_hours(enabled));
            }
            ControlAction::SetTimerStandalone { enabled } => {
                self.with_timer_undo(undo, move || self.set_timer_standalone(enabled));
            }
            ControlAction::SetCurrentMap { index } => {
                self.with_match_undo(undo, move || self.set_current_map(Some(index)));
            }
            ControlAction::ClearCurrentMap => {
                self.with_match_undo(undo, move || self.set_current_map(None));
            }
            ControlAction::SetMapPick { index, team } => {
                let team = control_optional_team(team);
                self.with_match_undo(undo, move || {
                    let loser_picks = self
                        .state
                        .peek()
                        .current_match
                        .as_ref()
                        .is_some_and(|current| current.loser_picks);
                    if !loser_picks {
                        self.set_map_chosen_by(index, team);
                    }
                });
            }
            ControlAction::SetMapResult { index, outcome } => {
                self.with_match_undo(undo, move || match outcome {
                    ControlMapOutcome::A => {
                        self.set_map_scores(index, 1, 0);
                        self.set_map_completed(index, true);
                    }
                    ControlMapOutcome::B => {
                        self.set_map_scores(index, 0, 1);
                        self.set_map_completed(index, true);
                    }
                    ControlMapOutcome::Draw => {
                        self.set_map_scores(index, 0, 0);
                        self.set_map_completed(index, true);
                    }
                    ControlMapOutcome::Unplayed => self.set_map_completed(index, false),
                });
            }
            ControlAction::SetMapName { index, value } => {
                let mode = self.catalog.peek().game_mode_for_map_name(&value);
                self.with_match_undo(undo, move || {
                    self.update_match(move |current| {
                        set_map_name(current, index, &value, &mode);
                    });
                });
            }
            ControlAction::SetMapMode { index, mode } => {
                let use_derived = mode.trim().is_empty();
                let (name, derived) = {
                    let state = self.state.peek();
                    let name = state
                        .current_match
                        .as_ref()
                        .and_then(|current| current.maps.get(index))
                        .map(|map| map.name.clone())
                        .unwrap_or_default();
                    let derived = self.catalog.peek().game_mode_for_map_name(&name);
                    (name, derived)
                };
                self.with_match_undo(undo, move || {
                    if use_derived {
                        self.update_match(move |current| {
                            set_map_name(current, index, &name, &derived);
                        });
                    } else {
                        self.update_match(move |current| set_map_mode(current, index, &mode));
                    }
                });
            }
            ControlAction::SetMapScores {
                index,
                score_a,
                score_b,
            } => {
                self.with_match_undo(undo, move || {
                    self.set_map_scores(index, score_a, score_b);
                });
            }
            ControlAction::SetMapCompleted { index, enabled } => {
                self.with_match_undo(undo, move || self.set_map_completed(index, enabled));
            }
            ControlAction::InsertMap { index } => {
                self.with_match_undo(undo, move || self.insert_map(index));
            }
            ControlAction::RemoveMap { index } => {
                self.with_match_undo(undo, move || self.remove_map(index));
            }
            ControlAction::MoveMap { index, direction } => {
                self.with_match_undo(undo, move || self.move_map(index, isize::from(direction)));
            }
            ControlAction::ResetMaps => {
                self.with_match_undo(undo, move || self.reset_maps());
            }
            ControlAction::ResetHeroBans => {
                self.with_match_undo(undo, move || self.reset_hero_bans());
            }
            ControlAction::SetFirstBanTeam { index, team } => {
                let team = control_optional_team(team);
                self.with_match_undo(undo, move || self.set_first_ban_team(index, team));
            }
            ControlAction::SetHeroBan { index, team, hero } => {
                let team = control_team(team);
                self.with_match_undo(undo, move || self.set_hero_ban(index, team, &hero));
            }
            ControlAction::SetMapPoolIncluded { name, enabled } => {
                self.with_match_undo(undo, move || self.set_map_pool_included(&name, enabled));
            }
            ControlAction::MoveMapPool { .. } => {
                // Map pool is alphabetical; manual ordering is no longer used.
            }
            ControlAction::Show
            | ControlAction::Hide
            | ControlAction::ForceUpdate
            | ControlAction::SetScene(_)
            | ControlAction::NextScene
            | ControlAction::PreviousScene
            | ControlAction::Undo(_)
            | ControlAction::WithUndo { .. } => {}
        }
    }

    /// Drains control actions on the Dioxus UI task.
    ///
    /// The receiver outlives the page that triggered the server start, so it is
    /// spawned at the root scope. A page-scoped task would be dropped when the
    /// user navigates away, closing the channel and making every remote write
    /// fail as `control_unavailable`.
    pub fn spawn_control_receiver(&self, mut receiver: mpsc::UnboundedReceiver<ControlAction>) {
        let store = *self;
        spawn_forever(async move {
            while let Some(action) = receiver.recv().await {
                store.apply_control_action(action);
            }
        });
    }

    fn update_auto_overlay(&self, included: Vec<String>, active: Option<String>) {
        let (included, active) = canonical_auto_overlay(included, active);
        let mut included_signal = self.auto_overlay_included;
        let mut active_signal = self.auto_overlay_active;
        included_signal.set(included.clone());
        active_signal.set(active.clone());

        if let Some(frame) = auto_overlay_outbound(&included, active.as_deref()) {
            self.server.broadcast(frame);
        }
        self.server.set_remote_data(self.remote_data_snapshot());
    }

    /// Number of bundled and user assets in the current catalogue.
    #[must_use]
    #[allow(dead_code)]
    pub fn asset_count(&self) -> usize {
        self.catalog.read().len()
    }

    /// Clears the error banner.
    pub fn dismiss_error(&self) {
        let mut last_error = self.last_error;
        last_error.set(None);
    }

    /// Clears the success message.
    pub fn dismiss_notice(&self) {
        let mut notice = self.notice;
        notice.set(None);
    }

    /// Surfaces a user-facing error through the banner and a toast.
    pub fn report_error(&self, message: impl Into<String>) {
        let mut last_error = self.last_error;
        last_error.set(Some(message.into()));
    }

    /// Surfaces a user-facing success message through a toast.
    pub fn notify(&self, message: impl Into<String>) {
        let mut notice = self.notice;
        notice.set(Some(message.into()));
    }

    /// Replaces the local control password and applies it to a running server.
    pub fn set_control_token(&self, token: String) {
        match crate::control::save_token(&token) {
            Ok(token) => {
                self.server.set_control_token(token);
                self.server.clear_control_error();
                if self.server.is_running() {
                    self.restart_server();
                }
                self.notify("Control password saved.");
            }
            Err(error) => {
                self.server.set_control_error(error.clone());
                self.report_error(error);
            }
        }
    }

    /// Generates a fresh local control password and applies it to a running server.
    pub fn regenerate_control_token(&self) {
        match crate::control::create_token() {
            Ok(token) => {
                self.server.set_control_token(token);
                self.server.clear_control_error();
                if self.server.is_running() {
                    self.restart_server();
                }
                self.notify("Control password regenerated.");
            }
            Err(error) => {
                self.server.set_control_error(error);
                self.report_error("Could not regenerate the control password.");
            }
        }
    }

    /// Applies a mutation, validates the result and reprojects it.
    ///
    /// Validation repairs are logged rather than shown as errors because the
    /// persisted model is expected to heal itself after malformed edits.
    pub fn mutate(&self, mutate: impl FnOnce(&mut AppState)) {
        let mut state_signal = self.state;
        let repairs = {
            let mut state = state_signal.write();
            mutate(&mut state);
            validate_and_repair(&mut state)
        };
        for repair in &repairs {
            warn!(?repair, "repaired invalid state");
        }

        self.rebuild_catalog();
        let mut dirty = self.dirty;
        dirty.set(true);
        self.reproject();
    }

    /// Changes the overlay server port and restarts a running listener.
    pub fn set_port(&self, port: u16) {
        let port = port.clamp(1, u16::MAX);
        if self.state.peek().settings.overlay.port == port {
            return;
        }
        self.mutate(|state| state.settings.overlay.port = port);
        self.apply_network_change();
    }

    /// Enables or disables local network access without changing Tailscale.
    pub fn set_local_network(&self, enabled: bool) {
        let current = self.state.peek().settings.overlay.allow_lan;
        if current == enabled {
            return;
        }
        self.mutate(move |state| {
            let overlay = &mut state.settings.overlay;
            overlay.allow_lan = enabled;
            if !enabled && overlay.remote_access == RemoteAccessMode::Lan {
                overlay.remote_access = RemoteAccessMode::Off;
            } else if enabled && overlay.remote_access == RemoteAccessMode::Off {
                overlay.remote_access = RemoteAccessMode::Lan;
            }
        });
        self.apply_network_change();
    }

    /// Enables or disables Tailscale Serve without changing local network access.
    pub fn set_tailscale(&self, enabled: bool) {
        let active =
            self.state.peek().settings.overlay.remote_access == RemoteAccessMode::Tailscale;
        if active == enabled {
            return;
        }
        self.mutate(move |state| {
            let overlay = &mut state.settings.overlay;
            overlay.remote_access = if enabled {
                RemoteAccessMode::Tailscale
            } else if overlay.allow_lan {
                RemoteAccessMode::Lan
            } else {
                RemoteAccessMode::Off
            };
        });
        self.apply_network_change();
    }

    /// Starts the overlay server automatically on the next application launch.
    pub fn set_auto_start(&self, auto_start: bool) {
        if self.state.peek().settings.overlay.auto_start == auto_start {
            return;
        }
        self.mutate(|state| state.settings.overlay.auto_start = auto_start);
    }

    /// Enables or disables the startup update check.
    pub fn set_check_for_updates(&self, enabled: bool) {
        if self.state.peek().settings.updates.check_on_startup == enabled {
            return;
        }
        self.mutate(|state| state.settings.updates.check_on_startup = enabled);
    }

    /// Switches between served asset URLs and inline data URLs.
    pub fn set_asset_mode(&self, mode: AssetMode) {
        if self.server.asset_mode() == mode {
            return;
        }
        self.server.set_asset_mode(mode);
        self.reproject();
    }

    /// Changes the timer counting mode.
    pub fn set_timer_mode(&self, mode: TimerMode) {
        if self.state.peek().settings.timer.mode == mode {
            return;
        }
        self.mutate(|state| state.settings.timer.mode = mode);
    }

    /// Changes the timer text alignment.
    pub fn set_timer_alignment(&self, alignment: TimerAlignment) {
        if self.state.peek().settings.timer.alignment == alignment {
            return;
        }
        self.mutate(|state| state.settings.timer.alignment = alignment);
    }

    /// Toggles zero-padding for single-digit timer values.
    pub fn set_timer_leading_zeroes(&self, leading_zeroes: bool) {
        if self.state.peek().settings.timer.leading_zeroes == leading_zeroes {
            return;
        }
        self.mutate(|state| state.settings.timer.leading_zeroes = leading_zeroes);
    }

    /// Toggles hour digits on the timer overlay.
    pub fn set_timer_show_hours(&self, show_hours: bool) {
        if self.state.peek().settings.timer.show_hours == show_hours {
            return;
        }
        self.mutate(|state| state.settings.timer.show_hours = show_hours);
    }

    /// Toggles the standalone timer layout.
    pub fn set_timer_standalone(&self, standalone: bool) {
        if self.state.peek().settings.timer.standalone == standalone {
            return;
        }
        self.mutate(|state| state.settings.timer.standalone = standalone);
    }

    /// Changes the built-in overlay theme.
    ///
    /// The overlays pick the change up from the next `theme` broadcast, so a
    /// theme switch never needs a rebuild.
    pub fn set_theme(&self, theme: ThemePreset) {
        if self.state.peek().settings.display.theme == theme {
            return;
        }
        self.mutate(|state| state.settings.display.theme = theme);
    }

    /// Replaces the imported theme tokens.
    pub fn set_theme_tokens(&self, tokens: Option<BTreeMap<String, String>>) {
        if self.state.peek().settings.display.theme_tokens == tokens {
            return;
        }
        self.mutate(|state| state.settings.display.theme_tokens = tokens);
    }

    /// Opens the file picker and imports an overlay theme file.
    pub fn import_theme(&self) {
        let this = *self;
        spawn(async move {
            let picked = tokio::task::spawn_blocking(crate::assets_io::pick_theme_file).await;
            let path = match picked {
                Ok(path) => path,
                Err(error) => {
                    this.report_error(format!("The file picker failed: {error}"));
                    return;
                }
            };
            let Some(path) = path else {
                return;
            };

            let read = tokio::task::spawn_blocking(move || {
                std::fs::read_to_string(&path)
                    .map_err(|error| format!("Could not read the theme file: {error}"))
                    .and_then(|text| parse_theme_json(&text).map_err(|error| error.to_string()))
            })
            .await;

            match read {
                Ok(Ok(tokens)) => {
                    let count = tokens.len();
                    this.set_theme_tokens(Some(tokens));
                    this.notify(format!("Imported {count} theme tokens."));
                }
                Ok(Err(message)) => this.report_error(message),
                Err(error) => this.report_error(format!("The theme read task failed: {error}")),
            }
        });
    }

    /// Returns the merged bundled and user asset catalogue.
    #[must_use]
    pub fn catalog(&self) -> AssetCatalog {
        self.catalog.peek().clone()
    }

    /// Creates the default current match with eight empty map slots.
    pub fn create_match(&self) {
        let match_state = new_match();
        self.mutate(move |state| state.current_match = Some(match_state));
    }

    /// Sets the scheduled start of the current match, as typed into a
    /// `datetime-local` field. An empty value clears it.
    pub fn set_match_scheduled_at(&self, value: String) {
        let scheduled = if value.trim().is_empty() {
            None
        } else {
            Some(value)
        };
        self.update_match(|current| current.scheduled_at = scheduled);
    }

    /// Saves a snapshot of the current match into the saved-match library.
    ///
    /// A match with the same id is replaced, so saving twice does not create
    /// duplicates. The current match itself is left unchanged and stays live.
    pub fn save_current_match(&self) {
        let snapshot = self.state.peek().current_match.clone();
        let Some(snapshot) = snapshot else {
            self.report_error("There is no current match to save.");
            return;
        };
        let title = snapshot.title.clone();
        self.mutate(move |state| {
            if let Some(existing) = state
                .matches
                .iter_mut()
                .find(|entry| entry.id == snapshot.id)
            {
                *existing = snapshot;
            } else {
                state.matches.push(snapshot);
            }
        });
        self.notify(format!("Saved “{title}” to the match library."));
    }

    /// Loads a saved match as the current match for live control.
    pub fn load_saved_match(&self, id: MatchId) {
        let saved = self
            .state
            .peek()
            .matches
            .iter()
            .find(|entry| entry.id == id)
            .cloned();
        let Some(saved) = saved else { return };
        let title = saved.title.clone();
        self.mutate(move |state| state.current_match = Some(saved));
        self.notify(format!("Loaded “{title}” into the controller."));
    }

    /// Removes a saved match without touching the current match.
    pub fn delete_saved_match(&self, id: MatchId) {
        self.mutate(move |state| state.matches.retain(|entry| entry.id != id));
    }

    /// Exports the saved matches, including their map pools, to a JSON file.
    pub fn export_matches(&self) {
        let matches = self.state.peek().matches.clone();
        if matches.is_empty() {
            self.report_error("Save a match to the library before exporting.");
            return;
        }

        let this = *self;
        let count = matches.len();
        spawn(async move {
            let picked =
                tokio::task::spawn_blocking(crate::assets_io::pick_match_library_save).await;
            let path = match picked {
                Ok(Some(path)) => path,
                Ok(None) => return,
                Err(error) => {
                    this.report_error(format!("The save dialog failed: {error}"));
                    return;
                }
            };
            let display = path.display().to_string();
            let write_path = path.clone();
            let saved = tokio::task::spawn_blocking(move || {
                fgc_core::write_match_library(&write_path, &matches)
            })
            .await;
            match saved {
                Ok(Ok(())) => this.notify(format!("Exported {count} match(es) to {display}.")),
                Ok(Err(error)) => this.report_error(format!("Could not export matches: {error}")),
                Err(error) => this.report_error(format!("The export task failed: {error}")),
            }
        });
    }

    /// Imports saved matches from a JSON file, adding any new ids to the
    /// library without replacing the current project.
    pub fn import_matches(&self) {
        let this = *self;
        let current_ids = self
            .state
            .peek()
            .matches
            .iter()
            .map(|entry| entry.id.clone())
            .collect::<std::collections::BTreeSet<_>>();
        spawn(async move {
            let picked =
                tokio::task::spawn_blocking(crate::assets_io::pick_match_library_open).await;
            let path = match picked {
                Ok(Some(path)) => path,
                Ok(None) => return,
                Err(error) => {
                    this.report_error(format!("The open dialog failed: {error}"));
                    return;
                }
            };
            let imported =
                tokio::task::spawn_blocking(move || fgc_core::read_match_library(&path)).await;
            match imported {
                Ok(Ok(matches)) => {
                    let added = matches
                        .iter()
                        .filter(|entry| !current_ids.contains(&entry.id))
                        .count();
                    this.mutate(move |state| {
                        for entry in matches {
                            if state.matches.iter().any(|existing| existing.id == entry.id) {
                                continue;
                            }
                            state.matches.push(entry);
                        }
                    });
                    if added == 0 {
                        this.notify("No new matches to import.");
                    } else {
                        this.notify(format!("Imported {added} match(es)."));
                    }
                }
                Ok(Err(error)) => this.report_error(format!("Could not import matches: {error}")),
                Err(error) => this.report_error(format!("The import task failed: {error}")),
            }
        });
    }

    /// Applies an edit to the current match, if one exists.
    pub fn update_match(&self, update: impl FnOnce(&mut Match)) {
        self.mutate(|state| {
            if let Some(current) = state.current_match.as_mut() {
                update(current);
            }
        });
    }

    /// Assigns or clears one side of the current match.
    pub fn set_match_team(&self, side: TeamSide, team: Option<TeamId>) {
        self.update_match(|current| match side {
            TeamSide::A => current.team_a = team,
            TeamSide::B => current.team_b = team,
        });
    }

    /// Sets the match status.
    pub fn set_match_status(&self, status: MatchStatus) {
        self.update_match(|current| current.status = status);
    }

    /// Sets the side indicator shown by the game overlay.
    pub fn set_match_side(&self, side: Side) {
        self.update_match(|current| current.side = side);
    }

    /// Sets the first-to target and aligns the default map slots.
    ///
    /// Entered maps and user-added tiebreakers are preserved; only trailing
    /// empty slots are removed when the format needs fewer maps.
    pub fn set_match_first_to(&self, first_to: u8) {
        let first_to = first_to.clamp(1, 4);
        self.update_match(|current| {
            current.first_to = first_to;
            resize_maps_for_first_to(current);
        });
    }

    /// Enables loser picks and recalculates every map's picker.
    pub fn set_match_loser_picks(&self, enabled: bool) {
        self.update_match(|current| {
            current.loser_picks = enabled;
            if enabled {
                recalculate_loser_picks(&mut current.maps);
            }
        });
    }

    /// Switches between derived and manual match scores.
    pub fn set_manual_scoring(&self, enabled: bool) {
        self.update_match(|current| {
            current.scoring = if enabled {
                match &current.scoring {
                    Scoring::Manual { a, b } => Scoring::Manual { a: *a, b: *b },
                    Scoring::Derived => {
                        let (a, b) = derived_scores(current);
                        Scoring::Manual { a, b }
                    }
                }
            } else {
                Scoring::Derived
            };
        });
    }

    /// Sets one side of a manual match score.
    pub fn set_manual_score(&self, side: TeamSide, score: u16) {
        self.update_match(|current| {
            let (a, b) = match &current.scoring {
                Scoring::Manual { a, b } => (*a, *b),
                Scoring::Derived => derived_scores(current),
            };
            current.scoring = Scoring::Manual {
                a: if side == TeamSide::A { score } else { a },
                b: if side == TeamSide::B { score } else { b },
            };
        });
    }

    /// Updates a map name and its free-text mode.
    pub fn set_map_name(&self, index: usize, name: &str, mode: &str) {
        self.update_match(|current| set_map_name(current, index, name, mode));
    }

    /// Updates only a map's free-text mode.
    pub fn set_map_mode(&self, index: usize, mode: &str) {
        self.update_match(|current| set_map_mode(current, index, mode));
    }

    /// Updates one map's score.
    pub fn set_map_scores(&self, index: usize, score_a: u16, score_b: u16) {
        self.update_match(|current| set_map_scores(current, index, score_a, score_b));
    }

    /// Marks one map as complete or incomplete.
    pub fn set_map_completed(&self, index: usize, completed: bool) {
        self.update_match(|current| {
            if let Some(map) = current.maps.get_mut(index) {
                map.completed = completed;
            }
        });
    }

    /// Marks one map as the current map, or clears the current map.
    pub fn set_current_map(&self, index: Option<usize>) {
        self.update_match(|current| {
            current.current_map = index.filter(|index| *index < current.maps.len());
        });
    }

    /// Overrides one map's picker.
    pub fn set_map_chosen_by(&self, index: usize, side: Option<TeamSide>) {
        self.update_match(|current| {
            if let Some(map) = current.maps.get_mut(index) {
                map.chosen_by = side;
            }
        });
    }

    /// Inserts an empty map slot at `index`.
    pub fn insert_map(&self, index: usize) {
        self.update_match(|current| insert_map(current, index));
    }

    /// Removes one map slot.
    pub fn remove_map(&self, index: usize) {
        self.update_match(|current| remove_map(current, index));
    }

    /// Moves one map slot by `delta` positions.
    pub fn move_map(&self, index: usize, delta: isize) {
        self.update_match(|current| {
            move_map_slot(current, index, delta);
        });
    }

    /// Resets every map slot and hero-ban row.
    pub fn reset_maps(&self) {
        self.update_match(reset_maps);
    }

    /// Clears every hero ban.
    pub fn reset_hero_bans(&self) {
        self.update_match(reset_hero_bans);
    }

    /// Sets the team that placed the first ban for one map.
    pub fn set_first_ban_team(&self, index: usize, team: Option<TeamSide>) {
        self.update_match(|current| set_first_ban_team(current, index, team));
    }

    /// Sets one team's hero ban for one map.
    pub fn set_hero_ban(&self, index: usize, side: TeamSide, hero: &str) {
        self.update_match(|current| set_hero_ban(current, index, side, hero));
    }

    /// Assigns or clears one talent row with its on-air role.
    pub fn set_talent_assignment(&self, index: usize, talent: Option<TalentId>, role: TalentType) {
        self.update_match(|current| current.talent.set_assignment(index, talent, role));
    }

    /// Adds a blank talent row.
    pub fn add_talent_assignment(&self) {
        self.update_match(|current| current.talent.add_assignment());
    }

    /// Removes one talent row.
    pub fn remove_talent_assignment(&self, index: usize) {
        self.update_match(|current| current.talent.remove_assignment(index));
    }

    /// Assigns an interviewee from the talent library.
    pub fn set_interviewee_talent(&self, talent: Option<TalentId>) {
        self.update_match(|current| {
            let interviewee = current
                .talent
                .interviewee
                .get_or_insert_with(IntervieweeRef::default);
            interviewee.talent_id = talent;
            interviewee.player_id = None;
            interviewee.custom_name = None;
            interviewee.custom_subtext = None;
            interviewee.custom_portrait = None;
        });
    }

    /// Assigns an interviewee from one of the current match teams.
    pub fn set_interviewee_player(&self, _team_id: TeamId, player_id: PlayerId) {
        self.update_match(|current| {
            let interviewee = current
                .talent
                .interviewee
                .get_or_insert_with(IntervieweeRef::default);
            interviewee.player_id = Some(player_id);
            interviewee.talent_id = None;
            interviewee.custom_name = None;
            interviewee.custom_subtext = None;
            interviewee.custom_portrait = None;
        });
    }

    /// Sets a custom interviewee name, subtext and uploaded portrait.
    pub fn set_interviewee_custom(&self, name: &str, subtext: &str, portrait: Option<AssetId>) {
        self.update_match(|current| {
            let interviewee = current
                .talent
                .interviewee
                .get_or_insert_with(IntervieweeRef::default);
            interviewee.talent_id = None;
            interviewee.player_id = None;
            interviewee.custom_name = non_empty(name);
            interviewee.custom_subtext = non_empty(subtext);
            interviewee.custom_portrait = portrait;
        });
    }

    /// Adds or removes a map name from the map pool.
    pub fn set_map_pool_included(&self, name: &str, included: bool) {
        self.update_match(|current| toggle_map_pool(current, name, included));
    }

    /// Resends every projected overlay section.
    pub fn force_update(&self) {
        self.server
            .project_force(&self.state.peek(), &self.catalog.peek());
    }

    /// Sends one timer frame to the overlays.
    pub fn broadcast_timer(&self, message: Outbound) {
        self.server.broadcast(message);
    }

    /// Creates a team with the original application defaults.
    pub fn create_team(&self) -> TeamId {
        let team = new_team();
        let id = team.id.clone();
        self.mutate(move |state| state.teams.push(team));
        id
    }

    /// Applies an edit to one team.
    pub fn update_team(&self, id: &TeamId, update: impl FnOnce(&mut Team)) {
        self.mutate(|state| {
            if let Some(team) = state.teams.iter_mut().find(|team| &team.id == id) {
                update(team);
            }
        });
    }

    /// Imports a validated team plan, downloading every image first.
    ///
    /// The team and its assets are applied in one state mutation. If any URL
    /// fails, the project is left untouched.
    pub fn import_team(&self, plan: TeamImportPlan, mode: TeamImportMode) {
        if self.asset_busy() {
            return;
        }
        let Some(asset_store) = self.asset_store.peek().clone() else {
            self.report_error("Asset storage is unavailable.");
            return;
        };

        self.set_asset_busy(true);
        let this = *self;
        spawn(async move {
            let team_name = plan.team.name.clone();
            let TeamImportPlan { team, images } = plan;
            let mut fetched = Vec::with_capacity(images.len());

            for image in images {
                let url = match crate::assets_io::validate_import_url(&image.url) {
                    Ok(url) => url,
                    Err(error) => {
                        this.report_error(format!("{}: {error}", image.path));
                        this.set_asset_busy(false);
                        return;
                    }
                };
                if url.scheme() != "https" {
                    this.report_error(format!(
                        "{}: Only HTTPS image URLs can be imported.",
                        image.path
                    ));
                    this.set_asset_busy(false);
                    return;
                }
                let (bytes, filename) = match crate::assets_io::fetch_image(url).await {
                    Ok(result) => result,
                    Err(error) => {
                        this.report_error(format!("{}: {error}", image.path));
                        this.set_asset_busy(false);
                        return;
                    }
                };
                fetched.push((image, bytes, filename));
            }

            let inserted = tokio::task::spawn_blocking(move || {
                let mut assets = Vec::new();
                let mut by_url: HashMap<String, AssetId> = HashMap::new();
                let mut team = team;
                for (image, bytes, filename) in fetched {
                    let key = format!("{}:{}", image.url, image.category.slug());
                    let asset_id = if let Some(id) = by_url.get(&key) {
                        id.clone()
                    } else {
                        let outcome = asset_store
                            .insert(&image.name, image.category, &bytes, filename)
                            .map_err(|error| format!("{}: {error}", image.path))?;
                        let id = outcome.asset.id.clone();
                        assets.push(outcome.asset);
                        by_url.insert(key, id.clone());
                        id
                    };
                    match image.target {
                        TeamImportImageTarget::TeamLogo => team.logo = Some(asset_id),
                        TeamImportImageTarget::PlayerPortrait(index) => {
                            if let Some(player) = team.players.get_mut(index) {
                                player.portrait = Some(asset_id);
                            }
                        }
                        TeamImportImageTarget::PlayerFeaturedHero(index) => {
                            if let Some(player) = team.players.get_mut(index) {
                                player.featured_hero = Some(asset_id);
                            }
                        }
                    }
                }
                Ok::<(Team, Vec<CoreAsset>), String>((team, assets))
            })
            .await;

            match inserted {
                Ok(Ok((team, assets))) => {
                    this.mutate(move |state| {
                        state.assets.extend(assets);
                        apply_team_import(state, team, mode);
                    });
                    this.refresh_unused();
                    this.notify(format!("Imported “{team_name}”."));
                }
                Ok(Err(error)) => this.report_error(error),
                Err(error) => this.report_error(format!("The team import task failed: {error}")),
            }
            this.set_asset_busy(false);
        });
    }

    /// Reports every tournament or current-match reference to `id`.
    #[must_use]
    pub fn team_references(&self, id: &TeamId) -> Vec<TeamReference> {
        let state = self.state.peek();
        fgc_core::team_references(&state, id)
    }

    /// Deletes `id` when nothing references it.
    ///
    /// # Errors
    ///
    /// Returns the reference list when the team is still in use.
    pub fn delete_team(&self, id: &TeamId) -> Result<(), Vec<TeamReference>> {
        let references = self.team_references(id);
        if !references.is_empty() {
            return Err(references);
        }
        self.mutate(|state| state.teams.retain(|team| &team.id != id));
        Ok(())
    }

    /// Removes every tournament and current-match reference, then deletes the
    /// team.
    pub fn delete_team_with_cleanup(&self, id: &TeamId) {
        self.mutate(|state| {
            remove_team_references(state, id);
            state.teams.retain(|team| &team.id != id);
        });
    }

    /// Adds a player to `team_id` using the original defaults.
    pub fn create_player(&self, team_id: &TeamId) -> Option<PlayerId> {
        let player = new_player();
        let id = player.id.clone();
        let mut created = false;
        self.mutate(|state| {
            if let Some(team) = state.teams.iter_mut().find(|team| &team.id == team_id) {
                team.players.push(player);
                created = true;
            }
        });
        created.then_some(id)
    }

    /// Applies an edit to one player on a team.
    pub fn update_player(
        &self,
        team_id: &TeamId,
        player_id: &PlayerId,
        update: impl FnOnce(&mut Player),
    ) {
        self.mutate(|state| {
            if let Some(team) = state.teams.iter_mut().find(|team| &team.id == team_id)
                && let Some(player) = team
                    .players
                    .iter_mut()
                    .find(|player| &player.id == player_id)
            {
                update(player);
            }
        });
    }

    /// Removes one player from a team.
    pub fn delete_player(&self, team_id: &TeamId, player_id: &PlayerId) {
        self.mutate(|state| {
            if let Some(team) = state.teams.iter_mut().find(|team| &team.id == team_id) {
                team.players.retain(|player| &player.id != player_id);
            }
            clear_player_references(state, player_id);
        });
    }

    /// Creates a talent member with the original defaults.
    pub fn create_talent(&self) -> TalentId {
        let talent = new_talent();
        let id = talent.id.clone();
        self.mutate(move |state| state.talents.push(talent));
        id
    }

    /// Applies an edit to one talent member.
    pub fn update_talent(&self, id: &TalentId, update: impl FnOnce(&mut Talent)) {
        self.mutate(|state| {
            if let Some(talent) = state.talents.iter_mut().find(|talent| &talent.id == id) {
                update(talent);
            }
        });
    }

    /// Deletes a talent member and clears match assignments that used them.
    pub fn delete_talent(&self, id: &TalentId) {
        self.mutate(|state| {
            clear_talent_references(state, id);
            state.talents.retain(|talent| &talent.id != id);
        });
    }

    // -----------------------------------------------------------------------
    // Tournaments
    // -----------------------------------------------------------------------

    /// Applies an edit to one tournament.
    fn with_tournament(&self, id: &TournamentId, update: impl FnOnce(&mut Tournament)) {
        self.mutate(|state| {
            if let Some(tournament) = state.tournaments.iter_mut().find(|t| &t.id == id) {
                update(tournament);
            }
        });
    }

    /// Creates a tournament with the documented defaults.
    pub fn create_tournament(
        &self,
        name: impl Into<String>,
        format: BracketFormat,
    ) -> TournamentId {
        let tournament = new_tournament(name, format);
        let id = tournament.id.clone();
        self.mutate(move |state| state.tournaments.push(tournament));
        id
    }

    /// Deletes a tournament.
    pub fn delete_tournament(&self, id: &TournamentId) {
        self.mutate(|state| state.tournaments.retain(|tournament| &tournament.id != id));
    }

    /// Replaces a tournament with a preview that the operator has confirmed.
    pub fn commit_tournament(&self, tournament: Tournament) {
        self.mutate(|state| {
            if let Some(existing) = state
                .tournaments
                .iter_mut()
                .find(|existing| existing.id == tournament.id)
            {
                *existing = tournament;
            }
        });
    }

    /// Adds a team to the entrant list.
    pub fn add_tournament_entrant(&self, id: &TournamentId, team_id: TeamId) {
        self.with_tournament(id, |tournament| {
            core_add_entrant(tournament, team_id);
            core_refresh_tournament(tournament);
        });
    }

    /// Removes a team from the entrant list and normalises the seeds.
    pub fn remove_tournament_entrant(&self, id: &TournamentId, team_id: &TeamId) {
        self.with_tournament(id, |tournament| {
            core_remove_entrant(tournament, team_id);
            core_refresh_tournament(tournament);
        });
    }

    /// Moves an entrant to another seed position.
    pub fn move_tournament_entrant(&self, id: &TournamentId, from: usize, to: usize) {
        self.with_tournament(id, |tournament| {
            if from >= tournament.entrants.len() || to >= tournament.entrants.len() || from == to {
                return;
            }
            let entrant = tournament.entrants.remove(from);
            tournament.entrants.insert(to, entrant);
            for (index, entrant) in tournament.entrants.iter_mut().enumerate() {
                entrant.seed = u32::try_from(index + 1).unwrap_or(u32::MAX);
            }
            core_refresh_tournament(tournament);
        });
    }

    /// Reorders entrants by moving `dragged` before `before`, or to the end.
    pub fn reorder_tournament_entrant(
        &self,
        id: &TournamentId,
        dragged: &TeamId,
        before: Option<&TeamId>,
    ) {
        self.with_tournament(id, |tournament| {
            let ordered = core_entrants_in_seed_order(tournament);
            let Some(from) = ordered
                .iter()
                .position(|entrant| &entrant.team_id == dragged)
            else {
                return;
            };
            let mut ids: Vec<TeamId> = ordered
                .iter()
                .map(|entrant| entrant.team_id.clone())
                .collect();
            let insert_at = before
                .and_then(|target| ids.iter().position(|id| id == target))
                .unwrap_or(ids.len().saturating_sub(1));
            if insert_at == from {
                return;
            }
            let moving = ids.remove(from);
            ids.insert(insert_at, moving);
            core_set_entrants(tournament, ids);
            core_refresh_tournament(tournament);
        });
    }

    /// Loads a tournament fixture into the current match and refreshes overlays.
    #[allow(clippy::too_many_arguments)]
    pub fn push_tournament_match_to_overlay(
        &self,
        title: String,
        subtitle: String,
        team_a: Option<TeamId>,
        team_b: Option<TeamId>,
        score1: u16,
        score2: u16,
        status: BracketMatchStatus,
        first_to: u8,
    ) {
        let match_status = match status {
            BracketMatchStatus::Pending => MatchStatus::Pre,
            BracketMatchStatus::Live => MatchStatus::Live,
            BracketMatchStatus::Completed => MatchStatus::Post,
        };
        let mut match_state = new_match();
        match_state.title = title;
        match_state.subtitle = subtitle;
        match_state.team_a = team_a;
        match_state.team_b = team_b;
        match_state.first_to = first_to;
        match_state.status = match_status;
        match_state.scoring = Scoring::Manual {
            a: score1,
            b: score2,
        };

        self.mutate(move |state| state.current_match = Some(match_state));
        self.force_update();
        self.notify("Pushed fixture to the overlay controller.");
    }

    /// Renames a tournament.
    pub fn set_tournament_name(&self, id: &TournamentId, name: &str) {
        let trimmed = name.trim();
        if trimmed.is_empty() {
            return;
        }
        let name = trimmed.to_owned();
        self.with_tournament(id, |tournament| tournament.name = name);
    }

    /// Changes the selected bracket format.
    pub fn set_tournament_format(&self, id: &TournamentId, format: BracketFormat) {
        self.with_tournament(id, |tournament| tournament.format = format);
    }

    /// Changes the default first-to target for new matches.
    pub fn set_tournament_default_first_to(&self, id: &TournamentId, first_to: u8) {
        self.with_tournament(id, |tournament| {
            tournament.default_first_to = first_to.clamp(1, 4);
        });
    }

    /// Enables or disables the grand-final reset.
    pub fn set_tournament_grand_finals_reset(&self, id: &TournamentId, enabled: bool) {
        self.with_tournament(id, |tournament| {
            tournament.grand_finals_reset = enabled;
            core_refresh_tournament(tournament);
        });
    }

    /// Replaces the ordered tiebreaker list.
    pub fn set_tournament_tiebreakers(&self, id: &TournamentId, tiebreakers: Vec<Tiebreaker>) {
        let tiebreakers = if tiebreakers.is_empty() {
            DEFAULT_TIEBREAKERS.to_vec()
        } else {
            tiebreakers
        };
        self.with_tournament(id, |tournament| {
            tournament.tiebreakers = tiebreakers;
            core_refresh_tournament(tournament);
        });
    }

    /// Restores the default tiebreaker order.
    pub fn reset_tournament_tiebreakers(&self, id: &TournamentId) {
        self.with_tournament(id, |tournament| {
            tournament.tiebreakers = DEFAULT_TIEBREAKERS.to_vec();
            core_refresh_tournament(tournament);
        });
    }

    /// Sets how many teams advance from each group.
    pub fn set_tournament_playoff_qualifiers(&self, id: &TournamentId, qualifiers: u8) {
        self.with_tournament(id, |tournament| {
            tournament.playoff_qualifiers = qualifiers.max(1);
        });
    }

    /// Changes the playoff bracket format.
    pub fn set_tournament_playoff_format(&self, id: &TournamentId, format: BracketFormat) {
        self.with_tournament(id, |tournament| tournament.playoff_format = format);
    }

    /// Clears one generated stage and its derived results.
    pub fn reset_tournament_stage(&self, id: &TournamentId, stage: TournamentStage) {
        self.with_tournament(id, |tournament| core_reset_stage(tournament, stage));
    }

    /// Sets or clears a manual champion override.
    ///
    /// A champion that is not an entrant is ignored; clearing the override
    /// falls back to the derived champion.
    pub fn set_tournament_champion(&self, id: &TournamentId, champion: Option<TeamId>) {
        self.with_tournament(id, |tournament| {
            match champion {
                Some(team)
                    if tournament
                        .entrants
                        .iter()
                        .any(|entrant| entrant.team_id == team) =>
                {
                    tournament.champion = Some(team);
                    tournament.champion_manual = true;
                }
                Some(_) => {}
                None => {
                    tournament.champion = None;
                    tournament.champion_manual = false;
                }
            }
            core_refresh_tournament(tournament);
        });
    }

    /// Assigns or clears one bracket slot by hand.
    ///
    /// # Errors
    ///
    /// Returns a [`SlotError`] when the match is missing, the slot number is
    /// invalid or the same team would occupy both sides.
    pub fn set_tournament_slot(
        &self,
        id: &TournamentId,
        address: BracketSlot,
        team: Option<TeamId>,
    ) -> Result<(), SlotError> {
        let mut result = Err(SlotError::NotFound);
        self.mutate(|state| {
            if let Some(tournament) = state.tournaments.iter_mut().find(|t| &t.id == id) {
                result = core_set_slot(tournament, address, team);
            }
        });
        result
    }

    /// Appends an empty match to a round.
    pub fn add_tournament_match(
        &self,
        id: &TournamentId,
        section: BracketSection,
        round: usize,
    ) -> Option<MatchId> {
        let mut result = None;
        self.mutate(|state| {
            if let Some(tournament) = state.tournaments.iter_mut().find(|t| &t.id == id) {
                result = core_add_match(tournament, section, round);
            }
        });
        result
    }

    /// Removes a match and clears every link that pointed at it.
    pub fn remove_tournament_match(&self, id: &TournamentId, match_id: &MatchId) -> bool {
        let mut result = false;
        self.mutate(|state| {
            if let Some(tournament) = state.tournaments.iter_mut().find(|t| &t.id == id) {
                result = core_remove_match(tournament, match_id);
            }
        });
        result
    }

    /// Appends an empty round to a section and returns its index.
    pub fn add_tournament_round(&self, id: &TournamentId, section: BracketSection) -> usize {
        let mut result = 0;
        self.mutate(|state| {
            if let Some(tournament) = state.tournaments.iter_mut().find(|t| &t.id == id) {
                result = core_add_round(tournament, section);
            }
        });
        result
    }

    /// Removes a round and its matches.
    pub fn remove_tournament_round(
        &self,
        id: &TournamentId,
        section: BracketSection,
        round: usize,
    ) -> bool {
        let mut result = false;
        self.mutate(|state| {
            if let Some(tournament) = state.tournaments.iter_mut().find(|t| &t.id == id) {
                result = core_remove_round(tournament, section, round);
            }
        });
        result
    }

    /// Renames a round.
    pub fn rename_tournament_round(
        &self,
        id: &TournamentId,
        section: BracketSection,
        round: usize,
        name: &str,
    ) -> bool {
        let name = name.to_owned();
        let mut result = false;
        self.mutate(|state| {
            if let Some(tournament) = state.tournaments.iter_mut().find(|t| &t.id == id) {
                result = core_rename_round(tournament, section, round, name);
            }
        });
        result
    }

    /// Sets or clears a winner or loser link.
    ///
    /// # Errors
    ///
    /// Returns a [`LinkError`] when the link is dangling, points at the match
    /// itself or would create a cycle.
    pub fn set_tournament_link(
        &self,
        id: &TournamentId,
        match_id: &MatchId,
        kind: LinkKind,
        link: Option<MatchLink>,
    ) -> Result<(), LinkError> {
        let mut result = Err(LinkError::NotFound);
        self.mutate(|state| {
            if let Some(tournament) = state.tournaments.iter_mut().find(|t| &t.id == id) {
                result = core_set_link(tournament, match_id, kind, link);
            }
        });
        result
    }

    /// Sets a bracket match's scores and status, deriving the winner.
    pub fn set_tournament_result(
        &self,
        id: &TournamentId,
        match_id: &MatchId,
        score1: u16,
        score2: u16,
        status: BracketMatchStatus,
    ) -> bool {
        let mut result = false;
        self.mutate(|state| {
            if let Some(tournament) = state.tournaments.iter_mut().find(|t| &t.id == id) {
                result = core_set_bracket_result(tournament, match_id, score1, score2, status);
            }
        });
        result
    }

    /// Sets or clears a manual winner override.
    pub fn set_tournament_winner(
        &self,
        id: &TournamentId,
        match_id: &MatchId,
        winner: Option<TeamId>,
    ) -> bool {
        let mut result = false;
        self.mutate(|state| {
            if let Some(tournament) = state.tournaments.iter_mut().find(|t| &t.id == id) {
                result = core_set_bracket_winner(tournament, match_id, winner);
            }
        });
        result
    }

    /// Clears a bracket match's result and its downstream auto-fills.
    pub fn reset_tournament_match(&self, id: &TournamentId, match_id: &MatchId) -> bool {
        let mut result = false;
        self.mutate(|state| {
            if let Some(tournament) = state.tournaments.iter_mut().find(|t| &t.id == id) {
                result = core_reset_bracket_match(tournament, match_id);
            }
        });
        result
    }

    /// Changes one match's first-to override.
    pub fn set_tournament_match_first_to(
        &self,
        id: &TournamentId,
        match_id: &MatchId,
        first_to: u8,
    ) {
        self.with_tournament(id, |tournament| {
            if let Some(game) = core_match_mut(tournament, match_id) {
                game.first_to = first_to.clamp(1, 4);
            }
            core_refresh_tournament(tournament);
        });
    }

    /// Removes a group and all of its fixtures.
    pub fn remove_tournament_group(&self, id: &TournamentId, group_id: &GroupId) -> bool {
        let mut result = false;
        self.mutate(|state| {
            if let Some(tournament) = state.tournaments.iter_mut().find(|t| &t.id == id) {
                result = core_remove_group(tournament, group_id);
            }
        });
        result
    }

    /// Renames a group.
    pub fn rename_tournament_group(
        &self,
        id: &TournamentId,
        group_id: &GroupId,
        name: &str,
    ) -> bool {
        let name = name.to_owned();
        let mut result = false;
        self.mutate(|state| {
            if let Some(tournament) = state.tournaments.iter_mut().find(|t| &t.id == id) {
                result = core_rename_group(tournament, group_id, name);
            }
        });
        result
    }

    /// Replaces a group's team list and regenerates its fixtures.
    pub fn set_tournament_group_teams(
        &self,
        id: &TournamentId,
        group_id: &GroupId,
        teams: Vec<TeamId>,
    ) -> bool {
        let mut result = false;
        self.mutate(|state| {
            if let Some(tournament) = state.tournaments.iter_mut().find(|t| &t.id == id) {
                result = core_set_group_teams(tournament, group_id, teams);
            }
        });
        result
    }

    /// Adds a group fixture by hand.
    pub fn add_tournament_group_fixture(
        &self,
        id: &TournamentId,
        group_id: &GroupId,
        team1: TeamId,
        team2: TeamId,
    ) -> Option<MatchId> {
        let mut result = None;
        self.mutate(|state| {
            if let Some(tournament) = state.tournaments.iter_mut().find(|t| &t.id == id) {
                result = core_add_group_fixture(tournament, group_id, team1, team2);
            }
        });
        result
    }

    /// Removes a group fixture by hand.
    pub fn remove_tournament_group_fixture(&self, id: &TournamentId, fixture_id: &MatchId) -> bool {
        let mut result = false;
        self.mutate(|state| {
            if let Some(tournament) = state.tournaments.iter_mut().find(|t| &t.id == id) {
                result = core_remove_group_fixture(tournament, fixture_id);
            }
        });
        result
    }

    /// Sets a group fixture's scores and status.
    ///
    /// Playoff-seeding failures are intentionally silent here: the result is
    /// still saved, while **Bracket** reports why a playoff cannot be generated.
    ///
    /// # Errors
    ///
    /// Returns a not-found message when the fixture no longer exists.
    pub fn set_tournament_group_result(
        &self,
        id: &TournamentId,
        fixture_id: &MatchId,
        score1: u16,
        score2: u16,
        status: BracketMatchStatus,
    ) -> Result<(), String> {
        let mut result = Err("Tournament not found.".to_owned());
        self.mutate(|state| {
            if let Some(tournament) = state.tournaments.iter_mut().find(|t| &t.id == id) {
                result = if core_set_group_result(tournament, fixture_id, score1, score2, status) {
                    Ok(())
                } else {
                    Err("Group fixture not found.".to_owned())
                };
            }
        });
        result
    }

    /// Sets or clears a group fixture's manual winner override.
    pub fn set_tournament_group_winner(
        &self,
        id: &TournamentId,
        fixture_id: &MatchId,
        winner: Option<TeamId>,
    ) -> bool {
        let mut result = false;
        self.mutate(|state| {
            if let Some(tournament) = state.tournaments.iter_mut().find(|t| &t.id == id) {
                result = core_set_group_winner(tournament, fixture_id, winner);
            }
        });
        result
    }

    /// Changes one group fixture's first-to override.
    pub fn set_tournament_group_first_to(
        &self,
        id: &TournamentId,
        fixture_id: &MatchId,
        first_to: u8,
    ) -> bool {
        let mut result = false;
        self.mutate(|state| {
            if let Some(tournament) = state.tournaments.iter_mut().find(|t| &t.id == id) {
                result = core_set_group_first_to(tournament, fixture_id, first_to);
            }
        });
        result
    }

    /// Renames a user asset. Bundled assets are read-only.
    pub fn rename_asset(&self, id: AssetId, name: &str) {
        let trimmed = name.trim();
        if trimmed.is_empty() {
            self.report_error("Asset names cannot be empty.");
            return;
        }
        let asset = self
            .state
            .peek()
            .assets
            .iter()
            .find(|asset| asset.id == id)
            .cloned();
        match asset {
            None => {
                self.report_error("That asset is bundled and cannot be renamed.");
                return;
            }
            Some(asset) if asset.is_attachment() => {
                self.report_error("Attached images are edited from their parent asset.");
                return;
            }
            Some(_) => {}
        }

        self.mutate(|state| {
            if let Some(asset) = state.assets.iter_mut().find(|asset| asset.id == id) {
                asset.name = trimmed.to_owned();
            }
        });
    }

    /// Replaces a user asset's image while keeping its logical identity.
    ///
    /// Every team, player and overlay references the asset id, so they all
    /// follow the new bytes without being rewritten. The previous blob becomes
    /// unreferenced and is reclaimed after the next save. The callback
    /// receives `true` only after the image bytes were applied, so dialogs can
    /// close once the picker and disk work are done.
    pub fn replace_asset_image(&self, id: AssetId, on_finished: impl FnMut(bool) + 'static) {
        let asset = self
            .state
            .peek()
            .assets
            .iter()
            .find(|asset| asset.id == id)
            .cloned();
        let Some(asset) = asset else {
            self.report_error("That asset is unavailable.");
            return;
        };
        if asset.origin == AssetOrigin::Bundled {
            self.report_error("Bundled images cannot be replaced.");
            return;
        }
        if asset.is_attachment() {
            self.report_error("Attached images are replaced from their parent asset.");
            return;
        }
        if self.asset_busy() {
            return;
        }
        let Some(asset_store) = self.asset_store.peek().clone() else {
            self.report_error("Asset storage is unavailable.");
            return;
        };

        let name = asset.name.clone();
        let notice_name = name.clone();
        let category = asset.category;
        let mut on_finished = on_finished;
        self.set_asset_busy(true);
        let this = *self;
        spawn(async move {
            let picked = tokio::task::spawn_blocking(crate::assets_io::pick_image_file).await;
            let path = match picked {
                Ok(Some(path)) => path,
                Ok(None) => {
                    this.set_asset_busy(false);
                    on_finished(false);
                    return;
                }
                Err(error) => {
                    this.report_error(format!("The file picker failed: {error}"));
                    this.set_asset_busy(false);
                    on_finished(false);
                    return;
                }
            };

            let read = tokio::task::spawn_blocking(move || read_image_file(&path)).await;
            let (_, bytes, filename) = match read {
                Ok(Ok(value)) => value,
                Ok(Err(error)) => {
                    this.report_error(error);
                    this.set_asset_busy(false);
                    on_finished(false);
                    return;
                }
                Err(error) => {
                    this.report_error(format!("The file read task failed: {error}"));
                    this.set_asset_busy(false);
                    on_finished(false);
                    return;
                }
            };

            let inserted = tokio::task::spawn_blocking(move || {
                asset_store.insert(name, category, &bytes, filename)
            })
            .await;
            let mut replaced = false;
            match inserted {
                Ok(Ok(outcome)) => {
                    this.mutate(move |state| {
                        apply_asset_replacement(state, &id, &outcome.asset);
                    });
                    this.refresh_unused();
                    this.notify(format!("Replaced {notice_name}."));
                    replaced = true;
                }
                Ok(Err(error)) => {
                    this.report_error(format!("Could not replace the image: {error}"))
                }
                Err(error) => this.report_error(format!("The upload task failed: {error}")),
            }
            this.set_asset_busy(false);
            on_finished(replaced);
        });
    }

    /// Uploads a ban icon owned by one hero.
    ///
    /// The file is stored as an attached Hero asset, so it never appears in the
    /// library or in another hero's picker. Any previous attached icon is
    /// removed; a legacy library icon is only unlinked, never deleted.
    pub fn upload_hero_ban_icon(&self, hero_id: AssetId) {
        let Some(hero) = self
            .state
            .peek()
            .assets
            .iter()
            .find(|asset| asset.id == hero_id)
            .cloned()
        else {
            self.report_error("That hero is unavailable.");
            return;
        };
        if hero.is_attachment() || hero.origin == AssetOrigin::Bundled {
            self.report_error("Bundled heroes cannot be edited.");
            return;
        }
        if self.asset_busy() {
            return;
        }
        let Some(asset_store) = self.asset_store.peek().clone() else {
            self.report_error("Asset storage is unavailable.");
            return;
        };

        let previous_icon = hero.icon.clone();
        let icon_name = format!("{} ban icon", hero.name);
        self.set_asset_busy(true);
        let this = *self;
        spawn(async move {
            let picked = tokio::task::spawn_blocking(crate::assets_io::pick_image_file).await;
            let path = match picked {
                Ok(Some(path)) => path,
                Ok(None) => {
                    this.set_asset_busy(false);
                    return;
                }
                Err(error) => {
                    this.report_error(format!("The file picker failed: {error}"));
                    this.set_asset_busy(false);
                    return;
                }
            };

            let read = tokio::task::spawn_blocking(move || read_image_file(&path)).await;
            let (_, bytes, filename) = match read {
                Ok(Ok(value)) => value,
                Ok(Err(error)) => {
                    this.report_error(error);
                    this.set_asset_busy(false);
                    return;
                }
                Err(error) => {
                    this.report_error(format!("The file read task failed: {error}"));
                    this.set_asset_busy(false);
                    return;
                }
            };

            let inserted = tokio::task::spawn_blocking(move || {
                asset_store.insert(icon_name, AssetCategory::Hero, &bytes, filename)
            })
            .await;
            match inserted {
                Ok(Ok(mut outcome)) => {
                    outcome.asset.attachment =
                        Some(AssetAttachment::hero_ban_icon(hero_id.clone()));
                    let new_id = outcome.asset.id.clone();
                    this.mutate(move |state| {
                        if let Some(previous) = previous_icon.as_ref() {
                            remove_attached_asset(
                                state,
                                previous,
                                &hero_id,
                                AssetAttachmentKind::HeroBanIcon,
                            );
                        }
                        if let Some(hero) =
                            state.assets.iter_mut().find(|asset| asset.id == hero_id)
                        {
                            hero.icon = Some(new_id);
                        }
                        state.assets.push(outcome.asset);
                    });
                    this.refresh_unused();
                    this.notify("Ban icon updated for this hero.");
                }
                Ok(Err(error)) => this.report_error(format!("Could not upload the image: {error}")),
                Err(error) => this.report_error(format!("The upload task failed: {error}")),
            }
            this.set_asset_busy(false);
        });
    }

    /// Removes a hero's ban icon and deletes it when it is an attached asset.
    pub fn clear_hero_ban_icon(&self, hero_id: AssetId) {
        let previous_icon = self
            .state
            .peek()
            .assets
            .iter()
            .find(|asset| asset.id == hero_id)
            .and_then(|hero| hero.icon.clone());
        let Some(previous_icon) = previous_icon else {
            return;
        };

        self.mutate(move |state| {
            remove_attached_asset(
                state,
                &previous_icon,
                &hero_id,
                AssetAttachmentKind::HeroBanIcon,
            );
            if let Some(hero) = state.assets.iter_mut().find(|asset| asset.id == hero_id) {
                hero.icon = None;
            }
        });
        self.refresh_unused();
        self.notify("Ban icon removed.");
    }

    /// Uploads a transparent cut-out for a hero.
    ///
    /// The file is stored as an attached Hero asset, so it never appears in the
    /// library or in another hero's picker. Any previous attached cut-out is
    /// removed; a legacy library image is only unlinked, never deleted.
    pub fn upload_hero_transparent(&self, hero_id: AssetId) {
        let Some(hero) = self
            .state
            .peek()
            .assets
            .iter()
            .find(|asset| asset.id == hero_id)
            .cloned()
        else {
            self.report_error("That hero is unavailable.");
            return;
        };
        if hero.is_attachment() || hero.origin == AssetOrigin::Bundled {
            self.report_error("Bundled heroes cannot be edited.");
            return;
        }
        if self.asset_busy() {
            return;
        }
        let Some(asset_store) = self.asset_store.peek().clone() else {
            self.report_error("Asset storage is unavailable.");
            return;
        };

        let previous_transparent = hero.transparent.clone();
        let transparent_name = format!("{} transparent", hero.name);
        self.set_asset_busy(true);
        let this = *self;
        spawn(async move {
            let picked = tokio::task::spawn_blocking(crate::assets_io::pick_image_file).await;
            let path = match picked {
                Ok(Some(path)) => path,
                Ok(None) => {
                    this.set_asset_busy(false);
                    return;
                }
                Err(error) => {
                    this.report_error(format!("The file picker failed: {error}"));
                    this.set_asset_busy(false);
                    return;
                }
            };

            let read = tokio::task::spawn_blocking(move || read_image_file(&path)).await;
            let (_, bytes, filename) = match read {
                Ok(Ok(value)) => value,
                Ok(Err(error)) => {
                    this.report_error(error);
                    this.set_asset_busy(false);
                    return;
                }
                Err(error) => {
                    this.report_error(format!("The file read task failed: {error}"));
                    this.set_asset_busy(false);
                    return;
                }
            };

            let inserted = tokio::task::spawn_blocking(move || {
                asset_store.insert(transparent_name, AssetCategory::Hero, &bytes, filename)
            })
            .await;
            match inserted {
                Ok(Ok(mut outcome)) => {
                    outcome.asset.attachment =
                        Some(AssetAttachment::hero_transparent(hero_id.clone()));
                    let new_id = outcome.asset.id.clone();
                    this.mutate(move |state| {
                        if let Some(previous) = previous_transparent.as_ref() {
                            remove_attached_asset(
                                state,
                                previous,
                                &hero_id,
                                AssetAttachmentKind::HeroTransparent,
                            );
                        }
                        if let Some(hero) =
                            state.assets.iter_mut().find(|asset| asset.id == hero_id)
                        {
                            hero.transparent = Some(new_id);
                        }
                        state.assets.push(outcome.asset);
                    });
                    this.refresh_unused();
                    this.notify("Transparent art updated for this hero.");
                }
                Ok(Err(error)) => this.report_error(format!("Could not upload the image: {error}")),
                Err(error) => this.report_error(format!("The upload task failed: {error}")),
            }
            this.set_asset_busy(false);
        });
    }

    /// Removes a hero's transparent cut-out and deletes it when it is attached.
    pub fn clear_hero_transparent(&self, hero_id: AssetId) {
        let previous_transparent = self
            .state
            .peek()
            .assets
            .iter()
            .find(|asset| asset.id == hero_id)
            .and_then(|hero| hero.transparent.clone());
        let Some(previous_transparent) = previous_transparent else {
            return;
        };

        self.mutate(move |state| {
            remove_attached_asset(
                state,
                &previous_transparent,
                &hero_id,
                AssetAttachmentKind::HeroTransparent,
            );
            if let Some(hero) = state.assets.iter_mut().find(|asset| asset.id == hero_id) {
                hero.transparent = None;
            }
        });
        self.refresh_unused();
        self.notify("Transparent art removed.");
    }

    /// Uploads a hexagonal badge for a hero.
    ///
    /// The badge is the framed portrait used by the hero bans overlay. Like the
    /// transparent cut-out it is stored as an attached Hero asset, so it never
    /// appears in the library or in another hero's picker.
    pub fn upload_hero_badge(&self, hero_id: AssetId) {
        let Some(hero) = self
            .state
            .peek()
            .assets
            .iter()
            .find(|asset| asset.id == hero_id)
            .cloned()
        else {
            self.report_error("That hero is unavailable.");
            return;
        };
        if hero.is_attachment() || hero.origin == AssetOrigin::Bundled {
            self.report_error("Bundled heroes cannot be edited.");
            return;
        }
        if self.asset_busy() {
            return;
        }
        let Some(asset_store) = self.asset_store.peek().clone() else {
            self.report_error("Asset storage is unavailable.");
            return;
        };

        let previous_badge = hero.badge.clone();
        let badge_name = format!("{} badge", hero.name);
        self.set_asset_busy(true);
        let this = *self;
        spawn(async move {
            let picked = tokio::task::spawn_blocking(crate::assets_io::pick_image_file).await;
            let path = match picked {
                Ok(Some(path)) => path,
                Ok(None) => {
                    this.set_asset_busy(false);
                    return;
                }
                Err(error) => {
                    this.report_error(format!("The file picker failed: {error}"));
                    this.set_asset_busy(false);
                    return;
                }
            };

            let read = tokio::task::spawn_blocking(move || read_image_file(&path)).await;
            let (_, bytes, filename) = match read {
                Ok(Ok(value)) => value,
                Ok(Err(error)) => {
                    this.report_error(error);
                    this.set_asset_busy(false);
                    return;
                }
                Err(error) => {
                    this.report_error(format!("The file read task failed: {error}"));
                    this.set_asset_busy(false);
                    return;
                }
            };

            let inserted = tokio::task::spawn_blocking(move || {
                asset_store.insert(badge_name, AssetCategory::Hero, &bytes, filename)
            })
            .await;
            match inserted {
                Ok(Ok(mut outcome)) => {
                    outcome.asset.attachment = Some(AssetAttachment::hero_badge(hero_id.clone()));
                    let new_id = outcome.asset.id.clone();
                    this.mutate(move |state| {
                        if let Some(previous) = previous_badge.as_ref() {
                            remove_attached_asset(
                                state,
                                previous,
                                &hero_id,
                                AssetAttachmentKind::HeroBadge,
                            );
                        }
                        if let Some(hero) =
                            state.assets.iter_mut().find(|asset| asset.id == hero_id)
                        {
                            hero.badge = Some(new_id);
                        }
                        state.assets.push(outcome.asset);
                    });
                    this.refresh_unused();
                    this.notify("Badge art updated for this hero.");
                }
                Ok(Err(error)) => this.report_error(format!("Could not upload the image: {error}")),
                Err(error) => this.report_error(format!("The upload task failed: {error}")),
            }
            this.set_asset_busy(false);
        });
    }

    /// Removes a hero's badge and deletes it when it is attached.
    pub fn clear_hero_badge(&self, hero_id: AssetId) {
        let previous_badge = self
            .state
            .peek()
            .assets
            .iter()
            .find(|asset| asset.id == hero_id)
            .and_then(|hero| hero.badge.clone());
        let Some(previous_badge) = previous_badge else {
            return;
        };

        self.mutate(move |state| {
            remove_attached_asset(
                state,
                &previous_badge,
                &hero_id,
                AssetAttachmentKind::HeroBadge,
            );
            if let Some(hero) = state.assets.iter_mut().find(|asset| asset.id == hero_id) {
                hero.badge = None;
            }
        });
        self.refresh_unused();
        self.notify("Badge art removed.");
    }

    /// Sets the role of a hero, shown as a hexagon on the hero bans overlay.
    ///
    /// Passing `None` clears the role, and the overlay then hides the hexagon.
    pub fn set_hero_role(&self, hero_id: AssetId, role: Option<Role>) {
        let changed = self
            .state
            .peek()
            .assets
            .iter()
            .find(|asset| asset.id == hero_id)
            .is_some_and(|hero| hero.role != role);
        if !changed {
            return;
        }
        self.mutate(move |state| {
            if let Some(hero) = state.assets.iter_mut().find(|asset| asset.id == hero_id) {
                hero.role = role;
            }
        });
        self.notify(match role {
            Some(role) => format!("Role set to {}.", role.label()),
            None => "Role cleared.".to_owned(),
        });
    }

    /// Sets the game mode on a map asset.
    ///
    /// Passing `None` clears the tag and moves the map back to **Other**. Every
    /// map slot using that map follows the new tag unless its mode was typed by
    /// hand. Saved matches are refreshed too, so a loaded match stays correct.
    pub fn set_asset_game_mode(&self, id: AssetId, game_mode: Option<AssetId>) {
        let map_name = {
            let catalog = self.catalog.peek();
            catalog
                .in_category(AssetCategory::Map)
                .find(|asset| asset.id == id)
                .map(|asset| asset.name.clone())
        };

        self.set_asset_link(id, |asset, value| asset.game_mode = value, game_mode);

        if let Some(map_name) = map_name {
            let catalog = self.catalog.peek().clone();
            self.mutate(|state| {
                if let Some(current) = state.current_match.as_mut() {
                    refresh_slot_modes(&mut current.maps, &catalog, &map_name);
                }
                for saved in &mut state.matches {
                    refresh_slot_modes(&mut saved.maps, &catalog, &map_name);
                }
            });
        }
    }

    /// Applies one optional asset link to a user asset.
    fn set_asset_link(
        &self,
        id: AssetId,
        set: impl FnOnce(&mut CoreAsset, Option<AssetId>),
        value: Option<AssetId>,
    ) {
        let (editable, attached) = {
            let assets = &self.state.peek().assets;
            (
                assets.iter().any(|asset| asset.id == id),
                assets.iter().any(|asset| {
                    asset.is_attachment() && (asset.id == id || value.as_ref() == Some(&asset.id))
                }),
            )
        };
        if !editable {
            self.report_error("Bundled assets cannot be edited.");
            return;
        }
        if attached {
            self.report_error("Attached images are edited from their parent asset.");
            return;
        }
        if value.as_ref() == Some(&id) {
            self.report_error("An asset cannot link to itself.");
            return;
        }

        self.mutate(|state| {
            if let Some(asset) = state.assets.iter_mut().find(|asset| asset.id == id) {
                set(asset, value);
            }
        });
    }

    /// Deletes a user asset and clears every reference to it.
    ///
    /// The blob itself becomes eligible for garbage collection once the
    /// deletion is saved; the asset's previous bytes are never mutated.
    pub fn delete_asset(&self, id: AssetId) {
        let asset = self
            .state
            .peek()
            .assets
            .iter()
            .find(|asset| asset.id == id)
            .cloned();
        let Some(asset) = asset else {
            return;
        };
        if asset.is_attachment() {
            self.report_error("Attached images are deleted with their parent asset.");
            return;
        }
        let attached = attached_asset_ids(&self.state.peek(), &id);

        self.mutate(move |state| {
            state
                .assets
                .retain(|asset| asset.id != id && !attached.contains(&asset.id));
            clear_asset_references(state, &id);
            for child in &attached {
                clear_asset_references(state, child);
            }
        });
        self.refresh_unused();
        self.notify("Asset deleted. Its data is cleaned up after the next save.");
    }

    /// Opens the file picker and imports every chosen image into `category`.
    ///
    /// Reads and hashing stay on blocking tasks. One success toast summarises
    /// the batch; individual failures are reported without stopping the rest.
    pub fn import_assets_from_files(&self, category: AssetCategory) {
        self.import_assets_from_files_then(category, |_| {});
    }

    /// Like [`Self::import_assets_from_files`], but reports the new asset ids
    /// once the batch is stored so a picker can select the first upload.
    pub fn import_assets_from_files_then(
        &self,
        category: AssetCategory,
        on_imported: impl FnMut(Vec<AssetId>) + 'static,
    ) {
        if self.asset_busy() {
            return;
        }
        let Some(asset_store) = self.asset_store.peek().clone() else {
            self.report_error("Asset storage is unavailable.");
            return;
        };

        self.set_asset_busy(true);
        let this = *self;
        let mut on_imported = on_imported;
        spawn(async move {
            let picked = tokio::task::spawn_blocking(crate::assets_io::pick_image_files).await;
            let paths = match picked {
                Ok(paths) => paths,
                Err(error) => {
                    this.report_error(format!("The file picker failed: {error}"));
                    this.set_asset_busy(false);
                    return;
                }
            };
            if paths.is_empty() {
                this.set_asset_busy(false);
                return;
            }

            let reads = tokio::task::spawn_blocking(move || {
                paths
                    .into_iter()
                    .map(|path| {
                        let filename = path
                            .file_name()
                            .and_then(|name| name.to_str())
                            .map(ToOwned::to_owned);
                        let name = display_name_from_filename(filename.as_deref());
                        match std::fs::read(&path) {
                            Ok(bytes) => Ok((name, bytes, filename)),
                            Err(error) => Err(format!(
                                "Could not read “{}”: {error}",
                                filename.as_deref().unwrap_or("image")
                            )),
                        }
                    })
                    .collect::<Vec<_>>()
            })
            .await;

            let reads = match reads {
                Ok(reads) => reads,
                Err(error) => {
                    this.report_error(format!("The file read task failed: {error}"));
                    this.set_asset_busy(false);
                    return;
                }
            };

            let mut imported = Vec::new();
            let mut errors = Vec::new();
            for read in reads {
                let (name, bytes, filename) = match read {
                    Ok(value) => value,
                    Err(error) => {
                        errors.push(error);
                        continue;
                    }
                };
                let store = asset_store.clone();
                let inserted = tokio::task::spawn_blocking(move || {
                    store.insert(name, category, &bytes, filename)
                })
                .await;
                match inserted {
                    Ok(Ok(outcome)) => imported.push(outcome.asset),
                    Ok(Err(error)) => errors.push(format!("Could not import the image: {error}")),
                    Err(error) => errors.push(format!("The import task failed: {error}")),
                }
            }

            if !imported.is_empty() {
                let count = imported.len();
                let names = imported
                    .iter()
                    .take(3)
                    .map(|asset| asset.name.as_str())
                    .collect::<Vec<_>>()
                    .join(", ");
                let suffix = if count > 3 { "…" } else { "" };
                let ids = imported
                    .iter()
                    .map(|asset| asset.id.clone())
                    .collect::<Vec<_>>();
                this.mutate(move |state| state.assets.extend(imported));
                this.refresh_unused();
                this.notify(format!("Imported {count} image(s): {names}{suffix}"));
                on_imported(ids);
            }
            for error in errors {
                this.report_error(error);
            }
            this.set_asset_busy(false);
        });
    }

    /// Fetches an image from `raw_url` and imports it into `category`.
    pub fn import_asset_from_url(&self, category: AssetCategory, raw_url: &str) {
        if self.asset_busy() {
            return;
        }
        let url = match crate::assets_io::validate_import_url(raw_url) {
            Ok(url) => url,
            Err(error) => {
                self.report_error(error);
                return;
            }
        };
        let Some(asset_store) = self.asset_store.peek().clone() else {
            self.report_error("Asset storage is unavailable.");
            return;
        };

        self.set_asset_busy(true);
        let this = *self;
        spawn(async move {
            let fetched = crate::assets_io::fetch_image(url.clone()).await;
            let (bytes, filename) = match fetched {
                Ok(result) => result,
                Err(error) => {
                    this.report_error(error);
                    this.set_asset_busy(false);
                    return;
                }
            };

            let display_name = display_name_from_filename(filename.as_deref());
            finish_import(
                this,
                asset_store,
                category,
                display_name,
                bytes,
                Some(url.to_string()),
            )
            .await;
        });
    }

    /// Exports the current project into a new timestamped folder.
    pub fn export_bundle(&self) {
        if self.asset_busy() {
            return;
        }
        let Some(asset_store) = self.asset_store.peek().clone() else {
            self.report_error("Asset storage is unavailable.");
            return;
        };
        let state = self.state.peek().clone();

        self.set_asset_busy(true);
        let this = *self;
        spawn(async move {
            let picked = tokio::task::spawn_blocking(|| {
                crate::assets_io::pick_bundle_folder("Choose where to create the project bundle")
            })
            .await;
            let parent = match picked {
                Ok(Some(parent)) => parent,
                Ok(None) => {
                    this.set_asset_busy(false);
                    return;
                }
                Err(error) => {
                    this.report_error(format!("The folder picker failed: {error}"));
                    this.set_asset_busy(false);
                    return;
                }
            };

            let directory = crate::assets_io::unique_bundle_directory(&parent);
            let export_directory = directory.clone();
            let exported = tokio::task::spawn_blocking(move || {
                asset_store.export_bundle(&state, &export_directory)
            })
            .await;

            match exported {
                Ok(Ok(report)) => this.notify(format!(
                    "Exported {} file(s) ({}) to {}.",
                    report.files,
                    format_bytes(report.bytes),
                    directory.display()
                )),
                Ok(Err(error)) => {
                    this.report_error(format!("Could not export the project: {error}"))
                }
                Err(error) => this.report_error(format!("The export task failed: {error}")),
            }
            this.set_asset_busy(false);
        });
    }

    /// Imports a project bundle, replacing the current state.
    pub fn import_bundle(&self) {
        if self.asset_busy() {
            return;
        }
        let Some(asset_store) = self.asset_store.peek().clone() else {
            self.report_error("Asset storage is unavailable.");
            return;
        };

        self.set_asset_busy(true);
        let this = *self;
        spawn(async move {
            let picked = tokio::task::spawn_blocking(|| {
                crate::assets_io::pick_bundle_folder("Choose a project bundle folder")
            })
            .await;
            let directory = match picked {
                Ok(Some(directory)) => directory,
                Ok(None) => {
                    this.set_asset_busy(false);
                    return;
                }
                Err(error) => {
                    this.report_error(format!("The folder picker failed: {error}"));
                    this.set_asset_busy(false);
                    return;
                }
            };

            let imported =
                tokio::task::spawn_blocking(move || asset_store.import_bundle(&directory)).await;
            match imported {
                Ok(Ok((imported, report))) => {
                    this.allow_cleanup();
                    this.mutate(move |state| *state = imported);
                    this.refresh_unused();
                    this.notify(format!(
                        "Imported project ({} file(s), {}).",
                        report.files,
                        format_bytes(report.bytes)
                    ));
                }
                Ok(Err(error)) => {
                    this.report_error(format!("Could not import the project: {error}"))
                }
                Err(error) => this.report_error(format!("The import task failed: {error}")),
            }
            this.set_asset_busy(false);
        });
    }

    /// Exports the project's user artwork as a distributable content pack.
    ///
    /// A pack carries artwork only. Teams, players, talent and tournaments stay
    /// in the project that made it, so installing a pack never changes
    /// anybody's roster.
    pub fn export_content_pack(&self, info: fgc_core::PackInfo) {
        if self.asset_busy() {
            return;
        }
        let Some(asset_store) = self.asset_store.peek().clone() else {
            self.report_error("Asset storage is unavailable.");
            return;
        };
        let state = self.state.peek().clone();

        self.set_asset_busy(true);
        let this = *self;
        spawn(async move {
            let picked = tokio::task::spawn_blocking(|| {
                crate::assets_io::pick_bundle_folder("Choose where to create the content pack")
            })
            .await;
            let parent = match picked {
                Ok(Some(parent)) => parent,
                Ok(None) => {
                    this.set_asset_busy(false);
                    return;
                }
                Err(error) => {
                    this.report_error(format!("The folder picker failed: {error}"));
                    this.set_asset_busy(false);
                    return;
                }
            };

            let directory = crate::assets_io::unique_pack_directory(&parent);
            let export_directory = directory.clone();
            let exported = tokio::task::spawn_blocking(move || {
                asset_store.export_content_pack(&state, &export_directory, &info)
            })
            .await;

            match exported {
                Ok(Ok(report)) => this.notify(format!(
                    "Exported a content pack with {} asset(s) ({} file(s), {}) to {}.",
                    report.assets,
                    report.files,
                    format_bytes(report.bytes),
                    directory.display()
                )),
                Ok(Err(error)) => {
                    this.report_error(format!("Could not export the content pack: {error}"))
                }
                Err(error) => this.report_error(format!("The export task failed: {error}")),
            }
            this.set_asset_busy(false);
        });
    }

    /// Installs a content pack from a folder, adding its artwork to the
    /// project without touching teams, players, settings or the current match.
    pub fn import_content_pack(&self) {
        if self.asset_busy() {
            return;
        }
        let Some(asset_store) = self.asset_store.peek().clone() else {
            self.report_error("Asset storage is unavailable.");
            return;
        };

        self.set_asset_busy(true);
        let this = *self;
        spawn(async move {
            let picked = tokio::task::spawn_blocking(|| {
                crate::assets_io::pick_bundle_folder("Choose a content pack folder")
            })
            .await;
            let directory = match picked {
                Ok(Some(directory)) => directory,
                Ok(None) => {
                    this.set_asset_busy(false);
                    return;
                }
                Err(error) => {
                    this.report_error(format!("The folder picker failed: {error}"));
                    this.set_asset_busy(false);
                    return;
                }
            };

            install_content_pack(this, asset_store, directory).await;
        });
    }

    /// Downloads a content pack archive and installs it.
    pub fn import_content_pack_from_url(&self, raw_url: &str) {
        if self.asset_busy() {
            return;
        }
        let url = match crate::assets_io::validate_import_url(raw_url) {
            Ok(url) => url,
            Err(error) => {
                self.report_error(error);
                return;
            }
        };
        let Some(asset_store) = self.asset_store.peek().clone() else {
            self.report_error("Asset storage is unavailable.");
            return;
        };

        self.set_asset_busy(true);
        self.set_pack_stage(Some(PackImportStage::Downloading));
        let this = *self;
        spawn(async move {
            let fetched = crate::assets_io::fetch_pack(url).await;
            let bytes = match fetched {
                Ok(bytes) => bytes,
                Err(error) => {
                    this.report_error(error);
                    this.set_pack_stage(None);
                    this.set_asset_busy(false);
                    return;
                }
            };

            this.set_pack_stage(Some(PackImportStage::Unpacking));
            let directory = std::env::temp_dir().join(format!(
                "fgc-pack-{}",
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map(|duration| duration.as_nanos())
                    .unwrap_or_default()
            ));
            let extracted = tokio::task::spawn_blocking(move || {
                crate::assets_io::extract_pack_archive(bytes, &directory)
            })
            .await;
            let directory = match extracted {
                Ok(Ok(directory)) => directory,
                Ok(Err(error)) => {
                    this.report_error(error);
                    this.set_pack_stage(None);
                    this.set_asset_busy(false);
                    return;
                }
                Err(error) => {
                    this.report_error(format!("The unpack task failed: {error}"));
                    this.set_pack_stage(None);
                    this.set_asset_busy(false);
                    return;
                }
            };

            install_content_pack(this, asset_store, directory).await;
        });
    }

    /// Deletes unreferenced blobs, keeping anything the saved or current state
    /// still points at.
    pub fn clean_up_unused(&self) {
        if self.asset_busy() {
            return;
        }
        let Some(asset_store) = self.asset_store.peek().clone() else {
            self.report_error("Asset storage is unavailable.");
            return;
        };
        let state = self.state.peek().clone();
        let store = self.store.peek().clone();
        let cleanup_allowed = self.cleanup_allowed();

        self.set_asset_busy(true);
        let this = *self;
        spawn(async move {
            let collected = tokio::task::spawn_blocking(move || {
                let Some(keep) = cleanup_keep_hashes(cleanup_allowed, &state, store.as_ref())?
                else {
                    return Ok(None);
                };
                asset_store
                    .collect_garbage_hashes(&keep)
                    .map(Some)
                    .map_err(|error| error.to_string())
            })
            .await;

            match collected {
                Ok(Ok(Some(report))) => this.notify(format!(
                    "Removed {} unused file(s) ({}).",
                    report.files,
                    format_bytes(report.bytes)
                )),
                Ok(Ok(None)) => this.notify(CLEANUP_PAUSED_NOTICE),
                Ok(Err(error)) => this.report_error(error),
                Err(error) => this.report_error(format!("The cleanup task failed: {error}")),
            }
            this.refresh_unused();
            this.set_asset_busy(false);
        });
    }

    /// Recomputes the unused-asset totals using the same keep set as cleanup.
    pub fn refresh_unused(&self) {
        let Some(asset_store) = self.asset_store.peek().clone() else {
            return;
        };
        let state = self.state.peek().clone();
        let store = self.store.peek().clone();
        let cleanup_allowed = self.cleanup_allowed();
        let mut unused = self.unused;
        spawn(async move {
            let totals = tokio::task::spawn_blocking(move || {
                let Some(keep) = cleanup_keep_hashes(cleanup_allowed, &state, store.as_ref())?
                else {
                    return Ok(UnusedAssets::default());
                };
                asset_store
                    .unused_hashes(&keep)
                    .map_err(|error| error.to_string())
            })
            .await;
            match totals {
                Ok(Ok(totals)) => unused.set(totals),
                Ok(Err(error)) => {
                    unused.set(UnusedAssets::default());
                    warn!(%error, "could not count unused assets");
                }
                Err(error) => {
                    unused.set(UnusedAssets::default());
                    warn!(%error, "unused asset count task failed");
                }
            }
        });
    }

    /// The URL the overlay server serves an asset's bytes from.
    ///
    /// The app window prefers this over a data URL so a large library does not
    /// copy every image into the app process as base64 text. The server serves
    /// the bytes straight from disk and the WebView caches them by content
    /// hash. Returns `None` while the listener is not running.
    #[must_use]
    pub fn asset_served_url(&self, asset: &CoreAsset) -> Option<String> {
        self.server.local_asset_url(&asset.hash, &asset.ext)
    }

    /// Loads an asset's bytes and returns a data URL for previews and thumbnails.
    ///
    /// Results are cached by content hash so repeated thumbnail renders do not
    /// re-read and re-encode the same image.
    pub async fn asset_data_url(self, asset: CoreAsset) -> Option<String> {
        let key = format!("{}:{}", asset.hash, asset.ext);
        if let Some(url) = self.thumb_urls.peek().get(&key).cloned() {
            return Some(url);
        }

        let store = self.asset_store.peek().clone();
        let hash = asset.hash.clone();
        let ext = asset.ext.clone();
        let origin = asset.origin;
        let url = tokio::task::spawn_blocking(move || {
            let bytes = match origin {
                AssetOrigin::Bundled => fgc_server::bundled_asset_bytes_by_hash(&hash, &ext)
                    .map(std::borrow::Cow::into_owned),
                AssetOrigin::User => {
                    let store = store?;
                    store.read_blob(&hash, &ext).ok()
                }
            }?;
            Some(data_url_for(&asset, &bytes))
        })
        .await
        .ok()??;

        let mut cache = self.thumb_urls;
        let mut entries = cache.write();
        if entries.len() >= THUMB_URL_CACHE_LIMIT {
            entries.clear();
        }
        entries.insert(key, url.clone());
        Some(url)
    }

    /// Starts the overlay server with the current settings.
    pub fn start_server(&self) {
        let (config, base_url, outbound) = self.server_plan();
        let token = self.server.control_token();
        let remote_enabled = self.remote_control_enabled();
        let remote_data = self.remote_data_snapshot();
        let store = *self;
        self.server.set_base_url(base_url.clone());
        self.server.start(
            config,
            base_url,
            outbound,
            token,
            remote_enabled,
            remote_data,
            move |receiver| {
                store.spawn_control_receiver(receiver);
            },
        );
        self.sync_tailscale_serve(true);
    }

    /// Stops the overlay server and removes this app's Tailscale handler.
    pub fn stop_server(&self) {
        self.server.stop();
        self.sync_tailscale_serve(false);
    }

    /// Restarts the overlay server with the current settings.
    pub fn restart_server(&self) {
        let (config, base_url, outbound) = self.server_plan();
        let token = self.server.control_token();
        let remote_enabled = self.remote_control_enabled();
        let remote_data = self.remote_data_snapshot();
        let store = *self;
        self.server.set_base_url(base_url.clone());
        self.server.restart(
            config,
            base_url,
            outbound,
            token,
            remote_enabled,
            remote_data,
            move |receiver| {
                store.spawn_control_receiver(receiver);
            },
        );
        self.sync_tailscale_serve(true);
    }

    fn apply_network_change(&self) {
        self.server.set_base_url(self.current_base_url());

        if self.server.is_running() {
            self.restart_server();
        } else {
            self.sync_tailscale_serve(false);
        }
    }

    /// Installs or removes this app's Serve handlers to match the current
    /// switches. `server_will_run` is the desired listener state; handlers are
    /// only installed when the server is running and Tailscale is enabled.
    fn sync_tailscale_serve(&self, server_will_run: bool) {
        let (tailscale, port) = {
            let state = self.state.peek();
            (
                remote_access::is_tailscale_enabled(&state),
                state.settings.overlay.port,
            )
        };
        if tailscale && server_will_run {
            let mut serve = self.serve;
            spawn(async move {
                let result = tokio::task::spawn_blocking(move || {
                    match crate::tailscale::find_executable() {
                        Some(executable) => crate::tailscale::start_serve(&executable, port),
                        None => Err("Tailscale CLI not found".to_owned()),
                    }
                })
                .await;
                match result {
                    Ok(Ok(())) => serve.set(ServeState::Active),
                    Ok(Err(error)) => serve.set(ServeState::Failed(error)),
                    Err(error) => {
                        serve.set(ServeState::Failed(format!("Serve task failed: {error}")))
                    }
                }
            });
        } else {
            self.remove_tailscale_serve();
        }
    }

    /// Removes this app's handler on a blocking task.
    fn remove_tailscale_serve(&self) {
        let mut serve = self.serve;
        spawn(async move {
            let result =
                tokio::task::spawn_blocking(|| match crate::tailscale::find_executable() {
                    Some(executable) => crate::tailscale::stop_serve(&executable),
                    None => Ok(()),
                })
                .await;
            match result {
                Ok(Ok(())) => serve.set(ServeState::Off),
                Ok(Err(error)) => serve.set(ServeState::Failed(error)),
                Err(error) => {
                    serve.set(ServeState::Failed(format!("Teardown task failed: {error}")))
                }
            }
        });
    }

    fn remote_control_enabled(&self) -> bool {
        let state = self.state.peek();
        remote_access::is_local_enabled(&state) || remote_access::is_tailscale_enabled(&state)
    }

    fn server_plan(&self) -> (ServerConfig, String, Vec<Outbound>) {
        let state = self.state.peek();
        let overlay = &state.settings.overlay;
        let mut config = server_config(overlay.port, overlay.allow_lan, self.server.asset_mode());

        if let Ok(dir) = fgc_core::overlays_override_dir() {
            config = config.with_overlay_override_dir(dir);
        }
        let blob_root = fgc_core::assets_root().ok();
        if let Some(root) = &blob_root {
            config = config.with_blob_dir(root);
        }
        config = config.with_media_roots(MediaRoots {
            starting: advert_directory(&state.settings.display.downtime.starting.advert_source),
            intermission: advert_directory(
                &state.settings.display.downtime.intermission.advert_source,
            ),
            ending: replay_media_root(&state.settings.display.ending_replay_source),
        });

        let base_url = self.current_base_url();
        let mut outbound = project_outbound(
            &state,
            &self.catalog.peek(),
            &base_url,
            self.server.asset_mode(),
            blob_root.as_deref(),
        );
        let included = self.auto_overlay_included();
        let active = self.auto_overlay_active();
        if let Some(frame) = auto_overlay_outbound(&included, active.as_deref()) {
            outbound.push(frame);
        }
        outbound.push(background_outbound(self.background_opaque()));
        outbound.push(Outbound::Show {
            visible: self.overlays_visible(),
        });
        (config, base_url, outbound)
    }

    fn rebuild_catalog(&self) {
        let catalog = build_catalog(&self.state.peek());
        let mut catalog_signal = self.catalog;
        catalog_signal.set(catalog);
    }

    fn reproject(&self) {
        self.server
            .project(&self.state.peek(), &self.catalog.peek());
        self.server.set_remote_data(self.remote_data_snapshot());
    }

    fn remote_data_snapshot(&self) -> String {
        remote_data_json(
            &self.state.peek(),
            &self.catalog.peek(),
            &self.auto_overlay_included(),
            self.auto_overlay_active().as_deref(),
        )
    }

    fn set_asset_busy(&self, busy: bool) {
        let mut asset_busy = self.asset_busy;
        asset_busy.set(busy);
    }

    fn set_pack_stage(&self, stage: Option<PackImportStage>) {
        let mut pack_stage = self.pack_stage;
        pack_stage.set(stage);
    }

    fn allow_cleanup(&self) {
        let mut cleanup_allowed = self.cleanup_allowed;
        cleanup_allowed.set(true);
    }

    /// Saves dirty state synchronously and tears down Tailscale Serve on exit.
    pub(crate) fn flush_state_for_exit(&self) {
        // Released before the runtime shuts down so a Tailscale handler
        // cannot outlive the app. Only this app's `/fgc` and `/` paths are
        // touched.
        crate::tailscale::find_executable()
            .and_then(|executable| crate::tailscale::stop_serve(&executable).err())
            .inspect(|error| warn!(%error, "failed to tear down Tailscale Serve on exit"));
        if *self.dirty.peek() {
            let store = self.store.peek().clone();
            let snapshot = self.state.cloned();
            match store.save(&snapshot) {
                Ok(()) => {
                    let allowed = *self.cleanup_allowed.peek();
                    if !allowed {
                        warn!("asset cleanup on exit paused; saved state was not trusted");
                    } else if let Some(asset_store) = self.asset_store.peek().clone() {
                        match cleanup_keep_hashes(allowed, &snapshot, store.as_ref()) {
                            Ok(Some(keep)) => {
                                if let Err(error) = asset_store.collect_garbage_hashes(&keep) {
                                    warn!(%error, "asset cleanup on exit failed");
                                }
                            }
                            Ok(None) => {
                                warn!("asset cleanup on exit paused; saved state was not trusted");
                            }
                            Err(error) => {
                                warn!(%error, "asset cleanup on exit could not read saved state");
                            }
                        }
                    }
                }
                Err(error) => warn!(%error, "failed to save state on exit"),
            }
        }
    }

    /// Orderly shutdown after a launched update handoff: bound the wait for
    /// any in-flight periodic save, flush state and tracing, then exit so the
    /// installer can replace the executable.
    pub(crate) async fn shutdown_after_update(&self) {
        let deadline = Instant::now() + Duration::from_secs(2);
        while *self.saving.peek() && Instant::now() < deadline {
            tokio::time::sleep(Duration::from_millis(25)).await;
        }
        self.flush_state_for_exit();
        crate::flush_logging();
        std::process::exit(0);
    }

    fn spawn_saver(&self) {
        let mut dirty = self.dirty;
        let mut saving = self.saving;
        let state = self.state;
        let store = self.store;
        let asset_store = self.asset_store;
        let mut unused = self.unused;
        let mut last_error = self.last_error;
        let cleanup_allowed = self.cleanup_allowed;

        use_future(move || async move {
            loop {
                tokio::time::sleep(SAVE_INTERVAL).await;
                if !*dirty.peek() || *saving.peek() {
                    continue;
                }

                let store = store.peek().clone();
                let gc_store = store.clone();
                let snapshot = state.cloned();
                dirty.set(false);
                saving.set(true);

                match persist(store, snapshot).await {
                    Ok(()) => {
                        debug!("state saved");
                        let allowed = *cleanup_allowed.peek();
                        if !allowed {
                            unused.set(UnusedAssets::default());
                            debug!("asset cleanup paused; saved state was not trusted");
                        } else if let Some(asset_store) = asset_store.peek().clone() {
                            let current = state.peek().clone();
                            let collected = tokio::task::spawn_blocking(move || {
                                let Some(keep) =
                                    cleanup_keep_hashes(allowed, &current, gc_store.as_ref())?
                                else {
                                    return Ok(None);
                                };
                                asset_store
                                    .collect_garbage_hashes(&keep)
                                    .map(Some)
                                    .map_err(|error| error.to_string())
                            })
                            .await;
                            match collected {
                                Ok(Ok(Some(report))) => {
                                    if report.files > 0 {
                                        debug!(
                                            files = report.files,
                                            bytes = report.bytes,
                                            "collected unused asset blobs"
                                        );
                                    }
                                    unused.set(UnusedAssets::default());
                                }
                                Ok(Ok(None)) => {
                                    unused.set(UnusedAssets::default());
                                    debug!("asset cleanup paused; saved state was not trusted");
                                }
                                Ok(Err(error)) => {
                                    warn!(%error, "asset cleanup after save failed");
                                }
                                Err(error) => {
                                    warn!(%error, "asset cleanup task after save failed");
                                }
                            }
                        }
                    }
                    Err(error) => {
                        dirty.set(true);
                        last_error.set(Some(format!("Could not save: {error}")));
                    }
                }
                saving.set(false);
            }
        });

        let app = *self;
        use_drop(move || app.flush_state_for_exit());
    }

    fn spawn_startup_gc(&self) {
        let Some(asset_store) = self.asset_store.peek().clone() else {
            return;
        };
        let state = self.state.peek().clone();
        let mut unused = self.unused;

        spawn(async move {
            let collected = tokio::task::spawn_blocking(move || {
                let report = asset_store.collect_garbage(&state)?;
                let totals = asset_store.unused(&state)?;
                Ok::<_, fgc_core::CoreError>((report, totals))
            })
            .await;

            match collected {
                Ok(Ok((report, totals))) => {
                    unused.set(totals);
                    if report.files > 0 {
                        info!(
                            files = report.files,
                            bytes = report.bytes,
                            "collected unreferenced asset blobs on startup"
                        );
                    }
                }
                Ok(Err(error)) => warn!(%error, "startup asset cleanup failed"),
                Err(error) => warn!(%error, "startup asset cleanup task failed"),
            }
        });
    }
}

/// Applies new image bytes to an existing asset without changing its identity.
///
/// The name, category, position and hero attachments stay put so references
/// remain valid. Only the content identity and original filename change.
fn apply_asset_replacement(state: &mut AppState, id: &AssetId, replacement: &CoreAsset) -> bool {
    let Some(asset) = state.assets.iter_mut().find(|asset| &asset.id == id) else {
        return false;
    };
    asset.hash = replacement.hash.clone();
    asset.ext = replacement.ext.clone();
    asset.original_filename = replacement.original_filename.clone();
    true
}

/// Reads one picked image into the form used by [`AssetStore::insert`].
fn read_image_file(path: &Path) -> Result<(String, Vec<u8>, Option<String>), String> {
    let filename = path
        .file_name()
        .and_then(|name| name.to_str())
        .map(ToOwned::to_owned);
    let name = display_name_from_filename(filename.as_deref());
    let bytes = std::fs::read(path).map_err(|source| {
        format!(
            "Could not read “{}”: {source}",
            filename.as_deref().unwrap_or("image")
        )
    })?;
    Ok((name, bytes, filename))
}

/// Removes an attached asset only when it belongs to `owner` with `kind`.
fn remove_attached_asset(
    state: &mut AppState,
    id: &AssetId,
    owner: &AssetId,
    kind: AssetAttachmentKind,
) -> bool {
    let is_attached = state.assets.iter().any(|asset| {
        &asset.id == id
            && asset
                .attachment
                .as_ref()
                .is_some_and(|attachment| &attachment.owner == owner && attachment.kind == kind)
    });
    if !is_attached {
        return false;
    }

    state.assets.retain(|asset| &asset.id != id);
    clear_asset_references(state, id);
    true
}

/// Finds every asset attached to `owner`, including nested attachments.
fn attached_asset_ids(state: &AppState, owner: &AssetId) -> Vec<AssetId> {
    let mut found = Vec::new();
    let mut pending = vec![owner.clone()];
    while let Some(current) = pending.pop() {
        for asset in &state.assets {
            let is_child = asset
                .attachment
                .as_ref()
                .is_some_and(|attachment| attachment.owner == current);
            if is_child && !found.contains(&asset.id) {
                found.push(asset.id.clone());
                pending.push(asset.id.clone());
            }
        }
    }
    found
}

/// Removes every reference to `id` from teams, players, talent, asset links
/// and display settings.
pub fn clear_asset_references(state: &mut AppState, id: &AssetId) {
    for team in &mut state.teams {
        if team.logo.as_ref() == Some(id) {
            team.logo = None;
        }
        for player in &mut team.players {
            if player.portrait.as_ref() == Some(id) {
                player.portrait = None;
            }
            if player.featured_hero.as_ref() == Some(id) {
                player.featured_hero = None;
            }
        }
    }

    for talent in &mut state.talents {
        if talent.portrait.as_ref() == Some(id) {
            talent.portrait = None;
        }
    }

    for asset in &mut state.assets {
        if asset.icon.as_ref() == Some(id) {
            asset.icon = None;
        }
        if asset.portrait.as_ref() == Some(id) {
            asset.portrait = None;
        }
        if asset.game_mode.as_ref() == Some(id) {
            asset.game_mode = None;
        }
        if asset.transparent.as_ref() == Some(id) {
            asset.transparent = None;
        }
        if asset.badge.as_ref() == Some(id) {
            asset.badge = None;
        }
    }

    if state.settings.display.tournament_logo.as_ref() == Some(id) {
        state.settings.display.tournament_logo = None;
    }
    if state.settings.display.watermark_logo.as_ref() == Some(id) {
        state.settings.display.watermark_logo = None;
    }
}

/// Refreshes the derived mode of every slot using `map_name`.
///
/// A slot typed by the owner keeps its own value; all other slots follow the
/// map's current game-mode tag. This is the single refresh path for both the
/// current match and saved matches.
fn refresh_slot_modes(slots: &mut [MapSlot], catalog: &AssetCatalog, map_name: &str) {
    let new_mode = catalog.game_mode_for_map_name(map_name);
    for slot in slots {
        if !slot.game_mode_manual && slot.name.eq_ignore_ascii_case(map_name) {
            slot.game_mode_name = new_mode.clone();
        }
    }
}

/// Derives a display name from a file name, falling back to a neutral label.
#[must_use]
pub fn display_name_from_filename(filename: Option<&str>) -> String {
    filename
        .and_then(|name| name.rsplit_once('.').map(|(stem, _)| stem))
        .map(str::trim)
        .filter(|stem| !stem.is_empty())
        .unwrap_or("Imported asset")
        .to_owned()
}

/// Builds the keep set for asset cleanup, or returns `None` when cleanup must
/// be paused because the saved state cannot be trusted.
fn cleanup_keep_hashes(
    cleanup_allowed: bool,
    state: &AppState,
    store: &dyn Store,
) -> Result<Option<BTreeSet<String>>, String> {
    if !cleanup_allowed {
        return Ok(None);
    }

    let saved = store
        .load()
        .map_err(|error| format!("Could not load saved state: {error}"))?;
    let mut keep = referenced_hashes(state);
    keep.extend(referenced_hashes(&saved));
    Ok(Some(keep))
}

/// Loads state from a store, returning defaults and an error message on failure.
#[must_use]
pub fn load_state(store: &dyn Store) -> (AppState, Option<String>) {
    match store.load() {
        Ok(state) => (state, None),
        Err(error) => (
            AppState::default(),
            Some(format!("Could not load saved state: {error}")),
        ),
    }
}

/// Returns `Some(value)` when the trimmed text is not empty.
fn non_empty(value: &str) -> Option<String> {
    if value.trim().is_empty() {
        None
    } else {
        Some(value.to_owned())
    }
}

/// Merges the embedded bundled catalogue with user assets.
#[must_use]
pub fn build_catalog(state: &AppState) -> AssetCatalog {
    let mut assets = fgc_server::bundled_catalog();
    assets.extend(state.assets.iter().cloned());
    AssetCatalog::new(assets)
}

/// Returns the default state file and data directories, falling back to an
/// in-memory store when the platform directories cannot be resolved.
fn bootstrap() -> Bootstrap {
    let directory_error = fgc_core::ensure_app_dirs()
        .err()
        .map(|error| format!("Could not create the data directories: {error}"));
    let asset_store = fgc_core::assets_root().ok().map(AssetStore::new);

    let store: Arc<dyn Store> = match fgc_core::state_file() {
        Ok(path) => Arc::new(JsonStore::new(path)),
        Err(error) => {
            let state = AppState::default();
            return Bootstrap {
                state: state.clone(),
                store: Arc::new(MemoryStore::new(state)),
                asset_store,
                loaded: false,
                error: Some(format!("Could not resolve the state file: {error}")),
            };
        }
    };

    let (state, load_error) = load_state(store.as_ref());
    let loaded = load_error.is_none();
    // A state file that cannot be parsed is moved aside rather than left in
    // place, so the next save cannot silently overwrite the operator's work.
    let load_error = load_error.map(|error| {
        let moved = fgc_core::quarantine_state_files();
        if moved.is_empty() {
            return error;
        }
        let paths = moved
            .iter()
            .map(|path| path.display().to_string())
            .collect::<Vec<_>>()
            .join(", ");
        format!("{error}. The unreadable file was kept as {paths}.")
    });
    Bootstrap {
        state,
        store,
        asset_store,
        loaded,
        error: directory_error.or(load_error),
    }
}

async fn persist(store: Arc<dyn Store>, state: AppState) -> Result<(), String> {
    match tokio::task::spawn_blocking(move || store.save(&state)).await {
        Ok(Ok(())) => Ok(()),
        Ok(Err(error)) => Err(error.to_string()),
        Err(error) => Err(format!("save task failed: {error}")),
    }
}

/// Installs a content pack folder into the project.
///
/// Only the artwork is added. Teams, players, talent, tournaments, the
/// settings and the current match are left exactly as they are, so a pack
/// can be installed into a live broadcast without disturbing it.
async fn install_content_pack(
    this: AppStore,
    asset_store: AssetStore,
    directory: std::path::PathBuf,
) {
    this.set_pack_stage(Some(PackImportStage::Installing));
    let installed = this.state.peek().assets.clone();
    let imported = tokio::task::spawn_blocking(move || {
        asset_store.import_content_pack(&installed, &directory)
    })
    .await;

    match imported {
        Ok(Ok(outcome)) => {
            let count = outcome.added.len();
            let repaired = outcome.repaired.len();
            this.mutate(move |state| {
                for asset in &outcome.repaired {
                    if let Some(current) = state.assets.iter_mut().find(|a| a.id == asset.id) {
                        *current = asset.clone();
                    }
                }
                state.assets.extend(outcome.added);
            });
            this.refresh_unused();
            if count == 0 && repaired == 0 {
                this.notify("The content pack was already installed.");
            } else {
                this.notify(format!(
                    "Installed {count} asset(s) from the content pack ({} file(s), {}){}.",
                    outcome.report.files,
                    format_bytes(outcome.report.bytes),
                    if repaired == 0 {
                        String::new()
                    } else {
                        format!(" Repaired {repaired} link(s)")
                    }
                ));
            }
        }
        Ok(Err(error)) => this.report_error(format!("Could not install the content pack: {error}")),
        Err(error) => this.report_error(format!("The import task failed: {error}")),
    }
    this.set_pack_stage(None);
    this.set_asset_busy(false);
}

async fn finish_import(
    this: AppStore,
    asset_store: AssetStore,
    category: AssetCategory,
    name: String,
    bytes: Vec<u8>,
    original_filename: Option<String>,
) {
    let inserted = tokio::task::spawn_blocking(move || {
        asset_store.insert(name, category, &bytes, original_filename)
    })
    .await;

    match inserted {
        Ok(Ok(outcome)) => {
            let asset = outcome.asset;
            let for_state = asset.clone();
            this.mutate(move |state| state.assets.push(for_state));
            this.refresh_unused();
            this.notify(format!("Imported “{}”.", asset.name));
        }
        Ok(Err(error)) => this.report_error(format!("Could not import the image: {error}")),
        Err(error) => this.report_error(format!("The import task failed: {error}")),
    }
    this.set_asset_busy(false);
}

/// Deletes a team when nothing references it.
///
/// # Errors
///
/// Returns the reference list when the team is still in use.
/// Applies one imported team without mutating any other team.
fn apply_team_import(state: &mut AppState, team: Team, mode: TeamImportMode) {
    match mode {
        TeamImportMode::Create => state.teams.push(team),
        TeamImportMode::Upsert => {
            if let Some(existing) = state
                .teams
                .iter_mut()
                .find(|existing| existing.id == team.id)
            {
                *existing = team;
            } else {
                state.teams.push(team);
            }
        }
    }
}

#[cfg(test)]
mod team_import_tests {
    use super::*;

    #[test]
    fn upsert_replaces_a_team_with_the_same_id() {
        let mut state = AppState::default();
        let original = new_team();
        let original_id = original.id.clone();
        state.teams.push(original);
        let mut imported = new_team();
        imported.id = original_id.clone();
        imported.name = "Imported".to_owned();

        apply_team_import(&mut state, imported, TeamImportMode::Upsert);

        assert_eq!(state.teams.len(), 1);
        assert_eq!(state.teams[0].id, original_id);
        assert_eq!(state.teams[0].name, "Imported");
    }

    #[test]
    fn upsert_creates_a_missing_team_with_the_file_id() {
        let mut state = AppState::default();
        let mut imported = new_team();
        imported.id = TeamId::from_raw("imported-team");

        apply_team_import(&mut state, imported, TeamImportMode::Upsert);

        assert_eq!(state.teams.len(), 1);
        assert_eq!(state.teams[0].id.as_str(), "imported-team");
    }

    #[test]
    fn create_never_replaces_an_existing_team() {
        let mut state = AppState::default();
        let original = new_team();
        let original_id = original.id.clone();
        state.teams.push(original);
        let mut imported = new_team();
        imported.name = "Imported".to_owned();

        apply_team_import(&mut state, imported, TeamImportMode::Create);

        assert_eq!(state.teams.len(), 2);
        assert_eq!(state.teams[0].id, original_id);
        assert_ne!(state.teams[1].id, original_id);
    }
}

#[cfg(test)]
pub fn delete_team_checked(state: &mut AppState, id: &TeamId) -> Result<(), Vec<TeamReference>> {
    let references = fgc_core::team_references(state, id);
    if !references.is_empty() {
        return Err(references);
    }
    state.teams.retain(|team| &team.id != id);
    Ok(())
}

/// Builds a team with the original application defaults.
#[must_use]
pub fn new_team() -> Team {
    Team {
        id: TeamId::new(),
        name: "New Team".to_owned(),
        tag: "TAG".to_owned(),
        color: "#7C3AED".to_owned(),
        text_color: "#FFFFFF".to_owned(),
        color_from_logo: false,
        text_color_from_logo: false,
        computed_contrast: false,
        aux_color: "#1A1A24".to_owned(),
        logo: None,
        logo_background: false,
        players: Vec::new(),
    }
}

/// Builds a player with the original application defaults.
#[must_use]
pub fn new_player() -> Player {
    Player {
        id: PlayerId::new(),
        name: "New Player".to_owned(),
        role: Role::Damage,
        position: Position::Core,
        portrait: None,
        featured_hero: None,
        pronouns: None,
    }
}

/// Builds a talent member with the original application defaults.
#[must_use]
pub fn new_talent() -> Talent {
    Talent {
        id: TalentId::new(),
        display_name: String::new(),
        real_name: None,
        pronouns: None,
        social: None,
        portrait: None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use fgc_core::{Asset, CoreError, SocialLink, SocialPlatform};

    struct FailingStore;

    impl Store for FailingStore {
        fn load(&self) -> Result<AppState, CoreError> {
            Err(CoreError::StorePoisoned)
        }

        fn save(&self, _state: &AppState) -> Result<(), CoreError> {
            Ok(())
        }
    }

    fn team(name: &str) -> Team {
        Team {
            id: TeamId::new(),
            name: name.to_owned(),
            tag: "PCH".to_owned(),
            color: "#000000".to_owned(),
            text_color: "#ffffff".to_owned(),
            color_from_logo: false,
            text_color_from_logo: false,
            computed_contrast: false,
            aux_color: "#090909".to_owned(),
            logo: None,
            logo_background: false,
            players: Vec::new(),
        }
    }

    fn user_asset(name: &str) -> Asset {
        Asset::new_user(name, AssetCategory::Logo, "0".repeat(64), "png", None)
            .expect("valid asset")
    }

    #[test]
    fn load_state_returns_the_stored_state() {
        let mut state = AppState::default();
        state.teams.push(team("Peaches"));
        let store = MemoryStore::new(state.clone());
        let (loaded, error) = load_state(&store);
        assert!(error.is_none());
        assert_eq!(loaded, state);
    }

    #[test]
    fn load_state_falls_back_to_defaults_on_error() {
        let (loaded, error) = load_state(&FailingStore);
        assert_eq!(loaded, AppState::default());
        assert!(error.is_some());
    }

    #[test]
    fn cleanup_keep_hashes_pauses_when_cleanup_is_not_allowed() {
        let keep = cleanup_keep_hashes(false, &AppState::default(), &FailingStore)
            .expect("paused cleanup should not report an error");

        assert!(keep.is_none());
    }

    #[test]
    fn cleanup_keep_hashes_refuses_unreadable_saved_state() {
        let error = cleanup_keep_hashes(true, &AppState::default(), &FailingStore)
            .expect_err("unreadable saved state should refuse cleanup");

        assert!(error.contains("Could not load saved state"), "{error}");
    }

    #[test]
    fn cleanup_keep_hashes_unions_saved_and_current_references() {
        let mut saved = AppState::default();
        saved.assets.push(
            Asset::new_user("Saved", AssetCategory::Logo, "1".repeat(64), "png", None)
                .expect("saved asset"),
        );
        let store = MemoryStore::new(saved);
        let mut current = AppState::default();
        current.assets.push(
            Asset::new_user("Current", AssetCategory::Logo, "2".repeat(64), "png", None)
                .expect("current asset"),
        );

        let keep = cleanup_keep_hashes(true, &current, &store)
            .expect("saved state should load")
            .expect("cleanup should be allowed");

        assert!(keep.contains(&"1".repeat(64)));
        assert!(keep.contains(&"2".repeat(64)));
    }

    #[test]
    fn changing_a_game_mode_tag_refreshes_derived_map_slots_only() {
        let mut map = Asset::new_user("Ilios", AssetCategory::Map, "1".repeat(64), "png", None)
            .expect("map asset");
        let control = Asset::new_user(
            "Control",
            AssetCategory::GameMode,
            "2".repeat(64),
            "png",
            None,
        )
        .expect("control asset");
        let escort = Asset::new_user(
            "Escort",
            AssetCategory::GameMode,
            "3".repeat(64),
            "png",
            None,
        )
        .expect("escort asset");
        map.game_mode = Some(escort.id.clone());
        let catalog = AssetCatalog::new(vec![map, control, escort]);

        let mut current = new_match();
        {
            let slots = &mut current.maps;
            slots[0].name = "Ilios".to_owned();
            slots[0].game_mode_name = "Control".to_owned();
            slots[1].name = "Ilios".to_owned();
            slots[1].game_mode_name = "Hybrid".to_owned();
            slots[1].game_mode_manual = true;
            slots[2].name = "Nepal".to_owned();
            slots[2].game_mode_name = "Control".to_owned();
        }

        refresh_slot_modes(&mut current.maps, &catalog, "Ilios");

        assert_eq!(current.maps[0].game_mode_name, "Escort");
        assert_eq!(current.maps[1].game_mode_name, "Hybrid");
        assert_eq!(current.maps[2].game_mode_name, "Control");
    }

    #[test]
    fn setting_a_map_game_mode_through_the_store_refreshes_slots() {
        fn scenario() -> Element {
            let mut map = Asset::new_user("Ilios", AssetCategory::Map, "1".repeat(64), "png", None)
                .expect("map asset");
            let control = Asset::new_user(
                "Control",
                AssetCategory::GameMode,
                "2".repeat(64),
                "png",
                None,
            )
            .expect("control asset");
            let escort = Asset::new_user(
                "Escort",
                AssetCategory::GameMode,
                "3".repeat(64),
                "png",
                None,
            )
            .expect("escort asset");
            map.game_mode = Some(control.id.clone());
            let map_id = map.id.clone();
            let escort_id = escort.id.clone();

            let mut initial = AppState::default();
            initial.assets.extend([map, control, escort]);
            let mut current = new_match();
            current.maps[0].name = "Ilios".to_owned();
            current.maps[0].game_mode_name = "Control".to_owned();
            initial.current_match = Some(current);

            let store = AppStore::test_store(initial);
            store.set_asset_game_mode(map_id, Some(escort_id));

            let state = store.state.peek();
            let match_state = state.current_match.as_ref().expect("current match");
            assert_eq!(match_state.maps[0].game_mode_name, "Escort");
            VNode::empty()
        }

        let mut dom = VirtualDom::new(scenario);
        dom.rebuild_in_place();
    }

    #[test]
    fn a_manual_map_mode_survives_tag_changes_until_the_map_name_changes() {
        let mut current = new_match();
        set_map_name(&mut current, 0, "Ilios", "Control");
        assert!(!current.maps[0].game_mode_manual);
        set_map_mode(&mut current, 0, "Custom");
        assert!(current.maps[0].game_mode_manual);
        set_map_name(&mut current, 0, "Ilios", "Escort");
        assert!(!current.maps[0].game_mode_manual);
        assert_eq!(current.maps[0].game_mode_name, "Escort");
    }

    #[test]
    fn catalogue_contains_bundled_and_user_assets() {
        let mut state = AppState::default();
        let user = user_asset("Custom logo");
        state.assets.push(user.clone());

        let catalog = build_catalog(&state);
        assert!(catalog.len() > 1);
        assert!(catalog.get(&user.id).is_some());
    }

    #[test]
    fn validation_repairs_duplicate_team_ids() {
        let mut state = AppState::default();
        let first = team("Peaches");
        let mut second = team("Mangoes");
        second.id = first.id.clone();
        state.teams.push(first);
        state.teams.push(second);

        let repairs = validate_and_repair(&mut state);
        assert!(!repairs.is_empty());
    }

    #[test]
    fn blob_paths_are_not_required_for_served_projection() {
        // Served projection must not touch the filesystem; an empty catalogue
        // is enough to prove the helper is pure. The theme, ending, schedule and
        // downtime frames are the only sections projected without a match.
        let state = AppState::default();
        let catalog = AssetCatalog::default();
        let outbound = project_outbound(
            &state,
            &catalog,
            "http://127.0.0.1:3001",
            AssetMode::Served,
            None,
        );
        assert_eq!(outbound.len(), 5);
        match &outbound[0] {
            Outbound::Message { kind, data } => {
                assert_eq!(kind, "theme");
                assert_eq!(data["preset"], "hexNight");
            }
            other => panic!("expected the theme frame, got {other:?}"),
        }
        match &outbound[1] {
            Outbound::Message { kind, data } => {
                assert_eq!(kind, "endingOverlay");
                assert_eq!(data["text"], "Thanks for watching!");
            }
            other => panic!("expected the endingOverlay frame, got {other:?}"),
        }
        match &outbound[2] {
            Outbound::Message { kind, data } => {
                assert_eq!(kind, "scheduleOverlay");
                assert_eq!(data["showDate"], false);
                assert_eq!(data["matches"].as_array().map(Vec::len), Some(0));
            }
            other => panic!("expected the scheduleOverlay frame, got {other:?}"),
        }
        match &outbound[3] {
            Outbound::Message { kind, data } => {
                assert_eq!(kind, "downtimeOverlay");
                assert_eq!(data["starting"]["title"], "Starting Soon");
                assert_eq!(data["intermission"]["title"], "Be Right Back");
            }
            other => panic!("expected the downtimeOverlay frame, got {other:?}"),
        }
        match &outbound[4] {
            Outbound::Message { kind, data } => {
                assert_eq!(kind, "downtimeChrome");
                assert!(data["heading"].is_null());
                assert!(data.get("sponsors").is_none());
            }
            other => panic!("expected the downtimeChrome frame, got {other:?}"),
        }
    }

    #[test]
    fn server_plan_uses_the_configured_port() {
        let config = server_config(4123, false, AssetMode::Served);
        assert_eq!(config.port, 4123);
    }

    #[test]
    fn overlay_visibility_toggle_is_ephemeral() {
        fn scenario() -> Element {
            let store = AppStore::test_store(AppState::default());
            assert!(store.overlays_visible());

            store.set_overlays_visible(false);
            assert!(!store.overlays_visible());
            assert!(!*store.dirty.peek());

            store.set_overlays_visible(true);
            assert!(store.overlays_visible());
            assert!(!*store.dirty.peek());
            VNode::empty()
        }

        let mut dom = VirtualDom::new(scenario);
        dom.rebuild_in_place();
    }

    #[test]
    fn background_mode_toggle_is_ephemeral() {
        fn scenario() -> Element {
            let store = AppStore::test_store(AppState::default());
            assert!(store.background_opaque());
            let (_config, _base_url, outbound) = store.server_plan();
            assert!(outbound.contains(&background_outbound(true)));

            store.set_background_opaque(false);
            assert!(!store.background_opaque());
            assert!(!*store.dirty.peek());
            let (_config, _base_url, outbound) = store.server_plan();
            assert!(outbound.contains(&background_outbound(false)));

            store.set_background_opaque(true);
            assert!(store.background_opaque());
            assert!(!*store.dirty.peek());
            let (_config, _base_url, outbound) = store.server_plan();
            assert!(outbound.contains(&background_outbound(true)));
            VNode::empty()
        }

        let mut dom = VirtualDom::new(scenario);
        dom.rebuild_in_place();
    }

    #[test]
    fn server_plan_broadcasts_current_overlay_visibility() {
        fn scenario() -> Element {
            let store = AppStore::test_store(AppState::default());

            let (_config, _base_url, outbound) = store.server_plan();
            assert_eq!(outbound.last(), Some(&Outbound::Show { visible: true }));

            store.set_overlays_visible(false);
            let (_config, _base_url, outbound) = store.server_plan();
            assert_eq!(outbound.last(), Some(&Outbound::Show { visible: false }));
            VNode::empty()
        }

        let mut dom = VirtualDom::new(scenario);
        dom.rebuild_in_place();
    }

    #[test]
    fn auto_overlay_selection_is_ephemeral_and_canonical() {
        fn scenario() -> Element {
            let store = AppStore::test_store(AppState::default());
            assert_eq!(store.auto_overlay_included(), ["game-overlay.html"]);
            assert_eq!(
                store.auto_overlay_active().as_deref(),
                Some("game-overlay.html")
            );

            store.set_auto_overlay_included("map-select.html", true);
            store.set_auto_overlay_included("map-select.html", true);
            store.set_auto_overlay_included("bad.html", true);
            assert_eq!(
                store.auto_overlay_included(),
                ["game-overlay.html", "map-select.html"]
            );

            store.set_auto_overlay_active("map-select.html");
            assert_eq!(
                store.auto_overlay_active().as_deref(),
                Some("map-select.html")
            );
            assert!(!*store.dirty.peek());

            store.set_auto_overlay_included("map-select.html", false);
            assert_eq!(
                store.auto_overlay_active().as_deref(),
                Some("game-overlay.html")
            );

            store.set_auto_overlay_included("game-overlay.html", false);
            assert!(store.auto_overlay_included().is_empty());
            assert_eq!(store.auto_overlay_active(), None);
            assert!(!*store.dirty.peek());

            store.set_auto_overlay_included("hero-bans.html", true);
            assert_eq!(
                store.auto_overlay_active().as_deref(),
                Some("hero-bans.html")
            );
            VNode::empty()
        }

        let mut dom = VirtualDom::new(scenario);
        dom.rebuild_in_place();
    }

    #[test]
    fn auto_overlay_hotkeys_follow_fixed_positions_and_included_order() {
        fn scenario() -> Element {
            let store = AppStore::test_store(AppState::default());
            for file in ["map-select.html", "row-casters.html"] {
                store.set_auto_overlay_included(file, true);
            }

            store.activate_auto_overlay_number(2);
            assert_eq!(
                store.auto_overlay_active().as_deref(),
                Some("map-select.html")
            );

            store.activate_auto_overlay_number(7);
            assert_eq!(
                store.auto_overlay_active().as_deref(),
                Some("row-casters.html")
            );

            store.activate_auto_overlay_number(3);
            assert_eq!(
                store.auto_overlay_active().as_deref(),
                Some("row-casters.html")
            );

            store.cycle_auto_overlay(1);
            assert_eq!(
                store.auto_overlay_active().as_deref(),
                Some("game-overlay.html")
            );

            store.cycle_auto_overlay(-1);
            assert_eq!(
                store.auto_overlay_active().as_deref(),
                Some("row-casters.html")
            );

            store.set_auto_overlay_included("ending.html", true);
            store.activate_auto_overlay_number(0);
            assert_eq!(store.auto_overlay_active().as_deref(), Some("ending.html"));
            store.activate_auto_overlay_number(10);
            assert_eq!(store.auto_overlay_active().as_deref(), Some("ending.html"));
            VNode::empty()
        }

        let mut dom = VirtualDom::new(scenario);
        dom.rebuild_in_place();
    }

    #[test]
    fn server_plan_seeds_auto_overlay_and_show() {
        fn scenario() -> Element {
            let store = AppStore::test_store(AppState::default());
            store.set_auto_overlay_included("map-select.html", true);
            store.set_auto_overlay_active("map-select.html");

            let (_config, _base_url, outbound) = store.server_plan();
            let expected = auto_overlay_outbound(
                &["game-overlay.html".to_owned(), "map-select.html".to_owned()],
                Some("map-select.html"),
            )
            .expect("auto overlay frame");

            assert!(outbound.contains(&expected));
            assert_eq!(outbound.last(), Some(&Outbound::Show { visible: true }));
            VNode::empty()
        }

        let mut dom = VirtualDom::new(scenario);
        dom.rebuild_in_place();
    }

    #[test]
    fn deleting_an_asset_clears_every_reference() {
        let mut state = AppState::default();
        let asset = user_asset("Referenced");
        let id = asset.id.clone();
        state.assets.push(asset);

        let mut linked = user_asset("Linked");
        linked.icon = Some(id.clone());
        linked.portrait = Some(id.clone());
        linked.game_mode = Some(id.clone());
        state.assets.push(linked);

        let mut peach = team("Peaches");
        peach.logo = Some(id.clone());
        peach.players.push(Player {
            id: PlayerId::new(),
            name: "Player".to_owned(),
            role: Role::default(),
            position: Default::default(),
            portrait: Some(id.clone()),
            featured_hero: Some(id.clone()),
            pronouns: None,
        });
        state.teams.push(peach);

        state.talents.push(Talent {
            id: TalentId::new(),
            display_name: "Caster".to_owned(),
            real_name: None,
            pronouns: None,
            social: None,
            portrait: Some(id.clone()),
        });
        state.settings.display.tournament_logo = Some(id.clone());
        state.settings.display.watermark_logo = Some(id.clone());

        clear_asset_references(&mut state, &id);

        assert!(state.teams[0].logo.is_none());
        assert!(state.teams[0].players[0].portrait.is_none());
        assert!(state.teams[0].players[0].featured_hero.is_none());
        assert!(state.talents[0].portrait.is_none());
        assert!(state.assets[1].icon.is_none());
        assert!(state.assets[1].portrait.is_none());
        assert!(state.assets[1].game_mode.is_none());
        assert!(state.settings.display.tournament_logo.is_none());
        assert!(state.settings.display.watermark_logo.is_none());
    }

    #[test]
    fn replacing_an_asset_keeps_its_identity_and_references() {
        let mut original = user_asset("Peach logo");
        original.added_at = Some("2026-01-01T00:00:00Z".to_owned());
        original.icon = Some(AssetId::new());
        let id = original.id.clone();
        let name = original.name.clone();
        let category = original.category;
        let added_at = original.added_at.clone();
        let icon = original.icon.clone();

        let replacement = Asset::new_user(
            "ignored",
            category,
            "f".repeat(64),
            "webp",
            Some("new-art.webp".to_owned()),
        )
        .expect("replacement asset");

        let mut state = AppState::default();
        state.assets.push(original);

        assert!(apply_asset_replacement(&mut state, &id, &replacement));

        let asset = &state.assets[0];
        assert_eq!(asset.id, id);
        assert_eq!(asset.name, name);
        assert_eq!(asset.category, category);
        assert_eq!(asset.added_at, added_at);
        assert_eq!(asset.icon, icon);
        assert_eq!(asset.hash, "f".repeat(64));
        assert_eq!(asset.ext, "webp");
        assert_eq!(asset.original_filename.as_deref(), Some("new-art.webp"));
    }

    #[test]
    fn attached_asset_ids_follows_every_generation() {
        let hero = user_asset("Sojourn");
        let icon = user_asset("Sojourn ban icon");
        let nested = user_asset("Sojourn animation");
        let other = user_asset("Unrelated");

        let mut state = AppState::default();
        let hero_id = hero.id.clone();
        let icon_id = icon.id.clone();
        let nested_id = nested.id.clone();
        state.assets.extend([hero, other]);
        state.assets.push(icon.clone());
        state.assets.push(nested.clone());
        state.assets[2].attachment = Some(AssetAttachment::hero_ban_icon(hero_id.clone()));
        state.assets[3].attachment = Some(AssetAttachment::hero_ban_icon(icon_id.clone()));

        let attached = attached_asset_ids(&state, &hero_id);

        assert_eq!(attached, vec![icon_id, nested_id]);
    }

    #[test]
    fn deleting_a_hero_removes_its_attached_icon() {
        fn scenario() -> Element {
            let hero = user_asset("Sojourn");
            let icon = user_asset("Sojourn ban icon");
            let hero_id = hero.id.clone();
            let icon_id = icon.id.clone();
            let mut initial = AppState::default();
            initial.assets.extend([hero, icon]);
            initial.assets[1].attachment = Some(AssetAttachment::hero_ban_icon(hero_id.clone()));

            let store = AppStore::test_store(initial);
            store.delete_asset(hero_id.clone());

            let assets = &store.state.peek().assets;
            assert!(!assets.iter().any(|asset| asset.id == hero_id));
            assert!(!assets.iter().any(|asset| asset.id == icon_id));
            VNode::empty()
        }

        let mut dom = VirtualDom::new(scenario);
        dom.rebuild_in_place();
    }

    #[test]
    fn remove_attached_asset_ignores_a_different_owner() {
        let mut state = AppState::default();
        let hero = user_asset("Sojourn");
        let other_hero = user_asset("Kiriko");
        let icon = user_asset("Ban icon");
        let hero_id = hero.id.clone();
        let other_id = other_hero.id.clone();
        let icon_id = icon.id.clone();
        state.assets.extend([hero, other_hero, icon]);
        state.assets[2].attachment = Some(AssetAttachment::hero_ban_icon(other_id));

        let removed = remove_attached_asset(
            &mut state,
            &icon_id,
            &hero_id,
            AssetAttachmentKind::HeroBanIcon,
        );

        assert!(!removed);
        assert!(state.assets.iter().any(|asset| asset.id == icon_id));
    }

    #[test]
    fn display_names_drop_the_extension_and_fall_back() {
        assert_eq!(
            display_name_from_filename(Some("team-logo.png")),
            "team-logo"
        );
        assert_eq!(
            display_name_from_filename(Some(".hidden")),
            "Imported asset"
        );
        assert_eq!(display_name_from_filename(None), "Imported asset");
    }

    #[test]
    fn new_records_match_the_original_defaults() {
        let team = new_team();
        assert_eq!(team.name, "New Team");
        assert_eq!(team.tag, "TAG");
        assert_eq!(team.color, "#7C3AED");
        assert_eq!(team.text_color, "#FFFFFF");
        assert_eq!(team.aux_color, "#1A1A24");
        assert!(team.players.is_empty());

        let player = new_player();
        assert_eq!(player.name, "New Player");
        assert_eq!(player.role, Role::Damage);
        assert_eq!(player.position, Position::Core);

        let talent = new_talent();
        assert!(talent.display_name.is_empty());
        assert!(talent.social.is_none());
    }

    #[test]
    fn roster_order_and_enum_values_survive_round_trip() {
        let mut state = AppState::default();
        let mut peaches = new_team();
        peaches.name = "Peaches".to_owned();

        let mut first = new_player();
        first.name = "First".to_owned();
        first.role = Role::Tank;
        first.position = Position::Core;

        let mut second = new_player();
        second.name = "Second".to_owned();
        second.role = Role::Support;
        second.position = Position::Coach;

        peaches.players.push(first);
        peaches.players.push(second);
        state.teams.push(peaches);

        let json = serde_json::to_string(&state).expect("serialise state");
        let value: serde_json::Value = serde_json::from_str(&json).expect("parse state");
        assert_eq!(value["teams"][0]["players"][0]["role"], "tank");
        assert_eq!(value["teams"][0]["players"][1]["position"], "coach");

        let loaded: AppState = serde_json::from_str(&json).expect("deserialise state");
        let names: Vec<&str> = loaded.teams[0]
            .players
            .iter()
            .map(|player| player.name.as_str())
            .collect();
        assert_eq!(names, vec!["First", "Second"]);
        assert_eq!(loaded.teams[0].players[0].role, Role::Tank);
        assert_eq!(loaded.teams[0].players[0].position, Position::Core);
        assert_eq!(loaded.teams[0].players[1].role, Role::Support);
        assert_eq!(loaded.teams[0].players[1].position, Position::Coach);
    }

    #[test]
    fn full_team_roster_and_talent_survive_save_and_reload() {
        let directory = tempfile::tempdir().expect("temporary directory");
        let path = directory.path().join("app.json");
        let store = JsonStore::new(path);

        let mut state = AppState::default();
        let mut team = new_team();
        team.name = "Peaches".to_owned();
        team.tag = "PCH".to_owned();

        let mut match_state = new_match();
        match_state.team_a_record = Some("12-4".to_owned());
        state.current_match = Some(match_state);

        let mut player = new_player();
        player.name = "Ripe".to_owned();
        player.role = Role::Support;
        player.position = Position::Sub;
        player.pronouns = Some("she/her".to_owned());
        team.players.push(player);

        let mut talent = new_talent();
        talent.display_name = "Caster".to_owned();
        talent.real_name = Some("Real Name".to_owned());
        talent.pronouns = Some("they/them".to_owned());
        talent.social = Some(SocialLink {
            platform: SocialPlatform::YouTube,
            handle: "@caster".to_owned(),
        });

        state.teams.push(team);
        state.talents.push(talent);
        store.save(&state).expect("save state");

        let loaded = store.load().expect("load state");
        let loaded_team = &loaded.teams[0];
        assert_eq!(loaded_team.name, "Peaches");
        assert_eq!(loaded_team.tag, "PCH");
        assert_eq!(
            loaded
                .current_match
                .as_ref()
                .and_then(|m| m.team_a_record.as_deref()),
            Some("12-4")
        );
        assert_eq!(loaded_team.players.len(), 1);
        assert_eq!(loaded_team.players[0].name, "Ripe");
        assert_eq!(loaded_team.players[0].role, Role::Support);
        assert_eq!(loaded_team.players[0].position, Position::Sub);
        assert_eq!(loaded_team.players[0].pronouns.as_deref(), Some("she/her"));

        let loaded_talent = &loaded.talents[0];
        assert_eq!(loaded_talent.display_name, "Caster");
        assert_eq!(loaded_talent.real_name.as_deref(), Some("Real Name"));
        assert_eq!(loaded_talent.pronouns.as_deref(), Some("they/them"));
        let social = loaded_talent.social.as_ref().expect("social link");
        assert_eq!(social.platform, SocialPlatform::YouTube);
        assert_eq!(social.handle, "@caster");
    }

    #[test]
    fn team_deletion_is_blocked_while_referenced_and_cleanup_removes_references() {
        let mut state = AppState::default();
        let team = new_team();
        let id = team.id.clone();
        state.teams.push(team);
        state.tournaments.push(
            serde_json::from_value(serde_json::json!({
                "id": "tournament-1",
                "name": "Test Cup",
                "entrants": [{ "teamId": id.as_str(), "seed": 1 }]
            }))
            .expect("valid tournament"),
        );

        let references = delete_team_checked(&mut state, &id).expect_err("deletion is blocked");
        assert_eq!(references.len(), 1);
        assert!(state.teams.iter().any(|team| team.id == id));

        remove_team_references(&mut state, &id);
        assert!(delete_team_checked(&mut state, &id).is_ok());
        assert!(!state.teams.iter().any(|team| team.id == id));
    }

    #[test]
    fn talent_crud_round_trip() {
        let mut state = AppState::default();
        let mut talent = new_talent();
        talent.display_name = "Caster".to_owned();
        talent.real_name = Some("Real Name".to_owned());
        talent.pronouns = Some("they/them".to_owned());
        talent.social = Some(SocialLink {
            platform: SocialPlatform::Twitch,
            handle: "@caster".to_owned(),
        });
        state.talents.push(talent);

        let json = serde_json::to_string(&state).expect("serialise state");
        let value: serde_json::Value = serde_json::from_str(&json).expect("parse state");
        assert_eq!(value["talents"][0]["social"]["platform"], "twitch");
        assert_eq!(value["talents"][0]["social"]["handle"], "@caster");

        let loaded: AppState = serde_json::from_str(&json).expect("deserialise state");
        let loaded_talent = &loaded.talents[0];
        assert_eq!(loaded_talent.display_name, "Caster");
        assert_eq!(loaded_talent.real_name.as_deref(), Some("Real Name"));
        assert_eq!(loaded_talent.pronouns.as_deref(), Some("they/them"));
        let social = loaded_talent.social.as_ref().expect("social link");
        assert_eq!(social.platform, SocialPlatform::Twitch);
        assert_eq!(social.handle, "@caster");
    }

    #[test]
    fn player_updates_apply_only_to_the_selected_team() {
        let mut state = AppState::default();
        let mut peaches = new_team();
        let player = new_player();
        let player_id = player.id.clone();
        peaches.players.push(player);
        let peaches_id = peaches.id.clone();
        let mangoes_id = new_team().id;
        state.teams.push(peaches);
        state.teams.push(new_team());

        let team = state
            .teams
            .iter_mut()
            .find(|team| team.id == peaches_id)
            .expect("selected team");
        let player = team
            .players
            .iter_mut()
            .find(|player| player.id == player_id)
            .expect("selected player");
        player.name = "Updated".to_owned();
        player.role = Role::Support;

        assert_eq!(state.teams[0].players[0].name, "Updated");
        assert_eq!(state.teams[0].players[0].role, Role::Support);
        assert!(state.teams[1].players.is_empty());
        assert_ne!(peaches_id, mangoes_id);
    }

    #[test]
    fn remote_score_adjust_clamps_and_undo_restores_the_match() {
        fn scenario() -> Element {
            let state = AppState {
                current_match: Some(new_match()),
                ..AppState::default()
            };
            let store = AppStore::test_store(state);

            store.apply_control_action(ControlAction::WithUndo {
                action: Box::new(ControlAction::ScoreAdjust {
                    team: ControlTeamSide::A,
                    delta: -1,
                }),
                undo: "undo-score".to_owned(),
            });
            let current = store.state().peek().current_match.clone().expect("match");
            assert_eq!(current.scoring, Scoring::Manual { a: 0, b: 0 });

            store.apply_control_action(ControlAction::Undo("undo-score".to_owned()));
            let current = store.state().peek().current_match.clone().expect("match");
            assert_eq!(current.scoring, Scoring::Derived);
            VNode::empty()
        }

        let mut dom = VirtualDom::new(scenario);
        dom.rebuild_in_place();
    }

    #[test]
    fn remote_hero_ban_is_undoable_and_no_match_is_a_no_op() {
        fn scenario() -> Element {
            let state = AppState {
                current_match: Some(new_match()),
                ..AppState::default()
            };
            let store = AppStore::test_store(state);

            store.apply_control_action(ControlAction::WithUndo {
                action: Box::new(ControlAction::SetHeroBan {
                    index: 0,
                    team: ControlTeamSide::B,
                    hero: "Ana".to_owned(),
                }),
                undo: "undo-ban".to_owned(),
            });
            let current = store.state().peek().current_match.clone().expect("match");
            assert_eq!(current.hero_bans[0].team_b, vec!["Ana"]);

            store.apply_control_action(ControlAction::Undo("undo-ban".to_owned()));
            let current = store.state().peek().current_match.clone().expect("match");
            assert!(current.hero_bans[0].team_b.is_empty());

            let empty = AppStore::test_store(AppState::default());
            empty.apply_control_action(ControlAction::WithUndo {
                action: Box::new(ControlAction::SetMatchTitle {
                    value: "Ignored".to_owned(),
                }),
                undo: "undo-empty".to_owned(),
            });
            assert!(empty.state().peek().current_match.is_none());
            VNode::empty()
        }

        let mut dom = VirtualDom::new(scenario);
        dom.rebuild_in_place();
    }

    fn available_status(version: &str) -> UpdateStatus {
        UpdateStatus::Available {
            current: fgc_core::VERSION.to_owned(),
            latest: version.to_owned(),
            url: format!("https://example.test/releases/{version}"),
            notes: String::new(),
        }
    }

    fn test_result(version: &str, ok: bool, exit_code: i32) -> UpdateResult {
        UpdateResult {
            attempted_version: version.to_owned(),
            exit_code,
            ok,
            timestamp: "2026-12-22T10:00:00Z".to_owned(),
        }
    }

    thread_local! {
        static STORE_RUNTIME_TEST: std::cell::RefCell<Option<Box<dyn FnOnce()>>> =
            std::cell::RefCell::new(None);
    }

    fn with_store_runtime(run: impl FnOnce() + 'static) {
        STORE_RUNTIME_TEST.with(|slot| *slot.borrow_mut() = Some(Box::new(run)));
        fn scenario() -> Element {
            STORE_RUNTIME_TEST.with(|slot| {
                if let Some(run) = slot.borrow_mut().take() {
                    run();
                }
            });
            VNode::empty()
        }
        let mut dom = VirtualDom::new(scenario);
        dom.rebuild_in_place();
    }

    fn set_status(store: &AppStore, status: UpdateStatus) {
        let mut slot = store.update_status;
        slot.set(status);
    }

    fn set_attempt(store: &AppStore, attempt: UpdateAttemptState) {
        let mut slot = store.update_attempt;
        slot.set(attempt);
    }

    #[test]
    fn progress_percent_floors_and_only_reaches_100_at_total() {
        assert_eq!(update_progress_percent(0, Some(100)), 0);
        assert_eq!(update_progress_percent(1, Some(100)), 1);
        assert_eq!(update_progress_percent(199, Some(200)), 99);
        assert_eq!(update_progress_percent(200, Some(200)), 100);
        assert_eq!(update_progress_percent(250, Some(200)), 100);
        assert_eq!(update_progress_percent(10, None), 0);
        assert_eq!(update_progress_percent(10, Some(0)), 0);
    }

    #[test]
    fn request_update_opens_confirmation_and_dismiss_returns_idle() {
        with_store_runtime(|| {
            let store = AppStore::test_store(AppState::default());
            set_status(&store, available_status("99.0.0"));

            store.request_update_from(UpdatePromptOrigin::Settings);
            assert_eq!(
                store.update_attempt(),
                UpdateAttemptState::Confirming {
                    version: "99.0.0".to_owned()
                }
            );
            assert_eq!(
                store.update_prompt_origin(),
                Some(UpdatePromptOrigin::Settings)
            );

            store.dismiss_confirmation();
            assert_eq!(store.update_attempt(), UpdateAttemptState::Idle);
        });
    }

    #[test]
    fn request_update_requires_supported_install_kind() {
        with_store_runtime(|| {
            let store = AppStore::test_store(AppState::default());
            set_status(&store, available_status("99.0.0"));
            {
                let mut kind = store.install_kind;
                kind.set(InstallKind::Portable);
            }
            store.request_update_from(UpdatePromptOrigin::Sidebar);
            assert_eq!(store.update_attempt(), UpdateAttemptState::Idle);
        });
    }

    #[test]
    fn cancel_download_marks_cancelled_and_keeps_release_available() {
        with_store_runtime(|| {
            let store = AppStore::test_store(AppState::default());
            set_status(&store, available_status("99.0.0"));
            let cancel = CancelFlag::new();
            {
                let mut slot = store.update_cancel;
                slot.set(Some(cancel.clone()));
            }
            set_attempt(
                &store,
                UpdateAttemptState::Downloading {
                    version: "99.0.0".to_owned(),
                    received: 10,
                    total: Some(100),
                },
            );

            store.cancel_download();

            assert!(cancel.is_cancelled());
            assert_eq!(
                store.update_attempt(),
                UpdateAttemptState::Cancelled {
                    version: "99.0.0".to_owned()
                }
            );
            assert_eq!(
                store.available_release(),
                Some((
                    "99.0.0".to_owned(),
                    "https://example.test/releases/99.0.0".to_owned()
                ))
            );
        });
    }

    #[test]
    fn prepare_errors_map_to_the_exact_failure_stage_and_copy() {
        with_store_runtime(|| {
            let store = AppStore::test_store(AppState::default());
            set_attempt(
                &store,
                UpdateAttemptState::Downloading {
                    version: "9.9.9".to_owned(),
                    received: 0,
                    total: None,
                },
            );
            {
                let mut url = store.update_attempt_release_url;
                url.set(Some("https://example.test/release".to_owned()));
            }
            let generation = store.update_generation();
            store.apply_prepare_error(
                generation,
                "9.9.9",
                UpdateError::Download("network".to_owned()),
            );
            assert_eq!(
                store.update_attempt(),
                UpdateAttemptState::Failed {
                    stage: UpdateFailureStage::Download,
                    version: "9.9.9".to_owned(),
                    message:
                        "Could not download v9.9.9. Check your internet connection or try again later."
                            .to_owned(),
                    installer_path: None,
                    release_url: Some("https://example.test/release".to_owned()),
                }
            );

            store.apply_prepare_error(
                generation,
                "9.9.9",
                UpdateError::Verify("bad hash".to_owned()),
            );
            let UpdateAttemptState::Failed {
                stage,
                message,
                installer_path,
                ..
            } = store.update_attempt()
            else {
                panic!("expected verify failure");
            };
            assert_eq!(stage, UpdateFailureStage::Verify);
            assert_eq!(
                message,
                "The downloaded file was not the expected file. Nothing was installed. Try downloading it again."
            );
            assert!(installer_path.is_none());
        });
    }

    #[test]
    fn install_launch_error_keeps_the_verified_installer_for_recovery() {
        with_store_runtime(|| {
            let store = AppStore::test_store(AppState::default());
            let dir = tempfile::tempdir().expect("temp dir");
            let installer = dir
                .path()
                .join(crate::updates::download::setup_asset_name("9.9.9"));
            std::fs::write(&installer, b"verified").unwrap();
            let prepared = crate::updates::PreparedUpdate {
                attempted_version: "9.9.9".to_owned(),
                install_kind: InstallKind::PerUserInstalled {
                    install_dir: dir.path().join("install"),
                },
                install_dir: dir.path().join("install"),
                installer_path: installer.clone(),
                release_url: "https://example.test/release".to_owned(),
            };
            let generation = store.update_generation();
            store.apply_install_error(
                generation,
                &prepared,
                UpdateError::Install("could not launch".to_owned()),
            );
            match store.update_attempt() {
                UpdateAttemptState::Failed {
                    stage,
                    version,
                    message,
                    installer_path,
                    ..
                } => {
                    assert_eq!(stage, UpdateFailureStage::Install);
                    assert_eq!(version, "9.9.9");
                    assert_eq!(
                        message,
                        "The installer did not finish. The update was not completed."
                    );
                    assert_eq!(installer_path, Some(installer));
                }
                other => panic!("expected install failure, got {other:?}"),
            }
        });
    }

    #[test]
    fn reconciliation_matching_success_sets_success_toast_and_idle() {
        with_store_runtime(|| {
            let store = AppStore::test_store(AppState::default());
            let dir = tempfile::tempdir().expect("temp dir");
            let reconciliation = Reconciliation::ResultOk {
                result: test_result(fgc_core::VERSION, true, 0),
            };
            store.apply_reconciliation(&reconciliation, dir.path());
            assert_eq!(store.update_attempt(), UpdateAttemptState::Idle);
            assert_eq!(
                store.notice(),
                Some(format!("Updated to v{}", fgc_core::VERSION))
            );
        });
    }

    #[test]
    fn reconciliation_success_with_mismatched_running_version_is_install_failure() {
        with_store_runtime(|| {
            let store = AppStore::test_store(AppState::default());
            let dir = tempfile::tempdir().expect("temp dir");
            let installer = dir
                .path()
                .join(crate::updates::download::setup_asset_name("9.9.9"));
            std::fs::write(&installer, b"verified").unwrap();
            let reconciliation = Reconciliation::ResultOk {
                result: test_result("9.9.9", true, 0),
            };
            store.apply_reconciliation(&reconciliation, dir.path());
            match store.update_attempt() {
                UpdateAttemptState::Failed {
                    stage,
                    version,
                    message,
                    installer_path,
                    ..
                } => {
                    assert_eq!(stage, UpdateFailureStage::Install);
                    assert_eq!(version, "9.9.9");
                    assert_eq!(
                        message,
                        "The installer did not finish. The update was not completed."
                    );
                    assert_eq!(installer_path, Some(installer.clone()));
                    assert!(installer.exists(), "recovery installer must remain");
                }
                other => panic!("expected install failure, got {other:?}"),
            }
            assert_eq!(store.notice(), None);
        });
    }

    #[test]
    fn reconciliation_failed_result_keeps_staged_installer_and_cleans_stale_files() {
        with_store_runtime(|| {
            let store = AppStore::test_store(AppState::default());
            let dir = tempfile::tempdir().expect("temp dir");
            let installer = dir
                .path()
                .join(crate::updates::download::setup_asset_name("9.9.9"));
            std::fs::write(&installer, b"verified").unwrap();
            let stale = dir.path().join("old.exe.part");
            std::fs::write(&stale, b"partial").unwrap();
            let reconciliation = Reconciliation::ResultFailed {
                result: test_result("9.9.9", false, 1),
            };
            store.apply_reconciliation(&reconciliation, dir.path());
            assert!(installer.exists(), "failed installer must be kept");
            assert!(!stale.exists(), "stale partial download was cleaned");
            match store.update_attempt() {
                UpdateAttemptState::Failed {
                    stage,
                    installer_path,
                    message,
                    ..
                } => {
                    assert_eq!(stage, UpdateFailureStage::Install);
                    assert_eq!(installer_path, Some(installer));
                    assert_eq!(
                        message,
                        "The installer did not finish. The update was not completed."
                    );
                }
                other => panic!("expected install failure, got {other:?}"),
            }
            assert_eq!(store.notice(), None);
        });
    }

    #[test]
    fn reconciliation_failed_result_without_installer_uses_fallback_copy() {
        with_store_runtime(|| {
            let store = AppStore::test_store(AppState::default());
            let dir = tempfile::tempdir().expect("temp dir");
            let reconciliation = Reconciliation::ResultFailed {
                result: test_result("9.9.9", false, 1),
            };
            store.apply_reconciliation(&reconciliation, dir.path());
            match store.update_attempt() {
                UpdateAttemptState::Failed {
                    installer_path,
                    message,
                    ..
                } => {
                    assert!(installer_path.is_none());
                    assert_eq!(
                        message,
                        "The installer did not finish. Try again or use View release to download it."
                    );
                }
                other => panic!("expected install failure, got {other:?}"),
            }
        });
    }

    #[test]
    fn reconciliation_stalled_attempt_maps_to_did_not_complete_with_age() {
        with_store_runtime(|| {
            let store = AppStore::test_store(AppState::default());
            let dir = tempfile::tempdir().expect("temp dir");
            let installer = dir
                .path()
                .join(crate::updates::download::setup_asset_name("9.9.9"));
            std::fs::write(&installer, b"verified").unwrap();
            let now = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map(|duration| duration.as_secs())
                .unwrap_or(0);
            let marker = AttemptMarker {
                attempted_version: "9.9.9".to_owned(),
                pid: 42,
                timestamp: now.saturating_sub(120).to_string(),
            };
            let reconciliation = Reconciliation::AttemptWithoutResult {
                marker: marker.clone(),
            };
            store.apply_reconciliation(&reconciliation, dir.path());
            match store.update_attempt() {
                UpdateAttemptState::DidNotComplete {
                    version,
                    marker_age,
                    installer_path,
                } => {
                    assert_eq!(version, "9.9.9");
                    assert!(marker_age >= Duration::from_secs(120), "{marker_age:?}");
                    assert_eq!(installer_path, Some(installer.clone()));
                    assert!(installer.exists());
                }
                other => panic!("expected did-not-complete, got {other:?}"),
            }
            assert_eq!(store.notice(), None);
        });
    }

    #[test]
    fn stalled_reset_is_age_gated_and_clears_the_marker_before_confirmation() {
        with_store_runtime(|| {
            let store = AppStore::test_store(AppState::default());
            set_status(&store, available_status("99.0.0"));
            let dir = tempfile::tempdir().expect("temp dir");
            let now = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map(|duration| duration.as_secs())
                .unwrap_or(0);

            let young_marker = AttemptMarker {
                attempted_version: "99.0.0".to_owned(),
                pid: 42,
                timestamp: now.to_string(),
            };
            crate::updates::handoff::write_attempt_marker(
                &crate::updates::handoff::attempt_marker_path(dir.path()),
                &young_marker,
            )
            .unwrap();
            set_attempt(
                &store,
                UpdateAttemptState::DidNotComplete {
                    version: "99.0.0".to_owned(),
                    marker_age: Duration::from_secs(60),
                    installer_path: None,
                },
            );
            store.retry_stalled_attempt_in(dir.path(), UpdatePromptOrigin::Settings);
            assert!(matches!(
                store.update_attempt(),
                UpdateAttemptState::DidNotComplete { .. }
            ));
            assert!(crate::updates::handoff::attempt_marker_exists(dir.path()).unwrap());

            let old_marker = AttemptMarker {
                attempted_version: "99.0.0".to_owned(),
                pid: 42,
                timestamp: now.saturating_sub(2000).to_string(),
            };
            crate::updates::handoff::write_attempt_marker(
                &crate::updates::handoff::attempt_marker_path(dir.path()),
                &old_marker,
            )
            .unwrap();
            set_attempt(
                &store,
                UpdateAttemptState::DidNotComplete {
                    version: "99.0.0".to_owned(),
                    marker_age: STALE_ATTEMPT_MIN_AGE + Duration::from_secs(1),
                    installer_path: None,
                },
            );
            store.retry_stalled_attempt_in(dir.path(), UpdatePromptOrigin::Settings);

            assert!(!crate::updates::handoff::attempt_marker_exists(dir.path()).unwrap());
            assert_eq!(
                store.update_attempt(),
                UpdateAttemptState::Confirming {
                    version: "99.0.0".to_owned()
                }
            );
            assert_eq!(
                store.update_prompt_origin(),
                Some(UpdatePromptOrigin::Settings)
            );
        });
    }

    #[test]
    fn stale_generation_finalizer_cannot_clobber_a_new_attempt() {
        with_store_runtime(|| {
            let store = AppStore::test_store(AppState::default());
            set_status(&store, available_status("99.0.0"));
            let old_generation = store.begin_update_task();
            let old_cancel = CancelFlag::new();
            {
                let mut slot = store.update_cancel;
                slot.set(Some(old_cancel.clone()));
            }
            set_attempt(
                &store,
                UpdateAttemptState::Downloading {
                    version: "99.0.0".to_owned(),
                    received: 10,
                    total: Some(100),
                },
            );
            store.cancel_download();
            assert!(old_cancel.is_cancelled());
            assert!(store.update_task_in_flight());
            store.request_update_from(UpdatePromptOrigin::Sidebar);
            assert!(
                matches!(store.update_attempt(), UpdateAttemptState::Cancelled { .. }),
                "an in-flight task must block a new confirmation"
            );
            store.finish_update_task(old_generation);
            assert!(!store.update_task_in_flight());

            let new_generation = store.begin_update_task();
            assert!(new_generation > old_generation);
            let new_cancel = CancelFlag::new();
            {
                let mut slot = store.update_cancel;
                slot.set(Some(new_cancel.clone()));
            }
            set_attempt(
                &store,
                UpdateAttemptState::Downloading {
                    version: "99.0.0".to_owned(),
                    received: 25,
                    total: Some(100),
                },
            );

            // Late writes from the old task must all be no-ops.
            store.report_download_progress(old_generation, "99.0.0", 90, 100);
            store.set_cancelled_if_current(old_generation, "99.0.0");
            store.clear_update_cancel_if_current(old_generation);
            store.set_dry_run_command_if_current(old_generation, "stale".to_owned());
            store.apply_prepare_error(
                old_generation,
                "99.0.0",
                UpdateError::Download("stale error".to_owned()),
            );
            store.finish_update_task(old_generation);

            assert_eq!(
                store.update_attempt(),
                UpdateAttemptState::Downloading {
                    version: "99.0.0".to_owned(),
                    received: 25,
                    total: Some(100),
                }
            );
            assert!(
                store.update_cancel.read().is_some(),
                "the new attempt's cancel flag must survive"
            );
            assert!(!new_cancel.is_cancelled());
            assert!(store.dry_run_command().is_none());
            assert!(
                store.update_task_in_flight(),
                "the stale finalizer must not clear the new in-flight task"
            );
        });
    }

    #[test]
    fn confirm_update_without_a_release_payload_dismisses_and_fails_honestly() {
        with_store_runtime(|| {
            let store = AppStore::test_store(AppState::default());
            set_status(&store, available_status("99.0.0"));
            store.request_update_from(UpdatePromptOrigin::Settings);
            assert!(matches!(
                store.update_attempt(),
                UpdateAttemptState::Confirming { .. }
            ));
            store.confirm_update();
            match store.update_attempt() {
                UpdateAttemptState::Failed {
                    stage,
                    version,
                    message,
                    installer_path,
                    ..
                } => {
                    assert_eq!(stage, UpdateFailureStage::Check);
                    assert!(version.is_empty());
                    assert_eq!(message, UPDATE_CHECK_FAILED_MESSAGE);
                    assert!(installer_path.is_none());
                }
                other => panic!("expected check failure, got {other:?}"),
            }
        });
    }

    #[test]
    fn confirm_update_with_a_mismatched_release_payload_fails_closed() {
        with_store_runtime(|| {
            let store = AppStore::test_store(AppState::default());
            set_status(&store, available_status("99.0.0"));
            store.request_update_from(UpdatePromptOrigin::Sidebar);
            {
                let mut info = store.release_info;
                info.set(Some(ReleaseInfo {
                    tag: "v9.9.9".to_owned(),
                    version: parse_tag("v9.9.9"),
                    name: String::new(),
                    url: "https://example.test/release".to_owned(),
                    notes: String::new(),
                    published_at: String::new(),
                    assets: Vec::new(),
                }));
            }
            store.confirm_update();
            assert!(matches!(
                store.update_attempt(),
                UpdateAttemptState::Failed {
                    stage: UpdateFailureStage::Check,
                    ..
                }
            ));
        });
    }

    #[test]
    fn initial_download_total_comes_from_the_exact_release_asset() {
        let release = ReleaseInfo {
            tag: "v99.0.0".to_owned(),
            version: parse_tag("v99.0.0"),
            name: String::new(),
            url: "https://example.test/release".to_owned(),
            notes: String::new(),
            published_at: String::new(),
            assets: vec![crate::updates::ReleaseAsset {
                name: "fruiterra-gc-99.0.0-windows-x64-setup.exe".to_owned(),
                size: 48_000_000,
                url: "https://example.test/setup.exe".to_owned(),
                digest: None,
            }],
        };
        assert_eq!(initial_download_total(&release, "99.0.0"), Some(48_000_000));
        assert_eq!(initial_download_total(&release, "98.0.0"), None);
    }

    #[test]
    fn reconciliation_none_cleans_stale_staged_files_without_touching_marker_installer() {
        with_store_runtime(|| {
            let store = AppStore::test_store(AppState::default());
            let dir = tempfile::tempdir().expect("temp dir");
            let stale_part = dir.path().join("old-setup.exe.part");
            let stale_exe = dir.path().join("fruiterra-gc-1.0.0-windows-x64-setup.exe");
            std::fs::write(&stale_part, b"partial").unwrap();
            std::fs::write(&stale_exe, b"old").unwrap();
            store.apply_reconciliation(&Reconciliation::None, dir.path());
            assert!(!stale_part.exists());
            assert!(!stale_exe.exists());
            assert_eq!(store.update_attempt(), UpdateAttemptState::Idle);
        });
    }
}
