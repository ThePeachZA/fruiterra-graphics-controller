//! Application shell: providers, navigation, page chrome and status bar.

use dioxus::prelude::*;
use dioxus_icons::lucide::{
    Check, CircleAlert, CircleArrowUp, Clock, Gamepad2, Images, Mic, MonitorPlay, PanelLeftClose,
    PanelLeftOpen, Pause, Play, RefreshCw, Settings2, SlidersHorizontal, Square, Trophy,
    UsersRound,
};
use dioxus_primitives::toast::{ToastOptions, use_toast};
use fgc_core::{TimerAlignment, TimerMode};
use fgc_protocol::TimerActionDto;
use fgc_server::ControlTimerCommand;
use tokio::sync::mpsc;

use crate::assets_io::format_bytes;
use crate::components::button::{Button, ButtonSize, ButtonVariant};
use crate::components::dialog::{Dialog, DialogDescription, DialogTitle};
use crate::components::input::Input;
use crate::components::switch::Switch;
use crate::components::toast::ToastProvider;
use crate::components::{Field, ToggleRow, focus_element_later, focus_element_later_if_lost};
use crate::state::{
    AppStore, UpdateAttemptState, UpdateFailureStage, UpdatePromptOrigin, install_type_short,
    update_progress_percent,
};
use crate::status::{status_text, status_tone};
use crate::theme::Destination;
use crate::timer::{
    TimerController, TimerState, broadcast_tick, format_clock, join_time, parse_non_negative,
    send_timer_action, split_time, target_countdown_script,
};
use crate::views::DestinationView;

const DX_THEME_CSS: Asset = asset!("/assets/dx-components-theme.css");
const THEME_CSS: Asset = asset!("/assets/theme.css");
const APP_CSS: Asset = asset!("/assets/app.css");
const COMPONENTS_CSS: Asset = asset!("/assets/components.css");
const OVERLAY_CSS: Asset = asset!("/assets/overlay.css");
const SETTINGS_CSS: Asset = asset!("/assets/settings.css");
const ASSETS_CSS: Asset = asset!("/assets/assets.css");
const TEAMS_CSS: Asset = asset!("/assets/teams.css");
const MATCH_CONTROLLER_CSS: Asset = asset!("/assets/match-controller.css");
const TOURNAMENT_CSS: Asset = asset!("/assets/tournament.css");
const PLACEHOLDER_CSS: Asset = asset!("/assets/placeholder.css");
// These vendored CSS modules are not injected into the desktop document on
// demand. Without explicit links, dialogs are unpositioned and inputs fall
// back to browser-default styling.
const DIALOG_CSS: Asset = asset!("/src/components/dialog/style.css");
const INPUT_CSS: Asset = asset!("/src/components/input/style.css");
const BUTTON_CSS: Asset = asset!("/src/components/button/style.css");

const INTER_LATIN: Asset = asset!("/assets/fonts/Inter-latin.woff2");
const INTER_LATIN_EXT: Asset = asset!("/assets/fonts/Inter-latin-ext.woff2");

/// `@font-face` rules for the locally bundled Inter variable font.
///
/// Manganis does not rewrite `url()` references inside stylesheets, so the
/// rules are generated here from [`Asset`] constants and injected as a
/// `<style>` element.
const FONT_FACES: &str = r#"
@font-face {
    font-family: "Inter";
    font-style: normal;
    font-weight: 100 900;
    font-display: swap;
    src: url("__LATIN__") format("woff2");
    unicode-range: U+0000-00FF, U+0131, U+0152-0153, U+02BB-02BC, U+02C6, U+02DA,
        U+02DC, U+0304, U+0308, U+0329, U+2000-206F, U+20AC, U+2122, U+2191, U+2193,
        U+2212, U+2215, U+FEFF, U+FFFD;
}
@font-face {
    font-family: "Inter";
    font-style: normal;
    font-weight: 100 900;
    font-display: swap;
    src: url("__LATIN_EXT__") format("woff2");
    unicode-range: U+0100-02BA, U+02BD-02C5, U+02C7-02CC, U+02CE-02D7, U+02DD-02FF,
        U+0304, U+0308, U+0329, U+1D00-1DBF, U+1E00-1E9F, U+1EF2-1EFF, U+2020,
        U+20A0-20AB, U+20AD-20C0, U+2113, U+2C60-2C7F, U+A720-A7FF;
}
"#;

/// Root component.
#[component]
pub fn App() -> Element {
    let store = AppStore::use_store();
    use_context_provider(|| store);
    // Keep a stalled attempt's age fresh so the age-gated reset appears when
    // the marker reaches 30 minutes while the app stays open.
    use_future(move || async move {
        loop {
            tokio::time::sleep(std::time::Duration::from_secs(30)).await;
            store.refresh_stalled_marker_age();
        }
    });
    // The timer lives above the destination switch so it keeps counting while
    // the operator visits another destination.
    let timer = TimerController::use_controller();
    use_context_provider(|| timer);
    // Remote timer commands arrive on the shared control channel; the root is
    // the only place with both the store and the ephemeral timer state.
    use_future(move || async move {
        let (sender, mut receiver) = mpsc::unbounded_channel();
        store.set_timer_control_channel(sender);
        while let Some((command, undo)) = receiver.recv().await {
            let previous: TimerState = *(timer.state).peek();
            match command {
                ControlTimerCommand::Start => start_timer(store, timer),
                ControlTimerCommand::Pause => pause_timer(store, timer),
                ControlTimerCommand::Stop => stop_timer(store, timer),
            }
            store.record_undo(undo, move || restore_timer_state(store, timer, previous));
        }
    });
    let mut destination = use_signal(|| Destination::Overlay);
    let mut compact_nav = use_signal(|| false);

    let font_faces = FONT_FACES
        .replace("__LATIN__", &INTER_LATIN.to_string())
        .replace("__LATIN_EXT__", &INTER_LATIN_EXT.to_string());

    rsx! {
        document::Link { rel: "stylesheet", href: DX_THEME_CSS }
        document::Link { rel: "stylesheet", href: THEME_CSS }
        document::Link { rel: "stylesheet", href: APP_CSS }
        document::Link { rel: "stylesheet", href: COMPONENTS_CSS }
        document::Link { rel: "stylesheet", href: OVERLAY_CSS }
        document::Link { rel: "stylesheet", href: SETTINGS_CSS }
        document::Link { rel: "stylesheet", href: ASSETS_CSS }
        document::Link { rel: "stylesheet", href: TEAMS_CSS }
        document::Link { rel: "stylesheet", href: MATCH_CONTROLLER_CSS }
        document::Link { rel: "stylesheet", href: TOURNAMENT_CSS }
        document::Link { rel: "stylesheet", href: PLACEHOLDER_CSS }
        document::Link { rel: "stylesheet", href: DIALOG_CSS }
        document::Link { rel: "stylesheet", href: INPUT_CSS }
        document::Link { rel: "stylesheet", href: BUTTON_CSS }
        style { dangerous_inner_html: font_faces }
        ToastProvider {
            ErrorToasts {}
            NoticeToasts {}
            div { class: if compact_nav() { "fgc-app fgc-app--compact-nav" } else { "fgc-app" },
                Sidebar {
                    destination: destination(),
                    compact: compact_nav(),
                    on_navigate: move |next| destination.set(next),
                    on_toggle_compact: move |_| compact_nav.toggle(),
                    on_open_updates: move |_| {
                        destination.set(Destination::Settings);
                        store.open_update_settings();
                    },
                }
                main { class: "fgc-main",
                    PageHeader { destination: destination() }
                    ErrorBanner {}
                    div { class: "fgc-content",
                        DestinationView { destination: destination() }
                    }
                }
                FloatingTimer {}
            }
            UpdateConfirmationDialog { compact: compact_nav() }
        }
    }
}

