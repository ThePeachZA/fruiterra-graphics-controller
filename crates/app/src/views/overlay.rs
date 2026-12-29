//! Overlay destination: server controls and OBS Browser Source URLs.

use std::time::{Duration, Instant};

use dioxus::prelude::*;
use dioxus_primitives::toast::{ToastOptions, use_toast};
use fgc_core::{
    AdvertTransition, AssetCategory, AssetId, DowntimeScreen, ThemePreset, TournamentId,
};
use fgc_server::{AssetMode, ServerStatus};

use crate::assets_io::{open_browser, open_overlays_folder};
use crate::components::asset_picker::AssetPicker;
use crate::components::button::{Button, ButtonSize, ButtonVariant};
use crate::components::input::Input;
use crate::components::switch::Switch;
use crate::components::{Disclosure, Field, KeyValue, KeyValues, Panel, ToggleRow};
use crate::remote_access::{self, OverlayUrlGroup};
use crate::server::{
    DEFAULT_PORT, OVERLAY_FILES, SCENE_OVERLAY_FILES, overlay_source_files,
    overlay_url_with_background,
};
use crate::state::AppStore;
use crate::status::{broadcast_age_text, client_count_text, status_text, status_tone};

#[derive(Clone, Copy, PartialEq, Eq)]
enum OverlayTab {
    Setup,
    Appearance,
}

impl OverlayTab {
    const ALL: [Self; 2] = [Self::Setup, Self::Appearance];
    fn label(self) -> &'static str {
        match self {
            Self::Setup => "Setup",
            Self::Appearance => "Appearance",
        }
    }
}

