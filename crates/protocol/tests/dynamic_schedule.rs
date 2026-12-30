//! Schedule rows from the manual schedule rows or selected tournament brackets.

mod support;

use fgc_core::{
    AssetId, MatchId, ScheduleMatch, ScheduleOverride, ScheduleWinner, Team, TeamId, Tournament,
    TournamentId,
};
use fgc_protocol::{Projector, SCHEDULE_OVERLAY_SECTION, schedule_overlay_for_state};
use serde_json::json;

fn second_team() -> Team {
    Team {
        id: TeamId::from_raw("team-c"),
        name: "Charlie".to_owned(),
        tag: "CHR".to_owned(),
        color: "#2266cc".to_owned(),
        text_color: "#ffffff".to_owned(),
        color_from_logo: false,
        text_color_from_logo: false,
        computed_contrast: false,
        aux_color: "#111111".to_owned(),
        logo: Some(AssetId::from_raw("asset-logo-t")),
        logo_background: true,
        players: Vec::new(),
    }
}

fn bracket_tournament(id: &str, name: &str, matches: Vec<serde_json::Value>) -> Tournament {
    serde_json::from_value(json!({
        "id": id,
        "name": name,
        "winners": [{ "name": "Semifinals", "matches": matches }],
        "groups": [],
        "groupMatches": []
    }))
    .expect("tournament fixture")
}

fn auto(state: &mut fgc_core::AppState) {
    state.settings.display.schedule.auto_bracket = true;
}

#[test]
fn manual_mode_never_pulls_the_current_or_saved_matches() {
    let mut state = support::fixture_state();
    state.teams.push(second_team());
    let mut saved = support::minimal_match();
    saved.id = MatchId::from_raw("match-saved");
    saved.title = "Upper Final".to_owned();
    saved.scheduled_at = Some("2026-12-26T19:30".to_owned());
    saved.team_a = Some(TeamId::from_raw("team-c"));
    saved.team_b = Some(TeamId::from_raw("team-a"));
    state.matches.push(saved);
    state.settings.display.schedule.matches.push(ScheduleMatch {
        time: "21:00".to_owned(),
        date: "Dec 26".to_owned(),
        home: "Manual Home".to_owned(),
        away: "Manual Away".to_owned(),
        winner: ScheduleWinner::None,
        ..ScheduleMatch::default()
    });

    let message =
        schedule_overlay_for_state(&state, &support::fixture_catalog(), &support::resolver());
    assert_eq!(message.kind, SCHEDULE_OVERLAY_SECTION);
    let rows = &message.data.matches;
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].time, "21:00");
    assert_eq!(rows[0].date, "Dec 26");
    assert_eq!(rows[0].home, "Manual Home");
    assert_eq!(rows[0].away, "Manual Away");
}

#[test]
fn auto_mode_uses_selected_tournaments_upcoming_first_and_ignores_manual_rows() {
    let mut state = support::fixture_state();
    state.teams.push(second_team());
    auto(&mut state);
    state.settings.display.schedule.matches.push(ScheduleMatch {
        time: "21:00".to_owned(),
        home: "Manual Home".to_owned(),
        away: "Manual Away".to_owned(),
        ..ScheduleMatch::default()
    });
    let tournament: Tournament = serde_json::from_value(json!({
        "id": "tournament-1",
        "name": "Cup",
        "winners": [
            {
                "name": "Semifinals",
                "matches": [
                    {
                        "id": "fixture-1",
                        "slot1": "team-a",
                        "slot2": "team-c",
                        "score1": 2,
                        "score2": 1,
                        "status": "completed",
                        "winner": "team-a"
                    }
                ]
            }
        ],
        "groups": [{ "id": "group-a", "name": "Group A" }],
        "groupMatches": [
            {
                "id": "group-fixture-1",
                "group": "group-a",
                "team1": "team-c",
                "team2": "team-b"
            }
        ]
    }))
    .expect("tournament fixture");
    state.tournaments.push(tournament);

    let message =
        schedule_overlay_for_state(&state, &support::fixture_catalog(), &support::resolver());
    let rows = &message.data.matches;
    assert_eq!(rows.len(), 2);

    assert_eq!(rows[0].home, "Charlie");
    assert_eq!(rows[0].away, "Bravo");
    assert_eq!(rows[0].stage.as_deref(), Some("Group A"));
    assert_eq!(rows[0].score_text, "VS");
    assert_eq!(rows[0].winner, "none");
    assert!(!rows[0].completed);

    assert_eq!(rows[1].home, "Alpha");
    assert_eq!(rows[1].away, "Charlie");
    assert_eq!(rows[1].stage.as_deref(), Some("Semifinals"));
    assert_eq!(rows[1].score_text, "2-1");
    assert_eq!(rows[1].winner, "home");
    assert!(rows[1].completed);
    assert_eq!(rows[1].home_color.as_deref(), Some("#ff0000"));
    assert_eq!(rows[1].away_color.as_deref(), Some("#2266cc"));
}

