//! The Settings dialog: separate appearance and colour-theme pickers.

use rune::tok::motion;
use rune::{El, Tx, col, text};
use rune_kit::{Dialog, Divider, Kit, SegmentedControl};

use crate::app::{AppState, Msg, update};
use crate::domain::{Appearance, ColorTheme};

fn settings_body(s: &AppState, k: &Kit) -> El {
    let appearance_labels = Appearance::ALL.map(Appearance::label);
    let appearance_picker =
        SegmentedControl::new(&appearance_labels, Some(s.settings.appearance.index()))
            .label("Appearance")
            .width(None)
            .on_pick(|s: &mut AppState, index, tx: &mut Tx| {
                if let Some(appearance) = Appearance::from_index(index) {
                    update(s, Msg::SetAppearance(appearance));
                    tx.color_motion(motion::CALM);
                }
            })
            .build(k)
            .key("appearance-picker");

    let theme_labels = ColorTheme::ALL.map(ColorTheme::label);
    let theme_picker = SegmentedControl::new(&theme_labels, Some(s.settings.color_theme.index()))
        .label("Color theme")
        .width(None)
        .on_pick(|s: &mut AppState, index, tx: &mut Tx| {
            if let Some(theme) = ColorTheme::from_index(index) {
                update(s, Msg::SetColorTheme(theme));
                tx.color_motion(motion::CALM);
            }
        })
        .build(k)
        .key("color-theme-picker");

    col()
        .key("settings-body")
        .w_full()
        .px(16.0)
        .pb(16.0)
        .gap(8.0)
        .child(text("Appearance").font(k.ty.ui_medium).color(k.c.text_base))
        .child(
            text("System follows your desktop's light or dark setting.")
                .font(k.ty.small)
                .color(k.c.text_muted)
                .wrap(),
        )
        .child(appearance_picker)
        .child(Divider::horizontal().build(k))
        .child(
            text("Color theme")
                .font(k.ty.ui_medium)
                .color(k.c.text_base),
        )
        .child(
            text("Each theme has light and dark variants; Appearance chooses which one.")
                .font(k.ty.small)
                .color(k.c.text_muted)
                .wrap(),
        )
        .child(theme_picker)
        .child(
            text("The window updates immediately. Both choices are remembered in Settings.")
                .font(k.ty.small)
                .color(k.c.text_faint)
                .wrap(),
        )
        .child(super::update::settings_section(s, k))
}

/// Appends the modal overlay to `layer` when Settings is open.
pub fn dialog(s: &AppState, k: &Kit, layer: &mut Vec<El>) {
    Dialog::new("settings", "Settings")
        .description("Appearance, theme and updates")
        .open(s.settings_open)
        .width(420.0)
        .fit()
        .on_close(|s: &mut AppState| update(s, Msg::CloseSettings))
        .child(settings_body(s, k))
        .build(k, layer);
}
