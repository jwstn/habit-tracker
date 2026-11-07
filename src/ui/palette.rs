//! The Cmd/Ctrl+K command palette and its bulk-add panels.

use rune::{El, Key, KeyEvent, LiveRegion, ScrollSpec, Tx, col, row, text};
use rune_kit::{Dialog, Kit, TextArea, TextInput};

use crate::app::{AppState, Msg, update};
use crate::palette::{self, PaletteItem};

/// Appends the palette modal to `layer` when it is open.
pub fn dialog(s: &AppState, k: &Kit, layer: &mut Vec<El>) {
    if !s.palette.open {
        return;
    }

    let mode = s.palette.mode;
    Dialog::new("palette", mode.title())
        .description(mode.description())
        .open(true)
        .width(560.0)
        .fit()
        .on_close(|s: &mut AppState| update(s, Msg::ClosePalette))
        .child(body(s, k))
        .build(k, layer);
}

fn body(s: &AppState, k: &Kit) -> El {
    if s.palette.mode.is_bulk() {
        bulk_body(s, k)
    } else {
        list_body(s, k)
    }
}

fn list_body(s: &AppState, k: &Kit) -> El {
    let items = palette::items(s);
    let selected = s.palette.selected.min(items.len().saturating_sub(1));
    let selected_key = items
        .get(selected)
        .map(|item| format!("palette-{}", item.key));

    let input = TextInput::new(&s.palette.query)
        .placeholder("Type a command or search…")
        .label("Command palette")
        .width(None)
        .on_edit(|s: &mut AppState| &mut s.palette.query)
        .on_change(|s: &mut AppState, _: &mut Tx| update(s, Msg::PaletteQueryChanged))
        .on_key(
            |s: &mut AppState, event: &KeyEvent, _: &mut Tx| match event.key {
                Key::Up => {
                    update(s, Msg::PaletteMove(-1));
                    true
                }
                Key::Down => {
                    update(s, Msg::PaletteMove(1));
                    true
                }
                _ => false,
            },
        )
        .on_submit(|s: &mut AppState, _: &mut Tx| update(s, Msg::PaletteRun))
        .active_descendant(selected_key)
        .build(k)
        .key("palette-input");

    let list = if items.is_empty() {
        empty_state(k)
    } else {
        let mut rows = Vec::new();
        let mut group = "";
        for (index, item) in items.iter().enumerate() {
            if item.group != group {
                group = item.group;
                rows.push(group_header(k, group));
            }
            rows.push(item_row(k, item, index, items.len(), selected));
        }
        col()
            .key("palette-list")
            .w_full()
            .gap(2.0)
            .role("listbox")
            .label(if s.palette.mode.is_search() {
                "Results"
            } else {
                "Commands"
            })
            .children(rows)
    };

    let hint = if s.palette.mode.is_search() {
        "↑↓ navigate · ↵ jump · esc close"
    } else {
        "↑↓ navigate · ↵ run · esc close"
    };

    col()
        .key("palette-body")
        .w_full()
        .gap(8.0)
        .px(16.0)
        .pb(16.0)
        .child(input)
        .child(
            col()
                .key("palette-scroll")
                .w_full()
                .h(410.0)
                .min_h(0.0)
                .scroll(ScrollSpec {
                    stick_bottom: false,
                })
                .child(list),
        )
        .child(
            text(format!("{} results · {hint}", items.len()))
                .key("palette-count")
                .font(k.ty.small)
                .color(k.c.text_faint)
                .live_region(LiveRegion::Polite),
        )
}

fn group_header(k: &Kit, group: &str) -> El {
    text(group.to_owned())
        .font(k.ty.small)
        .color(k.c.text_faint)
        .pt(6.0)
}

fn item_row(k: &Kit, item: &PaletteItem, index: usize, len: usize, selected: usize) -> El {
    let is_selected = index == selected;
    let mut row = row()
        .key(format!("palette-{}", item.key))
        .w_full()
        .h(if item.detail.is_some() { 38.0 } else { 30.0 })
        .gap(8.0)
        .center_y()
        .radius(k.radius.sm)
        .role("option")
        .label(item.label.clone())
        .position_in_set(index, len)
        .on_hover(move |s: &mut AppState| update(s, Msg::PaletteHover(index)))
        .on_press(move |s: &mut AppState| update(s, Msg::PaletteChoose(index)));

    if is_selected {
        row = row.fill(k.c.layer_02);
    }

    let content = if let Some(detail) = &item.detail {
        col()
            .key("palette-item-text")
            .gap(1.0)
            .grow(1.0)
            .child(text(item.label.clone()).font(k.ty.ui).color(k.c.text_base))
            .child(text(detail.clone()).font(k.ty.small).color(k.c.text_faint))
    } else {
        col().key("palette-item-text").grow(1.0).child(
            text(item.label.clone())
                .font(k.ty.ui)
                .color(if is_selected {
                    k.c.text_base
                } else {
                    k.c.text_muted
                }),
        )
    };

    row.child(content).child(
        text(item.shortcut.unwrap_or_default().to_owned())
            .font(k.ty.small)
            .color(k.c.text_faint),
    )
}

fn empty_state(k: &Kit) -> El {
    col()
        .key("palette-empty")
        .w_full()
        .h(410.0)
        .center()
        .child(
            text("No commands or items match.")
                .font(k.ty.ui)
                .color(k.c.text_muted),
        )
        .child(
            text("Try a different word, or press esc to close.")
                .font(k.ty.small)
                .color(k.c.text_faint),
        )
}

fn bulk_body(s: &AppState, k: &Kit) -> El {
    let mode = s.palette.mode;
    let input = TextArea::new(&s.palette.bulk)
        .label(mode.title())
        .placeholder("One item per line")
        .width(None)
        .rows(7)
        .on_edit(|s: &mut AppState| &mut s.palette.bulk)
        .on_key(|s: &mut AppState, event: &KeyEvent, _: &mut Tx| {
            if event.key != Key::Enter {
                return false;
            }
            let follow = event.mods.cmd && event.mods.shift;
            let submit = event.mods.ctrl || (event.mods.cmd && !event.mods.shift);
            if follow {
                update(s, Msg::SubmitBulk { follow: true });
                true
            } else if submit {
                update(s, Msg::SubmitBulk { follow: false });
                true
            } else if !event.mods.cmd && !event.mods.ctrl && !event.mods.alt {
                s.palette.bulk.insert("\n");
                true
            } else {
                false
            }
        })
        .build(k)
        .key("palette-bulk-input");

    col()
        .key("palette-bulk")
        .w_full()
        .gap(8.0)
        .px(16.0)
        .pb(16.0)
        .child(
            text("One item per line")
                .font(k.ty.small)
                .color(k.c.text_muted),
        )
        .child(input)
        .child(
            text("↵ new line · Ctrl+Enter save · Cmd/Ctrl+Shift+Enter save & follow")
                .font(k.ty.small)
                .color(k.c.text_faint),
        )
}
