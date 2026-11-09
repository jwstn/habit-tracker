//! The Cmd/Ctrl+K command palette and its bulk-add panels.

use rune::{El, Key, KeyEvent, LiveRegion, ScrollSpec, Tx, col, el, row, text};
use rune_kit::{Button, ButtonVariant, ControlSize, Dialog, Kit, TextInput};

use crate::app::{AppState, FOCUS_CHROME_IDLE, Msg, update};
use crate::hotkeys;
use crate::palette::{self, PaletteItem, PaletteMode};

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
    let selected = s.palette.selected_index(items.len());
    let selected_key = items.get(selected).map(PaletteItem::row_key);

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
                Key::PageUp => {
                    update(s, Msg::PaletteMove(-5));
                    true
                }
                Key::PageDown => {
                    update(s, Msg::PaletteMove(5));
                    true
                }
                Key::Home => {
                    update(s, Msg::PaletteMove(i32::MIN));
                    true
                }
                Key::End => {
                    update(s, Msg::PaletteMove(i32::MAX));
                    true
                }
                _ => false,
            },
        )
        .on_submit(|s: &mut AppState, tx: &mut Tx| {
            update(s, Msg::PaletteRun);
            if s.focus_mode {
                tx.wake_after(FOCUS_CHROME_IDLE);
            }
        })
        .active_descendant(selected_key)
        .build(k)
        .key("palette-input");

    let list = if items.is_empty() {
        empty_state(k)
    } else {
        let mut groups: Vec<(&'static str, Vec<(usize, &PaletteItem)>)> = Vec::new();
        for (index, item) in items.iter().enumerate() {
            match groups.last_mut() {
                Some((group, entries)) if *group == item.group => entries.push((index, item)),
                _ => groups.push((item.group, vec![(index, item)])),
            }
        }

        let mut list = col()
            .key("palette-list")
            .w_full()
            .gap(6.0)
            .role("listbox")
            .label(if s.palette.mode.is_search() {
                "Results"
            } else {
                "Commands"
            });

        for (group, entries) in groups {
            let group_len = entries.len();
            let rows: Vec<El> = entries
                .iter()
                .enumerate()
                .map(|(local, (global, item))| {
                    item_row(k, item, *global, local, group_len, selected)
                })
                .collect();
            list = list.child(
                col()
                    .key(format!(
                        "palette-group-{}",
                        group.to_lowercase().replace(' ', "-")
                    ))
                    .w_full()
                    .gap(2.0)
                    .role("group")
                    .label(group)
                    .child(
                        text(group.to_owned())
                            .font(k.ty.small)
                            .color(k.c.text_faint)
                            .pt(6.0)
                            .a11y_hidden(),
                    )
                    .children(rows),
            );
        }
        list
    };

    let hint = if s.palette.mode == PaletteMode::DeleteNote {
        "↑↓ navigate · ↵ delete · esc close"
    } else if s.palette.mode.is_search() {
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
            row()
                .key("palette-footer")
                .w_full()
                .gap(8.0)
                .center_y()
                .child(
                    text(format!("{} results", items.len()))
                        .key("palette-count")
                        .font(k.ty.small)
                        .color(k.c.text_faint)
                        .live_region(LiveRegion::Polite),
                )
                .child(el().grow(1.0))
                .child(
                    text(hint.to_owned())
                        .key("palette-hint")
                        .font(k.ty.small)
                        .color(k.c.text_faint),
                ),
        )
}