/// Sidebar with the seven original destinations.
#[component]
fn Sidebar(
    destination: Destination,
    compact: bool,
    on_navigate: EventHandler<Destination>,
    on_toggle_compact: EventHandler<()>,
    on_open_updates: EventHandler<()>,
) -> Element {
    let store = use_context::<AppStore>();
    let status = store.server().status();
    let tone = status_tone(&status);
    let label = status_text(&status);
    let toggle_label = if compact {
        "Expand navigation"
    } else {
        "Collapse navigation"
    };
    rsx! {
        aside { class: "fgc-sidebar",
            div { class: "fgc-brand",
                div { class: "fgc-brand__row",
                    div { class: "fgc-brand__mark", "FG" }
                    div { class: "fgc-brand__text",
                        p { class: "fgc-brand__name", "Fruiterra" }
                        p { class: "fgc-brand__sub", "Graphics Controller" }
                    }
                }
                button {
                    class: "fgc-nav-toggle fgc-nav-toggle--header",
                    r#type: "button",
                    aria_label: toggle_label,
                    aria_expanded: !compact,
                    title: toggle_label,
                    onclick: move |_| on_toggle_compact.call(()),
                    if compact {
                        PanelLeftOpen { size: 16 }
                    } else {
                        PanelLeftClose { size: 16 }
                    }
                }
            }
            nav { class: "fgc-nav", aria_label: "Destinations",
                for item in Destination::ALL {
                    button {
                        key: "{item.label()}",
                        class: if item == destination {
                            "fgc-nav__item fgc-nav__item--active"
                        } else {
                            "fgc-nav__item"
                        },
                        r#type: "button",
                        aria_current: if item == destination { "page" } else { "false" },
                        aria_label: item.label(),
                        title: item.label(),
                        "data-label": item.label(),
                        onclick: move |_| on_navigate.call(item),
                        {nav_icon(item)}
                        span { class: "fgc-nav__label", "{item.label()}" }
                    }
                }
            }
            SidebarUpdateNotice { compact, on_open_updates }
            div { class: "fgc-sidebar__footer",
                div { class: "fgc-sidebar__footer-row",
                    div { class: "fgc-sidebar__status", title: "{label}",
                        span { class: "fgc-sidebar__status-icon",
                            span { class: "fgc-dot fgc-dot--{tone}" }
                        }
                        span { class: "fgc-sidebar__status-label", "{label}" }
                    }
                    div { class: "fgc-sidebar__footer-meta",
                        button {
                            class: "fgc-sidebar__report",
                            r#type: "button",
                            title: "Report issue on GitHub",
                            aria_label: "Report issue on GitHub",
                            onclick: move |_| {
                                open_external_url("https://github.com/ThePeachZA/fruiterra-graphics-controller/issues/new/choose");
                            },
                            "Report issue"
                        }
                        span { class: "fgc-sidebar__version fgc-mono", "v{fgc_core::VERSION}" }
                    }
                }
            }
        }
    }
}

/// Decorative Lucide icon for a navigation item. The button's text label
/// carries the accessible name, so the SVG has no accessible name of its own.
fn nav_icon(destination: Destination) -> Element {
    let class = "fgc-nav__icon";
    let size = 18;
    match destination {
        Destination::MatchController => rsx! { Gamepad2 { class, size } },
        Destination::Overlay => rsx! { MonitorPlay { class, size } },
        Destination::Teams => rsx! { UsersRound { class, size } },
        Destination::Talent => rsx! { Mic { class, size } },
        Destination::Assets => rsx! { Images { class, size } },
        Destination::Tournament => rsx! { Trophy { class, size } },
        Destination::Settings => rsx! { Settings2 { class, size } },
    }
}

/// Page title and description for the current destination.
#[component]
fn PageHeader(destination: Destination) -> Element {
    rsx! {
        header { class: "fgc-page-header",
            div {
                h1 { class: "fgc-page-header__title", "{destination.label()}" }
                p { class: "fgc-page-header__blurb", "{destination.blurb()}" }
            }
        }
    }
}

/// Dismissible banner for the most recent user-facing error.
#[component]
fn ErrorBanner() -> Element {
    let store = use_context::<AppStore>();
    let Some(message) = store.last_error() else {
        return rsx! {};
    };

    rsx! {
        div { class: "fgc-banner", role: "alert",
            div { class: "fgc-banner__body",
                p { class: "fgc-banner__title", "Something needs attention" }
                p { class: "fgc-banner__message", "{message}" }
            }
            button {
                class: "fgc-banner__close",
                r#type: "button",
                aria_label: "Dismiss error",
                onclick: move |_| store.dismiss_error(),
                "×"
            }
        }
    }
}

enum SidebarView {
    Available {
        version: String,
        url: String,
    },
    Downloading {
        version: String,
        received: u64,
        total: Option<u64>,
    },
    Verified {
        version: String,
    },
    Installing {
        version: String,
    },
    Failed {
        stage: UpdateFailureStage,
        message: String,
        installer_path: Option<std::path::PathBuf>,
        release_url: Option<String>,
    },
    DidNotComplete {
        version: String,
        marker_age: std::time::Duration,
        release_url: Option<String>,
    },
    None,
}

