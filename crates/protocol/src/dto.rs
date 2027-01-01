use fgc_core::{
    AdvertTransition, MatchStatus, Position, Role, Side, SocialLink, TalentType, TeamSide,
    TimerAlignment, TimerSettings,
};
use serde::{Deserialize, Serialize};

/// A `{ "type": ..., "data": ... }` envelope.
///
/// `show` is the one exception to the envelope shape; see [`ShowMessage`].
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Message<T> {
    /// Message type read by the overlay subscriber.
    #[serde(rename = "type")]
    pub kind: String,
    /// Section payload.
    pub data: T,
}

impl<T> Message<T> {
    /// Wraps `data` in an envelope with `kind`.
    #[must_use]
    pub fn new(kind: impl Into<String>, data: T) -> Self {
        Self {
            kind: kind.into(),
            data,
        }
    }
}

/// The `show` message.
///
/// The original overlays read `data.visible` from the **top level** of the
/// frame (`frame.visible`), not from a `data` object. The app never sends this
/// message in v1, but it must remain wire-compatible for third-party overlays
/// and future UI toggles.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ShowMessage {
    /// Message type; always `show`.
    #[serde(rename = "type")]
    pub kind: String,
    /// Whether the overlay is visible.
    pub visible: bool,
}

impl ShowMessage {
    /// Creates a `show` frame.
    #[must_use]
    pub fn new(visible: bool) -> Self {
        Self {
            kind: "show".to_owned(),
            visible,
        }
    }
}

/// Section key for the session-only auto-overlay scene selection.
pub const AUTO_OVERLAY_SECTION: &str = "autoOverlay";

/// Session-only scene selection for the `autoOverlay` page.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AutoOverlayDto {
    /// Bundled overlay filenames included in the scene switcher.
    pub included: Vec<String>,
    /// Included filename currently shown by the scene switcher.
    pub active: Option<String>,
}

impl AutoOverlayDto {
    /// Creates an auto-overlay payload.
    #[must_use]
    pub fn new(included: Vec<String>, active: Option<String>) -> Self {
        Self { included, active }
    }
}

/// Section key for the stream ending overlay text.
pub const ENDING_OVERLAY_SECTION: &str = "endingOverlay";

/// Text payload for the `endingOverlay` page.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EndingOverlayDto {
    /// Configured ending text.
    pub text: String,
    /// Whether the credits block is shown.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub show_credits: bool,
    /// Pure Markdown credits text.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub credits: String,
    /// Whether the replays block is shown.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub show_replays: bool,
    /// Resolved replay video URLs.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub replays: Vec<String>,
    /// Whether replay videos play their audio; absent keeps the overlay default on.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub replay_audio: Option<bool>,
}

impl EndingOverlayDto {
    /// Creates an ending-overlay payload.
    #[must_use]
    pub fn new(text: impl Into<String>) -> Self {
        Self {
            text: text.into(),
            show_credits: false,
            credits: String::new(),
            show_replays: false,
            replays: Vec::new(),
            replay_audio: None,
        }
    }
}

/// Section key for the standalone schedule overlay.
pub const SCHEDULE_OVERLAY_SECTION: &str = "scheduleOverlay";

/// One rendered match row in the schedule overlay.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ScheduleOverlayMatchDto {
    /// Match start time.
    pub time: String,
    /// Optional match date.
    pub date: String,
    /// Home team name.
    pub home: String,
    /// Away team name.
    pub away: String,
    /// Home team logo URL, resolved from stored team data.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub home_logo: Option<String>,
    /// Away team logo URL, resolved from stored team data.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub away_logo: Option<String>,
    /// Home team colour, resolved from stored team data.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub home_color: Option<String>,
    /// Away team colour, resolved from stored team data.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub away_color: Option<String>,
    /// Home team short tag, resolved from stored team data.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub home_abbr: Option<String>,
    /// Away team short tag, resolved from stored team data.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub away_abbr: Option<String>,
    /// Stage, round or match label, when available from the match controller or tournament.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stage: Option<String>,
    /// Round or group name for tournament fixtures, omitted for match and manual rows.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub round_label: Option<String>,
    /// `VS` when no score is set, otherwise the score line such as `0-0`.
    pub score_text: String,
    /// Marked winner: `home`, `away` or `none`.
    pub winner: String,
    /// Whether the match is completed.
    pub completed: bool,
}

