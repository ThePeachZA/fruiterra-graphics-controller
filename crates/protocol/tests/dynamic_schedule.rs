//! Dynamic schedule rows from the match controller, saved matches and tournaments.

mod support;

use fgc_core::{AssetId, MatchId, ScheduleMatch, ScheduleWinner, Team, TeamId, Tournament};
use fgc_protocol::{SCHEDULE_OVERLAY_SECTION, schedule_overlay_for_state};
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

#[test]
fn current_and_saved_matches_win_over_manual_rows_and_resolve_stored_teams() {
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
    assert_eq!(rows.len(), 2);

    assert_eq!(rows[0].home, "Alpha");
    assert_eq!(rows[0].away, "Bravo");
    assert_eq!(rows[0].stage.as_deref(), Some("Grand Final"));
    assert_eq!(rows[0].home_color.as_deref(), Some("#ff0000"));
    assert_eq!(
        rows[0].home_logo.as_deref(),
        Some(format!("http://127.0.0.1:3001/assets/{}.png", support::hash(0x11)).as_str())
    );
    assert_eq!(rows[0].away_logo, None);

    assert_eq!(rows[1].home, "Charlie");
    assert_eq!(rows[1].away, "Alpha");
    assert_eq!(rows[1].time, "19:30");
    assert_eq!(rows[1].date, "Dec 26");
    assert_eq!(rows[1].stage.as_deref(), Some("Upper Final"));
    assert_eq!(rows[1].score_text, "VS");
    assert_eq!(
        rows[1].home_logo.as_deref(),
        Some(format!("http://127.0.0.1:3001/assets/{}.png", support::hash(0x12)).as_str())
    );
}

#[test]
fn tournament_fixtures_fill_rows_when_no_matches_are_loaded() {
    let mut state = support::fixture_state();
    state.teams.push(second_team());
    state.current_match = None;
    state.matches.clear();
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

    assert_eq!(rows[0].home, "Alpha");
    assert_eq!(rows[0].away, "Charlie");
    assert_eq!(rows[0].stage.as_deref(), Some("Semifinals"));
    assert_eq!(rows[0].score_text, "2-1");
    assert_eq!(rows[0].winner, "home");
    assert!(rows[0].completed);
    assert_eq!(rows[0].home_color.as_deref(), Some("#ff0000"));
    assert_eq!(rows[0].away_color.as_deref(), Some("#2266cc"));

    assert_eq!(rows[1].home, "Charlie");
    assert_eq!(rows[1].away, "Bravo");
    assert_eq!(rows[1].stage.as_deref(), Some("Group A"));
    assert_eq!(rows[1].score_text, "VS");
    assert_eq!(rows[1].winner, "none");
    assert!(!rows[1].completed);
}

#[test]
fn manual_rows_resolve_stored_team_names_logos_and_colours() {
    let mut state = support::fixture_state();
    state.current_match = None;
    state.settings.display.schedule.matches = vec![ScheduleMatch {
        time: "20:00".to_owned(),
        date: "Dec 26".to_owned(),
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
}