fn sidebar_view(store: AppStore) -> SidebarView {
    let attempt = store.update_attempt();
    let dismissed = store.update_dismissed();
    let fallback_url = store.current_update_release_url();
    match attempt {
        UpdateAttemptState::Idle
        | UpdateAttemptState::Confirming { .. }
        | UpdateAttemptState::Cancelled { .. }
        | UpdateAttemptState::Failed {
            stage: UpdateFailureStage::Check,
            ..
        } => {
            if !dismissed && let Some((version, url)) = store.available_release() {
                SidebarView::Available { version, url }
            } else {
                SidebarView::None
            }
        }
        UpdateAttemptState::Downloading {
            version,
            received,
            total,
        } => SidebarView::Downloading {
            version,
            received,
            total,
        },
        UpdateAttemptState::Verified { version, .. } => SidebarView::Verified { version },
        UpdateAttemptState::Installing { version } => SidebarView::Installing { version },
        UpdateAttemptState::Failed {
            stage,
            version: _,
            message,
            installer_path,
            release_url,
        } => SidebarView::Failed {
            stage,
            message,
            installer_path,
            release_url: release_url.or(fallback_url),
        },
        UpdateAttemptState::DidNotComplete {
            version,
            marker_age,
            installer_path: _,
        } => SidebarView::DidNotComplete {
            version,
            marker_age,
            release_url: fallback_url
                .or_else(|| Some(crate::updates::LATEST_RELEASE_URL.to_owned())),
        },
    }
}

fn failure_sidebar_detail(
    stage: UpdateFailureStage,
    message: &str,
    installer_path: Option<&std::path::Path>,
) -> String {
    if stage == UpdateFailureStage::Install && installer_path.is_some() {
        "The installer did not finish. Open Updates for the saved installer.".to_owned()
    } else {
        message.to_owned()
    }
}

fn sidebar_cancel_target(state: &UpdateAttemptState, compact: bool) -> Option<&'static str> {
    match state {
        UpdateAttemptState::Cancelled { .. } => Some(if compact {
            "fgc-sidebar-update-action"
        } else {
            "fgc-sidebar-update-install"
        }),
        UpdateAttemptState::Failed {
            stage,
            installer_path,
            ..
        } => {
            if *stage == UpdateFailureStage::Install && installer_path.is_some() {
                Some("fgc-sidebar-update-open")
            } else {
                Some("fgc-sidebar-update-try-again")
            }
        }
        UpdateAttemptState::DidNotComplete { marker_age, .. } => Some(
            if *marker_age >= crate::updates::handoff::STALE_ATTEMPT_MIN_AGE {
                "fgc-sidebar-update-try-again"
            } else {
                "fgc-sidebar-update-release"
            },
        ),
        UpdateAttemptState::Verified { .. } | UpdateAttemptState::Installing { .. } => {
            Some("fgc-sidebar-update-release")
        }
        _ => None,
    }
}

fn open_release_url(url: &str) -> EventHandler<MouseEvent> {
    let url = url.to_owned();
    EventHandler::new(move |_| open_external_url(&url))
}

