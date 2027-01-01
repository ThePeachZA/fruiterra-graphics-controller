use std::collections::{BTreeMap, BTreeSet};

use fgc_core::{
    AppState, AssetCategory, AssetId, DowntimeScreen, DowntimeSettings, MAX_SCHEDULE_MATCHES,
    Match, MatchId, ScheduleSettings, Scoring, Team, TeamId, TeamSide, TimerSettings, Tournament,
    team_record as core_team_record,
};

use crate::{
    AUTO_OVERLAY_SECTION, AssetCatalog, AssetUrlResolver, AutoOverlayDto, CasterDto, CastersDto,
    DOWNTIME_CHROME_SECTION, DOWNTIME_OVERLAY_SECTION, DowntimeChromeDto, DowntimeOverlayDto,
    DowntimeScreenDto, ENDING_OVERLAY_SECTION, EndingOverlayDto, HeroBansDto, IntervieweeDto,
    MapDto, MapPoolGroupDto, MapPoolMapDto, Message, PlayerDto, SCHEDULE_OVERLAY_SECTION,
    ScheduleOverlayDto, ScheduleOverlayMatchDto, ScoreboardDto, ShowMessage, SideIconsDto, TeamDto,
    TimerActionDto, TimerPayload, TimerSettingsDto, TimerTickDto,
};

/// Message types that carry the identical scoreboard payload.
pub const SCOREBOARD_TYPES: [&str; 5] = [
    "scoreboard",
    "gameOverlay",
    "mapSelect",
    "heroBans",
    "teamRoster",
];

/// Bundled logo used as the watermark when no custom watermark is configured.
pub const DEFAULT_WATERMARK_NAME: &str = "Peach";

/// Projects domain state into the wire DTOs.
///
/// Projection is pure in served mode: it reads the catalogue and formats URLs,
/// but never touches the filesystem.
pub struct Projector<'a> {
    state: &'a AppState,
    catalog: &'a AssetCatalog,
    resolver: &'a dyn AssetUrlResolver,
}

impl<'a> Projector<'a> {
    /// Creates a projector over the current state, asset catalogue and resolver.
    #[must_use]
    pub fn new(
        state: &'a AppState,
        catalog: &'a AssetCatalog,
        resolver: &'a dyn AssetUrlResolver,
    ) -> Self {
        Self {
            state,
            catalog,
            resolver,
        }
    }

    /// Builds the scoreboard payload.
    #[must_use]
    pub fn scoreboard(&self, match_state: &Match) -> ScoreboardDto {
        let team_a = self.team(match_state.team_a.as_ref());
        let team_b = self.team(match_state.team_b.as_ref());

        let logo_a = team_a
            .and_then(|team| team.logo.as_ref())
            .and_then(|id| self.resolve(id));
        let logo_b = team_b
            .and_then(|team| team.logo.as_ref())
            .and_then(|id| self.resolve(id));

        let (score_a, score_b) = scores(match_state);
        let current = match_state
            .current_map
            .and_then(|index| match_state.maps.get(index));
        let casters = self.casters(match_state);
        let show_hero_bans = self.state.settings.display.show_hero_bans;

        let record_a = self.match_record(match_state, TeamSide::A);
        let record_b = self.match_record(match_state, TeamSide::B);

        ScoreboardDto {
            team_a: team_a.map(|team| team_dto(team, logo_a.clone(), record_a.clone())),
            team_b: team_b.map(|team| team_dto(team, logo_b.clone(), record_b.clone())),
            score_a,
            score_b,
            title: match_state.title.clone(),
            subtitle: match_state.subtitle.clone(),
            current_map: current.map(|slot| slot.name.clone()).unwrap_or_default(),
            current_map_index: match_state.current_map,
            first_to: match_state.first_to,
            map_type: current
                .map(|slot| slot.game_mode_name.clone())
                .unwrap_or_default(),
            status: match_state.status,
            side: match_state.side,
            swap_sides: match_state.swap_sides,
            loser_picks: match_state.loser_picks,
            game_mode_icons: self.game_mode_icons(),
            hero_icons: if show_hero_bans {
                self.hero_icons()
            } else {
                BTreeMap::new()
            },
            hero_portraits: self.hero_portraits(match_state),
            hero_transparent: self.hero_transparent(match_state),
            hero_badges: self.hero_badges(match_state),
            hero_roles: self.hero_roles(match_state),
            side_icons: self.side_icons(),
            role_icons: self.role_icons(),
            team_a_players: self.players(team_a),
            team_b_players: self.players(team_b),
            maps: self.maps(match_state, team_a, team_b),
            hero_bans: if show_hero_bans {
                hero_bans(match_state)
            } else {
                Vec::new()
            },
            map_pool: match_state.map_pool.clone(),
            map_pool_data: self.map_pool_data(match_state, logo_a.as_deref(), logo_b.as_deref()),
            casters_data: casters.casters_data,
            tournament_logo_url: tournament_logo_url(self.state, self.catalog, self.resolver),
            watermark_logo_url: self.watermark_logo_url(),
            team_colors_enabled: self.state.settings.display.team_colors_enabled,
            team_abbreviations: self.state.settings.display.team_abbreviations,
            show_player_portraits: match_state.show_player_portraits,
        }
    }

