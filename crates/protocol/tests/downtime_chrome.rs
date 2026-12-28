//! The shared downtime chrome: the optional heading and the sponsor strip.

mod support;

use fgc_core::{AssetId, Sponsor, TournamentId};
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
    assert!(message.data.sponsors.is_empty());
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
fn sponsors_keep_their_order_resolve_logos_and_stop_at_five() {
    let mut state = support::fixture_state();
    state.settings.display.sponsors = vec![
        Sponsor {
            name: "Acme".to_owned(),
            logo: Some(AssetId::from_raw("asset-logo-a")),
        },
        Sponsor {
            name: "Bolts".to_owned(),
            logo: None,
        },
        Sponsor {
            name: "Comet".to_owned(),
            logo: Some(AssetId::from_raw("asset-logo-t")),
        },
        Sponsor {
            name: "Delta".to_owned(),
            logo: None,
        },
        Sponsor {
            name: "Ember".to_owned(),
            logo: None,
        },
        Sponsor {
            name: "Frost".to_owned(),
            logo: None,
        },
    ];

    let message = downtime_chrome(&state, &support::fixture_catalog(), &support::resolver());
    let sponsors = &message.data.sponsors;
    assert_eq!(sponsors.len(), 5);
    assert_eq!(sponsors[0].name, "Acme");
    assert_eq!(
        sponsors[0].logo_url.as_deref(),
        Some(format!("http://127.0.0.1:3001/assets/{}.png", support::hash(0x11)).as_str())
    );
    assert_eq!(sponsors[1].logo_url, None);
    assert_eq!(sponsors[2].name, "Comet");
    assert_eq!(
        sponsors[2].logo_url.as_deref(),
        Some(format!("http://127.0.0.1:3001/assets/{}.png", support::hash(0x12)).as_str())
    );
    assert_eq!(sponsors[4].name, "Ember");
}