/// Condensed update notice pinned above the sidebar footer.
#[component]
fn SidebarUpdateNotice(compact: bool, on_open_updates: EventHandler<()>) -> Element {
    let store = use_context::<AppStore>();
    let installable = store.install_kind().is_installable();
    let view = sidebar_view(store);
    let cancel_focused = use_signal(|| false);
    let previous_attempt = use_signal(|| UpdateAttemptState::Idle);

    use_effect(move || {
        let current = store.update_attempt();
        let previous = previous_attempt.peek().clone();
        if previous != current {
            let mut slot = previous_attempt;
            slot.set(current.clone());
        }
        if matches!(current, UpdateAttemptState::Downloading { .. }) {
            if !matches!(previous, UpdateAttemptState::Downloading { .. }) {
                let mut slot = cancel_focused;
                slot.set(false);
            }
            return;
        }
        if !matches!(previous, UpdateAttemptState::Downloading { .. }) {
            return;
        }
        let focused = *cancel_focused.peek();
        {
            let mut slot = cancel_focused;
            slot.set(false);
        }
        if !focused {
            return;
        }
        if let Some(target) = sidebar_cancel_target(&current, compact) {
            focus_element_later_if_lost("fgc-sidebar-update-cancel", target);
        }
    });

    if compact {
        return match view {
            SidebarView::None => rsx! {},
            SidebarView::Available { version, url: _ } if installable => {
                let label = format!("Download and install v{version}");
                let label_title = label.clone();
                rsx! {
                    div { class: "fgc-sidebar__update",
                        Button {
                            class: "fgc-sidebar__update-action",
                            id: "fgc-sidebar-update-action",
                            variant: ButtonVariant::Ghost,
                            size: ButtonSize::Sm,
                            r#type: "button",
                            aria_label: label,
                            title: label_title,
                            onclick: move |_| store.request_update_from(UpdatePromptOrigin::Sidebar),
                            span { class: "fgc-sidebar__update-icon", aria_hidden: "true",
                                CircleArrowUp { size: 20 }
                            }
                        }
                    }
                }
            }
            SidebarView::Available { version, url } => {
                let explanation = install_type_short(&store.install_kind());
                let label =
                    format!("v{version} is available. Open the release page. {explanation}");
                let label_title = label.clone();
                rsx! {
                    div { class: "fgc-sidebar__update",
                        Button {
                            class: "fgc-sidebar__update-action",
                            id: "fgc-sidebar-update-action",
                            variant: ButtonVariant::Ghost,
                            size: ButtonSize::Sm,
                            r#type: "button",
                            aria_label: label,
                            title: label_title,
                            onclick: open_release_url(&url),
                            span { class: "fgc-sidebar__update-icon", aria_hidden: "true",
                                CircleArrowUp { size: 20 }
                            }
                        }
                    }
                }
            }
            SidebarView::Downloading {
                version,
                received,
                total,
            } => {
                let percent = update_progress_percent(received, total);
                let label =
                    format!("Downloading v{version}, {percent} percent. Open update settings.");
                let label_title = label.clone();
                rsx! {
                    div { class: "fgc-sidebar__update",
                        Button {
                            class: "fgc-sidebar__update-action",
                            id: "fgc-sidebar-update-action",
                            variant: ButtonVariant::Ghost,
                            size: ButtonSize::Sm,
                            r#type: "button",
                            aria_label: label,
                            title: label_title,
                            onclick: move |_| on_open_updates.call(()),
                            span { class: "fgc-sidebar__update-icon", aria_hidden: "true",
                                RefreshCw { class: "fgc-update-spinner", size: 20 }
                            }
                        }
                    }
                }
            }
            SidebarView::Verified { version } => {
                let label = format!("v{version} downloaded and verified. Open update settings.");
                let label_title = label.clone();
                rsx! {
                    div { class: "fgc-sidebar__update",
                        Button {
                            class: "fgc-sidebar__update-action",
                            id: "fgc-sidebar-update-action",
                            variant: ButtonVariant::Ghost,
                            size: ButtonSize::Sm,
                            r#type: "button",
                            aria_label: label,
                            title: label_title,
                            onclick: move |_| on_open_updates.call(()),
                            span {
                                class: "fgc-sidebar__update-icon",
                                style: "color: var(--fgc-success);",
                                aria_hidden: "true",
                                Check { size: 20 }
                            }
                        }
                    }
                }
            }
            SidebarView::Installing { version } => {
                let label = format!("Installing v{version}. The app will now close.");
                let label_title = label.clone();
                rsx! {
                    div { class: "fgc-sidebar__update",
                        Button {
                            class: "fgc-sidebar__update-action",
                            id: "fgc-sidebar-update-action",
                            variant: ButtonVariant::Ghost,
                            size: ButtonSize::Sm,
                            r#type: "button",
                            aria_label: label,
                            title: label_title,
                            onclick: move |_| on_open_updates.call(()),
                            span { class: "fgc-sidebar__update-icon", aria_hidden: "true",
                                RefreshCw { class: "fgc-update-spinner", size: 20 }
                            }
                        }
                    }
                }
            }
            SidebarView::Failed { .. } => rsx! {
                div { class: "fgc-sidebar__update fgc-sidebar__update--failed",
                    Button {
                        class: "fgc-sidebar__update-action",
                        id: "fgc-sidebar-update-action",
                        variant: ButtonVariant::Ghost,
                        size: ButtonSize::Sm,
                        r#type: "button",
                        aria_label: "Update failed. Open update settings.",
                        title: "Update failed. Open update settings.",
                        onclick: move |_| on_open_updates.call(()),
                        span { class: "fgc-sidebar__update-icon", aria_hidden: "true",
                            CircleAlert { size: 20 }
                        }
                    }
                }
            },
            SidebarView::DidNotComplete { .. } => rsx! {
                div { class: "fgc-sidebar__update fgc-sidebar__update--failed",
                    Button {
                        class: "fgc-sidebar__update-action",
                        id: "fgc-sidebar-update-action",
                        variant: ButtonVariant::Ghost,
                        size: ButtonSize::Sm,
                        r#type: "button",
                        aria_label: "The update did not finish. Open update settings.",
                        title: "The update did not finish. Open update settings.",
                        onclick: move |_| on_open_updates.call(()),
                        span { class: "fgc-sidebar__update-icon", aria_hidden: "true",
                            CircleAlert { size: 20 }
                        }
                    }
                }
            },
        };
    }

    match view {
        SidebarView::None => rsx! {},
        SidebarView::Available { version, url } => {
            let explanation = install_type_short(&store.install_kind());
            let narrow_url = url.clone();
            let narrow_label = if installable {
                format!("Download and install v{version}")
            } else {
                format!("v{version} is available. Open the release page. {explanation}")
            };
            let narrow_label_title = narrow_label.clone();
            rsx! {
                div { class: "fgc-sidebar__update",
                    div { class: "fgc-sidebar__update-header",
                        Button {
                            class: "fgc-sidebar__update-action",
                            id: "fgc-sidebar-update-action",
                            variant: ButtonVariant::Ghost,
                            size: ButtonSize::Sm,
                            r#type: "button",
                            aria_label: narrow_label,
                            title: narrow_label_title,
                            onclick: move |_| {
                                if installable {
                                    store.request_update_from(UpdatePromptOrigin::Sidebar);
                                } else {
                                    open_external_url(&narrow_url);
                                }
                            },
                            span { class: "fgc-sidebar__update-icon", aria_hidden: "true",
                                CircleArrowUp { size: 20 }
                            }
                        }
                        span { class: "fgc-sidebar__update-icon", aria_hidden: "true",
                            CircleArrowUp { size: 20 }
                        }
                        div {
                            class: "fgc-sidebar__update-copy",
                            role: "status",
                            aria_live: "polite",
                            aria_atomic: "true",
                            span { class: "fgc-sidebar__update-title", "Update available" }
                            span { class: "fgc-sidebar__update-version fgc-mono", "v{version}" }
                        }
                        Button {
                            class: "fgc-sidebar__update-dismiss",
                            variant: ButtonVariant::Ghost,
                            size: ButtonSize::IconXs,
                            r#type: "button",
                            aria_label: "Dismiss update notice",
                            title: "Dismiss",
                            onclick: move |_| store.dismiss_update_notice(),
                            span { aria_hidden: "true", "×" }
                        }
                    }
                    div { class: "fgc-sidebar__update-actions",
                        if installable {
                            Button {
                                variant: ButtonVariant::Primary,
                                size: ButtonSize::Xs,
                                r#type: "button",
                                id: "fgc-sidebar-update-install",
                                onclick: move |_| store.request_update_from(UpdatePromptOrigin::Sidebar),
                                "Install"
                            }
                        }
                        Button {
                            variant: ButtonVariant::Ghost,
                            size: ButtonSize::Xs,
                            r#type: "button",
                            onclick: open_release_url(&url),
                            id: "fgc-sidebar-update-release",
                            "View release"
                        }
                    }
                    if !installable {
                        p { class: "fgc-sidebar__update-detail", "{explanation}" }
                    }
                }
            }
        }
        SidebarView::Downloading {
            version,
            received,
            total,
        } => {
            let percent = update_progress_percent(received, total);
            let total_bytes = total.unwrap_or(0);
            let meta = format!(
                "{} / {} · {percent}%",
                format_bytes(received),
                format_bytes(total_bytes)
            );
            let aria_text = format!(
                "{} of {}, {percent} percent",
                format_bytes(received),
                format_bytes(total_bytes)
            );
            let cancel_label = format!("Cancel download of v{version}");
            let release_url = store.current_update_release_url();
            rsx! {
                div { class: "fgc-sidebar__update",
                    div { class: "fgc-sidebar__update-header",
                        Button {
                            class: "fgc-sidebar__update-action",
                            id: "fgc-sidebar-update-action",
                            variant: ButtonVariant::Ghost,
                            size: ButtonSize::Sm,
                            r#type: "button",
                            aria_label: "Downloading v{version}, {percent} percent. Open update settings.",
                            title: "Downloading v{version}, {percent} percent. Open update settings.",
                            onclick: move |_| on_open_updates.call(()),
                            span { class: "fgc-sidebar__update-icon", aria_hidden: "true",
                                RefreshCw { class: "fgc-update-spinner", size: 20 }
                            }
                        }
                        span { class: "fgc-sidebar__update-icon", aria_hidden: "true",
                            RefreshCw { class: "fgc-update-spinner", size: 20 }
                        }
                        div {
                            class: "fgc-sidebar__update-copy",
                            role: "status",
                            aria_live: "polite",
                            aria_atomic: "true",
                            span { class: "fgc-sidebar__update-title", "Downloading v{version}" }
                        }
                    }
                    p { class: "fgc-sidebar__update-detail fgc-sidebar__update-meta fgc-mono", "{meta}" }
                    UpdateProgressTrack {
                        version: version.clone(),
                        percent,
                        busy: true,
                        valuetext: aria_text,
                    }
                    div { class: "fgc-sidebar__update-actions",
                        if let Some(url) = release_url {
                            Button {
                                variant: ButtonVariant::Ghost,
                                size: ButtonSize::Xs,
                                r#type: "button",
                                onclick: open_release_url(&url),
                                id: "fgc-sidebar-update-release",
                                "View release"
                            }
                        }
                        Button {
                            variant: ButtonVariant::Outline,
                            size: ButtonSize::Xs,
                            r#type: "button",
                            id: "fgc-sidebar-update-cancel",
                            aria_label: cancel_label,
                            title: format!("Cancel download of v{version}"),
                            onfocus: move |_| {
                                let mut slot = cancel_focused;
                                slot.set(true);
                            },
                            onclick: move |_| store.cancel_download(),
                            "Cancel"
                        }
                    }
                }
            }
        }
        SidebarView::Verified { version } => {
            let release_url = store.current_update_release_url();
            rsx! {
                div { class: "fgc-sidebar__update",
                    div { class: "fgc-sidebar__update-header",
                        Button {
                            class: "fgc-sidebar__update-action",
                            id: "fgc-sidebar-update-action",
                            variant: ButtonVariant::Ghost,
                            size: ButtonSize::Sm,
                            r#type: "button",
                            aria_label: "v{version} downloaded and verified. Open update settings.",
                            title: "v{version} downloaded and verified. Open update settings.",
                            onclick: move |_| on_open_updates.call(()),
                            span {
                                class: "fgc-sidebar__update-icon",
                                style: "color: var(--fgc-success);",
                                aria_hidden: "true",
                                Check { size: 20 }
                            }
                        }
                        span {
                            class: "fgc-sidebar__update-icon",
                            style: "color: var(--fgc-success);",
                            aria_hidden: "true",
                            Check { size: 20 }
                        }
                        div {
                            class: "fgc-sidebar__update-copy",
                            role: "status",
                            aria_live: "polite",
                            aria_atomic: "true",
                            span { class: "fgc-sidebar__update-title", "Download verified" }
                            span { class: "fgc-sidebar__update-detail", "v{version} is ready to install." }
                        }
                    }
                    UpdateProgressTrack {
                        version: version.clone(),
                        percent: 100,
                        busy: false,
                        valuetext: "100 percent".to_owned(),
                    }
                    div { class: "fgc-sidebar__update-actions",
                        if let Some(url) = release_url {
                            Button {
                                variant: ButtonVariant::Ghost,
                                size: ButtonSize::Xs,
                                r#type: "button",
                                onclick: open_release_url(&url),
                                id: "fgc-sidebar-update-release",
                                "View release"
                            }
                        }
                    }
                }
            }
        }
        SidebarView::Installing { version } => {
            let release_url = store.current_update_release_url();
            let announcement = format!("Installing v{version}. The app will now close.");
            rsx! {
                div { class: "fgc-sidebar__update",
                    div { class: "fgc-sidebar__update-header",
                        Button {
                            class: "fgc-sidebar__update-action",
                            id: "fgc-sidebar-update-action",
                            variant: ButtonVariant::Ghost,
                            size: ButtonSize::Sm,
                            r#type: "button",
                            aria_label: "Installing v{version}. The app will now close.",
                            title: "Installing v{version}. The app will now close.",
                            onclick: move |_| on_open_updates.call(()),
                            span { class: "fgc-sidebar__update-icon", aria_hidden: "true",
                                RefreshCw { class: "fgc-update-spinner", size: 20 }
                            }
                        }
                        span { class: "fgc-sidebar__update-icon", aria_hidden: "true",
                            RefreshCw { class: "fgc-update-spinner", size: 20 }
                        }
                        div {
                            class: "fgc-sidebar__update-copy",
                            role: "status",
                            aria_live: "polite",
                            aria_atomic: "true",
                            aria_label: announcement,
                            span { class: "fgc-sidebar__update-title", "Installing…" }
                            span { class: "fgc-sidebar__update-detail", "The app will now close." }
                        }
                    }
                    UpdateProgressTrack {
                        version: version.clone(),
                        percent: 100,
                        busy: false,
                        valuetext: "100 percent".to_owned(),
                    }
                    div { class: "fgc-sidebar__update-actions",
                        if let Some(url) = release_url {
                            Button {
                                variant: ButtonVariant::Ghost,
                                size: ButtonSize::Xs,
                                r#type: "button",
                                onclick: open_release_url(&url),
                                id: "fgc-sidebar-update-release",
                                "View release"
                            }
                        }
                    }
                }
            }
        }
        SidebarView::Failed {
            stage,
            message,
            installer_path,
            release_url,
        } => {
            let detail = failure_sidebar_detail(stage, &message, installer_path.as_deref());
            let staged = stage == UpdateFailureStage::Install && installer_path.is_some();
            rsx! {
                div { class: "fgc-sidebar__update fgc-sidebar__update--failed",
                    div { class: "fgc-sidebar__update-header",
                        Button {
                            class: "fgc-sidebar__update-action",
                            id: "fgc-sidebar-update-action",
                            variant: ButtonVariant::Ghost,
                            size: ButtonSize::Sm,
                            r#type: "button",
                            aria_label: "Update failed. Open update settings.",
                            title: "Update failed. Open update settings.",
                            onclick: move |_| on_open_updates.call(()),
                            span { class: "fgc-sidebar__update-icon", aria_hidden: "true",
                                CircleAlert { size: 20 }
                            }
                        }
                        span { class: "fgc-sidebar__update-icon", aria_hidden: "true",
                            CircleAlert { size: 20 }
                        }
                        div {
                            class: "fgc-sidebar__update-copy",
                            role: "alert",
                            span { class: "fgc-sidebar__update-title", "Update failed" }
                            span { class: "fgc-sidebar__update-detail", "{detail}" }
                        }
                    }
                    div { class: "fgc-sidebar__update-actions",
                        if staged {
                            Button {
                                variant: ButtonVariant::Primary,
                                size: ButtonSize::Xs,
                                r#type: "button",
                                id: "fgc-sidebar-update-open",
                                onclick: move |_| on_open_updates.call(()),
                                "Open Updates"
                            }
                        } else {
                            Button {
                                variant: ButtonVariant::Primary,
                                size: ButtonSize::Xs,
                                r#type: "button",
                                id: "fgc-sidebar-update-try-again",
                                onclick: move |_| store.request_update_from(UpdatePromptOrigin::Sidebar),
                                "Try again"
                            }
                        }
                        if let Some(url) = release_url {
                            Button {
                                variant: ButtonVariant::Ghost,
                                size: ButtonSize::Xs,
                                r#type: "button",
                                onclick: open_release_url(&url),
                                id: "fgc-sidebar-update-release",
                                "View release"
                            }
                        }
                    }
                }
            }
        }
        SidebarView::DidNotComplete {
            version,
            marker_age,
            release_url,
        } => {
            let detail = format!(
                "The update to v{version} did not complete. Your current version is still installed."
            );
            let can_retry = marker_age >= crate::updates::handoff::STALE_ATTEMPT_MIN_AGE;
            rsx! {
                div { class: "fgc-sidebar__update fgc-sidebar__update--failed",
                    div { class: "fgc-sidebar__update-header",
                        Button {
                            class: "fgc-sidebar__update-action",
                            id: "fgc-sidebar-update-action",
                            variant: ButtonVariant::Ghost,
                            size: ButtonSize::Sm,
                            r#type: "button",
                            aria_label: "The update did not finish. Open update settings.",
                            title: "The update did not finish. Open update settings.",
                            onclick: move |_| on_open_updates.call(()),
                            span { class: "fgc-sidebar__update-icon", aria_hidden: "true",
                                CircleAlert { size: 20 }
                            }
                        }
                        span { class: "fgc-sidebar__update-icon", aria_hidden: "true",
                            CircleAlert { size: 20 }
                        }
                        div {
                            class: "fgc-sidebar__update-copy",
                            role: "alert",
                            span { class: "fgc-sidebar__update-title", "Update did not finish" }
                            span { class: "fgc-sidebar__update-version fgc-mono", "v{version}" }
                            span { class: "fgc-sidebar__update-detail", "{detail}" }
                        }
                    }
                    if !can_retry {
                        p { class: "fgc-sidebar__update-detail",
                            "An update is still in progress. Wait a few minutes and try again."
                        }
                    }
                    div { class: "fgc-sidebar__update-actions",
                        if can_retry {
                            Button {
                                variant: ButtonVariant::Primary,
                                size: ButtonSize::Xs,
                                r#type: "button",
                                id: "fgc-sidebar-update-try-again",
                                onclick: move |_| store.retry_stalled_attempt_from(UpdatePromptOrigin::Sidebar),
                                "Try again"
                            }
                        }
                        if let Some(url) = release_url {
                            Button {
                                variant: ButtonVariant::Ghost,
                                size: ButtonSize::Xs,
                                r#type: "button",
                                onclick: open_release_url(&url),
                                id: "fgc-sidebar-update-release",
                                "View release"
                            }
                        }
                    }
                }
            }
        }
    }
}