    /// Builds all five scoreboard-bearing messages with identical payloads.
    #[must_use]
    pub fn scoreboard_messages(&self, match_state: &Match) -> Vec<Message<ScoreboardDto>> {
        let data = self.scoreboard(match_state);
        SCOREBOARD_TYPES
            .iter()
            .map(|kind| Message::new(*kind, data.clone()))
            .collect()
    }

    /// Builds the `casters` payload.
    #[must_use]
    pub fn casters(&self, match_state: &Match) -> CastersDto {
        let casters_data = match_state
            .talent
            .assignment_rows()
            .into_iter()
            .filter_map(|assignment| {
                let talent_id = assignment.talent_id?;
                self.state
                    .talents
                    .iter()
                    .find(|talent| talent.id == talent_id)
                    .map(|talent| CasterDto {
                        role: assignment.role,
                        display_name: talent.display_name.clone(),
                        pronouns: talent.pronouns.clone(),
                        social_media: talent.social.clone(),
                        portrait_url: talent.portrait.as_ref().and_then(|id| self.resolve(id)),
                    })
            })
            .collect();

        CastersDto {
            casters_data,
            interviewee: self.interviewee(match_state),
        }
    }

    /// Builds the interview subject from a talent, a rostered player, or a
    /// custom entry, in that order.
    #[must_use]
    fn interviewee(&self, match_state: &Match) -> Option<IntervieweeDto> {
        let interviewee = match_state.talent.interviewee.as_ref()?;

        if let Some(talent_id) = interviewee.talent_id.as_ref() {
            let talent = self
                .state
                .talents
                .iter()
                .find(|talent| &talent.id == talent_id)?;
            let display_name = talent.display_name.clone();
            if display_name.trim().is_empty() {
                return None;
            }
            return Some(IntervieweeDto {
                display_name,
                subtext: talent
                    .pronouns
                    .clone()
                    .or_else(|| interviewee.custom_subtext.clone())
                    .filter(|text| !text.trim().is_empty()),
                portrait_url: talent.portrait.as_ref().and_then(|id| self.resolve(id)),
            });
        }

        if let Some(player_id) = interviewee.player_id.as_ref() {
            let (team, player) = self.state.teams.iter().find_map(|team| {
                team.players
                    .iter()
                    .find(|player| &player.id == player_id)
                    .map(|player| (team, player))
            })?;
            let display_name = player.name.clone();
            if display_name.trim().is_empty() {
                return None;
            }
            let mut parts = vec![team.name.trim().to_owned(), player.role.label().to_owned()];
            parts.push(player.position.label().to_owned());
            if let Some(pronouns) = player
                .pronouns
                .as_ref()
                .map(|text| text.trim())
                .filter(|text| !text.is_empty())
            {
                parts.push(pronouns.to_owned());
            }
            let portrait_url = player
                .portrait
                .as_ref()
                .and_then(|id| self.resolve(id))
                .or_else(|| {
                    player
                        .featured_hero
                        .as_ref()
                        .and_then(|id| self.catalog.get(id))
                        .and_then(|asset| self.hero_art_url(asset))
                });
            return Some(IntervieweeDto {
                display_name,
                subtext: Some(parts.join(" · ")),
                portrait_url,
            });
        }

        let display_name = interviewee.custom_name.clone()?;
        if display_name.trim().is_empty() {
            return None;
        }
        Some(IntervieweeDto {
            display_name,
            subtext: interviewee
                .custom_subtext
                .clone()
                .filter(|text| !text.trim().is_empty()),
            portrait_url: interviewee
                .custom_portrait
                .as_ref()
                .and_then(|id| self.resolve(id)),
        })
    }

    /// Builds the `casters` message.
    #[must_use]
    pub fn casters_message(&self, match_state: &Match) -> Message<CastersDto> {
        Message::new("casters", self.casters(match_state))
    }

    fn team(&self, id: Option<&TeamId>) -> Option<&Team> {
        let id = id?;
        self.state.teams.iter().find(|team| &team.id == id)
    }

    fn resolve(&self, id: &AssetId) -> Option<String> {
        self.catalog
            .get(id)
            .and_then(|asset| self.resolver.url(asset))
    }

    /// Resolves the large art for a hero asset.
    ///
    /// A hero asset's own file is its portrait art; an optional `portrait` link
    /// overrides it. This mirrors the original's `hero.path || hero.portraitPath`
    /// preference for the large render.
    fn hero_art_url(&self, asset: &fgc_core::Asset) -> Option<String> {
        asset
            .portrait
            .as_ref()
            .and_then(|id| self.catalog.get(id))
            .and_then(|portrait| self.resolver.url(portrait))
            .or_else(|| self.resolver.url(asset))
    }

    /// Watermark URL, falling back to the bundled `Peach` logo.
    fn watermark_logo_url(&self) -> Option<String> {
        resolve_watermark_logo_url(self.state, self.catalog, self.resolver)
    }