impl ScheduleOverlayMatchDto {
    /// Creates a manual schedule row without stored-team metadata.
    #[must_use]
    pub fn new(
        time: impl Into<String>,
        date: impl Into<String>,
        home: impl Into<String>,
        away: impl Into<String>,
        score_text: impl Into<String>,
        winner: impl Into<String>,
        completed: bool,
    ) -> Self {
        Self {
            time: time.into(),
            date: date.into(),
            home: home.into(),
            away: away.into(),
            home_logo: None,
            away_logo: None,
            home_color: None,
            away_color: None,
            home_abbr: None,
            away_abbr: None,
            stage: None,
            round_label: None,
            score_text: score_text.into(),
            winner: winner.into(),
            completed,
        }
    }
}

/// Payload for the `scheduleOverlay` page.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ScheduleOverlayDto {
    /// Whether dates are shown beside match times.
    pub show_date: bool,
    /// Whether the board shows full team names (`true`) or short tags (`false`).
    pub full_names: bool,
    /// Visible match rows, at most five.
    pub matches: Vec<ScheduleOverlayMatchDto>,
    /// Tournament logo URL, or `null` when none is configured.
    pub tournament_logo_url: Option<String>,
    /// Watermark logo URL, or `null`.
    pub watermark_logo_url: Option<String>,
}

impl ScheduleOverlayDto {
    /// Creates a schedule-overlay payload without logos.
    #[must_use]
    pub fn new(show_date: bool, full_names: bool, matches: Vec<ScheduleOverlayMatchDto>) -> Self {
        Self {
            show_date,
            full_names,
            matches,
            tournament_logo_url: None,
            watermark_logo_url: None,
        }
    }
}

/// Section key for the standalone starting and intermission downtime overlays.
pub const DOWNTIME_OVERLAY_SECTION: &str = "downtimeOverlay";

/// Configuration for one downtime screen, including its resolved advert URLs.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DowntimeScreenDto {
    /// Heading shown above the optional blocks.
    pub title: String,
    /// Whether the `matchTimer` countdown block is shown.
    pub show_timer: bool,
    /// Whether the `scheduleOverlay` block is shown.
    pub show_schedule: bool,
    /// Whether the advert media block is shown.
    pub show_adverts: bool,
    /// Resolved advert URLs, rotated every 15 seconds when `show_adverts` is on.
    pub adverts: Vec<String>,
    /// How one advert changes to the next.
    pub advert_transition: AdvertTransition,
    /// Whether advert videos play with sound (muted by default).
    pub media_sound: bool,
}

/// Payload for the `downtimeOverlay` page.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DowntimeOverlayDto {
    /// Configuration for `starting.html`.
    pub starting: DowntimeScreenDto,
    /// Configuration for `intermission.html`.
    pub intermission: DowntimeScreenDto,
}

impl DowntimeOverlayDto {
    /// Creates a downtime-overlay payload.
    #[must_use]
    pub fn new(starting: DowntimeScreenDto, intermission: DowntimeScreenDto) -> Self {
        Self {
            starting,
            intermission,
        }
    }
}

/// Section key for the chrome shared by the four downtime screens.
pub const DOWNTIME_CHROME_SECTION: &str = "downtimeChrome";

/// Chrome shared by the ending, schedule, starting and intermission screens.
///
/// The heading replaces each screen's own title when the operator turns the
/// tournament-name switch on.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DowntimeChromeDto {
    /// Tournament name used as the top line, when one is selected.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub heading: Option<String>,
}

impl DowntimeChromeDto {
    /// Creates a chrome payload.
    #[must_use]
    pub fn new(heading: Option<String>) -> Self {
        Self { heading }
    }
}