/// Shared determinate progress track used by the sidebar and Settings.
#[component]
pub(crate) fn UpdateProgressTrack(
    version: String,
    percent: u64,
    busy: bool,
    valuetext: String,
) -> Element {
    let percent = percent.min(100);
    rsx! {
        div {
            class: "fgc-update-progress",
            role: "progressbar",
            aria_label: "Download progress for v{version}",
            aria_valuemin: "0",
            aria_valuemax: "100",
            aria_valuenow: "{percent}",
            aria_valuetext: "{valuetext}",
            aria_busy: if busy { "true" } else { "false" },
            div { class: "fgc-update-progress__track",
                div { class: "fgc-update-progress__bar", style: "width: {percent}%;" }
            }
        }
    }
}

/// One shared application-level confirmation dialog for update installs.
#[component]
fn UpdateConfirmationDialog(compact: bool) -> Element {
    let store = use_context::<AppStore>();
    let confirming = match store.update_attempt() {
        UpdateAttemptState::Confirming { version } => Some(version),
        _ => None,
    };
    let open = confirming.is_some();
    let origin = store
        .update_prompt_origin()
        .unwrap_or(UpdatePromptOrigin::Sidebar);

    use_effect(move || {
        if matches!(
            store.update_attempt(),
            UpdateAttemptState::Confirming { .. }
        ) {
            focus_element_later("fgc-update-confirm-cancel");
        }
    });

    let version = confirming.unwrap_or_default();
    let close = move || {
        let origin = store
            .update_prompt_origin()
            .unwrap_or(UpdatePromptOrigin::Sidebar);
        store.dismiss_confirmation();
        restore_update_focus(origin, compact, false);
    };
    let confirm = move |_| {
        store.confirm_update();
        restore_update_focus(origin, compact, true);
    };

    rsx! {
        Dialog {
            open,
            on_open_change: move |next: bool| {
                if !next {
                    close();
                }
            },
            DialogTitle { "Download and install v{version}?" }
            DialogDescription { "The app will close and reopen when done." }
            div { class: "fgc-dialog-actions",
                Button {
                    variant: ButtonVariant::Outline,
                    size: ButtonSize::Lg,
                    r#type: "button",
                    id: "fgc-update-confirm-cancel",
                    onclick: move |_| close(),
                    "Cancel"
                }
                Button {
                    variant: ButtonVariant::Primary,
                    size: ButtonSize::Lg,
                    r#type: "button",
                    onclick: confirm,
                    "Download and install"
                }
            }
        }
    }
}