    fn players(&self, team: Option<&Team>) -> Vec<PlayerDto> {
        let Some(team) = team else {
            return Vec::new();
        };

        team.players
            .iter()
            .map(|player| PlayerDto {
                name: player.name.clone(),
                role: player.role,
                position: player.position,
                pronouns: player.pronouns.clone(),
                portrait_url: player.portrait.as_ref().and_then(|id| self.resolve(id)),
                hero_image_url: player
                    .featured_hero
                    .as_ref()
                    .and_then(|id| self.catalog.get(id))
                    .and_then(|asset| self.hero_art_url(asset)),
            })
            .collect()
    }

    fn maps(
        &self,
        match_state: &Match,
        team_a: Option<&Team>,
        team_b: Option<&Team>,
    ) -> Vec<MapDto> {
        match_state
            .maps
            .iter()
            .map(|slot| {
                let chosen_by_name = match slot.chosen_by {
                    Some(TeamSide::A) => team_a.map(|team| team.tag.clone()),
                    Some(TeamSide::B) => team_b.map(|team| team.tag.clone()),
                    None => None,
                };

                MapDto {
                    name: slot.name.clone(),
                    map_type: slot.game_mode_name.clone(),
                    completed: slot.completed,
                    score_a: slot.score_a,
                    score_b: slot.score_b,
                    map_image_url: self
                        .catalog
                        .find_by_name(AssetCategory::Map, &slot.name)
                        .and_then(|asset| self.resolver.url(asset)),
                    chosen_by: slot.chosen_by,
                    chosen_by_name,
                }
            })
            .collect()
    }

    fn map_pool_data(
        &self,
        match_state: &Match,
        logo_a: Option<&str>,
        logo_b: Option<&str>,
    ) -> Vec<MapPoolGroupDto> {
        if match_state.map_pool.is_empty() {
            return Vec::new();
        }

        let mut chosen_by = BTreeMap::new();
        for slot in &match_state.maps {
            if !slot.name.is_empty() {
                chosen_by.insert(slot.name.clone(), slot.chosen_by);
            }
        }

        let mut groups: Vec<(String, Vec<String>)> = Vec::new();
        for name in &match_state.map_pool {
            let Some(asset) = self.catalog.find_by_name(AssetCategory::Map, name) else {
                continue;
            };
            let mode_name = asset
                .game_mode
                .as_ref()
                .and_then(|id| self.catalog.get(id))
                .map(|mode| mode.name.clone())
                .unwrap_or_else(|| "Other".to_owned());

            match groups.iter_mut().find(|(mode, _)| mode == &mode_name) {
                Some((_, maps)) => maps.push(name.clone()),
                None => groups.push((mode_name, vec![name.clone()])),
            }
        }

        let mut data: Vec<MapPoolGroupDto> = groups
            .into_iter()
            .map(|(mode_name, names)| {
                let mode_icons = self
                    .catalog
                    .find_exact(AssetCategory::GameMode, &mode_name)
                    .and_then(|asset| self.resolver.url(asset))
                    .into_iter()
                    .collect();

                let maps = names
                    .iter()
                    .map(|name| {
                        let chosen = chosen_by.get(name).copied().flatten();
                        let chosen_by_logo = match chosen {
                            Some(TeamSide::A) => logo_a.map(ToOwned::to_owned),
                            Some(TeamSide::B) => logo_b.map(ToOwned::to_owned),
                            None => None,
                        };

                        MapPoolMapDto {
                            name: name.clone(),
                            image_url: self
                                .catalog
                                .find_by_name(AssetCategory::Map, name)
                                .and_then(|asset| self.resolver.url(asset)),
                            chosen_by: chosen,
                            chosen_by_logo,
                        }
                    })
                    .collect();

                MapPoolGroupDto {
                    mode_name,
                    mode_icons,
                    maps,
                }
            })
            .collect();

        data.sort_by(|left, right| {
            mode_sort_key(&left.mode_name).cmp(&mode_sort_key(&right.mode_name))
        });
        data
    }

    fn game_mode_icons(&self) -> BTreeMap<String, String> {
        let mut icons = BTreeMap::new();
        for asset in self.catalog.in_category(AssetCategory::GameMode) {
            if let Some(url) = self.resolver.url(asset) {
                icons.insert(asset.name.to_lowercase(), url);
            }
        }
        icons
    }

    /// IDs of assets used as another hero's ban icon.
    fn icon_asset_ids(&self) -> BTreeSet<&str> {
        self.catalog
            .in_category(AssetCategory::Hero)
            .filter(|asset| asset.is_attachment())
            .map(|asset| asset.id.as_str())
            .chain(
                self.catalog
                    .in_category(AssetCategory::Hero)
                    .filter_map(|asset| asset.icon.as_ref())
                    .map(AssetId::as_str),
            )
            .collect()
    }

