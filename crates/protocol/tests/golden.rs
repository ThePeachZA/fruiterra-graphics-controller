//! Parsed-JSON golden tests for the wire contract.
//!
//! Fixtures live in `tests/fixtures/` and are derived field-by-field from the
//! original Electron projection (`src/views/MatchController.tsx`). Comparison
//! is on parsed JSON: key order is irrelevant, but every field and value must
//! match exactly.

mod support;

use std::fs;
use std::path::PathBuf;

use fgc_core::{AppState, DowntimeSettings, ScheduleMatch, ScheduleSettings, ScheduleWinner};
use fgc_protocol::{
    AssetCatalog, Message, Projector, SectionCache, TimerActionDto, auto_overlay, downtime_overlay,
    ending_overlay, schedule_overlay, show, timer_action, timer_tick,
};
use serde_json::Value;

fn fixture(name: &str) -> Value {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("fixtures")
        .join(name);
    let text = fs::read_to_string(&path).unwrap_or_else(|error| {
        panic!("failed to read fixture {}: {error}", path.display());
    });
    serde_json::from_str(&text).unwrap_or_else(|error| {
        panic!("failed to parse fixture {}: {error}", path.display());
    })
}

fn assert_fixture(name: &str, actual: &Value) {
    let expected = fixture(name);
    assert_eq!(&expected, actual, "fixture mismatch: {name}");
}

fn full_projector_parts() -> (AppState, AssetCatalog, fgc_protocol::ServedAssetResolver) {
    (
        support::fixture_state(),
        support::fixture_catalog(),
        support::resolver(),
    )
}

#[test]
fn scoreboard_full() {
    let (state, catalog, resolver) = full_projector_parts();
    let projector = Projector::new(&state, &catalog, &resolver);
    let match_state = state.current_match.as_ref().expect("fixture match");

    let actual = serde_json::to_value(Message::new(
        "scoreboard",
        projector.scoreboard(match_state),
    ))
    .expect("scoreboard JSON");

    assert_fixture("scoreboard_full.json", &actual);
}

#[test]
fn scoreboard_minimal() {
    let state = AppState::default();
    let catalog = AssetCatalog::default();
    let resolver = support::resolver();
    let projector = Projector::new(&state, &catalog, &resolver);

    let actual = serde_json::to_value(Message::new(
        "scoreboard",
        projector.scoreboard(&support::minimal_match()),
    ))
    .expect("minimal scoreboard JSON");

    assert_fixture("scoreboard_minimal.json", &actual);
}

#[test]
fn init_after_broadcast() {
    let (state, catalog, resolver) = full_projector_parts();
    let projector = Projector::new(&state, &catalog, &resolver);
    let cache = support::fixture_cache(&state, &projector);

    let actual = serde_json::to_value(cache.init()).expect("init JSON");

    assert_fixture("init_after_broadcast.json", &actual);
}

#[test]
fn init_empty() {
    let actual = serde_json::to_value(SectionCache::new().init()).expect("empty init JSON");

    assert_fixture("init_empty.json", &actual);
}

#[test]
fn casters() {
    let (state, catalog, resolver) = full_projector_parts();
    let projector = Projector::new(&state, &catalog, &resolver);
    let match_state = state.current_match.as_ref().expect("fixture match");

    let actual =
        serde_json::to_value(projector.casters_message(match_state)).expect("casters JSON");

    assert_fixture("casters.json", &actual);
}

#[test]
fn timer_tick_message() {
    let (state, _, _) = full_projector_parts();
    let actual =
        serde_json::to_value(timer_tick(&state.settings.timer, 0, 12, 34)).expect("tick JSON");

    assert_fixture("timer_tick.json", &actual);
}

#[test]
fn timer_tick_can_hide_hours() {
    let (mut state, _, _) = full_projector_parts();
    state.settings.timer.show_hours = false;
    let actual = serde_json::to_value(timer_tick(&state.settings.timer, 1, 12, 0))
        .expect("hidden-hour tick JSON");

    assert_eq!(
        actual,
        serde_json::json!({
            "type": "matchTimer",
            "data": {
                "hours": 1,
                "minutes": 12,
                "seconds": 0,
                "settings": {
                    "alignment": "center",
                    "leadingZeroes": true,
                    "showHours": false,
                    "standalone": false,
                },
            },
        })
    );
}

#[test]
fn timer_action_start() {
    let actual = serde_json::to_value(timer_action(TimerActionDto::start())).expect("start JSON");

    assert_fixture("timer_action_start.json", &actual);
}

#[test]
fn timer_action_pause() {
    let actual = serde_json::to_value(timer_action(TimerActionDto::pause())).expect("pause JSON");

    assert_fixture("timer_action_pause.json", &actual);
}

#[test]
fn timer_action_reset() {
    let actual =
        serde_json::to_value(timer_action(TimerActionDto::reset(0, 0, 0))).expect("reset JSON");

    assert_fixture("timer_action_reset.json", &actual);
}

#[test]
fn show_message() {
    let actual = serde_json::to_value(show(true)).expect("show JSON");

    assert_fixture("show.json", &actual);
}

