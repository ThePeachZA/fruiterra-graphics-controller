//! Match Controller destination: the tabs that drive the live overlays.
//!
//! All persistent edits go through [`AppStore`], which validates and reprojects
//! them. Timer run state is deliberately ephemeral and owned above this view
//! (see [`crate::timer`]), so visiting another destination neither stops the
//! clock nor resets it; the persisted timer settings stay in
//! `AppState::settings`.

use std::collections::BTreeMap;

use dioxus::prelude::*;
use fgc_core::{
    AssetCategory, Match, MatchStatus, PlayerId, Scoring, Side, Talent, TalentId, TalentType, Team,
    TeamId, TeamSide, TournamentId, empty_hero_bans, team_record as core_team_record,
};
use fgc_protocol::AssetCatalog;
use fgc_server::ServerStatus;

use crate::components::asset_picker::AssetPicker;
use crate::components::button::{Button, ButtonSize, ButtonVariant};
use crate::components::input::Input;
use crate::components::switch::Switch;
use crate::components::{CollapsiblePanel, Disclosure, Panel, ToggleRow};
use crate::state::AppStore;
use crate::timer::{TimerController, broadcast_tick};

/// The Match Controller tabs, in display order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum MatchTab {
    /// Teams, title, format, status, sides and scores.
    Setup,
    /// Map slots, scores and hero bans in one place.
    Maps,
    /// Caster, panel and interview assignments.
    Talent,
    /// Alphabetical map pool for the map-pool overlay.
    MapPool,
    /// Overlay-facing match behaviour.
    Config,
}

impl MatchTab {
    const ALL: [Self; 5] = [
        Self::Setup,
        Self::Maps,
        Self::Talent,
        Self::MapPool,
        Self::Config,
    ];

    const fn label(self) -> &'static str {
        match self {
            Self::Setup => "Match",
            Self::Maps => "Maps & Bans",
            Self::Talent => "Talent",
            Self::MapPool => "Map Pool",
            Self::Config => "Config",
        }
    }
}

/// The current match controller.
#[component]
pub fn MatchControllerView() -> Element {
    let store = use_context::<AppStore>();
    let state = store.state();
    let server = store.server();
    let match_state = state.read().current_match.clone();
    let status = server.status();
    let running = matches!(status, ServerStatus::Running { .. });
    let mut tab = use_signal(|| MatchTab::Setup);
    let timer = use_context::<TimerController>();

    use_effect(move || {
        let settings = state.read().settings.timer.clone();
        let current = (timer.state)();
        if !current.running {
            broadcast_tick(&store, &settings, current.total_seconds);
        }
    });

    let Some(match_state) = match_state else {
        return rsx! {
            div { class: "fgc-view",
                Panel {
                    title: "No current match".to_owned(),
                    description: "Create a match to start preparing the overlays.".to_owned(),
                    div { class: "fgc-empty",
                        p { "The match controller edits one current match at a time." }
                    }
                    div { class: "fgc-actions",
                        Button {
                            variant: ButtonVariant::Primary,
                            onclick: move |_| store.create_match(),
                            "Create match"
                        }
                    }
                }
            }
        };
    };

    let teams = state.read().teams.clone();
    let talents = state.read().talents.clone();

    rsx! {
        div { class: "fgc-view fgc-match",
            div { class: "fgc-match__toolbar",
                div { class: "fgc-match__identity",
                    p { class: "fgc-match__title",
                        if match_state.title.is_empty() {
                            "Untitled match"
                        } else {
                            "{match_state.title}"
                        }
                    }
                    p { class: "fgc-match__subtitle",
                        if match_state.subtitle.is_empty() {
                            "No subtitle"
                        } else {
                            "{match_state.subtitle}"
                        }
                    }
                }
                div { class: "fgc-actions",
                    Button {
                        variant: ButtonVariant::Primary,
                        size: ButtonSize::Sm,
                        disabled: !running,
                        onclick: move |_| store.force_update(),
                        "Force update"
                    }
                    Button {
                        variant: ButtonVariant::Destructive,
                        size: ButtonSize::Sm,
                        onclick: move |_| store.create_match(),
                        "New match"
                    }
                }
            }

            div { class: "fgc-tabs fgc-match__tabs",
                for item in MatchTab::ALL {
                    button {
                        key: "{item.label()}",
                        r#type: "button",
                        aria_pressed: tab() == item,
                        class: if tab() == item {
                            "fgc-tab fgc-tab--active"
                        } else {
                            "fgc-tab"
                        },
                        onclick: move |_| tab.set(item),
                        "{item.label()}"
                    }
                }
            }

            match tab() {
                MatchTab::Setup => rsx! {
                    MatchSetupTab { match_state: match_state.clone(), teams }
                },
                MatchTab::Maps => rsx! {
                    MapSelectionTab { match_state: match_state.clone(), teams: teams.clone() }
                },
                MatchTab::Talent => rsx! {
                    TalentTab { match_state: match_state.clone(), talents, teams }
                },
                MatchTab::MapPool => rsx! {
                    MapPoolTab { match_state: match_state.clone() }
                },
                MatchTab::Config => rsx! {
                    ConfigTab { match_state: match_state.clone() }
                },
            }
        }
    }
}