    /// Content identities that belong to a ban icon rather than hero art.
    ///
    /// A duplicate hero asset can carry the same bytes as an icon. Without
    /// this set it wins the name-keyed portrait map and `hero-bans.html` shows
    /// the small ban image instead of the hero's art.
    fn icon_identities(&self) -> BTreeSet<(String, String)> {
        let mut identities = BTreeSet::new();
        for id in self.icon_asset_ids() {
            if let Some(asset) = self
                .catalog
                .in_category(AssetCategory::Hero)
                .find(|asset| asset.id.as_str() == id)
            {
                identities.insert((asset.hash.clone(), asset.ext.clone()));
            }
        }
        identities
    }

    fn hero_icons(&self) -> BTreeMap<String, String> {
        let icon_ids = self.icon_asset_ids();
        let icon_identities = self.icon_identities();

        let mut icons = BTreeMap::new();
        for asset in self.catalog.in_category(AssetCategory::Hero) {
            // Attached icons, legacy linked icons and duplicate icon files are
            // not selectable heroes. The owning hero resolves the icon below.
            if icon_ids.contains(asset.id.as_str())
                || icon_identities.contains(&(asset.hash.clone(), asset.ext.clone()))
            {
                continue;
            }
            if let Some(url) = self.hero_icon_url(asset) {
                icons.insert(asset.name.clone(), url);
            }
        }
        icons
    }

    /// Resolves the small icon for a hero asset.
    ///
    /// Prefers an explicit `icon` link, then the large art (portrait override or
    /// the asset's own file). Imported heroes usually have no icon link, so
    /// without this fallback the overlay would draw an empty ban strip.
    fn hero_icon_url(&self, asset: &fgc_core::Asset) -> Option<String> {
        asset
            .icon
            .as_ref()
            .and_then(|id| self.catalog.get(id))
            .and_then(|icon| self.resolver.url(icon))
            .or_else(|| self.hero_art_url(asset))
    }

    fn hero_portraits(&self, match_state: &Match) -> BTreeMap<String, String> {
        let banned = banned_hero_names(match_state);

        let mut portraits = BTreeMap::new();
        for (name, asset) in self.banned_heroes(&banned) {
            if let Some(url) = self.hero_art_url(asset) {
                portraits.insert(name.to_owned(), url);
            }
        }
        portraits
    }

    /// The transparent cut-out art of the banned heroes, keyed by hero name.
    ///
    /// A hero may link a transparent image for the hero bans overlay. The
    /// overlay falls back to the square art when the link is absent.
    fn hero_transparent(&self, match_state: &Match) -> BTreeMap<String, String> {
        let banned = banned_hero_names(match_state);

        let mut transparent = BTreeMap::new();
        for (name, asset) in self.banned_heroes(&banned) {
            let Some(id) = asset.transparent.as_ref() else {
                continue;
            };
            let Some(linked) = self.catalog.get(id) else {
                continue;
            };
            let Some(url) = self.resolver.url(linked) else {
                continue;
            };
            transparent.insert(name.to_owned(), url);
        }
        transparent
    }

    /// The hexagonal badge art of the banned heroes, keyed by hero name.
    ///
    /// A hero may link a badge image for the hero bans overlay. The overlay
    /// falls back to the square art when the link is absent.
    fn hero_badges(&self, match_state: &Match) -> BTreeMap<String, String> {
        let banned = banned_hero_names(match_state);

        let mut badges = BTreeMap::new();
        for (name, asset) in self.banned_heroes(&banned) {
            let Some(id) = asset.badge.as_ref() else {
                continue;
            };
            let Some(linked) = self.catalog.get(id) else {
                continue;
            };
            let Some(url) = self.resolver.url(linked) else {
                continue;
            };
            badges.insert(name.to_owned(), url);
        }
        badges
    }

    /// The roles of the banned heroes, keyed by hero name.
    ///
    /// The value is the role slug (`tank`, `damage` or `support`), which the
    /// overlay resolves against the role icons.
    fn hero_roles(&self, match_state: &Match) -> BTreeMap<String, String> {
        let banned = banned_hero_names(match_state);

        let mut roles = BTreeMap::new();
        for (name, asset) in self.banned_heroes(&banned) {
            let Some(role) = asset.role else {
                continue;
            };
            roles.insert(name.to_owned(), role.slug().to_owned());
        }
        roles
    }

    /// The selectable hero assets the match bans.
    ///
    /// Ban icons, transparent art and duplicate files with the same bytes are
    /// not selectable heroes, so they are skipped. The owning hero resolves
    /// them through its own links.
    fn banned_heroes(&self, banned: &BTreeSet<&str>) -> Vec<(&str, &fgc_core::Asset)> {
        let icon_ids = self.icon_asset_ids();
        let icon_identities = self.icon_identities();

        self.catalog
            .in_category(AssetCategory::Hero)
            .filter(|asset| {
                !icon_ids.contains(asset.id.as_str())
                    && !icon_identities.contains(&(asset.hash.clone(), asset.ext.clone()))
                    && banned.contains(asset.name.as_str())
            })
            .map(|asset| (asset.name.as_str(), asset))
            .collect()
    }

