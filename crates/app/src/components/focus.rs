//! Focus helpers for controls that are replaced when a view re-renders.

use dioxus::prelude::*;

/// Moves focus to an element by id once it exists in the DOM.
///
/// Inline confirmations and the player editor replace their trigger, and the
/// match dialog is unmounted rather than toggled, so the browser leaves focus
/// on `body`. The element may not be rendered yet when the state change is
/// handled, so the script retries on animation frames for about a second.
pub fn focus_element_later(id: &str) {
    let script = format!(
        "(() => {{
            let tries = 0;
            const tick = () => {{
                const element = document.getElementById('{id}');
                if (element) {{
                    element.focus();
                    return;
                }}
                if (tries++ < 60) requestAnimationFrame(tick);
            }};
            tick();
        }})();"
    );
    let _ = document::eval(&script);
}

/// Moves focus to `target_id` only when focus was on `removed_id` or has
/// fallen back to the document/body because that control disappeared.
///
/// This avoids stealing focus when the user has already moved to another
/// control in the same surface.
pub fn focus_element_later_if_lost(removed_id: &str, target_id: &str) {
    let check = format!(
        "(() => {{
            const active = document.activeElement;
            if (!active || active === document.body) return true;
            return (active.id || '') === '{removed_id}';
        }})()"
    );
    let target = target_id.to_owned();
    spawn(async move {
        let lost = document::eval(&check).join::<bool>().await.unwrap_or(false);
        if lost {
            focus_element_later(&target);
        }
    });
}
