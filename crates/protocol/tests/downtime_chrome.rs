//! The shared downtime chrome heading.

mod support;

use fgc_core::TournamentId;
use fgc_protocol::{DOWNTIME_CHROME_SECTION, downtime_chrome};
use serde_json::json;

fn tournament(id: &str, name: &str) -> fgc_core::Tournament {
    serde_json::from_value(json!({
        "id": id,
        "name": name
    }))
    .expect("tournament fixture")
}

#[test]
fn the_chrome_starts_empty() {
    let state = support::fixture_state();
    let message = downtime_chrome(&state, &support::fixture_catalog(), &support::resolver());

    assert_eq!(message.kind, DOWNTIME_CHROME_SECTION);
    assert_eq!(message.data.heading, None);
    let value = serde_json::to_value(&message).expect("chrome JSON");
    assert!(
        value["data"].get("sponsors").is_none(),
        "sponsor strip must be gone from chrome: {value}"
    );
}

#[test]
fn the_heading_appears_only_when_the_switch_is_on() {
    let mut state = support::fixture_state();
    state
        .tournaments
        .push(tournament("tournament-1", "Fruiterra Cup"));
    state.settings.display.heading_tournament_id = Some(TournamentId::from_raw("tournament-1"));

    let off = downtime_chrome(&state, &support::fixture_catalog(), &support::resolver());
    assert_eq!(off.data.heading, None);

    state.settings.display.use_tournament_heading = true;
    let on = downtime_chrome(&state, &support::fixture_catalog(), &support::resolver());
    assert_eq!(on.data.heading.as_deref(), Some("Fruiterra Cup"));
}

#[test]
fn a_missing_tournament_leaves_the_heading_empty() {
    let mut state = support::fixture_state();
    state.settings.display.use_tournament_heading = true;
    state.settings.display.heading_tournament_id = Some(TournamentId::from_raw("tournament-gone"));

    let message = downtime_chrome(&state, &support::fixture_catalog(), &support::resolver());
    assert_eq!(message.data.heading, None);
}

#[test]
fn auto_mode_with_one_selected_tournament_follows_that_tournament() {
    let mut state = support::fixture_state();
    state
        .tournaments
        .push(tournament("tournament-1", "Fruiterra Cup"));
    state
        .tournaments
        .push(tournament("tournament-2", "Winter Series"));
    state.settings.display.use_tournament_heading = true;
    state.settings.display.schedule.auto_bracket = true;
    state
        .settings
        .display
        .schedule
        .tournament_ids
        .push(TournamentId::from_raw("tournament-2"));
    state.settings.display.heading_custom_text = "Ignored custom".to_owned();

    let message = downtime_chrome(&state, &support::fixture_catalog(), &support::resolver());
    assert_eq!(message.data.heading.as_deref(), Some("Winter Series"));
}

#[test]
fn auto_mode_with_multiple_tournaments_uses_custom_text_then_picked_tournament() {
    let mut state = support::fixture_state();
    state
        .tournaments
        .push(tournament("tournament-1", "Fruiterra Cup"));
    state
        .tournaments
        .push(tournament("tournament-2", "Winter Series"));
    state.settings.display.use_tournament_heading = true;
    state.settings.display.schedule.auto_bracket = true;
    state.settings.display.schedule.tournament_ids.extend([
        TournamentId::from_raw("tournament-1"),
        TournamentId::from_raw("tournament-2"),
    ]);

    let all = downtime_chrome(&state, &support::fixture_catalog(), &support::resolver());
    assert_eq!(all.data.heading.as_deref(), Some("Fruiterra Cup"));

    state.settings.display.heading_tournament_id = Some(TournamentId::from_raw("tournament-2"));
    let picked = downtime_chrome(&state, &support::fixture_catalog(), &support::resolver());
    assert_eq!(picked.data.heading.as_deref(), Some("Winter Series"));

    state.settings.display.heading_custom_text = "Fruiterra Finals".to_owned();
    let custom = downtime_chrome(&state, &support::fixture_catalog(), &support::resolver());
    assert_eq!(custom.data.heading.as_deref(), Some("Fruiterra Finals"));
}