    fn side_icons(&self) -> SideIconsDto {
        let mut icons = SideIconsDto::default();
        for asset in self.catalog.in_category(AssetCategory::Side) {
            let name = asset.name.to_lowercase();
            if name.contains("attack") && icons.attack.is_none() {
                icons.attack = self.resolver.url(asset);
            } else if name.contains("defend") && icons.defend.is_none() {
                icons.defend = self.resolver.url(asset);
            }
        }
        icons
    }

    fn role_icons(&self) -> BTreeMap<String, String> {
        let mut icons = BTreeMap::new();
        for asset in self.catalog.in_category(AssetCategory::Role) {
            if let Some(url) = self.resolver.url(asset) {
                icons.insert(asset.name.to_lowercase(), url.clone());
                icons.insert(asset.name.clone(), url);
            }
        }
        icons
    }
}

/// Resolves the configured tournament logo without a fallback.
fn tournament_logo_url(
    state: &AppState,
    catalog: &AssetCatalog,
    resolver: &dyn AssetUrlResolver,
) -> Option<String> {
    state
        .settings
        .display
        .tournament_logo
        .as_ref()
        .and_then(|id| catalog.get(id))
        .and_then(|asset| resolver.url(asset))
}

/// Watermark URL, falling back to the bundled `Peach` logo.
///
/// The fallback only applies when no watermark is configured or the
/// configured asset is missing; a configured asset whose bytes are
/// unavailable resolves to `null`, matching the original.
fn resolve_watermark_logo_url(
    state: &AppState,
    catalog: &AssetCatalog,
    resolver: &dyn AssetUrlResolver,
) -> Option<String> {
    match state.settings.display.watermark_logo.as_ref() {
        Some(id) => match catalog.get(id) {
            Some(asset) => resolver.url(asset),
            None => default_watermark_url(catalog, resolver),
        },
        None => default_watermark_url(catalog, resolver),
    }
}

fn default_watermark_url(
    catalog: &AssetCatalog,
    resolver: &dyn AssetUrlResolver,
) -> Option<String> {
    catalog
        .find_exact(AssetCategory::Logo, DEFAULT_WATERMARK_NAME)
        .and_then(|asset| resolver.url(asset))
}

/// Derived or manual scores, with draws ignored.
#[must_use]
pub fn scores(match_state: &Match) -> (u16, u16) {
    match &match_state.scoring {
        Scoring::Manual { a, b } => (*a, *b),
        Scoring::Derived => fgc_core::derived_scores(match_state),
    }
}

/// Builds a `matchTimer` tick message.
#[must_use]
pub fn timer_tick(
    settings: &TimerSettings,
    hours: u32,
    minutes: u32,
    seconds: u32,
) -> Message<TimerPayload> {
    Message::new(
        "matchTimer",
        TimerPayload::Tick(TimerTickDto {
            hours,
            minutes,
            seconds,
            settings: TimerSettingsDto::from(settings),
        }),
    )
}

/// Builds a `matchTimer` control message.
#[must_use]
pub fn timer_action(action: TimerActionDto) -> Message<TimerPayload> {
    Message::new("matchTimer", TimerPayload::Action(action))
}

/// Builds a `show` message with the top-level `visible` field overlays read.
#[must_use]
pub fn show(visible: bool) -> ShowMessage {
    ShowMessage::new(visible)
}

/// Builds the session-only `autoOverlay` scene-selection message.
#[must_use]
pub fn auto_overlay(included: Vec<String>, active: Option<String>) -> Message<AutoOverlayDto> {
    Message::new(AUTO_OVERLAY_SECTION, AutoOverlayDto::new(included, active))
}

/// Builds an `endingOverlay` message carrying the configured ending text.
#[must_use]
pub fn ending_overlay(text: &str) -> Message<EndingOverlayDto> {
    Message::new(ENDING_OVERLAY_SECTION, EndingOverlayDto::new(text))
}

/// Builds an `endingOverlay` message carrying ending text, credits and replays.
#[must_use]
pub fn ending_overlay_with_media(
    text: &str,
    show_credits: bool,
    credits: &str,
    show_replays: bool,
    replays: Vec<String>,
    replay_audio: bool,
) -> Message<EndingOverlayDto> {
    let credits_enabled = show_credits && !credits.trim().is_empty();
    let replays_enabled = show_replays && !replays.is_empty();
    Message::new(
        ENDING_OVERLAY_SECTION,
        EndingOverlayDto {
            text: text.to_owned(),
            show_credits: credits_enabled,
            credits: if credits_enabled {
                credits.to_owned()
            } else {
                String::new()
            },
            show_replays: replays_enabled,
            replays: if replays_enabled { replays } else { Vec::new() },
            replay_audio: replays_enabled.then_some(replay_audio),
        },
    )
}

/// Active Auto-mode tournaments, in selection order and deduplicated.
///
/// An empty `tournament_ids` list selects every tournament.
fn selected_auto_tournaments<'a>(
    state: &'a AppState,
    schedule: &ScheduleSettings,
) -> Vec<&'a Tournament> {
    if schedule.tournament_ids.is_empty() {
        return state.tournaments.iter().collect();
    }
    let mut seen: Vec<&fgc_core::TournamentId> = Vec::new();
    let mut selected = Vec::new();
    for id in &schedule.tournament_ids {
        if seen.contains(&id) {
            continue;
        }
        seen.push(id);
        if let Some(tournament) = state.tournaments.iter().find(|item| &item.id == id) {
            selected.push(tournament);
        }
    }
    selected
}