fn restore_update_focus(origin: UpdatePromptOrigin, compact: bool, confirmed: bool) {
    match origin {
        UpdatePromptOrigin::Settings => {
            if confirmed {
                focus_element_by_ids_later(&[
                    "fgc-settings-update-cancel",
                    "fgc-settings-update-install",
                ]);
            } else {
                focus_element_by_ids_later(&[
                    "fgc-settings-update-install",
                    "fgc-settings-update-try-again",
                ]);
            }
        }
        UpdatePromptOrigin::Sidebar => {
            if confirmed {
                if compact {
                    focus_element_later("fgc-sidebar-update-action");
                } else {
                    focus_element_by_ids_later(&[
                        "fgc-sidebar-update-cancel",
                        "fgc-sidebar-update-action",
                    ]);
                }
            } else if compact {
                focus_element_later("fgc-sidebar-update-action");
            } else {
                focus_element_by_ids_later(&[
                    "fgc-sidebar-update-install",
                    "fgc-sidebar-update-try-again",
                    "fgc-sidebar-update-action",
                ]);
            }
        }
    }
}

/// Focuses the first existing element among `ids` (retries for a short time).
fn focus_element_by_ids_later(ids: &[&str]) {
    let list = ids
        .iter()
        .map(|id| format!("'{}'", id.replace('\\', "\\\\").replace('\'', "\\'")))
        .collect::<Vec<_>>()
        .join(",");
    let script = format!(
        "(() => {{
            const ids = [{list}];
            let tries = 0;
            const tick = () => {{
                for (const id of ids) {{
                    const element = document.getElementById(id);
                    if (element) {{
                        element.focus();
                        return;
                    }}
                }}
                if (tries++ < 60) requestAnimationFrame(tick);
            }};
            tick();
        }})();"
    );
    let _ = document::eval(&script);
}

/// Surfaces new user-facing errors as toasts.
#[component]
fn ErrorToasts() -> Element {
    let store = use_context::<AppStore>();
    let toast = use_toast();
    let mut seen = use_signal(|| None::<String>);

    use_effect(move || {
        let current = store.last_error();
        if current != *seen.peek() {
            if let Some(message) = &current {
                toast.error(
                    "Something went wrong".to_owned(),
                    ToastOptions::new().description(message.clone()),
                );
            }
            seen.set(current);
        }
    });

    rsx! {}
}