/// Match identity, teams, format, sides and scores.
#[component]
fn MatchSetupTab(match_state: Match, teams: Vec<Team>) -> Element {
    let store = use_context::<AppStore>();
    let state = store.state();
    let saved_matches = state.read().matches.clone();
    let tournaments = state.read().tournaments.clone();
    let (score_a, score_b) = fgc_protocol::scores(&match_state);
    let manual = matches!(match_state.scoring, Scoring::Manual { .. });
    let (manual_a, manual_b) = match &match_state.scoring {
        Scoring::Manual { a, b } => (*a, *b),
        Scoring::Derived => (score_a, score_b),
    };
    let team_a = match_state
        .team_a
        .as_ref()
        .and_then(|id| teams.iter().find(|team| &team.id == id))
        .cloned();
    let team_b = match_state
        .team_b
        .as_ref()
        .and_then(|id| teams.iter().find(|team| &team.id == id))
        .cloned();
    let tournament_value = match_state
        .tournament_id
        .as_ref()
        .map_or_else(String::new, |id| id.as_str().to_owned());
    let selected_tournament = match_state
        .tournament_id
        .as_ref()
        .and_then(|id| tournaments.iter().find(|tournament| &tournament.id == id));
    let auto_record = |team: Option<&Team>| -> String {
        selected_tournament
            .and_then(|tournament| team.and_then(|team| core_team_record(tournament, &team.id)))
            .unwrap_or_else(|| "0-0".to_owned())
    };
    let record_a_auto = auto_record(team_a.as_ref());
    let record_b_auto = auto_record(team_b.as_ref());
    let record_a_value = match_state.team_a_record.clone().unwrap_or_default();
    let record_b_value = match_state.team_b_record.clone().unwrap_or_default();
    let has_manual_record = [&record_a_value, &record_b_value]
        .iter()
        .any(|value| !value.trim().is_empty());
    let record_note = match selected_tournament {
        Some(tournament) if !has_manual_record => {
            format!(
                "From {} — placeholders show group win-loss where played, otherwise seed. Clear a record to use it.",
                tournament.name
            )
        }
        Some(_) => "Manual records override the selected tournament.".to_owned(),
        None => {
            "Optional. Choose a tournament to fill records from its standings or seed.".to_owned()
        }
    };
    let team_a_tag = team_a
        .as_ref()
        .map_or_else(|| "Team A".to_owned(), |team| team.tag.clone());
    let team_b_tag = team_b
        .as_ref()
        .map_or_else(|| "Team B".to_owned(), |team| team.tag.clone());
    let team_a_value = match_state
        .team_a
        .as_ref()
        .map_or_else(String::new, |id| id.as_str().to_owned());
    let team_b_value = match_state
        .team_b
        .as_ref()
        .map_or_else(String::new, |id| id.as_str().to_owned());

    rsx! {
        div { class: "fgc-match-setup",
            div { class: "fgc-match-setup__column",
                Panel {
                    title: "Match info".to_owned(),
                    div { class: "fgc-form-row",
                        label { class: "fgc-field",
                            span { class: "fgc-field__label", "Title" }
                            Input {
                                value: "{match_state.title}",
                                placeholder: "e.g. Grand Finals",
                                oninput: move |event: FormEvent| store.update_match(|current| current.title = event.value()),
                            }
                        }
                        label { class: "fgc-field",
                            span { class: "fgc-field__label", "Subtitle" }
                            Input {
                                value: "{match_state.subtitle}",
                                placeholder: "e.g. Week 4",
                                oninput: move |event: FormEvent| store.update_match(|current| current.subtitle = event.value()),
                            }
                        }
                        label { class: "fgc-field",
                            span { class: "fgc-field__label", "Scheduled start" }
                            Input {
                                r#type: "datetime-local",
                                value: "{match_state.scheduled_at.clone().unwrap_or_default()}",
                                aria_label: "Scheduled start",
                                oninput: move |event: FormEvent| {
                                    store.set_match_scheduled_at(event.value());
                                },
                            }
                        }
                        label { class: "fgc-field",
                            span { class: "fgc-field__label", "Format" }
                            select {
                                class: "fgc-native-select",
                                value: "{match_state.first_to}",
                                onchange: move |event| {
                                    if let Ok(value) = event.value().parse::<u8>() {
                                        store.set_match_first_to(value);
                                    }
                                },
                                for value in 1..=4u8 {
                                    option {
                                        value: "{value}",
                                        selected: value == match_state.first_to,
                                        "First to {value}"
                                    }
                                }
                            }
                        }
                        label { class: "fgc-field",
                            span { class: "fgc-field__label", "Status" }
                            select {
                                class: "fgc-native-select",
                                value: match match_state.status {
                                    MatchStatus::Pre => "pre",
                                    MatchStatus::Live => "live",
                                    MatchStatus::Post => "post",
                                },
                                onchange: move |event| {
                                    let status = match event.value().as_str() {
                                        "live" => MatchStatus::Live,
                                        "post" => MatchStatus::Post,
                                        _ => MatchStatus::Pre,
                                    };
                                    store.set_match_status(status);
                                },
                                option { value: "pre", "Upcoming" }
                                option { value: "live", "Live" }
                                option { value: "post", "Complete" }
                            }
                        }
                        label { class: "fgc-field",
                            span { class: "fgc-field__label", "Side indicator" }
                            select {
                                class: "fgc-native-select",
                                value: "{match_state.side.as_u8()}",
                                onchange: move |event| {
                                    let side = match event.value().as_str() {
                                        "1" => Side::HomeAttacks,
                                        "2" => Side::HomeDefends,
                                        _ => Side::Neutral,
                                    };
                                    store.set_match_side(side);
                                },
                                option { value: "0", "Neutral" }
                                option { value: "1", "Attack / Defend" }
                                option { value: "2", "Defend / Attack" }
                            }
                        }
                    }
                }

                Panel {
                    title: "Teams".to_owned(),
                    label { class: "fgc-field",
                        span { class: "fgc-field__label", "Tournament" }
                        select {
                            class: "fgc-native-select",
                            value: "{tournament_value}",
                            onchange: move |event| {
                                let value = event.value();
                                store.update_match(|current| {
                                    current.tournament_id = if value.is_empty() {
                                        None
                                    } else {
                                        Some(TournamentId::from_raw(value))
                                    };
                                });
                            },
                            option { value: "", "No tournament" }
                            for tournament in tournaments.iter() {
                                option {
                                    key: "{tournament.id}",
                                    value: "{tournament.id}",
                                    selected: tournament.id.as_str() == tournament_value.as_str(),
                                    "{tournament.name}"
                                }
                            }
                        }
                    }
                    p { class: "fgc-note", "{record_note}" }
                    div { class: "fgc-match-teams",
                        label { class: "fgc-field",
                            span { class: "fgc-field__label", "Team A" }
                            select {
                                class: "fgc-native-select",
                                value: "{team_a_value}",
                                onchange: move |event| {
                                    let value = event.value();
                                    store.set_match_team(
                                        TeamSide::A,
                                        if value.is_empty() { None } else { Some(TeamId::from_raw(value)) },
                                    );
                                },
                                option { value: "", "Select team" }
                                for team in teams.iter() {
                                    option {
                                        key: "{team.id}",
                                        value: "{team.id}",
                                        selected: team.id.as_str() == team_a_value.as_str(),
                                        "{team.tag} — {team.name}"
                                    }
                                }
                            }
                        }
                        label { class: "fgc-field",
                            span { class: "fgc-field__label", "Team A record" }
                            Input {
                                value: "{record_a_value}",
                                placeholder: "{record_a_auto}",
                                maxlength: "24",
                                aria_label: "Team A record",
                                oninput: move |event: FormEvent| {
                                    let value = event.value();
                                    store.update_match(move |current| {
                                        current.team_a_record = (!value.trim().is_empty()).then_some(value);
                                    });
                                },
                            }
                        }
                        div { class: "fgc-match-teams__swap",
                            span { "VS" }
                            Switch {
                                checked: match_state.swap_sides,
                                aria_label: "Swap sides",
                                on_checked_change: move |checked| {
                                    store.update_match(|current| current.swap_sides = checked);
                                },
                            }
                            span { class: "fgc-note", "Swap sides" }
                        }
                        label { class: "fgc-field",
                            span { class: "fgc-field__label", "Team B" }
                            select {
                                class: "fgc-native-select",
                                value: "{team_b_value}",
                                onchange: move |event| {
                                    let value = event.value();
                                    store.set_match_team(
                                        TeamSide::B,
                                        if value.is_empty() { None } else { Some(TeamId::from_raw(value)) },
                                    );
                                },
                                option { value: "", "Select team" }
                                for team in teams.iter() {
                                    option {
                                        key: "{team.id}",
                                        value: "{team.id}",
                                        selected: team.id.as_str() == team_b_value.as_str(),
                                        "{team.tag} — {team.name}"
                                    }
                                }
                            }
                        }
                        label { class: "fgc-field",
                            span { class: "fgc-field__label", "Team B record" }
                            Input {
                                value: "{record_b_value}",
                                placeholder: "{record_b_auto}",
                                maxlength: "24",
                                aria_label: "Team B record",
                                oninput: move |event: FormEvent| {
                                    let value = event.value();
                                    store.update_match(move |current| {
                                        current.team_b_record = (!value.trim().is_empty()).then_some(value);
                                    });
                                },
                            }
                        }
                    }
                }
            }
            div { class: "fgc-match-setup__column",
                Panel {
                    title: "Score".to_owned(),
                    div { class: "fgc-match-score",
                        div { class: "fgc-match-score__team",
                            span { class: "fgc-match-score__tag", "{team_a_tag}" }
                            span { class: "fgc-match-score__value", "{score_a}" }
                        }
                        span { class: "fgc-match-score__dash", "–" }
                        div { class: "fgc-match-score__team",
                            span { class: "fgc-match-score__tag", "{team_b_tag}" }
                            span { class: "fgc-match-score__value", "{score_b}" }
                        }
                    }
                    p { class: "fgc-note",
                        if manual {
                            "Manual score override."
                        } else {
                            "Derived from completed map wins; draws are ignored."
                        }
                    }
                    div { class: "fgc-toggle-row",
                        div { class: "fgc-toggle-row__text",
                            p { class: "fgc-toggle-row__title", "Manual score override" }
                            p { class: "fgc-toggle-row__hint", "Enter the match score directly." }
                        }
                        Switch {
                            checked: manual,
                            aria_label: "Manual score override",
                            on_checked_change: move |checked| store.set_manual_scoring(checked),
                        }
                    }
                    if manual {
                        div { class: "fgc-form-row",
                            label { class: "fgc-field",
                                span { class: "fgc-field__label", "{team_a_tag}" }
                                Input {
                                    r#type: "number",
                                    value: "{manual_a}",
                                    oninput: move |event: FormEvent| {
                                        store.set_manual_score(TeamSide::A, parse_score(&event.value()));
                                    },
                                }
                            }
                            label { class: "fgc-field",
                                span { class: "fgc-field__label", "{team_b_tag}" }
                                Input {
                                    r#type: "number",
                                    value: "{manual_b}",
                                    oninput: move |event: FormEvent| {
                                        store.set_manual_score(TeamSide::B, parse_score(&event.value()));
                                    },
                                }
                            }
                        }
                    }
                }

                MatchLibraryPanel { saved: saved_matches, teams }
            }
        }
    }
}