/// Builds the `downtimeChrome` message shared by the four downtime screens.
///
/// The heading is the tournament name, and it is only present when the
/// operator turned the tournament-name switch on. A single active Auto-mode
/// tournament always supplies the heading; otherwise the custom heading text,
/// the explicitly picked tournament, the first Auto tournament and a lone
/// state tournament are tried in that order.
#[must_use]
pub fn downtime_chrome(
    state: &AppState,
    _catalog: &AssetCatalog,
    _resolver: &dyn AssetUrlResolver,
) -> Message<DowntimeChromeDto> {
    let display = &state.settings.display;
    let schedule = &display.schedule;
    let heading = if !display.use_tournament_heading {
        None
    } else {
        let active_auto = if schedule.auto_bracket {
            selected_auto_tournaments(state, schedule)
        } else {
            Vec::new()
        };
        let single_auto = if schedule.auto_bracket && active_auto.len() == 1 {
            active_auto
                .first()
                .map(|tournament| tournament.name.trim())
                .filter(|name| !name.is_empty())
                .map(ToOwned::to_owned)
        } else {
            None
        };
        if single_auto.is_some() {
            single_auto
        } else if !display.heading_custom_text.trim().is_empty() {
            Some(display.heading_custom_text.trim().to_owned())
        } else {
            let picked = display
                .heading_tournament_id
                .as_ref()
                .and_then(|id| state.tournaments.iter().find(|item| &item.id == id))
                .map(|tournament| tournament.name.trim())
                .filter(|name| !name.is_empty())
                .map(ToOwned::to_owned);
            if picked.is_some() {
                picked
            } else {
                let first_auto = active_auto
                    .first()
                    .map(|tournament| tournament.name.trim())
                    .filter(|name| !name.is_empty())
                    .map(ToOwned::to_owned);
                if first_auto.is_some() {
                    first_auto
                } else if state.tournaments.len() == 1 {
                    let name = state.tournaments[0].name.trim();
                    (!name.is_empty()).then(|| name.to_owned())
                } else {
                    None
                }
            }
        }
    };
    Message::new(DOWNTIME_CHROME_SECTION, DowntimeChromeDto::new(heading))
}

/// Builds a `scheduleOverlay` message carrying up to five configured matches.
#[must_use]
pub fn schedule_overlay(settings: &ScheduleSettings) -> Message<ScheduleOverlayDto> {
    let matches = settings
        .matches
        .iter()
        .take(MAX_SCHEDULE_MATCHES)
        .map(|entry| {
            let score_text = match (entry.home_score, entry.away_score) {
                (Some(home), Some(away)) => format!("{home}-{away}"),
                _ => "VS".to_owned(),
            };
            let mut row = ScheduleOverlayMatchDto::new(
                entry.time.clone(),
                entry.date.clone(),
                entry.home.clone(),
                entry.away.clone(),
                score_text,
                entry.winner.as_str(),
                entry.completed,
            );
            let label = entry.label.trim();
            if !label.is_empty() {
                row.stage = Some(label.to_owned());
            }
            row
        })
        .collect();
    Message::new(
        SCHEDULE_OVERLAY_SECTION,
        ScheduleOverlayDto::new(settings.show_date, settings.full_names, matches),
    )
}

#[derive(Clone, Debug, Default)]
struct ScheduleTeam {
    name: String,
    tag: String,
    logo: Option<String>,
    color: Option<String>,
}

/// Returns the team's short tag when it has one.
fn schedule_tag(team: &ScheduleTeam) -> Option<String> {
    (!team.tag.trim().is_empty()).then(|| team.tag.clone())
}

struct ScheduleContext<'a> {
    state: &'a AppState,
    catalog: &'a AssetCatalog,
    resolver: &'a dyn AssetUrlResolver,
}

impl ScheduleContext<'_> {
    fn team(&self, id: Option<&TeamId>) -> ScheduleTeam {
        let Some(team) = id.and_then(|id| self.state.teams.iter().find(|team| &team.id == id))
        else {
            return ScheduleTeam::default();
        };
        ScheduleTeam {
            name: team.name.clone(),
            tag: team.tag.clone(),
            logo: team
                .logo
                .as_ref()
                .and_then(|id| self.catalog.get(id))
                .and_then(|asset| self.resolver.url(asset)),
            color: (!team.color.trim().is_empty()).then(|| team.color.clone()),
        }
    }
}

struct FixtureOutcome {
    home_score: u16,
    away_score: u16,
    winner_id: Option<TeamId>,
    completed: bool,
}

