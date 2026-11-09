//! Throwaway prototype for the Cmd/Ctrl+K command palette and bulk-add panel.
//!
//! `cargo run --example palette_prototype -- --snap palette.png --scene palette`
//!
//! Scenes: palette, search-habits, search-todos, search-done, bulk-habits,
//! bulk-todos, empty.

use rune::{AppSpec, Cx, El, ScrollSpec, TextEdit, col, row, text};
use rune_kit::{Dialog, Kit, TextArea, TextInput};

use rune_native_app::domain::{Appearance, ColorTheme, DEFAULT_APP_FONT_SIZE};
use rune_native_app::theme;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Scene {
    #[default]
    Palette,
    SearchHabits,
    SearchTodos,
    SearchDone,
    BulkHabits,
    BulkTodos,
    Empty,
}

struct State {
    scene: Scene,
    open: bool,
    query: TextEdit,
    bulk: TextEdit,
    selected: usize,
}

impl Default for State {
    fn default() -> Self {
        let mut query = TextEdit::new("");
        query.focused = true;
        Self {
            scene: Scene::Palette,
            open: true,
            query,
            bulk: TextEdit::new(""),
            selected: 4,
        }
    }
}

fn main() {
    rune::run(AppSpec {
        scenes: SCENES,
        ..AppSpec::new(
            "Command palette prototype",
            (960.0, 680.0),
            State::default,
            view,
        )
    });
}