/// Surfaces new success messages as toasts.
#[component]
fn NoticeToasts() -> Element {
    let store = use_context::<AppStore>();
    let toast = use_toast();
    let mut seen = use_signal(|| None::<String>);

    use_effect(move || {
        let current = store.notice();
        if current != *seen.peek() {
            if let Some(message) = &current {
                toast.success(message.clone(), ToastOptions::new());
                store.dismiss_notice();
            }
            seen.set(current);
        }
    });

    rsx! {}
}

/// Compact always-on timer control pinned above the status bar.
///
/// The icon row starts, pauses and stops the clock from any destination.
/// Expanding the sliders button reveals the settings that used to live in
/// Settings and the Match Controller Timer tab. All settings still go through
/// [`AppStore`], and the run state stays in [`TimerController`], so the widget
/// and the overlay always agree.
#[component]
fn FloatingTimer() -> Element {
    let store = use_context::<AppStore>();
    let mut timer = use_context::<TimerController>();
    let settings = store.state().read().settings.timer.clone();
    let scheduled_start = store
        .state()
        .read()
        .current_match
        .as_ref()
        .and_then(|current| current.scheduled_at.clone());
    let current = (timer.state)();
    let target = (timer.target)();
    let duration = (timer.duration)();
    let mut expanded = use_signal(|| false);
    let mode = settings.mode;
    let target_value = if mode == TimerMode::Scheduled {
        scheduled_start.clone().unwrap_or_default()
    } else {
        target.clone()
    };

    // Keep the shared target signal in step with the current match's scheduled
    // start. The tick loop then reuses the same countdown machinery as the
    // manual target mode without persisting a second copy of the date. Read the
    // mode from the store here so switching modes reactively reruns the effect.
    use_effect(move || {
        if store.state().read().settings.timer.mode != TimerMode::Scheduled {
            return;
        }
        let Some(scheduled) = store
            .state()
            .read()
            .current_match
            .as_ref()
            .and_then(|current| current.scheduled_at.clone())
        else {
            (timer.target).set(String::new());
            return;
        };
        (timer.target).set(scheduled.clone());
        let mut timer_state = timer.state;
        spawn(async move {
            match document::eval(&target_countdown_script(&scheduled))
                .join::<i64>()
                .await
            {
                Ok(seconds) => timer_state.set(TimerState {
                    running: false,
                    total_seconds: u32::try_from(seconds).unwrap_or(0),
                }),
                Err(err) => tracing::warn!(%err, %scheduled, "scheduled timer eval failed"),
            }
        });
    });

    let countdown_fields = if mode == TimerMode::CountDown {
        let (hours, minutes, seconds) = split_time(duration);
        rsx! {
            div { class: "fgc-float-timer__duration",
                label { class: "fgc-field",
                    span { class: "fgc-field__label", "Hours" }
                    Input {
                        r#type: "number",
                        min: "0",
                        value: "{hours}",
                        aria_label: "Countdown hours",
                        oninput: move |event: FormEvent| {
                            let (_, minutes, seconds) = split_time((timer.duration)());
                            set_duration(store, timer, join_time(parse_non_negative(&event.value()), minutes, seconds));
                        },
                    }
                }
                label { class: "fgc-field",
                    span { class: "fgc-field__label", "Minutes" }
                    Input {
                        r#type: "number",
                        min: "0",
                        value: "{minutes}",
                        aria_label: "Countdown minutes",
                        oninput: move |event: FormEvent| {
                            let (hours, _, seconds) = split_time((timer.duration)());
                            set_duration(store, timer, join_time(hours, parse_non_negative(&event.value()), seconds));
                        },
                    }
                }
                label { class: "fgc-field",
                    span { class: "fgc-field__label", "Seconds" }
                    Input {
                        r#type: "number",
                        min: "0",
                        value: "{seconds}",
                        aria_label: "Countdown seconds",
                        oninput: move |event: FormEvent| {
                            let (hours, minutes, _) = split_time((timer.duration)());
                            set_duration(store, timer, join_time(hours, minutes, parse_non_negative(&event.value())));
                        },
                    }
                }
            }
        }
    } else {
        rsx! {}
    };

    rsx! {
        div { class: "fgc-float-timer", role: "group", aria_label: "Timer control",
            div { class: "fgc-float-timer__clock",
                Clock { class: "fgc-float-timer__icon", size: 16 }
                span {
                    class: if current.running {
                        "fgc-float-timer__value fgc-float-timer__value--running"
                    } else {
                        "fgc-float-timer__value"
                    },
                    "{format_clock(current.total_seconds)}"
                }
            }
            div { class: "fgc-float-timer__actions",
                button {
                    r#type: "button",
                    class: "fgc-float-timer__icon-button fgc-float-timer__icon-button--start",
                    aria_label: "Start timer",
                    title: "Start",
                    disabled: current.running
                        || (matches!(mode, TimerMode::Target | TimerMode::Scheduled)
                            && target_value.trim().is_empty()),
                    onclick: move |_| start_timer(store, timer),
                    Play { size: 15 }
                }
                button {
                    r#type: "button",
                    class: "fgc-float-timer__icon-button",
                    aria_label: "Pause timer",
                    title: "Pause",
                    disabled: !current.running,
                    onclick: move |_| pause_timer(store, timer),
                    Pause { size: 15 }
                }
                button {
                    r#type: "button",
                    class: "fgc-float-timer__icon-button fgc-float-timer__icon-button--stop",
                    aria_label: "Stop timer",
                    title: "Stop",
                    onclick: move |_| stop_timer(store, timer),
                    Square { size: 13 }
                }
                button {
                    r#type: "button",
                    class: "fgc-float-timer__icon-button fgc-float-timer__icon-button--settings",
                    aria_label: "Timer settings",
                    aria_expanded: expanded(),
                    aria_controls: "fgc-float-timer-settings",
                    title: "Timer settings",
                    onclick: move |_| {
                        let next = !expanded();
                        expanded.set(next);
                    },
                    SlidersHorizontal { size: 15 }
                }
            }
            if expanded() {
                div { id: "fgc-float-timer-settings", class: "fgc-float-timer__popup",
                    div { class: "fgc-float-timer__popup-header",
                        span { "Timer settings" }
                        button {
                            r#type: "button",
                            class: "fgc-float-timer__close",
                            aria_label: "Close timer settings",
                            onclick: move |_| expanded.set(false),
                            "×"
                        }
                    }
                    Field { label: "Mode".to_owned(),
                        select {
                            class: "fgc-native-select",
                            aria_label: "Timer mode",
                            value: match mode {
                                TimerMode::CountUp => "countup",
                                TimerMode::CountDown => "countdown",
                                TimerMode::Target => "target",
                                TimerMode::Scheduled => "scheduled",
                            },
                            onchange: move |event| {
                                let next = match event.value().as_str() {
                                    "countdown" => TimerMode::CountDown,
                                    "target" => TimerMode::Target,
                                    "scheduled" => TimerMode::Scheduled,
                                    _ => TimerMode::CountUp,
                                };
                                store.set_timer_mode(next);
                                set_timer_seconds(store, timer, initial_seconds(timer, next));
                            },
                            option { value: "countup", "Count up" }
                            option { value: "countdown", "Count down" }
                            option { value: "target", "Count to target" }
                            option { value: "scheduled", "Countdown to scheduled match" }
                        }
                    }
                    {countdown_fields}
                    if mode == TimerMode::Target {
                        Field {
                            label: "Target date and time".to_owned(),
                            hint: Some("Set a target before starting.".to_owned()),
                            Input {
                                r#type: "datetime-local",
                                value: "{target}",
                                aria_label: "Target date and time",
                                oninput: move |event: FormEvent| {
                                    (timer.target).set(event.value());
                                },
                            }
                        }
                    }
                    if mode == TimerMode::Scheduled {
                        Field {
                            label: "Scheduled start".to_owned(),
                            hint: Some("Set this on the Match tab.".to_owned()),
                            p { class: "fgc-field__value",
                                if let Some(scheduled) = scheduled_start.as_deref() {
                                    "{scheduled}"
                                } else {
                                    "Not scheduled"
                                }
                            }
                        }
                    }
                    Field { label: "Alignment".to_owned(),
                        select {
                            class: "fgc-native-select",
                            aria_label: "Timer alignment",
                            value: match settings.alignment {
                                TimerAlignment::Left => "left",
                                TimerAlignment::Center => "center",
                                TimerAlignment::Right => "right",
                            },
                            onchange: move |event| {
                                let alignment = match event.value().as_str() {
                                    "left" => TimerAlignment::Left,
                                    "right" => TimerAlignment::Right,
                                    _ => TimerAlignment::Center,
                                };
                                store.set_timer_alignment(alignment);
                            },
                            option { value: "left", "Left" }
                            option { value: "center", "Centre" }
                            option { value: "right", "Right" }
                        }
                    }
                    ToggleRow {
                        title: "Show hours".to_owned(),
                        hint: Some("When off, hours are added to the minutes.".to_owned()),
                        Switch {
                            checked: settings.show_hours,
                            aria_label: "Show hours",
                            on_checked_change: move |checked| {
                                store.set_timer_show_hours(checked);
                                let settings = store.state().peek().settings.timer.clone();
                                broadcast_tick(&store, &settings, timer.state.peek().total_seconds);
                            },
                        }
                    }
                    ToggleRow {
                        title: "Leading zeroes".to_owned(),
                        hint: Some("Pad single-digit values on the overlay.".to_owned()),
                        Switch {
                            checked: settings.leading_zeroes,
                            aria_label: "Leading zeroes",
                            on_checked_change: move |checked| store.set_timer_leading_zeroes(checked),
                        }
                    }
                    ToggleRow {
                        title: "Standalone timer".to_owned(),
                        hint: Some("Hide the timer surround.".to_owned()),
                        Switch {
                            checked: settings.standalone,
                            aria_label: "Standalone timer",
                            on_checked_change: move |checked| store.set_timer_standalone(checked),
                        }
                    }
                }
            }
        }
    }
}

