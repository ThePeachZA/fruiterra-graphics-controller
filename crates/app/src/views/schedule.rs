//! Schedule destination: upcoming matches for the standalone schedule overlay.

use dioxus::prelude::*;
use fgc_core::{MAX_SCHEDULE_MATCHES, ScheduleMatch, ScheduleWinner, Team, TeamId};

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
    drop(snapshot);
    let show_date = settings.show_date;
    let matches = settings.matches.clone();
    let can_add = matches.len() < MAX_SCHEDULE_MATCHES;

    rsx! {
        div { class: "fgc-view fgc-stack fgc-schedule-view",
            Panel {
                title: "Schedule overlay".to_owned(),
                description: "Up to five matches. Saved matches and the current match take priority, then tournament fixtures; these rows are the fallback when no match or tournament data exists.".to_owned(),
                class: "fgc-schedule-view__panel".to_owned(),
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
                div { class: "fgc-schedule-list",
                    if matches.is_empty() {
                        p { class: "fgc-note", "No matches yet. Add one to show it on schedule.html." }
                    }
                    for (index, entry) in matches.iter().cloned().enumerate() {
                        ScheduleRow { key: "{index}", index, total: matches.len(), show_date, entry, teams: teams.clone() }
                    }
                }
                div { class: "fgc-actions",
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
                    p { class: "fgc-note", "{matches.len()} / {MAX_SCHEDULE_MATCHES} shown" }
                }
            }
        }
    }
}

#[component]
fn ScheduleRow(
    index: usize,
    total: usize,
    show_date: bool,
    entry: ScheduleMatch,
    teams: Vec<Team>,
) -> Element {
    let store = use_context::<AppStore>();
    let has_score = entry.home_score.is_some() || entry.away_score.is_some();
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

    rsx! {
        div { class: "fgc-schedule-row",
            div { class: "fgc-schedule-row__head",
                p { class: "fgc-schedule-row__title", "Match {index + 1}" }
                div { class: "fgc-actions",
                    Button {
                        variant: ButtonVariant::Ghost,
                        size: ButtonSize::Xs,
                        disabled: index == 0,
                        onclick: move |_| {
                            store.mutate(|state| {
                                let list = &mut state.settings.display.schedule.matches;
                                if index > 0 && index < list.len() {
                                    list.swap(index - 1, index);
                                }
                            });
                        },
                        "Up"
                    }
                    Button {
                        variant: ButtonVariant::Ghost,
                        size: ButtonSize::Xs,
                        disabled: index + 1 >= total,
                        onclick: move |_| {
                            store.mutate(|state| {
                                let list = &mut state.settings.display.schedule.matches;
                                if index + 1 < list.len() {
                                    list.swap(index, index + 1);
                                }
                            });
                        },
                        "Down"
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

            div { class: "fgc-schedule-row__grid",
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

            div { class: "fgc-schedule-row__grid fgc-schedule-row__grid--score",
                Field { label: "Home score".to_owned(), hint: Some("Leave both blank for VS.".to_owned()),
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
                Field { label: "Away score".to_owned(), hint: Some("Leave both blank for VS.".to_owned()),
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
                ToggleRow {
                    title: "Completed".to_owned(),
                    hint: Some(if has_score { "Score will show on the overlay.".to_owned() } else { "Mark when the match is finished.".to_owned() }),
                    Switch {
                        checked: completed,
                        aria_label: "Match completed",
                        on_checked_change: move |checked| {
                            store.mutate(|state| {
                                if let Some(item) = state.settings.display.schedule.matches.get_mut(index) {
                                    item.completed = checked;
                                    if !checked {
                                        item.winner = ScheduleWinner::None;
                                    }
                                }
                            });
                        },
                    }
                }
                Field { label: "Winner".to_owned(),
                    select {
                        class: "fgc-native-select",
                        aria_label: "Match winner",
                        disabled: !completed,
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

fn parse_score(value: &str) -> Option<u32> {
    let trimmed = value.trim();
    if trimmed.is_empty() {
        return None;
    }
    trimmed.parse::<u32>().ok()
}