/// Saved matches with their map pools, ready to load or move to another
/// machine. The current match stays live while this list is used.
#[component]
fn MatchLibraryPanel(saved: Vec<Match>, teams: Vec<Team>) -> Element {
    let store = use_context::<AppStore>();

    rsx! {
        CollapsiblePanel {
            title: format!("Match library ({})", saved.len()),
            description: "Save a snapshot of the current match, load one here, or export the whole library.".to_owned(),
            div { class: "fgc-match-library",
                div { class: "fgc-actions",
                    Button {
                        variant: ButtonVariant::Primary,
                        size: ButtonSize::Sm,
                        onclick: move |_| store.save_current_match(),
                        "Save current"
                    }
                    Button {
                        variant: ButtonVariant::Outline,
                        size: ButtonSize::Sm,
                        onclick: move |_| store.export_matches(),
                        "Export…"
                    }
                    Button {
                        variant: ButtonVariant::Outline,
                        size: ButtonSize::Sm,
                        onclick: move |_| store.import_matches(),
                        "Import…"
                    }
                }
                Disclosure {
                    id: "fgc-match-library-list",
                    title: format!("Saved matches ({})", saved.len()),
                    if saved.is_empty() {
                            p { class: "fgc-note", "No saved matches yet. Use Save current to add one." }
                        } else {
                            div { class: "fgc-match-library__list",
                                for entry in saved.iter() {
                                    div { class: "fgc-match-library__item", key: "{entry.id}",
                                        div { class: "fgc-match-library__info",
                                            p { class: "fgc-match-library__title",
                                                if entry.title.trim().is_empty() {
                                                    "Untitled match"
                                                } else {
                                                    "{entry.title}"
                                                }
                                            }
                                            p { class: "fgc-match-library__meta",
                                                "{saved_match_teams(entry, &teams)}"
                                                if let Some(scheduled) = &entry.scheduled_at {
                                                    " · {scheduled}"
                                                }
                                            }
                                        }
                                        div { class: "fgc-match-library__actions",
                                            Button {
                                                variant: ButtonVariant::Ghost,
                                                size: ButtonSize::Sm,
                                                onclick: {
                                                    let id = entry.id.clone();
                                                    move |_| store.load_saved_match(id.clone())
                                                },
                                                "Load"
                                            }
                                            Button {
                                                variant: ButtonVariant::Ghost,
                                                size: ButtonSize::Sm,
                                                onclick: {
                                                    let id = entry.id.clone();
                                                    move |_| store.delete_saved_match(id.clone())
                                                },
                                                "Delete"
                                            }
                                        }
                                    }
                                }
                            }
                        }
                        p { class: "fgc-note",
                            "Map pools travel with each match. Import adds new matches without replacing teams, talent or assets."
                        }
                }
            }
        }
    }
}