/// Initial seconds shown when the counting mode changes.
fn initial_seconds(timer: TimerController, mode: TimerMode) -> u32 {
    match mode {
        TimerMode::CountDown => (timer.duration)(),
        TimerMode::CountUp | TimerMode::Target | TimerMode::Scheduled => 0,
    }
}

/// Starts the clock from the current display value, broadcasting the initial
/// count-down value first so the overlay cannot show stale time.
fn start_timer(store: AppStore, mut timer: TimerController) {
    let mode = store.state().peek().settings.timer.mode;
    let mut seconds = (timer.state).peek().total_seconds;
    if mode == TimerMode::CountDown && seconds == 0 {
        seconds = (timer.duration)();
    }
    if mode == TimerMode::CountUp && (timer.state).peek().total_seconds == 0 {
        // Count-up starts from zero by definition; no reset frame is needed.
    } else if mode != TimerMode::CountUp {
        let (hours, minutes, secs) = split_time(seconds);
        send_timer_action(&store, TimerActionDto::reset(hours, minutes, secs));
    }
    (timer.state).set(TimerState {
        running: true,
        total_seconds: seconds,
    });
    send_timer_action(&store, TimerActionDto::start());
}

/// Pauses the clock without changing the value shown.
fn pause_timer(store: AppStore, mut timer: TimerController) {
    let total_seconds = (timer.state).peek().total_seconds;
    (timer.state).set(TimerState {
        running: false,
        total_seconds,
    });
    send_timer_action(&store, TimerActionDto::pause());
}

/// Stops the clock and returns it to the configured starting value.
fn stop_timer(store: AppStore, timer: TimerController) {
    set_timer_seconds(
        store,
        timer,
        initial_seconds(timer, store.state().peek().settings.timer.mode),
    );
}

/// Sets the displayed seconds and tells the overlay to show the same value.
fn set_timer_seconds(store: AppStore, mut timer: TimerController, total_seconds: u32) {
    let (hours, minutes, seconds) = split_time(total_seconds);
    (timer.state).set(TimerState {
        running: false,
        total_seconds,
    });
    send_timer_action(&store, TimerActionDto::reset(hours, minutes, seconds));
}

/// Opens an external URL in the system browser.
pub(crate) fn open_external_url(url: &str) {
    #[cfg(target_os = "windows")]
    {
        let _ = std::process::Command::new("explorer").arg(url).spawn();
    }
    #[cfg(not(target_os = "windows"))]
    {
        let script = format!("window.open({url:?}, '_blank', 'noopener,noreferrer');");
        let _ = document::eval(&script);
    }
}

/// Restores the timer snapshot captured for a remote command.
fn restore_timer_state(store: AppStore, mut timer: TimerController, previous: TimerState) {
    (timer.state).set(previous);
    let (hours, minutes, seconds) = split_time(previous.total_seconds);
    send_timer_action(&store, TimerActionDto::reset(hours, minutes, seconds));
    send_timer_action(
        &store,
        if previous.running {
            TimerActionDto::start()
        } else {
            TimerActionDto::pause()
        },
    );
}

/// Updates the count-down duration and previews it in the widget.
fn set_duration(store: AppStore, mut timer: TimerController, total_seconds: u32) {
    (timer.duration).set(total_seconds);
    set_timer_seconds(store, timer, total_seconds);
}