type SceneFn = (&'static str, fn(&mut State));

const SCENES: &[SceneFn] = &[
    ("palette", |s| {
        s.scene = Scene::Palette;
        s.query.text = String::new();
        s.selected = 4;
    }),
    ("search-habits", |s| {
        s.scene = Scene::SearchHabits;
        s.query.text = "rea".into();
        s.selected = 0;
    }),
    ("search-todos", |s| {
        s.scene = Scene::SearchTodos;
        s.query.text = "pass".into();
        s.selected = 0;
    }),
    ("search-done", |s| {
        s.scene = Scene::SearchDone;
        s.query.text = "book".into();
        s.selected = 0;
    }),
    ("bulk-habits", |s| {
        s.scene = Scene::BulkHabits;
        s.bulk.text = "Read 20 pages\nMorning walk\nMeditate".into();
        s.bulk.focused = true;
    }),
    ("bulk-todos", |s| {
        s.scene = Scene::BulkTodos;
        s.bulk.text = "Renew passport\nDraft Q4 goals\nPick up dry cleaning".into();
        s.bulk.focused = true;
    }),
    ("empty", |s| {
        s.scene = Scene::Empty;
        s.query.text = "zzz".into();
        s.selected = 0;
    }),
];

fn view(s: &State, _: &mut Cx<State>) -> El {
    let k = theme::kit(Appearance::Dark, true, ColorTheme::Default, DEFAULT_APP_FONT_SIZE);
    let shell = app_shell(&k);
    let mut layer = Vec::new();

    Dialog::new("palette", "Command palette")
        .description("Navigate, create, search and change settings")
        .open(s.open)
        .width(560.0)
        .fit()
        .on_close(|s: &mut State| s.open = false)
        .child(
            col()
                .key("palette-dialog-body")
                .w_full()
                .px(16.0)
                .pb(16.0)
                .child(dialog_body(s, &k)),
        )
        .build(&k, &mut layer);

    rune_kit::root(shell, layer)
        .key("prototype-root")
        .fill(k.c.bg_base)
}

fn app_shell(k: &Kit) -> El {
    let nav = |label: &str, active: bool| {
        row()
            .key(format!("nav-{label}"))
            .w_full()
            .h(30.0)
            .px(8.0)
            .center_y()
            .radius(k.radius.sm)
            .fill(if active { k.c.layer_02 } else { k.c.layer_01 })
            .child(text(label.to_owned()).font(k.ty.ui).color(k.c.text_base))
    };

    let sidebar = col()
        .key("prototype-sidebar")
        .w(216.0)
        .h_full()
        .shrink()
        .gap(4.0)
        .padding(14.0)
        .fill(k.c.layer_01)
        .child(
            text("todoist")
                .font(k.ty.ui_medium)
                .color(k.c.text_base)
                .pb(12.0),
        )
        .child(nav("Habits", true))
        .child(nav("Todos", false))
        .child(nav("Done", false));

    let main = col()
        .key("prototype-main")
        .grow(1.0)
        .min_h(0.0)
        .gap(8.0)
        .padding(24.0)
        .child(text("Habits").font(k.ty.ui_medium).color(k.c.text_base))
        .child(
            text("July 26, 2026 · 3 habits · 127 completions")
                .font(k.ty.small)
                .color(k.c.text_muted),
        )
        .child(
            row()
                .key("prototype-placeholder")
                .w_full()
                .h(120.0)
                .radius(k.radius.lg)
                .fill(k.c.layer_01)
                .padding(16.0)
                .child(
                    text("The app behind the palette.")
                        .font(k.ty.ui)
                        .color(k.c.text_faint),
                ),
        );

    row()
        .key("prototype-shell")
        .w_full()
        .h_full()
        .child(sidebar)
        .child(main)
}

fn dialog_body(s: &State, k: &Kit) -> El {
    match s.scene {
        Scene::Palette => palette_body(s, k),
        Scene::SearchHabits => search_body(
            s,
            k,
            "Habits",
            &[
                ("Read 20 pages", "Habit"),
                ("Read before bed", "Habit"),
                ("Read the docs", "Habit"),
            ],
        ),
        Scene::SearchTodos => search_body(
            s,
            k,
            "Active todos",
            &[
                ("Renew passport", "Open"),
                ("Pick up dry cleaning", "Open"),
                ("Draft Q4 goals", "Open"),
            ],
        ),
        Scene::SearchDone => search_body(
            s,
            k,
            "Completed todos",
            &[
                ("Book dentist appointment", "Nov 4, 2026"),
                ("Send tax receipts to Priya", "Oct 30, 2026"),
                ("Book flights", "Oct 12, 2026"),
            ],
        ),
        Scene::BulkHabits => bulk_body(s, k, "New habits"),
        Scene::BulkTodos => bulk_body(s, k, "New todos"),
        Scene::Empty => empty_body(s, k),
    }
}

fn palette_body(s: &State, k: &Kit) -> El {
    let mut rows = Vec::new();
    let mut index = 0;
    let push_group = |rows: &mut Vec<El>, label: &str| {
        rows.push(
            text(label.to_owned())
                .font(k.ty.small)
                .color(k.c.text_faint)
                .pt(6.0),
        );
    };

    push_group(&mut rows, "Navigation");
    for (label, shortcut) in [("Habits", "⌘1"), ("Todos", "⌘2"), ("Done", "⌘3")] {
        rows.push(command_row(k, label, shortcut, s.selected == index));
        index += 1;
    }

    push_group(&mut rows, "Create");
    for (label, shortcut) in [("New habit", ""), ("New todo", "⌘⇧N")] {
        rows.push(command_row(k, label, shortcut, s.selected == index));
        index += 1;
    }

    push_group(&mut rows, "Search");
    for label in ["Search habits", "Search todos", "Search completed todos"] {
        rows.push(command_row(k, label, "", s.selected == index));
        index += 1;
    }

    push_group(&mut rows, "Settings");
    for (label, shortcut) in [
        ("Open Settings", "⌘,"),
        ("Appearance: System", ""),
        ("Appearance: Light", ""),
        ("Appearance: Dark", ""),
        ("Color theme: Default", ""),
        ("Color theme: Tokyo Night", ""),
        ("Check for updates", ""),
    ] {
        rows.push(command_row(k, label, shortcut, s.selected == index));
        index += 1;
    }

    palette_frame(
        s,
        k,
        col()
            .key("palette-commands")
            .w_full()
            .gap(2.0)
            .children(rows),
        "↑↓ navigate · ↵ run · esc close",
    )
}

fn command_row(k: &Kit, label: &str, shortcut: &str, selected: bool) -> El {
    let mut e = row()
        .key(format!("cmd-{}", label.to_lowercase().replace(' ', "-")))
        .w_full()
        .h(30.0)
        .gap(8.0)
        .center_y()
        .radius(k.radius.sm);
    if selected {
        e = e.fill(k.c.layer_02);
    }
    e.child(
        text(label.to_owned())
            .font(k.ty.ui)
            .color(if selected {
                k.c.text_base
            } else {
                k.c.text_muted
            })
            .grow(1.0),
    )
    .child(
        text(shortcut.to_owned())
            .font(k.ty.small)
            .color(k.c.text_faint),
    )
}

fn palette_frame(s: &State, k: &Kit, list: El, hint: &str) -> El {
    col()
        .key("palette-body")
        .w_full()
        .gap(8.0)
        .child(
            TextInput::new(&s.query)
                .placeholder("Type a command or search…")
                .label("Command palette")
                .width(None)
                .on_edit(|s: &mut State| &mut s.query)
                .build(k)
                .key("palette-input"),
        )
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
        .child(text(hint.to_owned()).font(k.ty.small).color(k.c.text_faint))
}

fn search_body(s: &State, k: &Kit, group: &str, results: &[(&str, &str)]) -> El {
    let mut rows = Vec::new();
    rows.push(
        text(group.to_owned())
            .font(k.ty.small)
            .color(k.c.text_faint)
            .pt(4.0),
    );
    for (i, (label, detail)) in results.iter().enumerate() {
        let mut e = row()
            .key(format!("result-{i}"))
            .w_full()
            .h(38.0)
            .gap(8.0)
            .center_y()
            .radius(k.radius.sm);
        if s.selected == i {
            e = e.fill(k.c.layer_02);
        }
        rows.push(
            e.child(
                col()
                    .key("result-text")
                    .gap(1.0)
                    .grow(1.0)
                    .child(text((*label).to_owned()).font(k.ty.ui).color(k.c.text_base))
                    .child(
                        text((*detail).to_owned())
                            .font(k.ty.small)
                            .color(k.c.text_faint),
                    ),
            ),
        );
    }

    palette_frame(
        s,
        k,
        col().key("search-results").w_full().gap(2.0).children(rows),
        "↑↓ navigate · ↵ jump · esc close",
    )
}

fn bulk_body(s: &State, k: &Kit, title: &str) -> El {
    col()
        .key("bulk-body")
        .w_full()
        .gap(8.0)
        .child(
            text(title.to_owned())
                .font(k.ty.ui_medium)
                .color(k.c.text_base),
        )
        .child(
            TextArea::new(&s.bulk)
                .label(title)
                .placeholder("One item per line")
                .width(None)
                .rows(7)
                .on_edit(|s: &mut State| &mut s.bulk)
                .build(k)
                .key("bulk-input"),
        )
        .child(
            text(
                "↵ add item · Ctrl+Enter save & close · Cmd/Ctrl+Shift+Enter save, close & follow",
            )
            .font(k.ty.small)
            .color(k.c.text_faint),
        )
}

fn empty_body(s: &State, k: &Kit) -> El {
    palette_frame(
        s,
        k,
        col()
            .key("palette-empty")
            .w_full()
            .h(410.0)
            .center()
            .child(
                text("No commands or items match “zzz”.")
                    .font(k.ty.ui)
                    .color(k.c.text_muted),
            )
            .child(
                text("Try “habits”, “todos”, “settings” or a habit title.")
                    .font(k.ty.small)
                    .color(k.c.text_faint),
            ),
        "esc close",
    )
}