#[test]
fn auto_overlay_message() {
    let actual = serde_json::to_value(auto_overlay(
        vec!["game-overlay.html".to_owned(), "map-select.html".to_owned()],
        Some("map-select.html".to_owned()),
    ))
    .expect("autoOverlay JSON");

    assert_fixture("auto_overlay.json", &actual);
}

#[test]
fn ending_overlay_message() {
    let actual =
        serde_json::to_value(ending_overlay("Thanks for watching!")).expect("endingOverlay JSON");

    assert_fixture("ending_overlay.json", &actual);
}

#[test]
fn ending_overlay_allows_empty_text() {
    let actual = serde_json::to_value(ending_overlay("")).expect("empty endingOverlay JSON");

    assert_eq!(
        actual,
        serde_json::json!({ "type": "endingOverlay", "data": { "text": "" } })
    );
}

#[test]
fn ending_overlay_media_carries_replay_audio_only_with_replays() {
    let replays = || vec!["/media/ending/final.mp4".to_owned()];
    let with_sound = serde_json::to_value(fgc_protocol::ending_overlay_with_media(
        "Thanks for watching!",
        true,
        "# Credits\nHost",
        true,
        replays(),
        true,
    ))
    .expect("endingOverlay with replays JSON");
    assert_eq!(with_sound["data"]["showCredits"], true);
    assert_eq!(with_sound["data"]["credits"], "# Credits\nHost");
    assert_eq!(with_sound["data"]["showReplays"], true);
    assert_eq!(with_sound["data"]["replays"][0], "/media/ending/final.mp4");
    assert_eq!(with_sound["data"]["replayAudio"], true);

    let muted = serde_json::to_value(fgc_protocol::ending_overlay_with_media(
        "Thanks for watching!",
        false,
        "",
        true,
        replays(),
        false,
    ))
    .expect("muted endingOverlay JSON");
    assert_eq!(muted["data"]["replayAudio"], false);
    assert!(muted["data"].get("credits").is_none());

    let no_replays = serde_json::to_value(fgc_protocol::ending_overlay_with_media(
        "Thanks for watching!",
        false,
        "",
        true,
        Vec::new(),
        false,
    ))
    .expect("endingOverlay without playable replays JSON");
    assert!(no_replays["data"].get("replays").is_none());
    assert!(no_replays["data"].get("replayAudio").is_none());
}

#[test]
fn schedule_overlay_message() {
    let settings = ScheduleSettings {
        show_date: true,
        full_names: true,
        bracket_order: Vec::new(),
        bracket_overrides: Vec::new(),
        auto_bracket: false,
        tournament_ids: Vec::new(),
        matches: vec![
            ScheduleMatch {
                time: "19:00".to_owned(),
                date: "Dec 24".to_owned(),
                label: "Opening Match".to_owned(),
                home_team_id: None,
                away_team_id: None,
                home: "Alpha".to_owned(),
                away: "Beta".to_owned(),
                home_score: None,
                away_score: None,
                completed: false,
                winner: ScheduleWinner::None,
            },
            ScheduleMatch {
                time: "20:30".to_owned(),
                date: "Dec 24".to_owned(),
                label: "Final".to_owned(),
                home_team_id: None,
                away_team_id: None,
                home: "Gamma".to_owned(),
                away: "Delta".to_owned(),
                home_score: Some(2),
                away_score: Some(1),
                completed: true,
                winner: ScheduleWinner::Home,
            },
        ],
    };
    let actual = serde_json::to_value(schedule_overlay(&settings)).expect("scheduleOverlay JSON");

    assert_fixture("schedule_overlay.json", &actual);
}

#[test]
fn downtime_overlay_message() {
    let settings = DowntimeSettings::default();
    let actual = serde_json::to_value(downtime_overlay(
        &settings,
        vec!["http://localhost:3001/media/starting/banner.png".to_owned()],
        Vec::new(),
    ))
    .expect("downtimeOverlay JSON");

    assert_fixture("downtime_overlay.json", &actual);
}

#[test]
fn downtime_overlay_carries_per_screen_advert_transition() {
    let mut settings = DowntimeSettings::default();
    settings.starting.advert_transition = fgc_core::AdvertTransition::Cut;
    let actual = serde_json::to_value(downtime_overlay(&settings, Vec::new(), Vec::new()))
        .expect("downtimeOverlay JSON");

    assert_eq!(actual["data"]["starting"]["advertTransition"], "cut");
    assert_eq!(
        actual["data"]["intermission"]["advertTransition"],
        "crossfade"
    );
}

#[test]
fn auto_overlay_allows_no_active_scene() {
    let actual =
        serde_json::to_value(auto_overlay(Vec::new(), None)).expect("empty autoOverlay JSON");

    assert_eq!(
        actual,
        serde_json::json!({ "type": "autoOverlay", "data": { "included": [], "active": null } })
    );
}

#[test]
fn show_hides_overlay() {
    let actual = serde_json::to_value(show(false)).expect("show JSON");

    assert_eq!(
        actual,
        serde_json::json!({ "type": "show", "visible": false })
    );
}