#[test]
fn auto_mode_reads_only_the_selected_tournaments() {
    let mut state = support::fixture_state();
    state.current_match = None;
    state.matches.clear();
    auto(&mut state);
    state.settings.display.schedule.tournament_ids = vec![TournamentId::from_raw("tournament-b")];
    state.tournaments.push(bracket_tournament(
        "tournament-a",
        "Cup A",
        vec![json!({ "id": "fixture-a", "slot1": "team-a", "slot2": "team-b" })],
    ));
    state.tournaments.push(bracket_tournament(
        "tournament-b",
        "Cup B",
        vec![json!({ "id": "fixture-b", "slot1": "team-b", "slot2": "team-a" })],
    ));

    let message =
        schedule_overlay_for_state(&state, &support::fixture_catalog(), &support::resolver());
    let rows = &message.data.matches;
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].home, "Bravo");
    assert_eq!(rows[0].away, "Alpha");
}

#[test]
fn auto_mode_does_not_fall_back_to_manual_rows() {
    let mut state = support::fixture_state();
    state.current_match = None;
    state.matches.clear();
    auto(&mut state);
    state.settings.display.schedule.matches.push(ScheduleMatch {
        time: "21:00".to_owned(),
        home: "Manual Home".to_owned(),
        away: "Manual Away".to_owned(),
        ..ScheduleMatch::default()
    });

    let message =
        schedule_overlay_for_state(&state, &support::fixture_catalog(), &support::resolver());
    assert!(message.data.matches.is_empty());
}

#[test]
fn bracket_fixture_row_carries_round_name_in_round_label() {
    let mut state = support::fixture_state();
    state.current_match = None;
    state.matches.clear();
    auto(&mut state);
    state.tournaments.push(bracket_tournament(
        "tournament-1",
        "Cup",
        vec![json!({ "id": "fixture-1", "slot1": "team-a", "slot2": "team-b" })],
    ));

    let message =
        schedule_overlay_for_state(&state, &support::fixture_catalog(), &support::resolver());
    let rows = &message.data.matches;
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].stage.as_deref(), Some("Semifinals"));
    assert_eq!(rows[0].round_label.as_deref(), Some("Semifinals"));
}

#[test]
fn group_fixture_row_carries_group_name_in_round_label() {
    let mut state = support::fixture_state();
    state.current_match = None;
    state.matches.clear();
    auto(&mut state);
    let tournament: Tournament = serde_json::from_value(json!({
        "id": "tournament-1",
        "name": "Cup",
        "winners": [],
        "groups": [{ "id": "group-a", "name": "Group A" }],
        "groupMatches": [
            {
                "id": "group-fixture-1",
                "group": "group-a",
                "team1": "team-a",
                "team2": "team-b"
            }
        ]
    }))
    .expect("tournament fixture");
    state.tournaments.push(tournament);

    let message =
        schedule_overlay_for_state(&state, &support::fixture_catalog(), &support::resolver());
    let rows = &message.data.matches;
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].stage.as_deref(), Some("Group A"));
    assert_eq!(rows[0].round_label.as_deref(), Some("Group A"));
}