/// Server lifecycle controls and copyable Browser Source URLs.
#[component]
pub fn OverlayView() -> Element {
    let store = use_context::<AppStore>();
    let server = store.server();
    let status = server.status();
    let busy = server.busy();
    let mut tab = use_signal(|| OverlayTab::Setup);

    let asset_mode = server.asset_mode();
    let state = store.state();
    let settings = {
        let snapshot = state.read();
        snapshot.settings.clone()
    };
    let port_text = use_signal(|| settings.overlay.port.to_string());
    let port_error = use_signal(|| None::<String>);
    let overlays_path = fgc_core::overlays_override_dir().map_or_else(
        |_| "Unavailable".to_owned(),
        |path| path.display().to_string(),
    );
    let team_colors = settings.display.team_colors_enabled;
    let ending_text = settings.display.ending_text;
    let ending_show_credits = settings.display.ending_show_credits;
    let ending_credits = settings.display.ending_credits.clone();
    let ending_show_replays = settings.display.ending_show_replays;
    let ending_replay_source = settings.display.ending_replay_source.clone();
    let ending_replay_audio = settings.display.ending_replay_audio;
    let starting_screen = settings.display.downtime.starting.clone();
    let intermission_screen = settings.display.downtime.intermission.clone();
    let use_tournament_heading = settings.display.use_tournament_heading;
    let heading_tournament_id = settings.display.heading_tournament_id.clone();
    let heading_custom_text = settings.display.heading_custom_text.clone();
    let tournaments = {
        let snapshot = state.read();
        snapshot.tournaments.clone()
    };

    let running = matches!(&status, ServerStatus::Running { .. });
    let tone = status_tone(&status);
    let label = status_text(&status);
    let _urls_visible = store.urls_visible();
    let overlays_visible = store.overlays_visible();
    let background_opaque = store.background_opaque();
    let mut clock = use_signal(Instant::now);

    use_future(move || async move {
        loop {
            tokio::time::sleep(Duration::from_secs(1)).await;
            clock.set(Instant::now());
        }
    });

    let clients = match &status {
        ServerStatus::Running { clients, .. } => *clients,
        _ => 0,
    };
    let last_broadcast_age = server
        .last_broadcast()
        .map(|last| clock.read().saturating_duration_since(last));
    let needs_reconnect = running && clients == 0;
    let active = tab();

    rsx! {
        div { class: "fgc-view fgc-stack fgc-overlay",
            div { class: "fgc-tabs",
                for item in OverlayTab::ALL {
                    button {
                        key: "{item.label()}",
                        r#type: "button",
                        aria_pressed: active == item,
                        class: if active == item { "fgc-tab fgc-tab--active" } else { "fgc-tab" },
                        onclick: move |_| tab.set(item),
                        "{item.label()}"
                    }
                }
            }
            if active == OverlayTab::Setup {
            div { class: "fgc-overlay__grid fgc-overlay__grid--setup",
            Panel {
                title: "Overlay server".to_owned(),
                description: "Start the local server and control the live overlays.".to_owned(),
                class: "fgc-overlay__panel fgc-overlay__panel--server".to_owned(),
                div { class: "fgc-status-row",
                    span { class: "fgc-status fgc-status--{tone}",
                        span { class: "fgc-dot fgc-dot--{tone}" }
                        "{label}"
                    }
                }
                KeyValues {
                    KeyValue {
                        label: "Overlay files".to_owned(),
                        value: OVERLAY_FILES.len().to_string(),
                    }
                    KeyValue {
                        label: "Live overlays".to_owned(),
                        value: if overlays_visible { "Visible".to_owned() } else { "Hidden".to_owned() },
                    }
                    KeyValue {
                        label: "Background".to_owned(),
                        value: if background_opaque { "Opaque".to_owned() } else { "Transparent".to_owned() },
                    }
                    KeyValue {
                        label: "Connected clients".to_owned(),
                        value: client_count_text(clients),
                    }
                    KeyValue {
                        label: "Last broadcast".to_owned(),
                        value: broadcast_age_text(last_broadcast_age),
                    }
                }
                div { class: "fgc-actions",
                    Button {
                        variant: ButtonVariant::Outline,
                        disabled: !running || busy,
                        aria_pressed: overlays_visible,
                        onclick: move |_| store.set_overlays_visible(!overlays_visible),
                        if overlays_visible { "Hide overlays" } else { "Show overlays" }
                    }
                    if running {
                        Button {
                            variant: ButtonVariant::Secondary,
                            disabled: busy,
                            onclick: move |_| store.stop_server(),
                            "Stop server"
                        }
                        Button {
                            variant: ButtonVariant::Outline,
                            disabled: busy,
                            onclick: move |_| store.restart_server(),
                            "Restart"
                        }
                    } else {
                        Button {
                            variant: ButtonVariant::Primary,
                            disabled: busy,
                            onclick: move |_| store.start_server(),
                            "Start server"
                        }
                    }
                }
                Field {
                    label: "Port".to_owned(),
                    hint: Some(format!("Default {DEFAULT_PORT}")),
                    error: port_error(),
                    div { class: "fgc-inline",
                        Input {
                            r#type: "number",
                            min: "1",
                            max: "65535",
                            value: "{port_text}",
                            aria_label: "Overlay server port",
                            oninput: move |event: FormEvent| {
                                set_port_text(port_text, event.value());
                            },
                            onkeydown: move |event: KeyboardEvent| {
                                if event.key() == Key::Enter {
                                    apply_port(store, port_text, port_error);
                                }
                            },
                        }
                        Button {
                            variant: ButtonVariant::Outline,
                            onclick: move |_| apply_port(store, port_text, port_error),
                            "Apply"
                        }
                    }
                }
                ToggleRow {
                    title: "Start server on launch".to_owned(),
                    hint: Some(
                        "Start the overlay server as soon as the application opens."
                            .to_owned(),
                    ),
                    Switch {
                        checked: settings.overlay.auto_start,
                        aria_label: "Start server on launch",
                        on_checked_change: move |value| store.set_auto_start(value),
                    }
                }
                Field {
                    label: "Asset URLs".to_owned(),
                    hint: Some(
                        "Served URLs keep payloads small. Inline data URLs embed every image in each message."
                            .to_owned(),
                    ),
                    select {
                        class: "fgc-native-select",
                        value: if asset_mode == AssetMode::Served { "served" } else { "data-url" },
                        aria_label: "Asset URL mode",
                        onchange: move |event| {
                            let mode = if event.value() == "data-url" {
                                AssetMode::DataUrl
                            } else {
                                AssetMode::Served
                            };
                            store.set_asset_mode(mode);
                        },
                        option { value: "served", "Served URLs (/assets/…)" }
                        option { value: "data-url", "Inline data URLs" }
                    }
                }
                ToggleRow {
                    title: "Opaque background".to_owned(),
                    hint: Some(
                        "Use a solid background instead of transparency."
                            .to_owned(),
                    ),
                    Switch {
                        checked: background_opaque,
                        disabled: !running || busy,
                        aria_label: "Opaque background",
                        on_checked_change: move |value| store.set_background_opaque(value),
                    }
                }

                if needs_reconnect {
                    p { class: "fgc-note", role: "status",
                        "No Browser Sources are connected. Open or refresh an OBS Browser Source to reconnect."
                    }
                }
            }
            Panel {
                title: "Overlay files".to_owned(),
                description: "Replace built-in overlay files locally.".to_owned(),
                class: "fgc-overlay__panel fgc-overlay__panel--files".to_owned(),
                KeyValues {
                    KeyValue { label: "Overlays folder".to_owned(), value: overlays_path }
                }
                div { class: "fgc-actions",
                    Button {
                        variant: ButtonVariant::Outline,
                        onclick: move |_| {
                            match open_overlays_folder() {
                                Ok(directory) => store.notify(format!(
                                    "Opened {}.",
                                    directory.display()
                                )),
                                Err(error) => store.report_error(error),
                            }
                        },
                        "Open overlays folder"
                    }
                }
                p { class: "fgc-note",
                    "Put an overlay HTML file in this folder to override it. Missing or broken files fall back to the built-in version."
                }
            }
            AutoOverlayController {}
            Panel {
                title: "Stream ending".to_owned(),
                description: "Closing text, optional scrolling credits and replay videos.".to_owned(),
                class: "fgc-overlay__panel fgc-overlay__panel--ending".to_owned(),
                Field {
                    label: "Ending text".to_owned(),
                    hint: Some("Shown by ending.html and the tenth auto-overlay scene (key 0). Also the closing line after credits finish. Leave empty for a blank ending.".to_owned()),
                    textarea {
                        class: "fgc-native-textarea",
                        value: "{ending_text}",
                        aria_label: "Ending text",
                        oninput: move |event: FormEvent| {
                            let value = event.value();
                            store.mutate(|state| {
                                state.settings.display.ending_text = value;
                            });
                        }
                    }
                }
                ToggleRow {
                    title: "Show credits".to_owned(),
                    hint: Some("Scrolls the credits upward, then shows the ending text.".to_owned()),
                    Switch {
                        checked: ending_show_credits,
                        aria_label: "Show credits on ending overlay",
                        on_checked_change: move |checked| {
                            store.mutate(|state| {
                                state.settings.display.ending_show_credits = checked;
                            });
                        }
                    }
                }
                Field {
                    label: "Credits (Markdown)".to_owned(),
                    hint: Some("Plain Markdown: headings with #, lists with -, **bold**, *italic*, a line with --- separates sections.".to_owned()),
                    textarea {
                        class: "fgc-native-textarea",
                        value: "{ending_credits}",
                        aria_label: "Ending credits Markdown",
                        oninput: move |event: FormEvent| {
                            let value = event.value();
                            store.mutate(|state| {
                                state.settings.display.ending_credits = value;
                            });
                        }
                    }
                }
                ToggleRow {
                    title: "Play replays".to_owned(),
                    hint: Some("Plays replay videos beside the credits, or on their own when credits are off.".to_owned()),
                    Switch {
                        checked: ending_show_replays,
                        aria_label: "Play replays on ending overlay",
                        on_checked_change: move |checked| {
                            store.mutate(|state| {
                                state.settings.display.ending_show_replays = checked;
                            });
                        }
                    }
                }
                Field {
                    label: "Replays folder or video".to_owned(),
                    hint: Some("A local folder of .mp4/.webm clips, a single local video file, or an http(s) video URL. Local files only play on the machine running the app.".to_owned()),
                    Input {
                        r#type: "text",
                        value: "{ending_replay_source}",
                        aria_label: "Ending replay source",
                        oninput: move |event: FormEvent| {
                            let value = event.value();
                            store.mutate(|state| {
                                state.settings.display.ending_replay_source = value;
                            });
                        },
                    }
                }
                ToggleRow {
                    title: "Replay sound".to_owned(),
                    hint: Some("Plays replay videos with their sound. The last choice is saved with your settings.".to_owned()),
                    Switch {
                        checked: ending_replay_audio,
                        aria_label: "Play ending replay audio",
                        on_checked_change: move |checked| {
                            store.mutate(|state| {
                                state.settings.display.ending_replay_audio = checked;
                            });
                        }
                    }
                }
            }
            DowntimeScreenPanel {
                slot: "starting",
                title: "Starting screen".to_owned(),
                description: "Shown by starting.html before the broadcast begins.".to_owned(),
                screen: starting_screen,
            }
            DowntimeScreenPanel {
                slot: "intermission",
                title: "Intermission screen".to_owned(),
                description: "Shown by intermission.html during a break.".to_owned(),
                screen: intermission_screen,
            }
            Panel {
                title: "Screen heading".to_owned(),
                description: "The top line shown on the ending, schedule, starting and intermission overlays.".to_owned(),
                class: "fgc-overlay__panel fgc-overlay__panel--heading".to_owned(),
                ToggleRow {
                    title: "Use the tournament name".to_owned(),
                    hint: Some("Replaces each screen's own title with a tournament heading. With Auto schedule and one tournament selected its name is used automatically.".to_owned()),
                    Switch {
                        checked: use_tournament_heading,
                        aria_label: "Use the tournament name as the screen heading",
                        on_checked_change: move |checked| {
                            store.mutate(|state| {
                                state.settings.display.use_tournament_heading = checked;
                            });
                        }
                    }
                }
                Field {
                    label: "Combined / custom heading".to_owned(),
                    hint: Some("Used when Auto schedule covers multiple tournaments. Leave empty to use the tournament picked below (or the first selected tournament).".to_owned()),
                    Input {
                        r#type: "text",
                        value: "{heading_custom_text}",
                        aria_label: "Custom screen heading",
                        oninput: move |event: FormEvent| {
                            let value = event.value();
                            store.mutate(|state| {
                                state.settings.display.heading_custom_text = value;
                            });
                        },
                    }
                }
                Field {
                    label: "Tournament".to_owned(),
                    hint: Some("Which tournament name the overlays show when a custom heading is not set.".to_owned()),
                    select {
                        class: "fgc-native-select",
                        aria_label: "Heading tournament",
                        value: heading_tournament_id.as_ref().map(ToString::to_string).unwrap_or_default(),
                        onchange: move |event| {
                            let next = event.value();
                            let chosen = (!next.is_empty()).then(|| TournamentId::from_raw(next));
                            store.mutate(|state| {
                                state.settings.display.heading_tournament_id = chosen;
                            });
                        },
                        option { value: "", "No tournament" }
                        for tournament in tournaments.iter() {
                            option {
                                key: "{tournament.id}",
                                value: "{tournament.id}",
                                selected: heading_tournament_id.as_ref() == Some(&tournament.id),
                                "{tournament.name}"
                            }
                        }
                    }
                }
            }
            OverlayUrls {}
            }
            } else {
            div { class: "fgc-overlay__grid fgc-overlay__grid--appearance",
            Panel {
                title: "Overlay appearance".to_owned(),
                description: "Choose what the overlays show.".to_owned(),
                class: "fgc-overlay__panel fgc-overlay__panel--appearance".to_owned(),
                ToggleRow {
                    title: "Team colours".to_owned(),
                    hint: Some(
                        if team_colors {
                            "Team colours are used on the overlays.".to_owned()
                        } else {
                            "Default white background with black text.".to_owned()
                        },
                    ),
                    Switch {
                        checked: team_colors,
                        aria_label: "Team colours",
                        on_checked_change: move |checked| {
                            store.mutate(|state| {
                                state.settings.display.team_colors_enabled = checked;
                            });
                        },
                    }
                }
                ToggleRow {
                    title: "Team abbreviations".to_owned(),
                    hint: None,
                    Switch {
                        checked: settings.display.team_abbreviations,
                        aria_label: "Team abbreviations",
                        on_checked_change: move |checked| {
                            store.mutate(|state| {
                                state.settings.display.team_abbreviations = checked;
                            });
                        },
                    }
                }
            }
            Panel {
                title: "Branding".to_owned(),
                description: "Tournament logo and watermark used by the overlays.".to_owned(),
                class: "fgc-overlay__panel fgc-overlay__panel--branding".to_owned(),
                AssetPicker {
                    label: "Tournament logo".to_owned(),
                    category: AssetCategory::Logo,
                    value: settings.display.tournament_logo.clone(),
                    on_change: move |value: Option<AssetId>| {
                        store.mutate(|state| state.settings.display.tournament_logo = value);
                    },
                }
                AssetPicker {
                    label: "Watermark".to_owned(),
                    category: AssetCategory::Logo,
                    value: settings.display.watermark_logo.clone(),
                    on_change: move |value: Option<AssetId>| {
                        store.mutate(|state| state.settings.display.watermark_logo = value);
                    },
                }
            }
            Panel {
                title: "Overlay theme".to_owned(),
                description: "Apply a preset to every bundled overlay.".to_owned(),
                class: "fgc-overlay__panel fgc-overlay__panel--theme".to_owned(),
                Field {
                    label: "Theme".to_owned(),
                    hint: Some("Applied to every bundled overlay straight away.".to_owned()),
                    select {
                        class: "fgc-native-select",
                        aria_label: "Overlay theme",
                        value: settings.display.theme.as_str(),
                        onchange: move |event| {
                            let next = match event.value().as_str() {
                                "light" => ThemePreset::Light,
                                _ => ThemePreset::NightBroadcast,
                            };
                            store.set_theme(next);
                        },
                        for preset in ThemePreset::all() {
                            option {
                                value: preset.as_str(),
                                selected: preset == settings.display.theme,
                                "{preset.label()}"
                            }
                        }
                    }
                }
                ToggleRow {
                    title: "Imported theme".to_owned(),
                    hint: Some(
                        match &settings.display.theme_tokens {
                            Some(tokens) => format!(
                                "{} tokens are layered over the selected theme.",
                                tokens.len()
                            ),
                            None => "Import a JSON theme file to override individual tokens."
                                .to_owned(),
                        },
                    ),
                    div { class: "fgc-actions",
                        Button {
                            variant: ButtonVariant::Secondary,
                            onclick: move |_| store.import_theme(),
                            "Import theme file"
                        }
                        if settings.display.theme_tokens.is_some() {
                            Button {
                                variant: ButtonVariant::Outline,
                                onclick: move |_| store.set_theme_tokens(None),
                                "Remove"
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

/// Session-only scene switcher for the single auto Browser Source.
#[component]
fn AutoOverlayController() -> Element {
    let store = use_context::<AppStore>();
    let included = store.auto_overlay_included();
    let active = store.auto_overlay_active();
    let hotkey_included = included.clone();
    let active_text = active.clone().unwrap_or_else(|| "None".to_owned());
    let status_text = if active.is_some() {
        format!("Active scene: {active_text}")
    } else {
        "Active scene: none — include at least one overlay".to_owned()
    };

    rsx! {
        Panel {
            title: "Auto-overlay scenes".to_owned(),
            description: "Pick the scenes available to the auto source and choose the active one.".to_owned(),
            class: "fgc-overlay__panel fgc-overlay__panel--scenes".to_owned(),
            div {
                class: "fgc-auto-scenes",
                tabindex: 0,
                aria_label: "Auto-overlay scene controller",
                onkeydown: move |event: KeyboardEvent| {
                    match event.key() {
                        Key::Character(key) if key.len() == 1 && key.as_bytes()[0].is_ascii_digit() => {
                            let Some(number) = key.parse::<u8>().ok() else {
                                return;
                            };
                            let index = if number == 0 {
                                SCENE_OVERLAY_FILES.len() - 1
                            } else {
                                usize::from(number - 1)
                            };
                            let Some(file) = SCENE_OVERLAY_FILES.get(index) else {
                                return;
                            };
                            if !hotkey_included.iter().any(|item| item == file) {
                                return;
                            }
                            event.prevent_default();
                            event.stop_propagation();
                            store.activate_auto_overlay_number(number);
                        }
                        Key::ArrowLeft | Key::ArrowRight if !hotkey_included.is_empty() => {
                            event.prevent_default();
                            event.stop_propagation();
                            let direction = if event.key() == Key::ArrowLeft { -1 } else { 1 };
                            store.cycle_auto_overlay(direction);
                        }
                        _ => {}
                    }
                },
                div { class: "fgc-auto-scenes__list", role: "group", aria_label: "Overlay scenes",
                    for (index, file) in SCENE_OVERLAY_FILES.iter().enumerate() {
                        {
                            let file = (*file).to_owned();
                            let is_included = included.contains(&file);
                            let is_active = active.as_deref() == Some(file.as_str());
                            let include_label = format!("Include {file} in the auto scene switcher");
                            let active_label = format!("Make {file} the active scene");
                            let active_file = file.clone();
                            rsx! {
                                div {
                                    key: "{file}",
                                    class: if is_included { "fgc-auto-scene" } else { "fgc-auto-scene fgc-auto-scene--excluded" },
                                    div { class: "fgc-auto-scene__head",
                                        label { class: "fgc-auto-scene__include",
                                            input {
                                                r#type: "checkbox",
                                                checked: is_included,
                                                aria_label: include_label,
                                                onkeydown: |event: KeyboardEvent| event.stop_propagation(),
                                                onchange: {
                                                    let file = file.clone();
                                                    move |event: FormEvent| {
                                                        store.set_auto_overlay_included(&file, event.checked());
                                                    }
                                                },
                                            }
                                            span { "Include" }
                                        }
                                        span { class: "fgc-auto-scene__key", aria_hidden: "true", "{(index + 1) % 10}" }
                                    }
                                    p { class: "fgc-auto-scene__file", "{file}" }
                                    label { class: "fgc-auto-scene__active",
                                        input {
                                            r#type: "radio",
                                            name: "auto-overlay-active",
                                            checked: is_active,
                                            disabled: !is_included,
                                            aria_label: active_label,
                                            onkeydown: |event: KeyboardEvent| event.stop_propagation(),
                                            onchange: move |_| store.set_auto_overlay_active(&active_file),
                                        }
                                        span { "Active" }
                                    }
                                }
                            }
                        }
                    }
                }
                div { class: "fgc-auto-scenes__side",
                    p { class: "fgc-auto-scenes__status", role: "status", "{status_text}" }
                    Disclosure {
                        title: "Keyboard shortcuts".to_owned(),
                        hint: Some("while this controller has focus".to_owned()),
                        p { class: "fgc-note", "Press 1–9 or 0 (tenth scene) to activate that numbered overlay when it is included." }
                        p { class: "fgc-note", "Use Left and Right arrow keys to cycle through the included overlays." }
                    }
                    p { class: "fgc-note",
                        "Scene selection lasts for this session only."
                    }
                }
            }
        }
    }
}

/// Every Browser Source URL set currently available, hidden until revealed.
///
/// The same component is used on the Overlay page so the visibility choice
/// stays consistent and no URL leaks anywhere.
#[component]
pub(crate) fn OverlayUrls() -> Element {
    let store = use_context::<AppStore>();
    let visible = store.urls_visible();
    let dns_name = store.tailscale_dns_name();
    let groups = {
        let state = store.state();
        let snapshot = state.read();
        remote_access::browser_source_groups(&snapshot, dns_name.as_deref())
    };

    rsx! {
        Panel {
            title: "Browser sources".to_owned(),
            description: "Copy a URL into an OBS Browser Source (1920x1080).".to_owned(),
            div { class: "fgc-url-toolbar",
                Button {
                    variant: ButtonVariant::Outline,
                    size: ButtonSize::Sm,
                    aria_pressed: visible,
                    onclick: move |_| store.set_urls_visible(!visible),
                    if visible { "Hide URLs" } else { "Show URLs" }
                }
                p { class: "fgc-note",
                    if visible {
                        "Use the address your OBS computer can reach."
                    } else {
                        "URLs are hidden. Show them when you are ready to copy."
                    }
                }
            }
            div { class: "fgc-url-groups",
                for group in groups {
                    UrlGroupCard {
                        key: "{group.key}",
                        group,
                        visible,
                    }
                }
            }
        }
    }
}

/// One access path's ten Browser Source URLs.
#[component]
fn UrlGroupCard(group: OverlayUrlGroup, visible: bool) -> Element {
    let store = use_context::<AppStore>();
    let background_opaque = store.background_opaque();
    let key = group.key;
    let count = format!("{} sources", overlay_source_files().count());

    rsx! {
        details { class: "fgc-url-group fgc-url-group--{key}",
            summary { class: "fgc-url-group__head",
                div { class: "fgc-url-group__identity",
                    div { class: "fgc-url-group__title-row",
                        h3 { class: "fgc-url-group__title", "{group.label}" }
                        span { class: "fgc-url-group__count", "{count}" }
                    }
                    p { class: "fgc-url-group__description", "{group.description}" }
                }
                span { class: "fgc-url-group__chevron", aria_hidden: "true", "▾" }
            }
            div { class: "fgc-url-group__body",

                div { class: "fgc-source-list",
                    for file in overlay_source_files() {
                        SourceRow {
                            key: "{file}",
                            file: file.to_owned(),
                            url: overlay_url_with_background(&group.base_url, file, background_opaque),
                            visible,
                        }
                    }
                }
            }
        }
    }
}

/// One overlay URL with open and copy buttons.
#[component]
fn SourceRow(file: String, url: String, visible: bool) -> Element {
    let store = use_context::<AppStore>();
    let toast = use_toast();
    let url_for_code = url.clone();
    let url_for_click = url.clone();
    let url_for_open = url.clone();
    let file_for_toast = file.clone();
    let file_for_open = file.clone();
    let open_label = format!("Open {file} in browser");
    let copy_label = format!("Copy {file} URL");

    rsx! {
        div { class: "fgc-source",
            div { class: "fgc-source__meta",
                p { class: "fgc-source__file", "{file}" }
                if visible {
                    code { class: "fgc-code", "{url_for_code}" }
                }
            }
            div { class: "fgc-actions",
                Button {
                    variant: ButtonVariant::Ghost,
                    size: ButtonSize::Sm,
                    disabled: !visible,
                    aria_label: open_label,
                    onclick: move |_| {
                        if let Err(error) = open_browser(&url_for_open) {
                            store.report_error(error);
                            return;
                        }
                        toast.success(
                            "Overlay opened".to_owned(),
                            ToastOptions::new().description(file_for_open.clone()),
                        );
                    },
                    "Open"
                }
                Button {
                    variant: ButtonVariant::Ghost,
                    size: ButtonSize::Sm,
                    aria_label: copy_label,
                    onclick: move |_| {
                        copy_to_clipboard(&url_for_click);
                        toast.success(
                            "Browser source copied".to_owned(),
                            ToastOptions::new().description(file_for_toast.clone()),
                        );
                    },
                    "Copy"
                }
            }
        }
    }
}

fn set_port_text(mut port_text: Signal<String>, value: String) {
    port_text.set(value);
}

fn apply_port(store: AppStore, port_text: Signal<String>, mut port_error: Signal<Option<String>>) {
    let raw = port_text.read().trim().to_owned();
    match raw.parse::<u16>() {
        Ok(port) if port != 0 => {
            port_error.set(None);
            store.set_port(port);
        }
        _ => port_error.set(Some("Enter a port between 1 and 65535.".to_owned())),
    }
}

/// Copies `text` to the clipboard, falling back to `execCommand` when the
/// async clipboard API is unavailable in the WebView.
pub(crate) fn copy_to_clipboard(text: &str) {
    let script = format!(
        "(() => {{ \
            const text = {text:?}; \
            const fallback = (value) => {{ \
                const area = document.createElement('textarea'); \
                area.value = value; \
                area.style.position = 'fixed'; \
                area.style.opacity = '0'; \
                document.body.appendChild(area); \
                area.select(); \
                try {{ document.execCommand('copy'); }} finally {{ area.remove(); }} \
            }}; \
            if (navigator.clipboard && navigator.clipboard.writeText) {{ \
                navigator.clipboard.writeText(text).catch(() => fallback(text)); \
            }} else {{ \
                fallback(text); \
            }} \
        }})();"
    );
    let _ = document::eval(&script);
}

#[component]
fn DowntimeScreenPanel(
    slot: &'static str,
    title: String,
    description: String,
    screen: DowntimeScreen,
) -> Element {
    let store = use_context::<AppStore>();
    let advert_hint = match slot {
        "starting" => "Folder path or http(s) URL for starting adverts",
        _ => "Folder path or http(s) URL for intermission adverts",
    };

    rsx! {
        Panel {
            title: title.clone(),
            description,
            class: "fgc-overlay__panel fgc-overlay__panel--downtime".to_owned(),
            Field { label: "Title".to_owned(),
                Input {
                    r#type: "text",
                    value: "{screen.title}",
                    aria_label: "{title} title",
                    oninput: move |event: FormEvent| {
                        let value = event.value();
                        store.mutate(|state| {
                            let target = if slot == "starting" {
                                &mut state.settings.display.downtime.starting
                            } else {
                                &mut state.settings.display.downtime.intermission
                            };
                            target.title = value;
                        });
                    },
                }
            }
            ToggleRow {
                title: "Show countdown timer".to_owned(),
                hint: Some("Reuse the existing match timer on this screen.".to_owned()),
                Switch {
                    checked: screen.show_timer,
                    aria_label: "{title} show countdown timer",
                    on_checked_change: move |checked| {
                        store.mutate(|state| {
                            let target = if slot == "starting" {
                                &mut state.settings.display.downtime.starting
                            } else {
                                &mut state.settings.display.downtime.intermission
                            };
                            target.show_timer = checked;
                        });
                    },
                }
            }
            ToggleRow {
                title: "Show schedule".to_owned(),
                hint: Some("Show matches from the match controller, saved matches, Schedule tab, or tournament.".to_owned()),
                Switch {
                    checked: screen.show_schedule,
                    aria_label: "{title} show schedule",
                    on_checked_change: move |checked| {
                        store.mutate(|state| {
                            let target = if slot == "starting" {
                                &mut state.settings.display.downtime.starting
                            } else {
                                &mut state.settings.display.downtime.intermission
                            };
                            target.show_schedule = checked;
                        });
                    },
                }
            }
            ToggleRow {
                title: "Show adverts".to_owned(),
                hint: Some("Rotate images and 16:9 videos every 15 seconds.".to_owned()),
                Switch {
                    checked: screen.show_adverts,
                    aria_label: "{title} show adverts",
                    on_checked_change: move |checked| {
                        store.mutate(|state| {
                            let target = if slot == "starting" {
                                &mut state.settings.display.downtime.starting
                            } else {
                                &mut state.settings.display.downtime.intermission
                            };
                            target.show_adverts = checked;
                        });
                    },
                }
            }
            Field {
                label: "Advert folder or URL".to_owned(),
                hint: Some(advert_hint.to_owned()),
                Input {
                    r#type: "text",
                    value: "{screen.advert_source}",
                    aria_label: "{title} advert folder or URL",
                    placeholder: "C:\\Adverts or https://example.com/ad.png",
                    oninput: move |event: FormEvent| {
                        let value = event.value();
                        store.mutate(|state| {
                            let target = if slot == "starting" {
                                &mut state.settings.display.downtime.starting
                            } else {
                                &mut state.settings.display.downtime.intermission
                            };
                            target.advert_source = value;
                        });
                    },
                }
            }
            Field {
                label: "Advert transition".to_owned(),
                hint: Some("Crossfade mixes one advert into the next; Clean cut swaps straight to the next advert.".to_owned()),
                select {
                    class: "fgc-native-select",
                    aria_label: "{title} advert transition",
                    value: match screen.advert_transition {
                        AdvertTransition::Crossfade => "crossfade",
                        AdvertTransition::Cut => "cut",
                    },
                    onchange: move |event: FormEvent| {
                        let transition = match event.value().as_str() {
                            "cut" => AdvertTransition::Cut,
                            _ => AdvertTransition::Crossfade,
                        };
                        store.mutate(|state| {
                            let target = if slot == "starting" {
                                &mut state.settings.display.downtime.starting
                            } else {
                                &mut state.settings.display.downtime.intermission
                            };
                            target.advert_transition = transition;
                        });
                    },
                    option {
                        value: "crossfade",
                        selected: screen.advert_transition == AdvertTransition::Crossfade,
                        "Crossfade"
                    }
                    option {
                        value: "cut",
                        selected: screen.advert_transition == AdvertTransition::Cut,
                        "Clean cut"
                    }
                }
            }
        }
    }
}