/// The scoreboard payload shared by five message types.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ScoreboardDto {
    /// Team A summary, or `null`.
    pub team_a: Option<TeamDto>,
    /// Team B summary, or `null`.
    pub team_b: Option<TeamDto>,
    /// Team A score.
    pub score_a: u16,
    /// Team B score.
    pub score_b: u16,
    /// Match title.
    pub title: String,
    /// Match subtitle.
    pub subtitle: String,
    /// Current map name, or `""`.
    pub current_map: String,
    /// Raw zero-based current map index, or `null`.
    pub current_map_index: Option<usize>,
    /// First to this many map wins.
    pub first_to: u8,
    /// Current map game-mode name, or `""`.
    pub map_type: String,
    /// Match status.
    pub status: MatchStatus,
    /// Numeric side indicator.
    pub side: Side,
    /// Whether the teams' sides are swapped.
    pub swap_sides: bool,
    /// Whether the loser of a map picks the next one.
    pub loser_picks: bool,
    /// Game-mode icons keyed by lower-case mode name.
    pub game_mode_icons: std::collections::BTreeMap<String, String>,
    /// Hero icons keyed by case-sensitive hero name.
    pub hero_icons: std::collections::BTreeMap<String, String>,
    /// Hero portraits keyed by case-sensitive hero name.
    pub hero_portraits: std::collections::BTreeMap<String, String>,
    /// Transparent hero art keyed by case-sensitive hero name.
    pub hero_transparent: std::collections::BTreeMap<String, String>,
    /// Hexagonal badge art keyed by case-sensitive hero name.
    pub hero_badges: std::collections::BTreeMap<String, String>,
    /// Hero roles keyed by case-sensitive hero name; the value is the role slug.
    pub hero_roles: std::collections::BTreeMap<String, String>,
    /// Attack and defend icons; values may be `null`.
    pub side_icons: SideIconsDto,
    /// Role icons keyed by both lower-case and original-case role name.
    pub role_icons: std::collections::BTreeMap<String, String>,
    /// Team A roster in display order.
    pub team_a_players: Vec<PlayerDto>,
    /// Team B roster in display order.
    pub team_b_players: Vec<PlayerDto>,
    /// Every map slot, including empty ones.
    pub maps: Vec<MapDto>,
    /// Hero bans per map.
    pub hero_bans: Vec<HeroBansDto>,
    /// Map pool names.
    pub map_pool: Vec<String>,
    /// Map pool grouped by game mode.
    pub map_pool_data: Vec<MapPoolGroupDto>,
    /// Casters and panel members.
    pub casters_data: Vec<CasterDto>,
    /// Tournament logo URL, or `null`.
    pub tournament_logo_url: Option<String>,
    /// Watermark logo URL, or `null`.
    pub watermark_logo_url: Option<String>,
    /// Whether team colours are used.
    pub team_colors_enabled: bool,
    /// Whether the overlays show the short team tag instead of the full name.
    pub team_abbreviations: bool,
    /// Whether player portraits are shown.
    pub show_player_portraits: bool,
}

/// A team summary inside the scoreboard payload.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TeamDto {
    /// Display name.
    pub name: String,
    /// Short tag.
    pub tag: String,
    /// Win-loss record; defaults to `"0-0"`.
    pub record: String,
    /// Primary colour.
    pub color: String,
    /// Text colour.
    pub text_color: String,
    /// Logo background colour.
    pub logo_bg_color: String,
    /// Logo URL, or `null`.
    pub logo_url: Option<String>,
}

/// A player inside the scoreboard payload.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PlayerDto {
    /// Display name.
    pub name: String,
    /// Role.
    pub role: Role,
    /// Roster position.
    pub position: Position,
    /// Pronouns, omitted when unset (matching the original's `undefined`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pronouns: Option<String>,
    /// Portrait URL, or `null`.
    pub portrait_url: Option<String>,
    /// Featured hero image URL, or `null`.
    pub hero_image_url: Option<String>,
}

/// One map slot inside the scoreboard payload.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MapDto {
    /// Map name.
    pub name: String,
    /// Game-mode display string (the wire `type` field).
    #[serde(rename = "type")]
    pub map_type: String,
    /// Whether the map is complete.
    pub completed: bool,
    /// Team A score.
    pub score_a: u16,
    /// Team B score.
    pub score_b: u16,
    /// Map image URL, or `null`.
    pub map_image_url: Option<String>,
    /// Team that chose the map, or `null`.
    pub chosen_by: Option<TeamSide>,
    /// Tag of the team that chose the map, or `null`.
    pub chosen_by_name: Option<String>,
}

/// Hero bans for one map.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HeroBansDto {
    /// Team that placed the first ban, or `null`.
    pub first_ban_team: Option<TeamSide>,
    /// Heroes banned by team A.
    pub team_a: Vec<String>,
    /// Heroes banned by team B.
    pub team_b: Vec<String>,
}