fn item_row(
    k: &Kit,
    item: &PaletteItem,
    index: usize,
    position: usize,
    group_len: usize,
    selected: usize,
) -> El {
    let is_selected = index == selected;
    let description = item
        .detail
        .clone()
        .or_else(|| item.shortcut.map(str::to_owned))
        .unwrap_or_default();

    let mut element = row()
        .key(item.row_key())
        .w_full()
        .h(if item.detail.is_some() { 38.0 } else { 30.0 })
        .gap(8.0)
        .center_y()
        .radius(k.radius.sm)
        .role("option")
        .label(item.label.clone())
        .description(description)
        .position_in_set(position, group_len)
        .on_hover(move |s: &mut AppState| update(s, Msg::PaletteHover(index)))
        .on_press_tx(move |s: &mut AppState, tx: &mut Tx| {
            update(s, Msg::PaletteChoose(index));
            if s.focus_mode {
                tx.wake_after(FOCUS_CHROME_IDLE);
            }
        });

    if is_selected {
        element = element.fill(k.c.layer_02);
    }

    let content = if let Some(detail) = &item.detail {
        col()
            .key("palette-item-text")
            .gap(1.0)
            .grow(1.0)
            .child(
                text(item.label.clone())
                    .font(k.ty.ui)
                    .color(k.c.text_base)
                    .a11y_hidden(),
            )
            .child(
                text(detail.clone())
                    .font(k.ty.small)
                    .color(k.c.text_faint)
                    .a11y_hidden(),
            )
    } else {
        col().key("palette-item-text").grow(1.0).child(
            text(item.label.clone())
                .font(k.ty.ui)
                .color(if is_selected {
                    k.c.text_base
                } else {
                    k.c.text_muted
                })
                .a11y_hidden(),
        )
    };

    element.child(content).child(
        text(item.shortcut.unwrap_or_default().to_owned())
            .font(k.ty.small)
            .color(k.c.text_faint)
            .a11y_hidden(),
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
    let (noun, label_noun) = if mode == PaletteMode::BulkHabits {
        ("habit", "Habit")
    } else {
        ("todo", "Todo")
    };

    let rows: Vec<El> = s
        .palette
        .bulk_rows
        .iter()
        .enumerate()
        .map(|(index, edit)| {
            let input = TextInput::new(edit)
                .label(format!("{label_noun} {}", index + 1))
                .placeholder(format!("{noun} {}", index + 1))
                .width(None)
                .on_edit(move |s: &mut AppState| &mut s.palette.bulk_rows[index])
                .on_key(|s: &mut AppState, event: &KeyEvent, _: &mut Tx| bulk_key(s, event))
                .build(k)
                .key(format!("bulk-row-{index}"));

            let mut item = row()
                .key(format!("bulk-row-wrap-{index}"))
                .w_full()
                .gap(8.0)
                .center_y()
                .child(input.grow(1.0));

            if s.palette.bulk_rows.len() > 1 {
                item = item.child(
                    Button::new(format!("Remove {noun} {}", index + 1))
                        .label_with(|font, ink| text("Remove".to_owned()).font(font).color(ink))
                        .variant(ButtonVariant::GhostMuted)
                        .control_size(ControlSize::Small)
                        .on_press(move |s: &mut AppState| update(s, Msg::BulkRemoveRow(index)))
                        .build(k)
                        .key(format!("bulk-remove-{index}"))
                        .on_key(move |s: &mut AppState, event: &KeyEvent, _: &mut Tx| {
                            if event.key == Key::Enter {
                                update(s, Msg::BulkRemoveRow(index));
                                true
                            } else {
                                false
                            }
                        }),
                );
            }
            item
        })
        .collect();

    let rows = col()
        .key("bulk-rows")
        .w_full()
        .gap(6.0)
        .max_h(320.0)
        .scroll(ScrollSpec {
            stick_bottom: false,
        })
        .children(rows);

    let footer = row()
        .key("bulk-footer")
        .w_full()
        .gap(8.0)
        .center_y()
        .child(
            Button::new("Add item")
                .variant(ButtonVariant::GhostMuted)
                .control_size(ControlSize::Small)
                .on_press(|s: &mut AppState| update(s, Msg::BulkAddRow))
                .build(k)
                .key("bulk-add-row"),
        )
        .child(el().grow(1.0))
        .child(
            Button::new("Save")
                .variant(ButtonVariant::Submit)
                .control_size(ControlSize::Small)
                .on_press(|s: &mut AppState| update(s, Msg::SubmitBulk { follow: false }))
                .build(k)
                .key("bulk-save"),
        )
        .child(
            Button::new("Save & follow")
                .variant(ButtonVariant::Neutral)
                .control_size(ControlSize::Small)
                .on_press(|s: &mut AppState| update(s, Msg::SubmitBulk { follow: true }))
                .build(k)
                .key("bulk-save-follow"),
        );

    col()
        .key("palette-bulk")
        .w_full()
        .gap(8.0)
        .px(16.0)
        .pb(16.0)
        .child(rows)
        .child(footer)
        .child(
            text(format!(
                "{} add item · {} save & close · {} save, close & follow",
                hotkeys::ADD_ITEM,
                hotkeys::SAVE_CLOSE,
                hotkeys::FOLLOW
            ))
            .font(k.ty.small)
            .color(k.c.text_faint),
        )
}

fn bulk_key(s: &mut AppState, event: &KeyEvent) -> bool {
    match hotkeys::bulk_enter(event) {
        hotkeys::BulkEnter::Follow => {
            update(s, Msg::SubmitBulk { follow: true });
            true
        }
        hotkeys::BulkEnter::Save => {
            update(s, Msg::SubmitBulk { follow: false });
            true
        }
        hotkeys::BulkEnter::AddItem => {
            update(s, Msg::BulkAddRow);
            true
        }
        hotkeys::BulkEnter::Consume => true,
        hotkeys::BulkEnter::None => false,
    }
}
