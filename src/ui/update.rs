//! The non-modal update banner and the Settings update section.

use rune::{El, Tx, col, row, text};
use rune_kit::{Button, ButtonVariant, ControlSize, Divider, Kit, Progress, StateColors};

use crate::app::{AppState, Msg, UpdateMsg, update};
use crate::update::{self, Release, UpdateState};

/// The banner above the content, when the current state has something to say.
pub fn banner(s: &AppState, k: &Kit) -> Option<El> {
    match &s.update {
        UpdateState::Available { release, .. } => Some(available_banner(k, release)),
        UpdateState::Downloading {
            release,
            downloaded,
            total,
        } => Some(downloading_banner(k, release, *downloaded, *total)),
        UpdateState::Verifying { release } => Some(status_banner(
            k,
            k.c.info,
            "Verifying update",
            &format!("Checking the downloaded Todiist {}…", release.version),
            Vec::new(),
        )),
        UpdateState::ReadyToInstall {
            release,
            can_self_install,
            ..
        } => Some(ready_banner(k, release, *can_self_install)),
        UpdateState::Installing { release } => Some(status_banner(
            k,
            k.c.info,
            "Installing update",
            &format!("Installing Todiist {}…", release.version),
            Vec::new(),
        )),
        UpdateState::UpToDate { manual: true, .. } => Some(status_banner(
            k,
            k.c.success,
            "Up to date",
            &format!(
                "Todiist {} is the latest version.",
                update::current_version()
            ),
            vec![later_button(k, "Dismiss")],
        )),
        UpdateState::Failed {
            message,
            manual: true,
        } => Some(failed_banner(k, message)),
        _ => None,
    }
}

fn available_banner(k: &Kit, release: &Release) -> El {
    let title = if release.mandatory {
        "Required update"
    } else {
        "Update available"
    };
    let mut actions = Vec::new();
    if !release.mandatory {
        actions.push(later_button(k, "Later"));
    }
    actions.push(
        Button::new("Download")
            .variant(ButtonVariant::Submit)
            .control_size(ControlSize::Small)
            .on_press(|s: &mut AppState| update(s, Msg::Update(UpdateMsg::Download)))
            .build(k)
            .key("update-download"),
    );

    let mut message = format!("Todiist {} is available.", release.version);
    if let Some(notes) = note_summary(release.notes.as_deref()) {
        message.push(' ');
        message.push_str(&notes);
    }

    let tone = if release.mandatory {
        k.c.warning
    } else {
        k.c.info
    };
    status_banner(k, tone, title, &message, actions)
}

fn downloading_banner(k: &Kit, release: &Release, downloaded: u64, total: u64) -> El {
    let fraction = if total == 0 {
        0.0
    } else {
        (downloaded as f32 / total as f32).clamp(0.0, 1.0)
    };
    let progress = Progress::new(Some(fraction))
        .label(format!(
            "Downloading Todiist {} · {} of {}",
            release.version,
            human_bytes(downloaded),
            human_bytes(total)
        ))
        .show_value()
        .build(k)
        .key("update-progress");

    banner_frame(k, k.c.info, "update-banner", "Downloading update").child(progress)
}

fn ready_banner(k: &Kit, release: &Release, can_self_install: bool) -> El {
    let mut actions = vec![later_button(k, "Later")];
    let message;
    let title;

    if can_self_install {
        title = "Restart to update";
        message = format!("Todiist {} is ready. Restart to finish.", release.version);
        actions.push(
            Button::new("Restart")
                .variant(ButtonVariant::Submit)
                .control_size(ControlSize::Small)
                .on_press(|s: &mut AppState| update(s, Msg::Update(UpdateMsg::Install)))
                .build(k)
                .key("update-restart"),
        );
    } else {
        title = "Update available";
        message = format!(
            "Todiist {} is downloaded. Open the release page to install it.",
            release.version
        );
        let (url, label) = match &release.notes_url {
            Some(url) => (url.clone(), "Open release page"),
            None => (release.artifact.url.clone(), "Open download"),
        };
        actions.push(
            Button::new(label)
                .variant(ButtonVariant::Submit)
                .control_size(ControlSize::Small)
                .on_press_tx(move |_s: &mut AppState, tx: &mut Tx| {
                    let _ = tx.open_url(&url);
                })
                .build(k)
                .key("update-open-release"),
        );
    }

    status_banner(k, k.c.info, title, &message, actions)
}

fn failed_banner(k: &Kit, message: &str) -> El {
    status_banner(
        k,
        k.c.danger,
        "Update failed",
        message,
        vec![
            Button::new("Retry")
                .variant(ButtonVariant::Neutral)
                .control_size(ControlSize::Small)
                .on_press(|s: &mut AppState| {
                    update(s, Msg::Update(UpdateMsg::Check { manual: true }))
                })
                .build(k)
                .key("update-retry"),
            later_button(k, "Dismiss"),
        ],
    )
}

