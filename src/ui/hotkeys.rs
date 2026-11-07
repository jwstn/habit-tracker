//! The keyboard shortcuts table, shared by the Settings dialog and its own
//! palette-opened dialog.

use rune::{El, col, row, text};
use rune_kit::{Dialog, Kit};

use crate::app::{AppState, Msg, update};
use crate::hotkeys;

/// A two-column table of every shortcut, grouped by context.
pub fn table(k: &Kit) -> El {
    let mut sections = Vec::new();
    for (index, (title, entries)) in hotkeys::sections().iter().enumerate() {
        let mut section = col()
            .key(format!("hotkeys-section-{index}"))
            .w_full()
            .gap(4.0)
            .role("rowgroup")
            .label((*title).to_owned())
            .child(
                text((*title).to_owned())
                    .font(k.ty.small)
                    .color(k.c.text_faint)
                    .pt(6.0)
                    .a11y_hidden(),
            );
        for (action, keys) in *entries {
            section = section.child(
                row()
                    .key(format!("hotkey-{}", slug(action)))
                    .w_full()
                    .h(28.0)
                    .gap(12.0)
                    .center_y()
                    .role("row")
                    .child(
                        text((*action).to_owned())
                            .font(k.ty.ui)
                            .color(k.c.text_base)
                            .grow(1.0)
                            .role("cell"),
                    )
                    .child(
                        text((*keys).to_owned())
                            .font(k.ty.small)
                            .color(k.c.text_muted)
                            .role("cell"),
                    ),
            );
        }
        sections.push(section);
    }

    col()
        .key("hotkeys-table")
        .w_full()
        .gap(10.0)
        .role("table")
        .label("Keyboard shortcuts")
        .child(
            row()
                .key("hotkeys-header")
                .w_full()
                .h(24.0)
                .gap(12.0)
                .center_y()
                .role("row")
                .child(
                    text("Action")
                        .font(k.ty.small)
                        .color(k.c.text_faint)
                        .grow(1.0)
                        .role("columnheader"),
                )
                .child(
                    text("Shortcut")
                        .font(k.ty.small)
                        .color(k.c.text_faint)
                        .role("columnheader"),
                ),
        )
        .children(sections)
}

fn slug(value: &str) -> String {
    let mut slug = String::new();
    for character in value.chars() {
        if character.is_alphanumeric() {
            slug.push(character.to_ascii_lowercase());
        } else if !slug.ends_with('-') {
            slug.push('-');
        }
    }
    slug.trim_matches('-').to_owned()
}

/// Appends the shortcuts dialog to `layer` when it is open.
pub fn dialog(s: &AppState, k: &Kit, layer: &mut Vec<El>) {
    if !s.hotkeys_open {
        return;
    }

    Dialog::new("hotkeys", "Keyboard shortcuts")
        .description("Every shortcut in todoist")
        .open(true)
        .width(560.0)
        .fit()
        .on_close(|s: &mut AppState| update(s, Msg::CloseHotkeys))
        .child(
            col()
                .key("hotkeys-body")
                .w_full()
                .px(16.0)
                .pb(16.0)
                .child(table(k)),
        )
        .build(k, layer);
}
