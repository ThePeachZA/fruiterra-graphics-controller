//! Settings destination: access, control, and project defaults.

use dioxus::prelude::*;
use dioxus_icons::lucide::CircleAlert;
use fgc_server::ServerStatus;

use crate::app::UpdateProgressTrack;
use crate::assets_io::format_bytes;
use crate::components::button::{Button, ButtonSize, ButtonVariant};
use crate::components::dialog::{Dialog, DialogDescription, DialogTitle};
use crate::components::focus_element_later_if_lost;
use crate::components::input::Input;
use crate::components::switch::Switch;
use crate::components::{Field, KeyValue, KeyValues, Panel, ToggleRow};
use crate::remote_access;
use crate::state::{
    AppStore, SettingsTab, UPDATE_CHECK_FAILED_MESSAGE, UpdateAttemptState, UpdateFailureStage,
    UpdatePromptOrigin, install_type_full, install_type_value, update_progress_percent,
};
use crate::tailscale::{TailscaleState, TailscaleStatus};
use crate::updates::{UpdateStatus, release_note_line};
use crate::views::overlay::copy_to_clipboard;

/// Editable settings that are live in milestone M4 and M5.
#[component]
pub fn SettingsView() -> Element {
    let store = use_context::<AppStore>();
    let state = store.state();
    let server = store.server();
    let settings = state.read().settings.clone();
    let unused = store.unused();
    let busy = store.asset_busy();
    let cleanup_allowed = store.cleanup_allowed();
    let update_status = store.update_status();
    let update_attempt = store.update_attempt();
    let update_check_failed = store.update_check_failed();
    let install_kind = store.install_kind();

    let mut confirm_backup = use_signal(|| false);
    let mut reveal_control_token = use_signal(|| false);
    let mut confirm_token = use_signal(|| false);
    let mut token_draft = use_signal(String::new);
    let mut token_dirty = use_signal(|| false);
    let mut qr_url = use_signal(|| None::<(String, String)>);

    let control_status = server.status();
    let control_port = match &control_status {
        ServerStatus::Running { port, .. } => *port,
        _ => settings.overlay.port,
    };
    let control_endpoint = format!("http://127.0.0.1:{control_port}/control");
    let endpoint_for_copy = control_endpoint.clone();
    let control_token = server.control_token();
    if !token_dirty() && token_draft() != control_token {
        token_draft.set(control_token.clone());
    }
    let token_for_save = token_draft();
    let token_for_copy = control_token.clone();
    let qr_svg_markup = qr_url().as_ref().and_then(|(_, url)| qr_svg(url));

    let tailscale: Option<TailscaleStatus> = store.tailscale_status();
    let tailscale_ready = matches!(
        tailscale.as_ref().map(|status| &status.state),
        Some(TailscaleState::Ready { .. })
    );
    let dns_name = tailscale.as_ref().and_then(|status| match &status.state {
        TailscaleState::Ready { dns_name, .. } if !dns_name.trim().is_empty() => {
            Some(dns_name.as_str())
        }
        _ => None,
    });

    let snapshot = state.read();
    let remote_mode = snapshot.settings.overlay.remote_access;
    let local_enabled = remote_access::is_local_enabled(&snapshot);
    let tailscale_enabled = remote_access::is_tailscale_enabled(&snapshot);
    let remote_status = remote_access::status_text(
        &snapshot,
        server.is_running(),
        store.urls_visible(),
        dns_name,
    );
    let remote_notice = remote_access::pending_notice(remote_mode);
    let serve_line = tailscale_enabled
        .then(|| remote_access::serve_text(&store.serve_state(), server.is_running()));
    let remote_control_available = local_enabled || tailscale_enabled;
    let remote_pages: Vec<(String, String)> =
        remote_access::browser_source_groups(&snapshot, dns_name)
            .into_iter()
            .filter(|group| group.key != "this-pc")
            .map(|group| {
                (
                    group.label.to_owned(),
                    format!("{}/remote", group.base_url.trim_end_matches('/')),
                )
            })
            .collect();
    drop(snapshot);

    let tailscale_summary = tailscale.as_ref().map_or_else(
        || "Checking Tailscale…".to_owned(),
        crate::tailscale::summary,
    );
    let tailscale_remedy = tailscale.as_ref().and_then(crate::tailscale::remedy);

    let active = store.settings_tab();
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
        let target = match &current {
            UpdateAttemptState::Cancelled { .. } => "fgc-settings-update-install",
            UpdateAttemptState::Failed { .. } | UpdateAttemptState::DidNotComplete { .. } => {
                "fgc-settings-update-try-again"
            }
            UpdateAttemptState::Verified { .. } | UpdateAttemptState::Installing { .. } => {
                "fgc-settings-update-release"
            }
            _ => return,
        };
        focus_element_later_if_lost("fgc-settings-update-cancel", target);
    });

    use_effect(move || store.refresh_unused());

    rsx! {
        div { class: "fgc-view fgc-settings",
            div { class: "fgc-tabs", role: "tablist", aria_label: "Settings sections",
                for item in SettingsTab::ALL {
                    button {
                        r#type: "button",
                        role: "tab",
                        class: if active == item { "fgc-tab fgc-tab--active" } else { "fgc-tab" },
                        aria_selected: if active == item { "true" } else { "false" },
                        aria_controls: "settings-panel",
                        tabindex: if active == item { "0" } else { "-1" },
                        onclick: move |_| store.set_settings_tab(item),
                        "{item.label()}"
                    }
                }
            }

            div { id: "settings-panel", role: "tabpanel", class: "fgc-settings__panel",
            if active == SettingsTab::Access {
            div { class: "fgc-stack",
            Panel {
                title: "Remote access".to_owned(),
                description: "Choose who can open overlays and the remote page.".to_owned(),
                div { class: "fgc-access-grid",
                    section { class: "fgc-access-card fgc-access-card--local",
                        div { class: "fgc-access-card__head",
                            div { class: "fgc-access-card__identity",
                                span { class: "fgc-access-card__icon", aria_hidden: "true", "⌂" }
                                div {
                                    h3 { class: "fgc-access-card__title", "Local network" }
                                    p { class: "fgc-access-card__hint",
                                        "Devices on this network. Allow the app through Windows firewall."
                                    }
                                }
                            }
                            Switch {
                                checked: local_enabled,
                                aria_label: "Local network access",
                                on_checked_change: move |value| store.set_local_network(value),
                            }
                        }
                    }
                    section { class: "fgc-access-card fgc-access-card--tailscale",
                        div { class: "fgc-access-card__head",
                            div { class: "fgc-access-card__identity",
                                span { class: "fgc-access-card__icon", aria_hidden: "true", "⇄" }
                                div {
                                    h3 { class: "fgc-access-card__title", "Tailscale" }
                                    p { class: "fgc-access-card__hint",
                                        "Devices on your tailnet. Needs Tailscale connected."
                                    }
                                }
                            }
                            Switch {
                                checked: tailscale_enabled,
                                disabled: !tailscale_ready,
                                aria_label: "Tailscale remote access",
                                on_checked_change: move |value| store.set_tailscale(value),
                            }
                        }
                        div { class: "fgc-access-card__diagnostics",
                            p { class: "fgc-note", role: "status", "{tailscale_summary}" }
                            Button {
                                variant: ButtonVariant::Outline,
                                size: ButtonSize::Sm,
                                onclick: move |_| store.refresh_tailscale(),
                                "Refresh"
                            }
                        }
                    }
                }
                div { class: "fgc-access-status", role: "status",
                    span { class: "fgc-access-status__label", "Status" }
                    span { "{remote_status}" }
                }
                if let Some(remedy) = tailscale_remedy {
                    p { class: "fgc-note", "{remedy}" }
                }
                if let Some(line) = serve_line {
                    p { class: "fgc-note", role: "status", "{line}" }
                }
                if let Some(notice) = remote_notice {
                    p { class: "fgc-note", "{notice}" }
                }
            }
            Panel {
                title: "Control".to_owned(),
                description: "Local endpoint for hardware and the browser control page.".to_owned(),
                KeyValues {
                    KeyValue {
                        label: "Endpoint".to_owned(),
                        value: control_endpoint.clone(),
                    }
                    KeyValue {
                        label: "Local access".to_owned(),
                        value: "This computer only".to_owned(),
                    }
                    KeyValue {
                        label: "Browser control".to_owned(),
                        value: if remote_control_available {
                            "Available on remote access".to_owned()
                        } else {
                            "Off".to_owned()
                        },
                    }
                }
                if remote_control_available {
                    div { class: "fgc-remote-pages",
                        div { class: "fgc-inline fgc-inline--split",
                            p { class: "fgc-note", "Open /remote on an enabled network address." }
                            Button {
                                variant: ButtonVariant::Outline,
                                size: ButtonSize::Sm,
                                aria_pressed: store.urls_visible(),
                                onclick: move |_| store.set_urls_visible(!store.urls_visible()),
                                if store.urls_visible() { "Hide URLs" } else { "Show URLs" }
                            }
                        }
                        for (label, url) in remote_pages.clone() {
                            {
                                let label_text = label.clone();
                                let url_text = url.clone();
                                let copy_url = url.clone();
                                let qr_label = label.clone();
                                let qr_target = url.clone();
                                rsx! {
                                    div { class: "fgc-inline fgc-inline--url",
                                        span { "{label_text}" }
                                        if store.urls_visible() {
                                            code { "{url_text}" }
                                            Button {
                                                variant: ButtonVariant::Ghost,
                                                size: ButtonSize::Sm,
                                                aria_label: format!("Copy {label} remote control page URL"),
                                                onclick: move |_| {
                                                    copy_to_clipboard(&copy_url);
                                                    store.notify("Remote control page URL copied.");
                                                },
                                                "Copy"
                                            }
                                            Button {
                                                variant: ButtonVariant::Ghost,
                                                size: ButtonSize::Sm,
                                                aria_label: format!("Show QR code for {label} remote control page"),
                                                onclick: move |_| qr_url.set(Some((qr_label.clone(), qr_target.clone()))),
                                                "QR"
                                            }
                                        } else {
                                            span { class: "fgc-note", "Hidden. Use Show URLs to reveal it." }
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
                Field {
                    label: "Control password".to_owned(),
                    hint: None,
                    error: server.control_error(),
                    div { class: "fgc-inline",
                        Input {
                            r#type: if reveal_control_token() { "text" } else { "password" },
                            value: token_draft(),
                            oninput: move |event: FormEvent| {
                                token_dirty.set(true);
                                token_draft.set(event.value());
                            },
                            aria_label: "Control password",
                            autocomplete: "off",
                        }
                        Button {
                            variant: ButtonVariant::Outline,
                            size: ButtonSize::Sm,
                            aria_label: if reveal_control_token() {
                                "Hide control password"
                            } else {
                                "Show control password"
                            },
                            onclick: move |_| reveal_control_token.set(!reveal_control_token()),
                            if reveal_control_token() { "Hide" } else { "Show" }
                        }
                        Button {
                            variant: ButtonVariant::Secondary,
                            size: ButtonSize::Sm,
                            disabled: token_for_save.trim().is_empty() || token_for_save == control_token,
                            onclick: {
                                let value = token_for_save.clone();
                                move |_| {
                                    store.set_control_token(value.clone());
                                    token_dirty.set(false);
                                }
                            },
                            "Save"
                        }
                        Button {
                            variant: ButtonVariant::Ghost,
                            size: ButtonSize::Sm,
                            aria_label: "Copy control password",
                            onclick: move |_| {
                                copy_to_clipboard(&token_for_copy);
                                store.notify("Control password copied.");
                            },
                            "Copy"
                        }
                    }
                }
                div { class: "fgc-actions",
                    Button {
                        variant: ButtonVariant::Ghost,
                        size: ButtonSize::Sm,
                        aria_label: "Copy control endpoint",
                        onclick: move |_| {
                            copy_to_clipboard(&endpoint_for_copy);
                            store.notify("Control endpoint copied.");
                        },
                        "Copy endpoint"
                    }
                    Button {
                        variant: ButtonVariant::Destructive,
                        size: ButtonSize::Sm,
                        onclick: move |_| confirm_token.set(true),
                        "Generate random"
                    }
                }
            }
            }
            }

            if active == SettingsTab::Project {
            div { class: "fgc-stack",
            Panel {
                title: "Asset storage".to_owned(),
                description: "Images stored for this project.".to_owned(),
                KeyValues {
                    KeyValue {
                        label: "Unused asset data".to_owned(),
                        value: format!("{} file(s), {}", unused.files, format_bytes(unused.bytes)),
                    }
                }
                div { class: "fgc-actions",
                    Button {
                        variant: ButtonVariant::Outline,
                        disabled: busy || !cleanup_allowed || unused.files == 0,
                        onclick: move |_| store.clean_up_unused(),
                        if busy { "Working..." } else { "Clean up now" }
                    }
                }
                if cleanup_allowed {
                    p { class: "fgc-note",
                        "Unused images are cleaned after save and on startup. Clean up now removes images this project no longer uses."
                    }
                } else {
                    p { class: "fgc-note", role: "status",
                        "Cleanup is paused because the saved project could not be read. Restore or import a project before deleting unused files."
                    }
                }
            }
            Panel {
                title: "Project folder".to_owned(),
                description: "Where this build stores its data.".to_owned(),
                KeyValues {
                    KeyValue {
                        label: "Project folder".to_owned(),
                        value: fgc_core::data_root_description(),
                    }
                }
                p { class: "fgc-note",
                    "Debug builds use a separate project folder. Use --data-dir <folder> to open a specific project."
                }
            }
            Panel {
                title: "Project backup".to_owned(),
                description: "Export or import this project.".to_owned(),
                div { class: "fgc-actions",
                    Button {
                        variant: ButtonVariant::Outline,
                        disabled: store.asset_busy(),
                        onclick: move |_| store.export_bundle(),
                        "Export project..."
                    }
                    Button {
                        variant: ButtonVariant::Outline,
                        disabled: store.asset_busy(),
                        onclick: move |_| confirm_backup.set(true),
                        "Import project..."
                    }
                }
                p { class: "fgc-note",
                    "Export creates a folder with project data and images. Import replaces the current project. To add art without replacing the project, use a content pack in Assets."
                }
            }
            }
            }

            if active == SettingsTab::Updates {
            div { class: "fgc-stack",
            Panel {
                title: "Updates".to_owned(),
                description: "Check GitHub for a newer release.".to_owned(),
                ToggleRow {
                    title: "Check for updates on startup".to_owned(),
                    hint: Some(
                        "Look for a newer release when the application opens.".to_owned(),
                    ),
                    Switch {
                        checked: settings.updates.check_on_startup,
                        aria_label: "Check for updates on startup",
                        on_checked_change: move |value| store.set_check_for_updates(value),
                    }
                }
                KeyValues {
                    KeyValue {
                        label: "Installed version".to_owned(),
                        value: fgc_core::VERSION.to_owned(),
                    }
                    KeyValue {
                        label: "Latest release".to_owned(),
                        value: latest_release_label(
                            &update_status,
                            &update_attempt,
                            update_check_failed,
                        ),
                    }
                    KeyValue {
                        label: "Install type".to_owned(),
                        value: install_type_value(&install_kind).to_owned(),
                    }
                }
                if !install_kind.is_installable()
                    && matches!(update_status, UpdateStatus::Available { .. })
                {
                    p { class: "fgc-note", "{install_type_full(&install_kind)}" }
                }
                UpdatesAttemptBlock { cancel_focused }
                UpdateFailureBlock {}
                UpdateDryRunBlock {}
                UpdatesActionRow {}
                if let Some(line) = update_panel_status_line(&update_status, &update_attempt) {
                    p {
                        class: if update_status.is_available() {
                            "fgc-note fgc-updates-status fgc-updates-status--available"
                        } else {
                            "fgc-note fgc-updates-status"
                        },
                        role: "status",
                        "{line}"
                    }
                }
            }
            }
            }
            }
        }

        Dialog {
            open: confirm_backup(),
            on_open_change: move |open: bool| if !open { confirm_backup.set(false) },
            DialogTitle { "Replace the current project?" }
            DialogDescription {
                "Importing a backup replaces teams, talent, tournaments, settings and the asset library. The current project is not kept."
            }
            div { class: "fgc-dialog-actions",
                Button {
                    variant: ButtonVariant::Outline,
                    onclick: move |_| confirm_backup.set(false),
                    "Cancel"
                }
                Button {
                    variant: ButtonVariant::Destructive,
                    disabled: store.asset_busy(),
                    onclick: move |_| {
                        store.import_bundle();
                        confirm_backup.set(false);
                    },
                    "Import project"
                }
            }
        }

        Dialog {
            open: confirm_token(),
            on_open_change: move |open: bool| if !open { confirm_token.set(false) },
            DialogTitle { "Generate a random control password?" }
            DialogDescription {
                "Connected remote pages and local scripts using the old password will need the new one."
            }
            div { class: "fgc-dialog-actions",
                Button {
                    variant: ButtonVariant::Outline,
                    onclick: move |_| confirm_token.set(false),
                    "Cancel"
                }
                Button {
                    variant: ButtonVariant::Destructive,
                    onclick: move |_| {
                        store.regenerate_control_token();
                        token_dirty.set(false);
                        confirm_token.set(false);
                    },
                    "Generate password"
                }
            }
        }

        Dialog {
            open: qr_url().is_some(),
            on_open_change: move |open: bool| if !open { qr_url.set(None) },
            DialogTitle { "Remote control QR" }
            DialogDescription { "Scan to open the remote page on a phone or tablet." }
            if let Some((label, url)) = qr_url() {
                div { class: "fgc-qr",
                    if let Some(svg) = qr_svg_markup.as_ref() {
                        div {
                            class: "fgc-qr__image",
                            dangerous_inner_html: "{svg}",
                        }
                    }
                    p { class: "fgc-note", "{label}" }
                    code { class: "fgc-qr__url", "{url}" }
                }
            }
            div { class: "fgc-dialog-actions",
                Button {
                    variant: ButtonVariant::Outline,
                    onclick: move |_| qr_url.set(None),
                    "Close"
                }
            }
        }
    }
}

/// Value for the "Latest release" row.
fn latest_release_label(
    status: &UpdateStatus,
    attempt: &UpdateAttemptState,
    check_failed: bool,
) -> String {
    match attempt {
        UpdateAttemptState::Confirming { version }
        | UpdateAttemptState::Downloading { version, .. }
        | UpdateAttemptState::Verified { version, .. }
        | UpdateAttemptState::Installing { version }
        | UpdateAttemptState::Cancelled { version }
        | UpdateAttemptState::DidNotComplete { version, .. } => format!("v{version}"),
        UpdateAttemptState::Failed { version, .. } if !version.is_empty() => {
            format!("v{version}")
        }
        UpdateAttemptState::Idle if check_failed => "Could not check".to_owned(),
        UpdateAttemptState::Failed { .. } => "Could not check".to_owned(),
        UpdateAttemptState::Idle => match status {
            UpdateStatus::Idle => "Not checked yet".to_owned(),
            UpdateStatus::Checking => "Checking…".to_owned(),
            UpdateStatus::UpToDate { latest, .. } => format!("v{latest} (up to date)"),
            UpdateStatus::Available { latest, .. } => format!("v{latest}"),
            UpdateStatus::Failed { .. } => "Could not check".to_owned(),
        },
    }
}

/// Release-note/status line for the Updates panel, including cancelled.
fn update_panel_status_line(status: &UpdateStatus, attempt: &UpdateAttemptState) -> Option<String> {
    if matches!(attempt, UpdateAttemptState::Cancelled { .. }) {
        return Some("Download cancelled. Nothing was installed.".to_owned());
    }
    match status {
        UpdateStatus::Available { notes, .. } => {
            Some(release_note_line(notes).unwrap_or_else(|| status.summary()))
        }
        UpdateStatus::Idle
        | UpdateStatus::Checking
        | UpdateStatus::UpToDate { .. }
        | UpdateStatus::Failed { .. } => None,
    }
}

#[component]
fn UpdatesAttemptBlock(cancel_focused: Signal<bool>) -> Element {
    let store = use_context::<AppStore>();
    match store.update_attempt() {
        UpdateAttemptState::Downloading {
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
            rsx! {
                div { class: "fgc-updates-attempt",
                    div { role: "status", aria_live: "polite", aria_atomic: "true",
                        h3 { "Downloading v{version}" }
                    }
                    p { class: "fgc-mono", "{meta}" }
                    UpdateProgressTrack {
                        version: version.clone(),
                        percent,
                        busy: true,
                        valuetext: aria_text,
                    }
                    Button {
                        variant: ButtonVariant::Outline,
                        size: ButtonSize::Lg,
                        r#type: "button",
                        id: "fgc-settings-update-cancel",
                        aria_label: cancel_label,
                        title: format!("Cancel download of v{version}"),
                        onfocus: move |_| {
                            let mut slot = cancel_focused;
                            slot.set(true);
                        },
                        onclick: move |_| store.cancel_download(),
                        "Cancel download"
                    }
                }
            }
        }
        UpdateAttemptState::Verified { version, .. } => {
            let announcement = format!("v{version} is ready to install.");
            rsx! {
                div { class: "fgc-updates-attempt",
                    div { role: "status", aria_live: "polite", aria_atomic: "true",
                        h3 { "Download verified" }
                        p { class: "fgc-note", "{announcement}" }
                    }
                    UpdateProgressTrack {
                        version: version.clone(),
                        percent: 100,
                        busy: false,
                        valuetext: "100 percent".to_owned(),
                    }
                }
            }
        }
        UpdateAttemptState::Installing { version } => {
            let announcement = format!("Installing v{version}. The app will now close.");
            rsx! {
                div { class: "fgc-updates-attempt",
                    div {
                        role: "status",
                        aria_live: "polite",
                        aria_atomic: "true",
                        aria_label: announcement,
                        h3 { "Installing…" }
                        p { class: "fgc-note", "The app will now close." }
                    }
                    UpdateProgressTrack {
                        version: version.clone(),
                        percent: 100,
                        busy: false,
                        valuetext: "100 percent".to_owned(),
                    }
                }
            }
        }
        _ => rsx! {},
    }
}

#[derive(Clone, PartialEq, Eq)]
struct FailureView {
    stage: UpdateFailureStage,
    message: String,
    installer_path: Option<std::path::PathBuf>,
    marker_age: Option<std::time::Duration>,
}

fn failure_view(
    status: &UpdateStatus,
    attempt: &UpdateAttemptState,
    check_failed: bool,
) -> Option<FailureView> {
    match attempt {
        UpdateAttemptState::Failed {
            stage,
            message,
            installer_path,
            ..
        } => Some(FailureView {
            stage: *stage,
            message: message.clone(),
            installer_path: installer_path.clone(),
            marker_age: None,
        }),
        UpdateAttemptState::DidNotComplete {
            version,
            marker_age,
            installer_path,
        } => Some(FailureView {
            stage: UpdateFailureStage::Install,
            message: format!(
                "The update to v{version} did not complete. Your current version is still installed."
            ),
            installer_path: installer_path.clone(),
            marker_age: Some(*marker_age),
        }),
        UpdateAttemptState::Idle | UpdateAttemptState::Cancelled { .. }
            if check_failed || matches!(status, UpdateStatus::Failed { .. }) =>
        {
            Some(FailureView {
                stage: UpdateFailureStage::Check,
                message: UPDATE_CHECK_FAILED_MESSAGE.to_owned(),
                installer_path: None,
                marker_age: None,
            })
        }
        _ => None,
    }
}

#[component]
fn UpdateFailureBlock() -> Element {
    let store = use_context::<AppStore>();
    let status = store.update_status();
    let attempt = store.update_attempt();
    let check_failed_flag = store.update_check_failed();
    let Some(view) = failure_view(&status, &attempt, check_failed_flag) else {
        return rsx! {};
    };
    let heading = if view.stage == UpdateFailureStage::Check {
        "Update check failed"
    } else {
        "Update failed"
    };
    let path_text = view
        .installer_path
        .as_ref()
        .map(|path| path.display().to_string());
    let copy_value = path_text.clone();
    let young_marker = view
        .marker_age
        .is_some_and(|age| age < crate::updates::handoff::STALE_ATTEMPT_MIN_AGE);
    rsx! {
        div { class: "fgc-updates-failure", role: "alert",
            div { class: "fgc-inline",
                span { aria_hidden: "true", CircleAlert { size: 18 } }
                h3 { "{heading}" }
            }
            KeyValues {
                KeyValue {
                    label: "Failed stage".to_owned(),
                    value: view.stage.label().to_owned(),
                }
            }
            p { class: "fgc-note", "{view.message}" }
            if young_marker {
                p { class: "fgc-note",
                    "An update is still in progress. Wait a few minutes and try again."
                }
            }
            if let Some(path) = path_text {
                p { class: "fgc-note",
                    "The installer is saved at "
                    code { class: "fgc-updates-failure__path", "{path}" }
                    " — run it to finish."
                }
                if let Some(value) = copy_value {
                    Button {
                        variant: ButtonVariant::Outline,
                        size: ButtonSize::Lg,
                        r#type: "button",
                        onclick: move |_| {
                            copy_to_clipboard(&value);
                            store.notify("Installer path copied.");
                        },
                        "Copy path"
                    }
                }
            }
        }
    }
}

#[component]
fn UpdateDryRunBlock() -> Element {
    let store = use_context::<AppStore>();
    let Some(command) = store.dry_run_command() else {
        return rsx! {};
    };
    rsx! {
        div { class: "fgc-updates-attempt",
            p { class: "fgc-note", "Dry run — the command that would have run:" }
            code { class: "fgc-code", "{command}" }
        }
    }
}

#[component]
fn UpdatesActionRow() -> Element {
    let store = use_context::<AppStore>();
    let status = store.update_status();
    let attempt = store.update_attempt();
    let install_kind = store.install_kind();
    let available = store.available_release();
    let release_url = store.current_update_release_url();
    let check_disabled = store.check_now_disabled();
    let active = attempt.is_active();
    let did_not_complete = matches!(attempt, UpdateAttemptState::DidNotComplete { .. });
    let stalled_retryable = matches!(
        &attempt,
        UpdateAttemptState::DidNotComplete { marker_age, .. }
            if *marker_age >= crate::updates::handoff::STALE_ATTEMPT_MIN_AGE
    );
    let attempt_failed = matches!(
        &attempt,
        UpdateAttemptState::Failed { stage, .. } if *stage != UpdateFailureStage::Check
    );
    let check_failed = store.update_check_failed()
        || matches!(
            attempt,
            UpdateAttemptState::Failed {
                stage: UpdateFailureStage::Check,
                ..
            }
        )
        || matches!(
            (&attempt, &status),
            (
                UpdateAttemptState::Idle | UpdateAttemptState::Cancelled { .. },
                UpdateStatus::Failed { .. }
            )
        );
    let installable = install_kind.is_installable();
    let show_view_release = release_url.is_some()
        && (available.is_some() || !matches!(attempt, UpdateAttemptState::Idle) || check_failed);
    rsx! {
        div { class: "fgc-actions",
            if stalled_retryable {
                Button {
                    variant: ButtonVariant::Primary,
                    size: ButtonSize::Lg,
                    r#type: "button",
                    id: "fgc-settings-update-try-again",
                    onclick: move |_| store.retry_stalled_attempt_from(UpdatePromptOrigin::Settings),
                    "Try again"
                }
            } else if !active && attempt_failed {
                Button {
                    variant: ButtonVariant::Primary,
                    size: ButtonSize::Lg,
                    r#type: "button",
                    id: "fgc-settings-update-try-again",
                    disabled: available.is_none(),
                    onclick: move |_| store.request_update_from(UpdatePromptOrigin::Settings),
                    "Try again"
                }
            } else if !active
                && !did_not_complete
                && !check_failed
                && available.is_some()
                && installable
            {
                Button {
                    variant: ButtonVariant::Primary,
                    size: ButtonSize::Lg,
                    r#type: "button",
                    id: "fgc-settings-update-install",
                    onclick: move |_| store.request_update_from(UpdatePromptOrigin::Settings),
                    "Download and install"
                }
            }
            Button {
                variant: ButtonVariant::Outline,
                size: ButtonSize::Lg,
                r#type: "button",
                disabled: check_disabled,
                onclick: move |_| store.refresh_update(),
                "Check now"
            }
            if show_view_release && let Some(url) = release_url {
                Button {
                    variant: ButtonVariant::Outline,
                    size: ButtonSize::Lg,
                    r#type: "button",
                    id: "fgc-settings-update-release",
                    aria_label: "View release on GitHub".to_owned(),
                    onclick: move |_| crate::app::open_external_url(&url),
                    "View release"
                }
            }
        }
    }
}

fn qr_svg(url: &str) -> Option<String> {
    let code = qrcode::QrCode::new(url.as_bytes()).ok()?;
    let image = code
        .render::<qrcode::render::svg::Color<'_>>()
        .min_dimensions(220, 220)
        .dark_color(qrcode::render::svg::Color("#111827"))
        .light_color(qrcode::render::svg::Color("#ffffff"))
        .quiet_zone(true)
        .build();
    Some(image)
}
