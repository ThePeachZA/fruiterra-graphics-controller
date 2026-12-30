//! Schedule destination: upcoming matches for the standalone schedule overlay.

use std::collections::HashMap;

use dioxus::prelude::*;
use fgc_core::{
    GroupId, MAX_SCHEDULE_MATCHES, MatchId, ScheduleMatch, ScheduleOverride, ScheduleWinner, Team,
    TeamId, Tournament, TournamentId,
};

use crate::components::button::{Button, ButtonSize, ButtonVariant};
use crate::components::input::Input;
use crate::components::switch::Switch;
use crate::components::{Field, Panel, ToggleRow};
use crate::state::AppStore;

/// Editor for the schedule overlay.
#[component]
pub fn ScheduleView() -> Element {
    let store = use_context::<AppStore>();
    let state = store.state();
    let snapshot = state.read();
    let settings = snapshot.settings.display.schedule.clone();
    let teams = snapshot.teams.clone();
    let tournaments = snapshot.tournaments.clone();
    drop(snapshot);
    let show_date = settings.show_date;
    let full_names = settings.full_names;
    let auto_bracket = settings.auto_bracket;
    let selected_tournament_ids = settings.tournament_ids.clone();
    let matches = settings.matches.clone();
    let match_count = matches.len();
    let can_add = matches.len() < MAX_SCHEDULE_MATCHES;
    let selected_count = selected_tournament_ids.len();
    let auto_tournaments: Vec<Tournament> = if selected_tournament_ids.is_empty() {
        tournaments.clone()
    } else {
        tournaments
            .iter()
            .filter(|tournament| selected_tournament_ids.contains(&tournament.id))
            .cloned()
            .collect()
    };
    let mut reorder_active = use_signal(|| false);
    let mut reorder_draft = use_signal(Vec::<usize>::new);
    let mut drag_match = use_signal(|| None::<usize>);
    let mut drop_match = use_signal(|| None::<usize>);
    let mut drag_pointer = use_signal(|| None::<(f64, f64)>);
    let mut drag_label = use_signal(|| None::<String>);
    let reordering = reorder_active();

    rsx! {
        div { class: "fgc-view fgc-stack fgc-schedule-view",
            Panel {
                title: "Schedule overlay".to_owned(),
                description: if auto_bracket {
                    "Up to five upcoming matches filled from the selected tournament brackets, then any completed ties. Never pulls from the Match Controller or saved match library.".to_owned()
                } else {
                    "Up to five manual matches. These rows are the only source in Manual mode.".to_owned()
                },
                class: "fgc-schedule-view__panel".to_owned(),
                ToggleRow {
                    title: "Auto bracket schedule".to_owned(),
                    hint: Some("On fills the board from tournament brackets. Off uses only the manual matches below.".to_owned()),
                    Switch {
                        checked: auto_bracket,
                        aria_label: "Fill the schedule from tournament brackets automatically",
                        on_checked_change: move |checked| {
                            store.mutate(|state| state.settings.display.schedule.auto_bracket = checked);
                        },
                    }
                }
                ToggleRow {
                    title: "Show dates".to_owned(),
                    hint: Some("Show or hide the date on every match row.".to_owned()),
                    Switch {
                        checked: show_date,
                        aria_label: "Show dates on schedule overlay",
                        on_checked_change: move |checked| {
                            store.mutate(|state| state.settings.display.schedule.show_date = checked);
                        },
                    }
                }
                ToggleRow {
                    title: "Full team names".to_owned(),
                    hint: "On shows the full team name on the schedule board. Off shows the short tag.".to_owned(),
                    Switch {
                        checked: full_names,
                        aria_label: "Show full team names on schedule overlay",
                        on_checked_change: move |checked| {
                            store.mutate(|state| state.settings.display.schedule.full_names = checked);
                        },
                    }
                }
                if auto_bracket {
                    div { class: "fgc-schedule-tournaments",
                        p { class: "fgc-note",
                            if selected_count == 0 {
                                "Using every tournament. Turn tournaments on to pick specific events."
                            } else {
                                "Using the selected tournaments. Turn them all off to use every tournament."
                            }
                        }
                        if tournaments.is_empty() {
                            p { class: "fgc-note", "No tournaments yet. Add a tournament bracket to fill the schedule." }
                        }
                        for tournament in tournaments.iter().cloned() {
                            {
                                let toggle_id = tournament.id.clone();
                                let checked = selected_tournament_ids.contains(&tournament.id);
                                rsx! {
                                    ToggleRow {
                                        key: "{tournament.id}",
                                        title: tournament.name.clone(),
                                        hint: Some("Include this tournament's bracket and group fixtures.".to_owned()),
                                        Switch {
                                            checked,
                                            aria_label: format!("Include {}", tournament.name),
                                            on_checked_change: move |on| {
                                                let id = toggle_id.clone();
                                                store.mutate(move |state| {
                                                    let ids = &mut state.settings.display.schedule.tournament_ids;
                                                    if on {
                                                        if !ids.contains(&id) {
                                                            ids.push(id.clone());
                                                        }
                                                    } else {
                                                        ids.retain(|existing| existing != &id);
                                                    }
                                                });
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                } else if reordering {
                    MatchOrganizer {
                        entries: matches.clone(),
                        teams: teams.clone(),
                        draft: reorder_draft,
                        drag: drag_match,
                        drop: drop_match,
                        pointer: drag_pointer,
                        label: drag_label,
                    }
                } else {
                    div { class: "fgc-schedule-list",
                        if matches.is_empty() {
                            p { class: "fgc-note", "No matches yet. Add one to show it on schedule.html." }
                        }
                        for (index, entry) in matches.iter().cloned().enumerate() {
                            ScheduleRow { key: "{index}", index, show_date, entry, teams: teams.clone() }
                        }
                    }
                }
                if !auto_bracket {
                    div { class: "fgc-actions",
                    if reordering {
                        Button {
                            variant: ButtonVariant::Primary,
                            onclick: move |_| {
                                let order = reorder_draft();
                                store.mutate(|state| {
                                    let schedule = &mut state.settings.display.schedule;
                                    let current = std::mem::take(&mut schedule.matches);
                                    let mut next: Vec<ScheduleMatch> = order
                                        .iter()
                                        .filter_map(|&index| current.get(index).cloned())
                                        .collect();
                                    for (index, item) in current.into_iter().enumerate() {
                                        if !order.contains(&index) {
                                            next.push(item);
                                        }
                                    }
                                    schedule.matches = next;
                                });
                                reorder_active.set(false);
                                reorder_draft.set(Vec::new());
                                drag_match.set(None);
                                drop_match.set(None);
                                drag_pointer.set(None);
                                drag_label.set(None);
                            },
                            "Save"
                        }
                        Button {
                            variant: ButtonVariant::Outline,
                            onclick: move |_| {
                                reorder_active.set(false);
                                reorder_draft.set(Vec::new());
                                drag_match.set(None);
                                drop_match.set(None);
                                drag_pointer.set(None);
                                drag_label.set(None);
                            },
                            "Cancel"
                        }
                        p { class: "fgc-note", "Drag the handle or use the arrows to set the board order." }
                    } else {
                        Button {
                            variant: ButtonVariant::Secondary,
                            disabled: !can_add,
                            onclick: move |_| {
                                store.mutate(|state| {
                                    let schedule = &mut state.settings.display.schedule;
                                    if schedule.matches.len() < MAX_SCHEDULE_MATCHES {
                                        schedule.matches.push(ScheduleMatch::default());
                                    }
                                });
                            },
                            "Add match"
                        }
                        Button {
                            variant: ButtonVariant::Secondary,
                            disabled: match_count < 2,
                            onclick: move |_| {
                                reorder_draft.set((0..match_count).collect());
                                drag_match.set(None);
                                drop_match.set(None);
                                drag_pointer.set(None);
                                drag_label.set(None);
                                reorder_active.set(true);
                            },
                            "Reorder matches"
                        }
                        p { class: "fgc-note", "{matches.len()} / {MAX_SCHEDULE_MATCHES} shown" }
                    }
                    }
                }
            }
            if auto_bracket && !auto_tournaments.is_empty() {
                BracketSchedulePanel {
                    tournaments: auto_tournaments.clone(),
                    teams: teams.clone(),
                    overrides: settings.bracket_overrides.clone(),
                    order: settings.bracket_order.clone(),
                }
            }
        }
    }
}

/// Compact organiser shown instead of the match edit cards while reordering.
#[component]
fn MatchOrganizer(
    entries: Vec<ScheduleMatch>,
    teams: Vec<Team>,
    draft: Signal<Vec<usize>>,
    drag: Signal<Option<usize>>,
    drop: Signal<Option<usize>>,
    pointer: Signal<Option<(f64, f64)>>,
    label: Signal<Option<String>>,
) -> Element {
    let order = draft();
    let dragged = drag();
    let drop_before = drop();

    rsx! {
        div {
            class: "fgc-schedule-organizer fgc-seed-drag-surface",
            onpointermove: move |event: PointerEvent| {
                let point = event.client_coordinates();
                pointer.set(Some((point.x, point.y)));
            },
            onpointerup: move |_| {
                drag.set(None);
                drop.set(None);
                pointer.set(None);
                label.set(None);
            },
            onpointercancel: move |_| {
                drag.set(None);
                drop.set(None);
                pointer.set(None);
                label.set(None);
            },
            onpointerleave: move |_| {
                if drag().is_some() {
                    drag.set(None);
                    drop.set(None);
                    pointer.set(None);
                    label.set(None);
                }
            },
            if order.is_empty() {
                p { class: "fgc-note", "No matches to reorder." }
            }
            for (position, original_index) in order.iter().cloned().enumerate() {
                {
                    let summary = entries
                        .get(original_index)
                        .map_or_else(String::new, |entry| match_summary(position + 1, entry, &teams));
                    let is_last = position + 1 >= order.len();
                    let row_class = if dragged == Some(original_index) {
                        "fgc-schedule-organizer__row fgc-schedule-organizer__row--dragging"
                    } else if drop_before == Some(original_index) {
                        "fgc-schedule-organizer__row fgc-schedule-organizer__row--drop-before"
                    } else {
                        "fgc-schedule-organizer__row"
                    };
                    let target_id = original_index;
                    let hover_id = original_index;
                    let leave_id = original_index;
                    let drag_id = original_index;
                    let drag_summary = summary.clone();
                    rsx! {
                        div {
                            key: "{original_index}",
                            class: row_class,
                            onpointerenter: move |_| {
                                if drag().is_some() && drag() != Some(hover_id) && drop() != Some(hover_id) {
                                    drop.set(Some(hover_id));
                                }
                            },
                            onpointerleave: move |_| {
                                if drop() == Some(leave_id) {
                                    drop.set(None);
                                }
                            },
                            onpointerup: move |event: PointerEvent| {
                                event.stop_propagation();
                                let Some(source) = drag() else {
                                    drop.set(None);
                                    return;
                                };
                                if source != target_id {
                                    let next = reordered_ids(&draft(), &source, Some(&target_id));
                                    draft.set(next);
                                }
                                drag.set(None);
                                drop.set(None);
                                pointer.set(None);
                                label.set(None);
                            },
                            onpointercancel: move |_| {
                                drag.set(None);
                                drop.set(None);
                                pointer.set(None);
                                label.set(None);
                            },
                            button {
                                r#type: "button",
                                class: "fgc-schedule-organizer__handle",
                                aria_label: "Drag match to reorder",
                                title: "Drag to reorder",
                                onpointerdown: move |event: PointerEvent| {
                                    event.prevent_default();
                                    drag.set(Some(drag_id));
                                    drop.set(None);
                                    let point = event.client_coordinates();
                                    pointer.set(Some((point.x, point.y)));
                                    label.set(Some(drag_summary.clone()));
                                },
                                "\u{2195}"
                            }
                            span { class: "fgc-schedule-organizer__label", "{summary}" }
                            div { class: "fgc-schedule-organizer__actions",
                                Button {
                                    variant: ButtonVariant::Ghost,
                                    size: ButtonSize::Sm,
                                    disabled: position == 0,
                                    aria_label: "Move match up",
                                    title: "Move up",
                                    onclick: move |_| {
                                        let next = shifted_order(&draft(), position, -1);
                                        draft.set(next);
                                        drag.set(None);
                                        drop.set(None);
                                        pointer.set(None);
                                        label.set(None);
                                    },
                                    "\u{2191}"
                                }
                                Button {
                                    variant: ButtonVariant::Ghost,
                                    size: ButtonSize::Sm,
                                    disabled: is_last,
                                    aria_label: "Move match down",
                                    title: "Move down",
                                    onclick: move |_| {
                                        let next = shifted_order(&draft(), position, 1);
                                        draft.set(next);
                                        drag.set(None);
                                        drop.set(None);
                                        pointer.set(None);
                                        label.set(None);
                                    },
                                    "\u{2193}"
                                }
                            }
                        }
                    }
                }
            }
            ScheduleDragGhost { pointer, label }
        }
    }
}

/// Pointer-following label shown while dragging a schedule row.
#[component]
fn ScheduleDragGhost(
    pointer: Signal<Option<(f64, f64)>>,
    label: Signal<Option<String>>,
) -> Element {
    let (Some((x, y)), Some(label)) = (pointer(), label()) else {
        return rsx! {};
    };
    let style = format!(
        "transform: translate3d({:.0}px, {:.0}px, 0);",
        x + 14.0,
        y + 12.0
    );
    rsx! {
        div {
            class: "fgc-drag-ghost",
            style: "{style}",
            aria_hidden: "true",
            span { class: "fgc-drag-ghost__grip", "\u{2195}" }
            span { class: "fgc-drag-ghost__label", "{label}" }
        }
    }
}
/// One editable schedule match card.
#[component]
fn ScheduleRow(index: usize, show_date: bool, entry: ScheduleMatch, teams: Vec<Team>) -> Element {
    let store = use_context::<AppStore>();
    let home_score = entry
        .home_score
        .map(|value| value.to_string())
        .unwrap_or_default();
    let away_score = entry
        .away_score
        .map(|value| value.to_string())
        .unwrap_or_default();
    let home_team_id = entry
        .home_team_id
        .as_ref()
        .map_or_else(String::new, |id| id.as_str().to_owned());
    let away_team_id = entry
        .away_team_id
        .as_ref()
        .map_or_else(String::new, |id| id.as_str().to_owned());
    let completed = entry.completed;
    let winner = entry.winner;
    let has_scores = entry.home_score.is_some() && entry.away_score.is_some();
    let shows_custom_names = home_team_id.is_empty() || away_team_id.is_empty();
    let matchup_class = if show_date {
        "fgc-schedule-row__grid fgc-schedule-row__grid--dated"
    } else {
        "fgc-schedule-row__grid"
    };

    rsx! {
        div { class: "fgc-schedule-row",
            div { class: "fgc-schedule-row__head",
                p { class: "fgc-schedule-row__title", "Match {index + 1}" }
                div { class: "fgc-actions",
                    Button {
                        variant: if completed { ButtonVariant::Secondary } else { ButtonVariant::Outline },
                        size: ButtonSize::Sm,
                        onclick: move |_| {
                            store.mutate(|state| {
                                if let Some(item) = state.settings.display.schedule.matches.get_mut(index) {
                                    item.completed = !item.completed;
                                    if !item.completed {
                                        item.winner = ScheduleWinner::None;
                                    }
                                }
                            });
                        },
                        if completed { "Reopen" } else { "Complete" }
                    }
                    Button {
                        variant: ButtonVariant::Destructive,
                        size: ButtonSize::Xs,
                        onclick: move |_| {
                            store.mutate(|state| {
                                let list = &mut state.settings.display.schedule.matches;
                                if index < list.len() {
                                    list.remove(index);
                                }
                            });
                        },
                        "Remove"
                    }
                }
            }

            div { class: matchup_class,
                Field { label: "Time".to_owned(),
                    Input {
                        r#type: "text",
                        value: "{entry.time}",
                        aria_label: "Match time",
                        placeholder: "19:00",
                        oninput: move |event: FormEvent| {
                            let value = event.value();
                            store.mutate(|state| {
                                if let Some(item) = state.settings.display.schedule.matches.get_mut(index) {
                                    item.time = value;
                                }
                            });
                        },
                    }
                }
                if show_date {
                    Field { label: "Date".to_owned(),
                        Input {
                            r#type: "text",
                            value: "{entry.date}",
                            aria_label: "Match date",
                            placeholder: "Dec 24",
                            oninput: move |event: FormEvent| {
                                let value = event.value();
                                store.mutate(|state| {
                                    if let Some(item) = state.settings.display.schedule.matches.get_mut(index) {
                                        item.date = value;
                                    }
                                });
                            },
                        }
                    }
                }
                Field { label: "Label".to_owned(),
                    Input {
                        r#type: "text",
                        value: "{entry.label}",
                        aria_label: "Match label",
                        placeholder: "Round 1 or Finals",
                        oninput: move |event: FormEvent| {
                            let value = event.value();
                            store.mutate(|state| {
                                if let Some(item) = state.settings.display.schedule.matches.get_mut(index) {
                                    item.label = value;
                                }
                            });
                        },
                    }
                }
                Field { label: "Home team from library".to_owned(),
                    select {
                        class: "fgc-native-select",
                        aria_label: "Home team from library",
                        value: "{home_team_id}",
                        onchange: move |event| {
                            let value = event.value();
                            store.mutate(|state| {
                                if let Some(item) = state.settings.display.schedule.matches.get_mut(index) {
                                    item.home_team_id = (!value.is_empty()).then(|| TeamId::from(value));
                                }
                            });
                        },
                        option { value: "", selected: home_team_id.is_empty(), "Custom name" }
                        for team in teams.iter() {
                            option { value: "{team.id}", selected: home_team_id == team.id.as_str(), "{team.name}" }
                        }
                    }
                }
                Field { label: "Away team from library".to_owned(),
                    select {
                        class: "fgc-native-select",
                        aria_label: "Away team from library",
                        value: "{away_team_id}",
                        onchange: move |event| {
                            let value = event.value();
                            store.mutate(|state| {
                                if let Some(item) = state.settings.display.schedule.matches.get_mut(index) {
                                    item.away_team_id = (!value.is_empty()).then(|| TeamId::from(value));
                                }
                            });
                        },
                        option { value: "", selected: away_team_id.is_empty(), "Custom name" }
                        for team in teams.iter() {
                            option { value: "{team.id}", selected: away_team_id == team.id.as_str(), "{team.name}" }
                        }
                    }
                }
            }

            if completed || shows_custom_names {
                div { class: "fgc-schedule-row__grid fgc-schedule-row__grid--score",
                    if home_team_id.is_empty() {
                        Field { label: "Home team (custom name)".to_owned(),
                            Input {
                                r#type: "text",
                                value: "{entry.home}",
                                aria_label: "Home team",
                                oninput: move |event: FormEvent| {
                                    let value = event.value();
                                    store.mutate(|state| {
                                        if let Some(item) = state.settings.display.schedule.matches.get_mut(index) {
                                            item.home = value;
                                        }
                                    });
                                },
                            }
                        }
                    }
                    if away_team_id.is_empty() {
                        Field { label: "Away team (custom name)".to_owned(),
                            Input {
                                r#type: "text",
                                value: "{entry.away}",
                                aria_label: "Away team",
                                oninput: move |event: FormEvent| {
                                    let value = event.value();
                                    store.mutate(|state| {
                                        if let Some(item) = state.settings.display.schedule.matches.get_mut(index) {
                                            item.away = value;
                                        }
                                    });
                                },
                            }
                        }
                    }
                    if completed {
                        Field { label: "Home score".to_owned(),
                    hint: Some("Leave both blank for VS.".to_owned()),
                            Input {
                                r#type: "number",
                                min: "0",
                                value: "{home_score}",
                                aria_label: "Home score",
                                oninput: move |event: FormEvent| {
                                    let value = parse_score(&event.value());
                                    store.mutate(|state| {
                                        if let Some(item) = state.settings.display.schedule.matches.get_mut(index) {
                                            item.home_score = value;
                                        }
                                    });
                                },
                            }
                        }
                        Field { label: "Away score".to_owned(),
                    hint: Some("Leave both blank for VS.".to_owned()),
                            Input {
                                r#type: "number",
                                min: "0",
                                value: "{away_score}",
                                aria_label: "Away score",
                                oninput: move |event: FormEvent| {
                                    let value = parse_score(&event.value());
                                    store.mutate(|state| {
                                        if let Some(item) = state.settings.display.schedule.matches.get_mut(index) {
                                            item.away_score = value;
                                        }
                                    });
                                },
                            }
                        }
                        Field { label: "Winner".to_owned(),
                            select {
                                class: "fgc-native-select",
                                aria_label: "Match winner",
                                disabled: !has_scores,
                                value: winner.as_str(),
                                onchange: move |event| {
                                    let next = match event.value().as_str() {
                                        "home" => ScheduleWinner::Home,
                                        "away" => ScheduleWinner::Away,
                                        _ => ScheduleWinner::None,
                                    };
                                    store.mutate(|state| {
                                        if let Some(item) = state.settings.display.schedule.matches.get_mut(index) {
                                            item.winner = next;
                                        }
                                    });
                                },
                                option { value: "none", selected: winner == ScheduleWinner::None, "None" }
                                option { value: "home", selected: winner == ScheduleWinner::Home, "Home team" }
                                option { value: "away", selected: winner == ScheduleWinner::Away, "Away team" }
                            }
                        }
                    }
                }
            }
        }
    }
}

/// One fixture listed in the Bracket schedule panel.
#[derive(Clone, PartialEq)]
struct BracketFixture {
    /// Fixture identifier.
    id: MatchId,
    /// Round or group name.
    stage: String,
    /// Fixture number label, such as `M1`.
    number: String,
    /// Home team name, or `TBD`.
    home: String,
    /// Away team name, or `TBD`.
    away: String,
}

/// Per-tournament fixture customisation: times, dates, hidden and order.
#[component]
fn BracketSchedulePanel(
    tournaments: Vec<Tournament>,
    teams: Vec<Team>,
    overrides: Vec<ScheduleOverride>,
    order: Vec<MatchId>,
) -> Element {
    let store = use_context::<AppStore>();
    let mut reorder_tournament = use_signal(|| None::<TournamentId>);
    let mut reorder_draft = use_signal(Vec::<MatchId>::new);
    let mut drag_fixture = use_signal(|| None::<MatchId>);
    let mut drop_fixture = use_signal(|| None::<MatchId>);
    let mut drag_pointer = use_signal(|| None::<(f64, f64)>);
    let mut drag_label = use_signal(|| None::<String>);
    let active_tournament = reorder_tournament();

    rsx! {
        Panel {
            title: "Bracket schedule".to_owned(),
            class: "fgc-schedule-view__panel fgc-schedule-bracket".to_owned(),
            for tournament in tournaments.iter() {
                {
                    let fixtures = tournament_fixtures(tournament, &teams, &order);
                    let tournament_id = tournament.id.clone();
                    let reordering = active_tournament.as_ref() == Some(&tournament_id);
                    let fixture_ids: Vec<MatchId> =
                        fixtures.iter().map(|fixture| fixture.id.clone()).collect();
                    let display_order = fixture_ids.clone();
                    let can_reorder = fixtures.len() >= 2;
                    let enter_id = tournament_id.clone();
                    rsx! {
                        section { key: "{tournament.id}", class: "fgc-schedule-bracket__tournament",
                            div { class: "fgc-schedule-bracket__head",
                                h3 { class: "fgc-schedule-bracket__name", "{tournament.name}" }
                                div { class: "fgc-actions",
                                    if reordering {
                                        Button {
                                            variant: ButtonVariant::Primary,
                                            size: ButtonSize::Sm,
                                            onclick: move |_| {
                                                let next_order = reorder_draft();
                                                let ids = fixture_ids.clone();
                                                store.mutate(move |state| {
                                                    let schedule = &mut state.settings.display.schedule;
                                                    schedule.bracket_order.retain(|id| !ids.contains(id));
                                                    for id in next_order {
                                                        if !schedule.bracket_order.contains(&id) {
                                                            schedule.bracket_order.push(id);
                                                        }
                                                    }
                                                });
                                                reorder_tournament.set(None);
                                                reorder_draft.set(Vec::new());
                                                drag_fixture.set(None);
                                                drop_fixture.set(None);
                                                drag_pointer.set(None);
                                                drag_label.set(None);
                                            },
                                            "Save"
                                        }
                                        Button {
                                            variant: ButtonVariant::Outline,
                                            size: ButtonSize::Sm,
                                            onclick: move |_| {
                                                reorder_tournament.set(None);
                                                reorder_draft.set(Vec::new());
                                                drag_fixture.set(None);
                                                drop_fixture.set(None);
                                                drag_pointer.set(None);
                                                drag_label.set(None);
                                            },
                                            "Cancel"
                                        }
                                    } else {
                                        Button {
                                            variant: ButtonVariant::Secondary,
                                            size: ButtonSize::Sm,
                                            disabled: !can_reorder,
                                            onclick: move |_| {
                                                reorder_draft.set(display_order.clone());
                                                drag_fixture.set(None);
                                                drop_fixture.set(None);
                                                drag_pointer.set(None);
                                                drag_label.set(None);
                                                reorder_tournament.set(Some(enter_id.clone()));
                                            },
                                            "Reorder"
                                        }
                                    }
                                }
                            }
                            if reordering {
                                FixtureOrganizer {
                                    fixtures: fixtures.clone(),
                                    draft: reorder_draft,
                                    drag: drag_fixture,
                                    drop: drop_fixture,
                                    pointer: drag_pointer,
                                    label: drag_label,
                                }
                            } else if fixtures.is_empty() {
                                p { class: "fgc-note", "No fixtures yet." }
                            } else {
                                div { class: "fgc-schedule-bracket__list",
                                    for fixture in fixtures.iter() {
                                        BracketFixtureRow {
                                            key: "{fixture.id}",
                                            fixture: fixture.clone(),
                                            override_entry: overrides
                                                .iter()
                                                .find(|entry| entry.match_id == fixture.id)
                                                .cloned(),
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

/// Compact organiser for one tournament's bracket fixtures.
#[component]
fn FixtureOrganizer(
    fixtures: Vec<BracketFixture>,
    draft: Signal<Vec<MatchId>>,
    drag: Signal<Option<MatchId>>,
    drop: Signal<Option<MatchId>>,
    pointer: Signal<Option<(f64, f64)>>,
    label: Signal<Option<String>>,
) -> Element {
    let order = draft();
    let dragged = drag();
    let drop_before = drop();

    rsx! {
        div {
            class: "fgc-schedule-organizer fgc-seed-drag-surface",
            onpointermove: move |event: PointerEvent| {
                let point = event.client_coordinates();
                pointer.set(Some((point.x, point.y)));
            },
            onpointerup: move |_| {
                drag.set(None);
                drop.set(None);
                pointer.set(None);
                label.set(None);
            },
            onpointercancel: move |_| {
                drag.set(None);
                drop.set(None);
                pointer.set(None);
                label.set(None);
            },
            onpointerleave: move |_| {
                if drag().is_some() {
                    drag.set(None);
                    drop.set(None);
                    pointer.set(None);
                    label.set(None);
                }
            },
            if order.is_empty() {
                p { class: "fgc-note", "No fixtures to reorder." }
            }
            for (position, fixture_id) in order.iter().cloned().enumerate() {
                {
                    let summary = fixtures
                        .iter()
                        .find(|fixture| fixture.id == fixture_id)
                        .map_or_else(|| fixture_id.to_string(), fixture_summary);
                    let is_last = position + 1 >= order.len();
                    let row_class = if dragged.as_ref() == Some(&fixture_id) {
                        "fgc-schedule-organizer__row fgc-schedule-organizer__row--dragging"
                    } else if drop_before.as_ref() == Some(&fixture_id) {
                        "fgc-schedule-organizer__row fgc-schedule-organizer__row--drop-before"
                    } else {
                        "fgc-schedule-organizer__row"
                    };
                    let target_id = fixture_id.clone();
                    let hover_id = fixture_id.clone();
                    let leave_id = fixture_id.clone();
                    let drag_id = fixture_id.clone();
                    let drag_summary = summary.clone();
                    rsx! {
                        div {
                            key: "{fixture_id}",
                            class: row_class,
                            onpointerenter: move |_| {
                                if drag().is_some() && drag().as_ref() != Some(&hover_id) && drop().as_ref() != Some(&hover_id) {
                                    drop.set(Some(hover_id.clone()));
                                }
                            },
                            onpointerleave: move |_| {
                                if drop().as_ref() == Some(&leave_id) {
                                    drop.set(None);
                                }
                            },
                            onpointerup: move |event: PointerEvent| {
                                event.stop_propagation();
                                let Some(source) = drag() else {
                                    drop.set(None);
                                    return;
                                };
                                if source != target_id {
                                    let next = reordered_ids(&draft(), &source, Some(&target_id));
                                    draft.set(next);
                                }
                                drag.set(None);
                                drop.set(None);
                                pointer.set(None);
                                label.set(None);
                            },
                            onpointercancel: move |_| {
                                drag.set(None);
                                drop.set(None);
                                pointer.set(None);
                                label.set(None);
                            },
                            button {
                                r#type: "button",
                                class: "fgc-schedule-organizer__handle",
                                aria_label: "Drag fixture to reorder",
                                title: "Drag to reorder",
                                onpointerdown: move |event: PointerEvent| {
                                    event.prevent_default();
                                    drag.set(Some(drag_id.clone()));
                                    drop.set(None);
                                    let point = event.client_coordinates();
                                    pointer.set(Some((point.x, point.y)));
                                    label.set(Some(drag_summary.clone()));
                                },
                                "\u{2195}"
                            }
                            span { class: "fgc-schedule-organizer__label", "{summary}" }
                            div { class: "fgc-schedule-organizer__actions",
                                Button {
                                    variant: ButtonVariant::Ghost,
                                    size: ButtonSize::Sm,
                                    disabled: position == 0,
                                    aria_label: "Move fixture up",
                                    title: "Move up",
                                    onclick: move |_| {
                                        let next = shifted_order(&draft(), position, -1);
                                        draft.set(next);
                                        drag.set(None);
                                        drop.set(None);
                                        pointer.set(None);
                                        label.set(None);
                                    },
                                    "\u{2191}"
                                }
                                Button {
                                    variant: ButtonVariant::Ghost,
                                    size: ButtonSize::Sm,
                                    disabled: is_last,
                                    aria_label: "Move fixture down",
                                    title: "Move down",
                                    onclick: move |_| {
                                        let next = shifted_order(&draft(), position, 1);
                                        draft.set(next);
                                        drag.set(None);
                                        drop.set(None);
                                        pointer.set(None);
                                        label.set(None);
                                    },
                                    "\u{2193}"
                                }
                            }
                        }
                    }
                }
            }
            ScheduleDragGhost { pointer, label }
        }
    }
}
/// One quiet row of the Bracket schedule panel.
#[component]
fn BracketFixtureRow(fixture: BracketFixture, override_entry: Option<ScheduleOverride>) -> Element {
    let store = use_context::<AppStore>();
    let time = override_entry
        .as_ref()
        .map_or_else(String::new, |entry| entry.time.clone());
    let date = override_entry
        .as_ref()
        .map_or_else(String::new, |entry| entry.date.clone());
    let hidden = override_entry.as_ref().is_some_and(|entry| entry.hidden);
    let has_override = override_entry.is_some();
    let time_id = fixture.id.clone();
    let date_id = fixture.id.clone();
    let hidden_id = fixture.id.clone();
    let clear_id = fixture.id.clone();
    let teams_label = format!("{} v {}", fixture.home, fixture.away);

    rsx! {
        div { class: "fgc-schedule-bracket__row",
            div { class: "fgc-schedule-bracket__meta",
                span { class: "fgc-schedule-bracket__stage", "{fixture.stage}" }
                span { class: "fgc-schedule-bracket__number", "{fixture.number}" }
            }
            span { class: "fgc-schedule-bracket__teams", "{teams_label}" }
            Field { label: "Time".to_owned(),
                Input {
                    r#type: "text",
                    value: "{time}",
                    aria_label: "Bracket fixture {fixture.number} time",
                    placeholder: "19:30",
                    oninput: move |event: FormEvent| {
                        let value = event.value();
                        update_override(store, &time_id, |entry| entry.time = value);
                    },
                }
            }
            Field { label: "Date".to_owned(),
                Input {
                    r#type: "text",
                    value: "{date}",
                    aria_label: "Bracket fixture {fixture.number} date",
                    placeholder: "Dec 26",
                    oninput: move |event: FormEvent| {
                        let value = event.value();
                        update_override(store, &date_id, |entry| entry.date = value);
                    },
                }
            }
            div { class: "fgc-schedule-bracket__hidden",
                span { class: "fgc-schedule-bracket__hidden-label", "Hidden" }
                Switch {
                    checked: hidden,
                    aria_label: "Hide bracket fixture {fixture.number} from the schedule board",
                    on_checked_change: move |checked| {
                        update_override(store, &hidden_id, |entry| entry.hidden = checked);
                    },
                }
            }
            Button {
                variant: ButtonVariant::Ghost,
                size: ButtonSize::Xs,
                disabled: !has_override,
                aria_label: "Clear overrides for bracket fixture {fixture.number}",
                onclick: move |_| clear_override(store, &clear_id),
                "Clear"
            }
        }
    }
}

/// Writes one override field for a fixture and removes the entry once every
/// field is cleared.
fn update_override(
    store: AppStore,
    match_id: &MatchId,
    update: impl FnOnce(&mut ScheduleOverride),
) {
    let id = match_id.clone();
    store.mutate(move |state| {
        let overrides = &mut state.settings.display.schedule.bracket_overrides;
        let position = overrides.iter().position(|entry| entry.match_id == id);
        let mut entry = position
            .map(|index| overrides.remove(index))
            .unwrap_or_else(|| ScheduleOverride {
                match_id: id.clone(),
                ..ScheduleOverride::default()
            });
        update(&mut entry);
        if entry.time.trim().is_empty() && entry.date.trim().is_empty() && !entry.hidden {
            return;
        }
        overrides.push(entry);
    });
}

/// Removes every override for a fixture.
fn clear_override(store: AppStore, match_id: &MatchId) {
    let id = match_id.clone();
    store.mutate(move |state| {
        state
            .settings
            .display
            .schedule
            .bracket_overrides
            .retain(|entry| entry.match_id != id);
    });
}

/// Lists every fixture of a tournament in the order the board shows them.
fn tournament_fixtures(
    tournament: &Tournament,
    teams: &[Team],
    order: &[MatchId],
) -> Vec<BracketFixture> {
    let mut fixtures = Vec::new();
    for round in tournament
        .winners
        .iter()
        .chain(&tournament.losers)
        .chain(&tournament.grand_final)
    {
        for game in &round.matches {
            fixtures.push(BracketFixture {
                id: game.id.clone(),
                stage: round.name.clone(),
                number: format!("M{}", game.number),
                home: fixture_team_name(teams, game.slot1.as_ref()),
                away: fixture_team_name(teams, game.slot2.as_ref()),
            });
        }
    }
    let mut group_counts: HashMap<GroupId, usize> = HashMap::new();
    for fixture in &tournament.group_matches {
        let ordinal = group_counts.entry(fixture.group.clone()).or_insert(0);
        *ordinal += 1;
        let stage = tournament
            .groups
            .iter()
            .find(|group| group.id == fixture.group)
            .map_or_else(String::new, |group| group.name.clone());
        fixtures.push(BracketFixture {
            id: fixture.id.clone(),
            stage,
            number: format!("F{ordinal}"),
            home: fixture_team_name(teams, fixture.team1.as_ref()),
            away: fixture_team_name(teams, fixture.team2.as_ref()),
        });
    }
    fixtures.sort_by_key(|fixture| {
        order
            .iter()
            .position(|id| id == &fixture.id)
            .map_or((1usize, 0usize), |position| (0usize, position))
    });
    fixtures
}

/// Team name for a bracket slot, or `TBD` when the slot is empty.
fn fixture_team_name(teams: &[Team], id: Option<&TeamId>) -> String {
    let Some(id) = id else {
        return "TBD".to_owned();
    };
    teams.iter().find(|team| &team.id == id).map_or_else(
        || id.to_string(),
        |team| {
            if team.name.trim().is_empty() {
                "TBD".to_owned()
            } else {
                team.name.clone()
            }
        },
    )
}

/// Team name for a hand-entered match row.
fn match_side_name(teams: &[Team], team_id: Option<&TeamId>, custom: &str) -> String {
    if let Some(id) = team_id
        && let Some(team) = teams.iter().find(|team| &team.id == id)
    {
        return team.name.clone();
    }
    let custom = custom.trim();
    if custom.is_empty() {
        "TBD".to_owned()
    } else {
        custom.to_owned()
    }
}

/// Summary line shown in the reorder organiser.
fn match_summary(number: usize, entry: &ScheduleMatch, teams: &[Team]) -> String {
    let home = match_side_name(teams, entry.home_team_id.as_ref(), &entry.home);
    let away = match_side_name(teams, entry.away_team_id.as_ref(), &entry.away);
    let time = entry.time.trim();
    if time.is_empty() {
        format!("Match {number} — {home} v {away}")
    } else {
        format!("Match {number} — {time} {home} v {away}")
    }
}

/// Summary line shown for a bracket fixture in the reorder organiser.
fn fixture_summary(fixture: &BracketFixture) -> String {
    let stage = fixture.stage.trim();
    if stage.is_empty() {
        format!("{} — {} v {}", fixture.number, fixture.home, fixture.away)
    } else {
        format!(
            "{stage} · {} — {} v {}",
            fixture.number, fixture.home, fixture.away
        )
    }
}

/// Returns the order after moving `dragged` into the slot occupied by `target`.
///
/// The destination index is read from the original order, matching the seed
/// reorder helper in the tournament preview.
fn reordered_ids<T: Clone + PartialEq>(order: &[T], dragged: &T, target: Option<&T>) -> Vec<T> {
    let index = target
        .and_then(|target| order.iter().position(|existing| existing == target))
        .unwrap_or(order.len().saturating_sub(1));
    let mut next: Vec<T> = order
        .iter()
        .filter(|item| *item != dragged)
        .cloned()
        .collect();
    next.insert(index.min(next.len()), dragged.clone());
    next
}

/// Moves the item at `position` one slot up (`delta = -1`) or down (`delta = 1`).
fn shifted_order<T: Clone>(order: &[T], position: usize, delta: isize) -> Vec<T> {
    let mut next = order.to_vec();
    if position >= next.len() {
        return next;
    }
    let target = if delta < 0 {
        let Some(target) = position.checked_sub(1) else {
            return next;
        };
        target
    } else {
        let target = position + 1;
        if target >= next.len() {
            return next;
        }
        target
    };
    next.swap(position, target);
    next
}

fn parse_score(value: &str) -> Option<u32> {
    let trimmed = value.trim();
    if trimmed.is_empty() {
        return None;
    }
    trimmed.parse::<u32>().ok()
}

#[cfg(test)]
mod tests {
    use super::shifted_order;

    #[test]
    fn shifted_order_moves_items_up_and_down_without_wrapping() {
        let order = vec![10, 20, 30];
        assert_eq!(shifted_order(&order, 1, -1), vec![20, 10, 30]);
        assert_eq!(shifted_order(&order, 1, 1), vec![10, 30, 20]);
        assert_eq!(shifted_order(&order, 0, -1), vec![10, 20, 30]);
        assert_eq!(shifted_order(&order, 2, 1), vec![10, 20, 30]);
        assert_eq!(shifted_order(&order, 5, 1), vec![10, 20, 30]);
    }
}