fn saved_match_teams(entry: &Match, teams: &[Team]) -> String {
    let tag = |id: &Option<TeamId>| -> String {
        id.as_ref()
            .and_then(|id| teams.iter().find(|team| &team.id == id))
            .map_or_else(|| "TBD".to_owned(), |team| team.tag.clone())
    };
    format!("{} vs {}", tag(&entry.team_a), tag(&entry.team_b))
}

/// Full name of the team selected for a side, with a stable label when it is unset.
fn selected_team_label(id: &Option<TeamId>, teams: &[Team], fallback: &str) -> String {
    id.as_ref()
        .and_then(|id| teams.iter().find(|team| &team.id == id))
        .and_then(|team| {
            let name = team.name.trim();
            if !name.is_empty() {
                return Some(name.to_owned());
            }
            let tag = team.tag.trim();
            (!tag.is_empty()).then(|| tag.to_owned())
        })
        .unwrap_or_else(|| fallback.to_owned())
}

/// Map slots, map names, modes, scores and per-map hero bans.
#[component]
fn MapSelectionTab(match_state: Match, teams: Vec<Team>) -> Element {
    let store = use_context::<AppStore>();
    let state = store.state();
    let show_bans = state.read().settings.display.show_hero_bans;
    let catalog = store.catalog();
    let maps = match_state.maps.clone();
    let bans = match_state.hero_bans.clone();
    let map_count = maps.len();

    let map_names: Vec<String> = catalog
        .in_category(AssetCategory::Map)
        .map(|asset| asset.name.clone())
        .collect();
    let mode_names: Vec<String> = catalog
        .in_category(AssetCategory::GameMode)
        .map(|asset| asset.name.clone())
        .collect();
    let heroes: Vec<String> = catalog
        .in_category(AssetCategory::Hero)
        .filter(|asset| catalog.is_selectable_hero(asset))
        .map(|asset| asset.name.clone())
        .collect();
    let team_a_label = selected_team_label(&match_state.team_a, &teams, "Team A");
    let team_b_label = selected_team_label(&match_state.team_b, &teams, "Team B");

    rsx! {
        div { class: "fgc-view",
            div { class: "fgc-match__section-header",
                p { class: "fgc-note",
                    "{map_count} map slots for a first-to-{match_state.first_to} series. The first map is picked by {team_a_label}; later maps follow the previous map's loser when loser picks is on. A map's mode follows the selected map."
                }
                div { class: "fgc-actions",
                    Button {
                        variant: ButtonVariant::Secondary,
                        size: ButtonSize::Sm,
                        onclick: move |_| store.insert_map(map_count),
                        "+ Add map"
                    }
                    Button {
                        variant: ButtonVariant::Destructive,
                        size: ButtonSize::Sm,
                        onclick: move |_| store.reset_maps(),
                        "Reset all maps"
                    }
                    if show_bans {
                        Button {
                            variant: ButtonVariant::Outline,
                            size: ButtonSize::Sm,
                            onclick: move |_| store.reset_hero_bans(),
                            "Reset all bans"
                        }
                    }
                }
            }

            div { class: "fgc-map-list",
                for (index, map) in maps.into_iter().enumerate() {
                    {
                        let catalog_for_name = catalog.clone();
                        let catalog_for_mode = catalog.clone();
                        let ban = bans.get(index).cloned().unwrap_or_else(empty_hero_bans);
                        let ban_team_a = ban.team_a.first().cloned().unwrap_or_default();
                        let ban_team_b = ban.team_b.first().cloned().unwrap_or_default();
                        let is_current = match_state.current_map == Some(index);
                        let chosen_by = map.chosen_by;
                        let loser_picks = match_state.loser_picks;
                        let label = format!("Map {}", index + 1);
                        rsx! {
                            Panel {
                                key: "{index}",
                                title: label,
                                div { class: "fgc-map-slot",
                                    div { class: "fgc-form-row",
                                        label { class: "fgc-field",
                                            span { class: "fgc-field__label", "Map name" }
                                            select {
                                                class: "fgc-native-select",
                                                aria_label: "Map name",
                                                value: "{map.name}",
                                                onchange: move |event| {
                                                    let value = event.value();
                                                    let mode = catalog_for_name.game_mode_for_map_name(&value);
                                                    store.set_map_name(index, &value, &mode);
                                                },
                                                option { value: "", "Select a map" }
                                                for name in map_names.iter() {
                                                    option { value: "{name}", selected: *name == map.name, "{name}" }
                                                }
                                                if !map.name.is_empty() && !map_names.contains(&map.name) {
                                                    option { value: "{map.name}", selected: true, "{map.name} (imported)" }
                                                }
                                            }
                                        }
                                        label { class: "fgc-field",
                                            span { class: "fgc-field__label", "Game mode" }
                                            select {
                                                class: "fgc-native-select",
                                                aria_label: "Game mode",
                                                value: "{map.game_mode_name}",
                                                onchange: move |event| {
                                                    let value = event.value();
                                                    if value.is_empty() {
                                                        let derived = catalog_for_mode.game_mode_for_map_name(&map.name);
                                                        store.set_map_name(index, &map.name, &derived);
                                                    } else {
                                                        store.set_map_mode(index, &value);
                                                    }
                                                },
                                                option { value: "", "From map" }
                                                for name in mode_names.iter() {
                                                    option { value: "{name}", selected: *name == map.game_mode_name, "{name}" }
                                                }
                                                if !map.game_mode_name.is_empty() && !mode_names.contains(&map.game_mode_name) {
                                                    option { value: "{map.game_mode_name}", selected: true, "{map.game_mode_name} (imported)" }
                                                }
                                            }
                                        }
                                        label { class: "fgc-field",
                                            span { class: "fgc-field__label", "Chosen by" }
                                            select {
                                                class: "fgc-native-select",
                                                disabled: loser_picks,
                                                value: match chosen_by {
                                                    Some(TeamSide::A) => "A",
                                                    Some(TeamSide::B) => "B",
                                                    None => "",
                                                },
                                                onchange: move |event| {
                                                    let side = match event.value().as_str() {
                                                        "A" => Some(TeamSide::A),
                                                        "B" => Some(TeamSide::B),
                                                        _ => None,
                                                    };
                                                    store.set_map_chosen_by(index, side);
                                                },
                                                option { value: "", "None" }
                                                option { value: "A", "{team_a_label}" }
                                                option { value: "B", "{team_b_label}" }
                                            }
                                        }
                                    }

                                    div { class: "fgc-map-slot__row",
                                        div { class: "fgc-toggle-row fgc-toggle-row--inline",
                                            div { class: "fgc-toggle-row__text",
                                                p { class: "fgc-toggle-row__title", "Current map" }
                                            }
                                            Switch {
                                                checked: is_current,
                                                aria_label: "Current map",
                                                on_checked_change: move |checked: bool| {
                                                    store.set_current_map(checked.then_some(index));
                                                },
                                            }
                                        }
                                        div { class: "fgc-toggle-row fgc-toggle-row--inline",
                                            div { class: "fgc-toggle-row__text",
                                                p { class: "fgc-toggle-row__title", "Complete" }
                                            }
                                            Switch {
                                                checked: map.completed,
                                                aria_label: "Complete",
                                                on_checked_change: move |checked| {
                                                    store.set_map_completed(index, checked);
                                                },
                                            }
                                        }
                                        div { class: "fgc-actions",
                                            Button {
                                                variant: ButtonVariant::Ghost,
                                                size: ButtonSize::Sm,
                                                disabled: index == 0,
                                                onclick: move |_| store.move_map(index, -1),
                                                "↑"
                                            }
                                            Button {
                                                variant: ButtonVariant::Ghost,
                                                size: ButtonSize::Sm,
                                                disabled: index + 1 >= map_count,
                                                onclick: move |_| store.move_map(index, 1),
                                                "↓"
                                            }
                                            Button {
                                                variant: ButtonVariant::Destructive,
                                                size: ButtonSize::Sm,
                                                onclick: move |_| store.remove_map(index),
                                                "Remove"
                                            }
                                        }
                                    }

                                    div { class: "fgc-map-slot__scores",
                                        label { class: "fgc-field",
                                            span { class: "fgc-field__label", "{team_a_label} score" }
                                            Input {
                                                r#type: "number",
                                                value: "{map.score_a}",
                                                oninput: move |event: FormEvent| {
                                                    store.set_map_scores(
                                                        index,
                                                        parse_score(&event.value()),
                                                        map.score_b,
                                                    );
                                                },
                                            }
                                        }
                                        span { class: "fgc-map-slot__vs", "vs" }
                                        label { class: "fgc-field",
                                            span { class: "fgc-field__label", "{team_b_label} score" }
                                            Input {
                                                r#type: "number",
                                                value: "{map.score_b}",
                                                oninput: move |event: FormEvent| {
                                                    store.set_map_scores(
                                                        index,
                                                        map.score_a,
                                                        parse_score(&event.value()),
                                                    );
                                                },
                                            }
                                        }
                                    }

                                    if show_bans {
                                        div { class: "fgc-map-slot__bans",
                                            p { class: "fgc-map-slot__bans-title", "Hero bans" }
                                            div { class: "fgc-form-row",
                                                label { class: "fgc-field",
                                                    span { class: "fgc-field__label", "First ban" }
                                                    select {
                                                        class: "fgc-native-select",
                                                        aria_label: "First ban team",
                                                        value: match ban.first_ban_team {
                                                            Some(TeamSide::A) => "A",
                                                            Some(TeamSide::B) => "B",
                                                            None => "",
                                                        },
                                                        onchange: move |event| {
                                                            let side = match event.value().as_str() {
                                                                "A" => Some(TeamSide::A),
                                                                "B" => Some(TeamSide::B),
                                                                _ => None,
                                                            };
                                                            store.set_first_ban_team(index, side);
                                                        },
                                                        option { value: "", "—" }
                                                        option { value: "A", "{team_a_label}" }
                                                        option { value: "B", "{team_b_label}" }
                                                    }
                                                }
                                                label { class: "fgc-field",
                                                    span { class: "fgc-field__label", "{team_a_label} ban" }
                                                    select {
                                                        class: "fgc-native-select",
                                                        aria_label: "{team_a_label} ban",
                                                        value: "{ban_team_a}",
                                                        onchange: move |event| {
                                                            store.set_hero_ban(index, TeamSide::A, &event.value());
                                                        },
                                                        option { value: "", "-" }
                                                        for name in heroes.iter() {
                                                            option { value: "{name}", selected: *name == ban_team_a, "{name}" }
                                                        }
                                                        if !ban_team_a.is_empty() && !heroes.contains(&ban_team_a) {
                                                            option { value: "{ban_team_a}", selected: true, "{ban_team_a} (imported)" }
                                                        }
                                                    }
                                                }
                                                label { class: "fgc-field",
                                                    span { class: "fgc-field__label", "{team_b_label} ban" }
                                                    select {
                                                        class: "fgc-native-select",
                                                        aria_label: "{team_b_label} ban",
                                                        value: "{ban_team_b}",
                                                        onchange: move |event| {
                                                            store.set_hero_ban(index, TeamSide::B, &event.value());
                                                        },
                                                        option { value: "", "-" }
                                                        for name in heroes.iter() {
                                                            option { value: "{name}", selected: *name == ban_team_b, "{name}" }
                                                        }
                                                        if !ban_team_b.is_empty() && !heroes.contains(&ban_team_b) {
                                                            option { value: "{ban_team_b}", selected: true, "{ban_team_b} (imported)" }
                                                        }
                                                    }
                                                }
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }

            if !show_bans {
                p { class: "fgc-note",
                    "Hero bans are hidden. Turn them on in Match Controller → Config."
                }
            }
        }
    }
}

/// Caster, panel and interview assignments.
#[component]
fn TalentTab(match_state: Match, talents: Vec<Talent>, teams: Vec<Team>) -> Element {
    let store = use_context::<AppStore>();
    let interviewee = match_state.talent.interviewee.clone().unwrap_or_default();
    let interviewee_source = if let Some(id) = interviewee.talent_id.as_ref() {
        format!("talent:{}", id.as_str())
    } else if let Some(id) = interviewee.player_id.as_ref() {
        format!("player:{}", id.as_str())
    } else {
        String::new()
    };
    let custom_name = interviewee.custom_name.clone().unwrap_or_default();
    let custom_subtext = interviewee.custom_subtext.clone().unwrap_or_default();
    let custom_name_for_subtext = custom_name.clone();
    let custom_subtext_for_name = custom_subtext.clone();
    let custom_name_for_image = custom_name.clone();
    let custom_subtext_for_image = custom_subtext.clone();
    let custom_portrait = interviewee.custom_portrait;
    let custom_portrait_for_name = custom_portrait.clone();
    let custom_portrait_for_subtext = custom_portrait.clone();
    let match_team_ids = [match_state.team_a.clone(), match_state.team_b.clone()];
    let player_options: Vec<(TeamId, PlayerId, String, String)> = teams
        .iter()
        .filter(|team| match_team_ids.iter().flatten().any(|id| id == &team.id))
        .flat_map(|team| {
            let team_label = if !team.name.trim().is_empty() {
                team.name.clone()
            } else if !team.tag.trim().is_empty() {
                team.tag.clone()
            } else {
                team.id.as_str().to_owned()
            };
            team.players
                .iter()
                .map(move |player| {
                    (
                        team.id.clone(),
                        player.id.clone(),
                        team_label.clone(),
                        player.name.clone(),
                    )
                })
                .collect::<Vec<_>>()
        })
        .collect();
    let player_options_for_change = player_options.clone();
    let assignment_rows = match_state.talent.assignment_rows();

    rsx! {
        div { class: "fgc-view",
            Panel {
                title: "Talent assignments".to_owned(),
                description: "Add as many casters, hosts, analysts and interviewers as the broadcast needs.".to_owned(),
                div { class: "fgc-actions",
                    Button {
                        variant: ButtonVariant::Secondary,
                        size: ButtonSize::Sm,
                        onclick: move |_| store.add_talent_assignment(),
                        "+ Add talent"
                    }
                }
                if assignment_rows.is_empty() {
                    p { class: "fgc-note",
                        "No talent assigned. Add a card for each person on air."
                    }
                } else {
                    div { class: "fgc-talent-grid",
                        for (index, assignment) in assignment_rows.iter().enumerate() {
                            {
                                let current = assignment
                                    .talent_id
                                    .as_ref()
                                    .map_or_else(String::new, |id| id.as_str().to_owned());
                                let current_id = assignment.talent_id.clone();
                                let role = assignment.role;
                                let row_label = format!("Talent {}", index + 1);
                                let display_name = assignment
                                    .talent_id
                                    .as_ref()
                                    .and_then(|id| talents.iter().find(|talent| &talent.id == id))
                                    .map_or_else(|| "Unassigned".to_owned(), |talent| talent.display_name.clone());
                                let assigned = !current.is_empty();
                                rsx! {
                                    div {
                                        key: "{index}",
                                        class: "fgc-talent-card",
                                        role: "group",
                                        aria_label: "{row_label} assignment",
                                        div { class: "fgc-talent-card__head",
                                            span {
                                                class: "fgc-talent-card__index",
                                                aria_hidden: "true",
                                                "{index + 1}"
                                            }
                                            div { class: "fgc-talent-card__identity",
                                                span {
                                                    class: if assigned {
                                                        "fgc-talent-card__name"
                                                    } else {
                                                        "fgc-talent-card__name fgc-talent-card__name--empty"
                                                    },
                                                    "{display_name}"
                                                }
                                                span { class: "fgc-talent-card__role", "{role.label()}" }
                                            }
                                            Button {
                                                variant: ButtonVariant::Ghost,
                                                size: ButtonSize::Sm,
                                                aria_label: format!("Remove {row_label}"),
                                                onclick: move |_| store.remove_talent_assignment(index),
                                                "Remove"
                                            }
                                        }
                                        div { class: "fgc-talent-card__fields",
                                            label { class: "fgc-field",
                                                span { class: "fgc-field__label", "Person" }
                                                select {
                                                    class: "fgc-native-select",
                                                    aria_label: "{row_label} talent",
                                                    value: "{current}",
                                                    onchange: move |event| {
                                                        let value = event.value();
                                                        store.set_talent_assignment(
                                                            index,
                                                            if value.is_empty() {
                                                                None
                                                            } else {
                                                                Some(TalentId::from_raw(value))
                                                            },
                                                            role,
                                                        );
                                                    },
                                                    option { value: "", "- Select -" }
                                                    for talent in talents.iter() {
                                                        option {
                                                            key: "{talent.id}",
                                                            value: "{talent.id}",
                                                            selected: talent.id.as_str() == current.as_str(),
                                                            "{talent.display_name}"
                                                        }
                                                    }
                                                }
                                            }
                                            label { class: "fgc-field",
                                                span { class: "fgc-field__label", "Role" }
                                                select {
                                                    class: "fgc-native-select fgc-talent-role",
                                                    aria_label: "{row_label} role",
                                                    value: role.slug(),
                                                    onchange: move |event| {
                                                        let Some(next) = TalentType::from_slug(&event.value()) else {
                                                            return;
                                                        };
                                                        store.set_talent_assignment(index, current_id.clone(), next);
                                                    },
                                                    for option in TalentType::ALL {
                                                        option {
                                                            key: "{option.slug()}",
                                                            value: option.slug(),
                                                            selected: option == role,
                                                            "{option.label()}"
                                                        }
                                                    }
                                                }
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }

            Panel {
                title: "Interview".to_owned(),
                description: "Choose the guest for the post-series interview.".to_owned(),
                div { class: "fgc-interview",
                    label { class: "fgc-field",
                        span { class: "fgc-field__label", "Interviewee" }
                        select {
                            class: "fgc-native-select",
                            aria_label: "Interviewee",
                            value: "{interviewee_source}",
                            onchange: move |event| {
                                let value = event.value();
                                if let Some(raw) = value.strip_prefix("player:") {
                                    if let Some((team_id, player_id, _, _)) = player_options_for_change
                                        .iter()
                                        .find(|(_, id, _, _)| id.as_str() == raw)
                                    {
                                        store.set_interviewee_player(team_id.clone(), player_id.clone());
                                    }
                                } else if let Some(raw) = value.strip_prefix("talent:") {
                                    store.set_interviewee_talent(Some(TalentId::from_raw(raw.to_owned())));
                                } else {
                                    store.set_interviewee_talent(None);
                                }
                            },
                            option { value: "", selected: interviewee_source.is_empty(), "Custom." }
                            for talent in talents.iter() {
                                option {
                                    key: "talent:{talent.id}",
                                    value: "talent:{talent.id}",
                                    selected: interviewee_source == format!("talent:{}", talent.id),
                                    "Talent \u{2022} {talent.display_name}"
                                }
                            }
                            for (_team_id, player_id, team_label, player_name) in player_options.iter() {
                                option {
                                    key: "player:{player_id}",
                                    value: "player:{player_id}",
                                    selected: interviewee_source == format!("player:{player_id}"),
                                    "{team_label} \u{2022} {player_name}"
                                }
                            }
                        }
                        if player_options.is_empty() {
                            span { class: "fgc-field__hint",
                                "No players on the match teams yet. Choose Custom. to enter a name."
                            }
                        }
                    }
                    if interviewee_source.is_empty() {
                        div { class: "fgc-interview__custom",
                            span { class: "fgc-interview__custom-title", "Custom guest" }
                            div { class: "fgc-form-row",
                                label { class: "fgc-field",
                                    span { class: "fgc-field__label", "Custom name" }
                                    Input {
                                        value: "{custom_name}",
                                        placeholder: "Enter name",
                                        oninput: move |event: FormEvent| {
                                            store.set_interviewee_custom(
                                                &event.value(),
                                                &custom_subtext_for_name,
                                                custom_portrait_for_name.clone(),
                                            );
                                        },
                                    }
                                }
                                label { class: "fgc-field",
                                    span { class: "fgc-field__label", "Custom subtext" }
                                    Input {
                                        value: "{custom_subtext}",
                                        placeholder: "e.g. Team, Role",
                                        oninput: move |event: FormEvent| {
                                            store.set_interviewee_custom(
                                                &custom_name_for_subtext,
                                                &event.value(),
                                                custom_portrait_for_subtext.clone(),
                                            );
                                        },
                                    }
                                }
                            }
                            div { class: "fgc-field",
                                AssetPicker {
                                    label: "Guest image".to_owned(),
                                    category: AssetCategory::Portrait,
                                    value: custom_portrait,
                                    on_change: move |portrait| {
                                        store.set_interviewee_custom(
                                            &custom_name_for_image,
                                            &custom_subtext_for_image,
                                            portrait,
                                        );
                                    },
                                }
                            }
                        }
                    } else if interviewee_source.starts_with("player:") {
                        p { class: "fgc-note",
                            "Portrait, team, role, position and pronouns come from the roster."
                        }
                    }
                }
            }
        }
    }
}

/// Overlay-facing match behaviour that is not tied to one map.
#[component]
fn ConfigTab(match_state: Match) -> Element {
    let store = use_context::<AppStore>();
    let state = store.state();
    let settings = state.read().settings.clone();
    let loser_picks = match_state.loser_picks;
    let portraits = match_state.show_player_portraits;

    rsx! {
        div { class: "fgc-view",
            Panel {
                title: "Match behaviour".to_owned(),
                description: "Controls that apply to the current match and its overlays.".to_owned(),
                ToggleRow {
                    title: "Loser picks".to_owned(),
                    hint: Some(
                        "Each map after the first is picked by the previous map's loser.".to_owned(),
                    ),
                    Switch {
                        checked: loser_picks,
                        aria_label: "Loser picks",
                        on_checked_change: move |checked: bool| store.set_match_loser_picks(checked),
                    }
                }
                ToggleRow {
                    title: "Player portraits".to_owned(),
                    hint: Some("Show portraits on the team roster overlays.".to_owned()),
                    Switch {
                        checked: portraits,
                        aria_label: "Player portraits",
                        on_checked_change: move |checked| {
                            store.update_match(|current| {
                                current.show_player_portraits = checked;
                            });
                        },
                    }
                }
                ToggleRow {
                    title: "Hero bans".to_owned(),
                    hint: Some("Show hero bans inside Maps & Bans.".to_owned()),
                    Switch {
                        checked: settings.display.show_hero_bans,
                        aria_label: "Hero bans",
                        on_checked_change: move |checked| {
                            store.mutate(|state| {
                                state.settings.display.show_hero_bans = checked;
                            });
                        },
                    }
                }
                p { class: "fgc-note",
                    "Team colours and abbreviations live on the Overlay page with the rest of the overlay appearance."
                }
            }
        }
    }
}

/// Alphabetical map pool used by the map-pool overlay.
#[component]
fn MapPoolTab(match_state: Match) -> Element {
    let store = use_context::<AppStore>();
    let catalog = store.catalog();
    let pool = match_state.map_pool.clone();
    let groups = map_groups(&catalog);

    rsx! {
        div { class: "fgc-stack",
            Panel {
                title: "Available maps".to_owned(),
                description: "Select maps to include. The map-pool overlay only shows maps that have a map asset.".to_owned(),
                if groups.is_empty() {
                    p { class: "fgc-note",
                        "No map assets are bundled yet. Add map images in Assets; the overlay only shows maps that have an asset."
                    }
                } else {
                    for (mode, names) in groups.iter() {
                        div { key: "{mode}", class: "fgc-map-pool__group",
                            p { class: "fgc-map-pool__mode", "{mode}" }
                            div { class: "fgc-map-pool__pills",
                                for name in names.iter() {
                                    {
                                        let included = pool.iter().any(|item| item == name);
                                        let name_for_change = name.clone();
                                        rsx! {
                                            button {
                                                key: "{name}",
                                                r#type: "button",
                                                class: if included {
                                                    "fgc-map-pool__pill fgc-map-pool__pill--selected"
                                                } else {
                                                    "fgc-map-pool__pill"
                                                },
                                                aria_pressed: included,
                                                onclick: move |_| {
                                                    store.set_map_pool_included(
                                                        &name_for_change,
                                                        !included,
                                                    );
                                                },
                                                "{name}"
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}

/// Groups map assets by their linked game mode, alphabetically.
fn map_groups(catalog: &AssetCatalog) -> Vec<(String, Vec<String>)> {
    let mut groups: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for asset in catalog.in_category(AssetCategory::Map) {
        let mode = asset
            .game_mode
            .as_ref()
            .and_then(|id| catalog.get(id))
            .map_or_else(|| "Other".to_owned(), |asset| asset.name.clone());
        groups.entry(mode).or_default().push(asset.name.clone());
    }
    for names in groups.values_mut() {
        names.sort();
    }
    groups.into_iter().collect()
}

/// Parses a non-negative score, treating blank or invalid input as zero.
fn parse_score(value: &str) -> u16 {
    value.trim().parse::<u16>().unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maps_and_bans_share_one_tab() {
        let labels: Vec<&str> = MatchTab::ALL.iter().map(|tab| tab.label()).collect();
        assert_eq!(
            labels,
            ["Match", "Maps & Bans", "Talent", "Map Pool", "Config"]
        );
    }

    #[test]
    fn scores_treat_invalid_input_as_zero() {
        assert_eq!(parse_score("12"), 12);
        assert_eq!(parse_score(""), 0);
        assert_eq!(parse_score("-1"), 0);
    }

    #[test]
    fn maps_and_bans_label_the_selected_teams() {
        let mut team_a = crate::state::new_team();
        team_a.name = "Pink Salamanders".to_owned();
        team_a.tag = "PS".to_owned();
        let mut team_b = crate::state::new_team();
        team_b.name = "Inglorious Blasters".to_owned();
        team_b.tag = "IB".to_owned();
        let teams = vec![team_a.clone(), team_b.clone()];

        assert_eq!(
            selected_team_label(&Some(team_a.id.clone()), &teams, "Team A"),
            "Pink Salamanders"
        );
        assert_eq!(
            selected_team_label(&Some(team_b.id.clone()), &teams, "Team B"),
            "Inglorious Blasters"
        );
        assert_eq!(selected_team_label(&None, &teams, "Team A"), "Team A");

        team_a.name.clear();
        let teams = vec![team_a, team_b];
        assert_eq!(
            selected_team_label(&Some(teams[0].id.clone()), &teams, "Team A"),
            "PS"
        );
    }

    #[test]
    fn hero_ban_pickers_keep_every_option_visible() {
        let source = include_str!("match_controller.rs");
        assert!(
            !source.contains("datalist { id: \"fgc-hero-names\""),
            "hero bans must not use a filtering datalist"
        );
        assert!(
            source.contains("aria_label: \"{team_a_label} ban\"")
                && source.contains("aria_label: \"{team_b_label} ban\"")
                && source.contains("for name in heroes.iter() {")
                && source.contains("\"{ban_team_a} (imported)\"")
                && source.contains("\"{ban_team_b} (imported)\""),
            "both hero pickers should render every hero and any imported value"
        );
        assert!(
            source.contains("store.set_hero_ban(index, TeamSide::A")
                && source.contains("store.set_hero_ban(index, TeamSide::B"),
            "hero bans should be plain catalog selects with no custom path"
        );
    }
}