#[test]
fn manual_rows_omit_round_label_key() {
    let mut state = support::fixture_state();
    state.current_match = None;
    state.settings.display.schedule.matches = vec![ScheduleMatch {
        time: "20:00".to_owned(),
        home: "Alpha".to_owned(),
        away: "Bravo".to_owned(),
        ..ScheduleMatch::default()
    }];

    let message =
        schedule_overlay_for_state(&state, &support::fixture_catalog(), &support::resolver());
    assert_eq!(message.data.matches[0].round_label, None);
    let value = serde_json::to_value(&message).expect("scheduleOverlay JSON");
    let rows = value["data"]["matches"].as_array().expect("matches array");
    assert!(!rows.is_empty());
    for row in rows {
        assert!(
            row.get("roundLabel").is_none(),
            "match row must not serialise roundLabel: {row}"
        );
    }
}

#[test]
fn manual_row_label_projects_as_stage_without_round_label() {
    let mut state = support::fixture_state();
    state.current_match = None;
    state.settings.display.schedule.matches = vec![ScheduleMatch {
        time: "20:00".to_owned(),
        label: "  Grand Final  ".to_owned(),
        home: "Alpha".to_owned(),
        away: "Bravo".to_owned(),
        ..ScheduleMatch::default()
    }];

    let message =
        schedule_overlay_for_state(&state, &support::fixture_catalog(), &support::resolver());
    assert_eq!(
        message.data.matches[0].stage.as_deref(),
        Some("Grand Final")
    );
    assert_eq!(message.data.matches[0].round_label, None);
    let value = serde_json::to_value(&message).expect("scheduleOverlay JSON");
    assert_eq!(value["data"]["matches"][0]["stage"], "Grand Final");
    assert!(value["data"]["matches"][0].get("roundLabel").is_none());
}

#[test]
fn manual_rows_resolve_stored_team_names_logos_and_colours() {
    let mut state = support::fixture_state();
    state.current_match = None;
    state.settings.display.schedule.matches = vec![ScheduleMatch {
        time: "20:00".to_owned(),
        date: "Dec 26".to_owned(),
        label: String::new(),
        home_team_id: Some(TeamId::from_raw("team-a")),
        away_team_id: Some(TeamId::from_raw("team-b")),
        home: "Fallback".to_owned(),
        away: "Fallback".to_owned(),
        winner: ScheduleWinner::Away,
        completed: true,
        home_score: Some(0),
        away_score: Some(3),
    }];

    let message =
        schedule_overlay_for_state(&state, &support::fixture_catalog(), &support::resolver());
    let rows = &message.data.matches;
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].home, "Alpha");
    assert_eq!(rows[0].away, "Bravo");
    assert_eq!(rows[0].home_color.as_deref(), Some("#ff0000"));
    assert_eq!(rows[0].away_color.as_deref(), Some("#00ff00"));
    assert_eq!(
        rows[0].home_logo.as_deref(),
        Some(format!("http://127.0.0.1:3001/assets/{}.png", support::hash(0x11)).as_str())
    );
    assert_eq!(rows[0].score_text, "0-3");
    assert_eq!(rows[0].winner, "away");
    assert_eq!(rows[0].home_abbr.as_deref(), Some("ALP"));
    assert_eq!(rows[0].away_abbr.as_deref(), Some("BRV"));
}

#[test]
fn manual_row_without_library_team_has_no_abbreviation() {
    let mut state = support::fixture_state();
    state.current_match = None;
    state.matches.clear();
    state.settings.display.schedule.matches = vec![ScheduleMatch {
        time: "18:00".to_owned(),
        date: "Dec 27".to_owned(),
        home: "Typed Home".to_owned(),
        away: "Typed Away".to_owned(),
        ..ScheduleMatch::default()
    }];

    let message =
        schedule_overlay_for_state(&state, &support::fixture_catalog(), &support::resolver());
    let rows = &message.data.matches;
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].home, "Typed Home");
    assert_eq!(rows[0].away, "Typed Away");
    assert_eq!(rows[0].home_abbr, None);
    assert_eq!(rows[0].away_abbr, None);
    assert!(message.data.full_names);
}

