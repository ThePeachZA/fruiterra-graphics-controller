//! Custom window title bar for the undecorated desktop window.

use std::time::{Duration, Instant};

use dioxus::desktop::use_window;
use dioxus::html::{InteractionLocation, input_data::MouseButton};
use dioxus::prelude::*;
use dioxus_icons::lucide::{Copy, Minus, PanelLeftClose, PanelLeftOpen, Square, X};

const DOUBLE_CLICK_INTERVAL: Duration = Duration::from_millis(400);
const DOUBLE_CLICK_SLOP: f64 = 6.0;

/// Draggable header showing the app name and native window controls.
///
/// Resize borders are handled by Tao's non-client hit testing on the
/// undecorated window, so no Win32 hook or overlay is needed here.
#[component]
pub fn TitleBar(compact: bool, on_toggle_compact: EventHandler<()>) -> Element {
    let desktop = use_window();
    let mut maximized = use_signal(|| desktop.is_maximized());
    let mut last_down = use_signal(|| None::<(Instant, f64, f64)>);

    // Keep the restore/maximize glyph in sync when Windows maximizes or
    // restores the window by snapping or double-clicking the title bar.
    let poll_window = desktop.clone();
    use_future(move || {
        let window = poll_window.clone();
        async move {
            loop {
                tokio::time::sleep(Duration::from_millis(500)).await;
                let current = window.is_maximized();
                if maximized() != current {
                    maximized.set(current);
                }
            }
        }
    });

    let restore_label = if maximized() {
        "Restore window"
    } else {
        "Maximize window"
    };
    let restore_title = if maximized() { "Restore" } else { "Maximize" };
    let toggle_label = if compact {
        "Expand navigation"
    } else {
        "Collapse navigation"
    };

    let drag_window = desktop.clone();
    let double_click_window = desktop.clone();
    let minimize_window = desktop.clone();
    let maximize_window = desktop.clone();
    let close_window = desktop.clone();

    rsx! {
        header { class: "fgc-titlebar",
            button {
                class: "fgc-titlebar__collapse fgc-nav-toggle",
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
            div {
                class: "fgc-titlebar__drag",
                onmousedown: move |event| {
                    if event.data().trigger_button() != Some(MouseButton::Primary) {
                        return;
                    }
                    let point = event.data().client_coordinates();
                    let now = Instant::now();
                    let is_double = last_down.peek().is_some_and(|(at, x, y)| {
                        now.duration_since(at) <= DOUBLE_CLICK_INTERVAL
                            && (point.x - x).abs() <= DOUBLE_CLICK_SLOP
                            && (point.y - y).abs() <= DOUBLE_CLICK_SLOP
                    });
                    if is_double {
                        last_down.set(None);
                        double_click_window.toggle_maximized();
                        maximized.set(double_click_window.is_maximized());
                    } else {
                        last_down.set(Some((now, point.x, point.y)));
                        drag_window.drag();
                    }
                },
                div { class: "fgc-titlebar__mark", "FG" }
                span { class: "fgc-titlebar__name", "{fgc_core::APP_NAME}" }
            }
            div { class: "fgc-titlebar__controls",
                button {
                    class: "fgc-titlebar__button",
                    r#type: "button",
                    aria_label: "Minimize window",
                    title: "Minimize",
                    onclick: move |_| minimize_window.set_minimized(true),
                    Minus { size: 14 }
                }
                button {
                    class: "fgc-titlebar__button",
                    r#type: "button",
                    aria_label: restore_label,
                    title: restore_title,
                    onclick: move |_| {
                        maximize_window.toggle_maximized();
                        maximized.set(maximize_window.is_maximized());
                    },
                    if maximized() {
                        Copy { size: 13 }
                    } else {
                        Square { size: 12 }
                    }
                }
                button {
                    class: "fgc-titlebar__button fgc-titlebar__button--close",
                    r#type: "button",
                    aria_label: "Close window",
                    title: "Close",
                    onclick: move |_| close_window.close(),
                    X { size: 14 }
                }
            }
        }
    }
}