/// One game-mode group in the map pool.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MapPoolGroupDto {
    /// Game-mode name.
    pub mode_name: String,
    /// Zero or one icon URL; always an array.
    pub mode_icons: Vec<String>,
    /// Maps in pool order.
    pub maps: Vec<MapPoolMapDto>,
}

/// One map inside a map-pool group.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MapPoolMapDto {
    /// Map name.
    pub name: String,
    /// Map image URL, or `null`.
    pub image_url: Option<String>,
    /// Team that chose the map, or `null`.
    pub chosen_by: Option<TeamSide>,
    /// Logo URL of the team that chose the map, or `null`.
    pub chosen_by_logo: Option<String>,
}

/// Attack and defend icons.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SideIconsDto {
    /// Attack icon URL, or `null`.
    pub attack: Option<String>,
    /// Defend icon URL, or `null`.
    pub defend: Option<String>,
}

/// The `casters` payload.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CastersDto {
    /// Casters, panel members and interviewer in display order.
    pub casters_data: Vec<CasterDto>,
    /// The person being interviewed, omitted when the match has none.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub interviewee: Option<IntervieweeDto>,
}

/// The subject of an interview segment.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct IntervieweeDto {
    /// On-screen name.
    pub display_name: String,
    /// Secondary line, omitted when unset.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub subtext: Option<String>,
    /// Portrait URL, or `null`.
    pub portrait_url: Option<String>,
}

/// One on-air talent member.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CasterDto {
    /// Role selected for this match assignment.
    pub role: TalentType,
    /// On-screen name.
    pub display_name: String,
    /// Pronouns, omitted when unset.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pronouns: Option<String>,
    /// Social link, omitted when unset.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub social_media: Option<SocialLink>,
    /// Portrait URL, or `null`.
    pub portrait_url: Option<String>,
}

/// Timer settings embedded in a tick payload.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TimerSettingsDto {
    /// Text alignment.
    pub alignment: TimerAlignment,
    /// Whether single-digit values are padded.
    pub leading_zeroes: bool,
    /// Whether hour digits are shown by the timer overlay.
    pub show_hours: bool,
    /// Whether the timer is shown standalone.
    pub standalone: bool,
}

impl From<&TimerSettings> for TimerSettingsDto {
    fn from(settings: &TimerSettings) -> Self {
        Self {
            alignment: settings.alignment,
            leading_zeroes: settings.leading_zeroes,
            show_hours: settings.show_hours,
            standalone: settings.standalone,
        }
    }
}

/// A timer tick payload.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TimerTickDto {
    /// Hours.
    pub hours: u32,
    /// Minutes.
    pub minutes: u32,
    /// Seconds.
    pub seconds: u32,
    /// Timer settings.
    pub settings: TimerSettingsDto,
}

/// Timer control action.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TimerActionKind {
    /// Start counting.
    Start,
    /// Pause counting.
    Pause,
    /// Reset to zero.
    Reset,
}

/// A timer control payload.
///
/// `start` and `pause` omit the time fields entirely; `reset` includes them.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TimerActionDto {
    /// Action to perform.
    pub action: TimerActionKind,
    /// Hours, present only for `reset`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hours: Option<u32>,
    /// Minutes, present only for `reset`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub minutes: Option<u32>,
    /// Seconds, present only for `reset`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub seconds: Option<u32>,
}

impl TimerActionDto {
    /// A `start` action.
    #[must_use]
    pub fn start() -> Self {
        Self {
            action: TimerActionKind::Start,
            hours: None,
            minutes: None,
            seconds: None,
        }
    }

    /// A `pause` action.
    #[must_use]
    pub fn pause() -> Self {
        Self {
            action: TimerActionKind::Pause,
            hours: None,
            minutes: None,
            seconds: None,
        }
    }

    /// A `reset` action carrying the reset time.
    #[must_use]
    pub fn reset(hours: u32, minutes: u32, seconds: u32) -> Self {
        Self {
            action: TimerActionKind::Reset,
            hours: Some(hours),
            minutes: Some(minutes),
            seconds: Some(seconds),
        }
    }
}

/// Either timer shape carried by `matchTimer`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum TimerPayload {
    /// A once-per-second tick.
    Tick(TimerTickDto),
    /// A control action.
    Action(TimerActionDto),
}