#[test]
fn bracket_override_sets_row_time_and_date() {
    let mut state = support::fixture_state();
    state.current_match = None;
    state.matches.clear();
    auto(&mut state);
    state.tournaments.push(bracket_tournament(
        "tournament-1",
        "Cup",
        vec![json!({ "id": "fixture-1", "slot1": "team-a", "slot2": "team-b" })],
    ));
    state.settings.display.schedule.bracket_overrides = vec![ScheduleOverride {
        match_id: MatchId::from_raw("fixture-1"),
        time: "19:30".to_owned(),
        date: "Dec 26".to_owned(),
        hidden: false,
    }];

    let message =
        schedule_overlay_for_state(&state, &support::fixture_catalog(), &support::resolver());
    let rows = &message.data.matches;
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].time, "19:30");
    assert_eq!(rows[0].date, "Dec 26");
    assert_eq!(rows[0].home_abbr.as_deref(), Some("ALP"));
    assert_eq!(rows[0].away_abbr.as_deref(), Some("BRV"));
}

#[test]
fn hidden_bracket_override_skips_fixture() {
    let mut state = support::fixture_state();
    state.current_match = None;
    state.matches.clear();
    auto(&mut state);
    state.tournaments.push(bracket_tournament(
        "tournament-1",
        "Cup",
        vec![json!({ "id": "fixture-1", "slot1": "team-a", "slot2": "team-b" })],
    ));
    state.settings.display.schedule.bracket_overrides = vec![ScheduleOverride {
        match_id: MatchId::from_raw("fixture-1"),
        hidden: true,
        ..ScheduleOverride::default()
    }];

    let message =
        schedule_overlay_for_state(&state, &support::fixture_catalog(), &support::resolver());
    assert!(message.data.matches.is_empty());
}

#[test]
fn bracket_order_reorders_bracket_fixtures() {
    let mut state = support::fixture_state();
    state.teams.push(second_team());
    state.current_match = None;
    state.matches.clear();
    auto(&mut state);
    state.tournaments.push(bracket_tournament(
        "tournament-1",
        "Cup",
        vec![
            json!({ "id": "fixture-1", "slot1": "team-a", "slot2": "team-b" }),
            json!({ "id": "fixture-2", "slot1": "team-c", "slot2": "team-a" }),
        ],
    ));
    state.settings.display.schedule.bracket_order = vec![
        MatchId::from_raw("fixture-2"),
        MatchId::from_raw("fixture-1"),
    ];

    let message =
        schedule_overlay_for_state(&state, &support::fixture_catalog(), &support::resolver());
    let rows = &message.data.matches;
    assert_eq!(rows.len(), 2);
    assert_eq!(rows[0].home, "Charlie");
    assert_eq!(rows[1].home, "Alpha");
}

#[test]
fn schedule_overlay_has_null_tournament_logo_when_unset() {
    let mut state = support::fixture_state();
    state.settings.display.tournament_logo = None;

    let message =
        schedule_overlay_for_state(&state, &support::fixture_catalog(), &support::resolver());
    assert_eq!(message.data.tournament_logo_url, None);
}

#[test]
fn schedule_overlay_resolves_configured_tournament_logo() {
    let state = support::fixture_state();

    let message =
        schedule_overlay_for_state(&state, &support::fixture_catalog(), &support::resolver());
    assert_eq!(
        message.data.tournament_logo_url.as_deref(),
        Some(format!("http://127.0.0.1:3001/assets/{}.png", support::hash(0x12)).as_str())
    );
}

#[test]
fn schedule_overlay_watermark_falls_back_like_scoreboard() {
    let state = support::fixture_state();
    let catalog = support::fixture_catalog();
    let resolver = support::resolver();
    let projector = Projector::new(&state, &catalog, &resolver);
    let scoreboard = projector.scoreboard(state.current_match.as_ref().expect("fixture match"));

    let message = schedule_overlay_for_state(&state, &catalog, &resolver);
    let expected = format!("http://127.0.0.1:3001/assets/{}.png", support::hash(0x13));
    assert_eq!(
        message.data.watermark_logo_url.as_deref(),
        Some(expected.as_str())
    );
    assert_eq!(
        message.data.watermark_logo_url,
        scoreboard.watermark_logo_url
    );
}