fn fixture_schedule_row(
    time: &str,
    date: &str,
    stage: &str,
    home_id: Option<&TeamId>,
    away_id: Option<&TeamId>,
    outcome: &FixtureOutcome,
    ctx: &ScheduleContext<'_>,
) -> Option<ScheduleOverlayMatchDto> {
    let home = ctx.team(home_id);
    let away = ctx.team(away_id);
    if home.name.is_empty() && away.name.is_empty() {
        return None;
    }
    let winner_id = outcome.winner_id.as_ref();
    let winner = if !outcome.completed {
        "none"
    } else if winner_id == home_id && home_id.is_some() {
        "home"
    } else if winner_id == away_id && away_id.is_some() {
        "away"
    } else {
        match outcome.home_score.cmp(&outcome.away_score) {
            std::cmp::Ordering::Greater => "home",
            std::cmp::Ordering::Less => "away",
            std::cmp::Ordering::Equal => "none",
        }
    };
    let home_abbr = schedule_tag(&home);
    let away_abbr = schedule_tag(&away);
    let stage = (!stage.trim().is_empty()).then(|| stage.to_owned());
    Some(ScheduleOverlayMatchDto {
        time: time.to_owned(),
        date: date.to_owned(),
        home: home.name,
        away: away.name,
        home_logo: home.logo,
        away_logo: away.logo,
        home_color: home.color,
        away_color: away.color,
        home_abbr,
        away_abbr,
        round_label: stage.clone(),
        stage,
        score_text: if outcome.completed {
            format!("{}-{}", outcome.home_score, outcome.away_score)
        } else {
            "VS".to_owned()
        },
        winner: winner.to_owned(),
        completed: outcome.completed,
    })
}

/// Builds the live `scheduleOverlay` message.
///
/// In Auto / Bracket mode the rows come only from the selected tournaments'
/// bracket and group fixtures, upcoming first, then in the operator's explicit
/// order. In Manual mode the rows come from the hand-entered Schedule tab.
/// The Match Controller's current match and the saved match library are never
/// used. Team names, logos and colours always resolve from stored team data
/// when a team is attached to the row.
#[must_use]
pub fn schedule_overlay_for_state(
    state: &AppState,
    catalog: &AssetCatalog,
    resolver: &dyn AssetUrlResolver,
) -> Message<ScheduleOverlayDto> {
    let schedule = &state.settings.display.schedule;
    let ctx = ScheduleContext {
        state,
        catalog,
        resolver,
    };

    let rows: Vec<ScheduleOverlayMatchDto> = if schedule.auto_bracket {
        let override_for = |id: &MatchId| {
            schedule
                .bracket_overrides
                .iter()
                .find(|entry| &entry.match_id == id)
        };
        let mut fixtures: Vec<(MatchId, usize, ScheduleOverlayMatchDto)> = Vec::new();
        let mut natural_index = 0usize;
        for tournament in selected_auto_tournaments(state, schedule) {
            for round in tournament
                .winners
                .iter()
                .chain(&tournament.losers)
                .chain(&tournament.grand_final)
            {
                for fixture in &round.matches {
                    let override_entry = override_for(&fixture.id);
                    if override_entry.is_some_and(|entry| entry.hidden) {
                        continue;
                    }
                    let (time, date) = override_entry
                        .map_or(("", ""), |entry| (entry.time.as_str(), entry.date.as_str()));
                    let outcome = FixtureOutcome {
                        home_score: fixture.score1,
                        away_score: fixture.score2,
                        winner_id: fixture.winner.clone(),
                        completed: fixture.status == fgc_core::BracketMatchStatus::Completed,
                    };
                    if let Some(row) = fixture_schedule_row(
                        time,
                        date,
                        &round.name,
                        fixture.slot1.as_ref(),
                        fixture.slot2.as_ref(),
                        &outcome,
                        &ctx,
                    ) {
                        fixtures.push((fixture.id.clone(), natural_index, row));
                        natural_index += 1;
                    }
                }
            }
            for fixture in &tournament.group_matches {
                let override_entry = override_for(&fixture.id);
                if override_entry.is_some_and(|entry| entry.hidden) {
                    continue;
                }
                let (time, date) = override_entry
                    .map_or(("", ""), |entry| (entry.time.as_str(), entry.date.as_str()));
                let group = tournament
                    .groups
                    .iter()
                    .find(|group| group.id == fixture.group)
                    .map_or_else(String::new, |group| group.name.clone());
                let outcome = FixtureOutcome {
                    home_score: fixture.score1,
                    away_score: fixture.score2,
                    winner_id: fixture.winner.clone(),
                    completed: fixture.status == fgc_core::BracketMatchStatus::Completed,
                };
                if let Some(row) = fixture_schedule_row(
                    time,
                    date,
                    &group,
                    fixture.team1.as_ref(),
                    fixture.team2.as_ref(),
                    &outcome,
                    &ctx,
                ) {
                    fixtures.push((fixture.id.clone(), natural_index, row));
                    natural_index += 1;
                }
            }
        }
        fixtures.sort_by_key(|(fixture_id, natural_index, row)| {
            let order = match schedule
                .bracket_order
                .iter()
                .position(|ordered| ordered == fixture_id)
            {
                Some(position) => (0usize, position),
                None => (1usize, *natural_index),
            };
            (usize::from(row.completed), order)
        });
        fixtures
            .into_iter()
            .take(MAX_SCHEDULE_MATCHES)
            .map(|(_, _, row)| row)
            .collect()
    } else {
        let mut rows = Vec::new();
        for entry in schedule.matches.iter().take(MAX_SCHEDULE_MATCHES) {
            let home = ctx.team(entry.home_team_id.as_ref());
            let away = ctx.team(entry.away_team_id.as_ref());
            let home_abbr = schedule_tag(&home);
            let away_abbr = schedule_tag(&away);
            let score_text = match (entry.home_score, entry.away_score) {
                (Some(home_score), Some(away_score)) => format!("{home_score}-{away_score}"),
                _ => "VS".to_owned(),
            };
            let label = entry.label.trim();
            rows.push(ScheduleOverlayMatchDto {
                time: entry.time.clone(),
                date: entry.date.clone(),
                home: if home.name.is_empty() {
                    entry.home.clone()
                } else {
                    home.name
                },
                away: if away.name.is_empty() {
                    entry.away.clone()
                } else {
                    away.name
                },
                home_logo: home.logo,
                away_logo: away.logo,
                home_color: home.color,
                away_color: away.color,
                home_abbr,
                away_abbr,
                stage: (!label.is_empty()).then(|| label.to_owned()),
                round_label: None,
                score_text,
                winner: entry.winner.as_str().to_owned(),
                completed: entry.completed,
            });
        }
        rows
    };

    Message::new(
        SCHEDULE_OVERLAY_SECTION,
        ScheduleOverlayDto {
            tournament_logo_url: tournament_logo_url(state, catalog, resolver),
            watermark_logo_url: resolve_watermark_logo_url(state, catalog, resolver),
            ..ScheduleOverlayDto::new(schedule.show_date, schedule.full_names, rows)
        },
    )
}

