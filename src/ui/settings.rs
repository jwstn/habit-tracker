//! The Settings dialog: a modal appearance picker that applies live.

use rune::tok::motion;
use rune::{El, Tx, col, text};
use rune_kit::{Dialog, Kit, SegmentedControl};

use crate::app::{AppState, Msg, update};
use crate::domain::Appearance;

fn settings_body(s: &AppState, k: &Kit) -> El {
    let labels = Appearance::ALL.map(Appearance::label);
    let picker = SegmentedControl::new(&labels, Some(s.settings.appearance.index()))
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
        .child(picker)
        .child(
            text("The window updates immediately. The choice is remembered in Settings.")
                .font(k.ty.small)
                .color(k.c.text_faint)
                .wrap(),
        )
        .child(super::update::settings_section(s, k))
}

/// Appends the modal overlay to `layer` when Settings is open.
pub fn dialog(s: &AppState, k: &Kit, layer: &mut Vec<El>) {
    Dialog::new("settings", "Settings")
        .description("Appearance and updates")
        .open(s.settings_open)
        .width(420.0)
        .fit()
        .on_close(|s: &mut AppState| update(s, Msg::CloseSettings))
        .child(settings_body(s, k))
        .build(k, layer);
}