fn status_banner(k: &Kit, tone: StateColors, title: &str, message: &str, actions: Vec<El>) -> El {
    let body = col()
        .key("update-copy")
        .gap(2.0)
        .grow(1.0)
        .min_w(0.0)
        .child(
            text(title.to_owned())
                .key("update-title")
                .font(k.ty.ui_medium)
                .color(tone.fg),
        )
        .child(
            text(message.to_owned())
                .key("update-message")
                .font(k.ty.small)
                .color(tone.fg)
                .wrap(),
        );

    let mut root = banner_frame(k, tone, "update-banner", title).child(body);
    if !actions.is_empty() {
        root = root.child(
            row()
                .key("update-actions")
                .gap(6.0)
                .center_y()
                .children(actions),
        );
    }
    root
}

fn banner_frame(k: &Kit, tone: StateColors, key: &str, label: &str) -> El {
    row()
        .key(key)
        .role("status")
        .label(label.to_owned())
        .w_full()
        .gap(12.0)
        .center_y()
        .padding(10.0)
        .fill(tone.bg)
        .radius(k.radius.md)
        .border(1.0, tone.border)
}

fn later_button(k: &Kit, label: &str) -> El {
    Button::new(label)
        .variant(ButtonVariant::GhostMuted)
        .control_size(ControlSize::Small)
        .on_press(|s: &mut AppState| update(s, Msg::Update(UpdateMsg::Later)))
        .build(k)
}

fn note_summary(notes: Option<&str>) -> Option<String> {
    let line = notes?
        .lines()
        .map(str::trim)
        .find(|line| !line.is_empty())?;
    let mut summary: String = line.chars().take(120).collect();
    if line.chars().count() > 120 {
        summary.push('…');
    }
    Some(summary)
}

fn human_bytes(bytes: u64) -> String {
    const MIB: f64 = 1024.0 * 1024.0;
    if bytes >= 1024 * 1024 {
        format!("{:.1} MB", bytes as f64 / MIB)
    } else if bytes >= 1024 {
        format!("{:.0} KB", bytes as f64 / 1024.0)
    } else {
        format!("{bytes} B")
    }
}

/// The Settings section: current version, status, and the manual check.
pub fn settings_section(s: &AppState, k: &Kit) -> El {
    let busy = matches!(
        s.update,
        UpdateState::Checking { .. }
            | UpdateState::Downloading { .. }
            | UpdateState::Verifying { .. }
            | UpdateState::Installing { .. }
    );
    let check_disabled = busy
        || matches!(
            s.update,
            UpdateState::ReadyToInstall { .. } | UpdateState::NotConfigured
        );
    let status_color = match &s.update {
        UpdateState::Failed { .. } => k.c.danger.fg,
        UpdateState::UpToDate { .. } => k.c.success.fg,
        _ => k.c.text_muted,
    };
    let button_label = if busy {
        "Checking…"
    } else {
        "Check for updates"
    };

    col()
        .key("settings-updates")
        .w_full()
        .gap(6.0)
        .child(Divider::horizontal().build(k))
        .child(text("Updates").font(k.ty.ui_medium).color(k.c.text_base))
        .child(
            row()
                .key("settings-version")
                .w_full()
                .gap(8.0)
                .center_y()
                .child(
                    text(format!("Todiist Native {}", update::current_version()))
                        .font(k.ty.small)
                        .color(k.c.text_muted)
                        .grow(1.0),
                )
                .child(
                    text(update::target_key().to_owned())
                        .font(k.ty.small)
                        .color(k.c.text_faint),
                ),
        )
        .child(
            text(settings_status(s))
                .key("update-status")
                .font(k.ty.small)
                .color(status_color)
                .wrap(),
        )
        .child(
            Button::new(button_label)
                .variant(ButtonVariant::Neutral)
                .control_size(ControlSize::Small)
                .disabled(check_disabled)
                .on_press(|s: &mut AppState| {
                    update(s, Msg::Update(UpdateMsg::Check { manual: true }))
                })
                .build(k)
                .key("check-for-updates"),
        )
}

fn settings_status(s: &AppState) -> String {
    match &s.update {
        UpdateState::NotConfigured => "Updates are not configured in this build.".into(),
        UpdateState::Idle => "Automatic checks run after launch and every 24 hours.".into(),
        UpdateState::Checking { .. } => "Checking for updates…".into(),
        UpdateState::UpToDate { .. } => "You're up to date.".into(),
        UpdateState::Available { release, .. } => {
            format!("Todiist {} is available.", release.version)
        }
        UpdateState::Deferred { release, .. } => {
            format!("Todiist {} will be offered again later.", release.version)
        }
        UpdateState::Downloading {
            release,
            downloaded,
            total,
        } => format!(
            "Downloading Todiist {}… {}%",
            release.version,
            percent(*downloaded, *total)
        ),
        UpdateState::Verifying { release } => format!("Verifying Todiist {}…", release.version),
        UpdateState::ReadyToInstall { release, .. } => {
            format!("Todiist {} is ready to install.", release.version)
        }
        UpdateState::Installing { release } => format!("Installing Todiist {}…", release.version),
        UpdateState::Failed { message, .. } => message.clone(),
    }
}

fn percent(downloaded: u64, total: u64) -> u64 {
    downloaded
        .saturating_mul(100)
        .checked_div(total)
        .unwrap_or(0)
        .min(100)
}