fn downtime_screen_dto(screen: &DowntimeScreen, adverts: Vec<String>) -> DowntimeScreenDto {
    DowntimeScreenDto {
        title: screen.title.clone(),
        show_timer: screen.show_timer,
        show_schedule: screen.show_schedule,
        show_adverts: screen.show_adverts,
        adverts,
        advert_transition: screen.advert_transition,
        media_sound: screen.media_sound,
    }
}

/// Builds a `downtimeOverlay` message for the starting and intermission screens.
#[must_use]
pub fn downtime_overlay(
    settings: &DowntimeSettings,
    starting_adverts: Vec<String>,
    intermission_adverts: Vec<String>,
) -> Message<DowntimeOverlayDto> {
    Message::new(
        DOWNTIME_OVERLAY_SECTION,
        DowntimeOverlayDto::new(
            downtime_screen_dto(&settings.starting, starting_adverts),
            downtime_screen_dto(&settings.intermission, intermission_adverts),
        ),
    )
}

impl<'a> Projector<'a> {
    /// Resolves a match record from the manual override, then the selected
    /// tournament's standings or seed.
    fn match_record(&self, match_state: &Match, side: TeamSide) -> String {
        let manual = match side {
            TeamSide::A => &match_state.team_a_record,
            TeamSide::B => &match_state.team_b_record,
        };
        if let Some(value) = manual
            .as_deref()
            .map(str::trim)
            .filter(|value| !value.is_empty())
        {
            return value.to_owned();
        }

        let team_id = match side {
            TeamSide::A => match_state.team_a.as_ref(),
            TeamSide::B => match_state.team_b.as_ref(),
        };
        if let (Some(tournament_id), Some(team_id)) = (&match_state.tournament_id, team_id)
            && let Some(tournament) = self
                .state
                .tournaments
                .iter()
                .find(|tournament| &tournament.id == tournament_id)
            && let Some(record) = core_team_record(tournament, team_id)
        {
            return record;
        }

        "0-0".to_owned()
    }
}

fn team_dto(team: &Team, logo_url: Option<String>, record: String) -> TeamDto {
    TeamDto {
        name: team.name.clone(),
        tag: team.tag.clone(),
        record,
        color: team.color.clone(),
        text_color: team.text_color.clone(),
        logo_bg_color: if !team.logo_background {
            team.color.clone()
        } else if team.aux_color.is_empty() {
            "#090909".to_owned()
        } else {
            team.aux_color.clone()
        },
        logo_url,
    }
}

fn hero_bans(match_state: &Match) -> Vec<HeroBansDto> {
    match_state
        .hero_bans
        .iter()
        .map(|bans| HeroBansDto {
            first_ban_team: bans.first_ban_team,
            team_a: bans.team_a.clone(),
            team_b: bans.team_b.clone(),
        })
        .collect()
}

/// The names of every hero the match bans.
fn banned_hero_names(match_state: &Match) -> BTreeSet<&str> {
    match_state
        .hero_bans
        .iter()
        .flat_map(|bans| {
            bans.team_a
                .iter()
                .chain(bans.team_b.iter())
                .map(String::as_str)
        })
        .collect()
}

fn mode_sort_key(name: &str) -> (bool, &str) {
    (matches!(name, "Flashpoint" | "Push"), name)
}
