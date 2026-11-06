//! The fixed left sidebar: brand, live-count navigation, and the Settings footer.

use rune::{El, TextStyle, col, el, row, text};
use rune_kit::{Kit, shell::Sidebar, shell::SidebarRow};

use crate::app::{AppState, Msg, Route, update};
use crate::domain::{active_todos, completed_todos};

fn brand(k: &Kit) -> El {
    let mark = text("T")
        .font(TextStyle::new(14.0, 700.0).lh(14.0))
        .color(k.c.text_contrast);
    row()
        .key("brand")
        .w_full()
        .gap(9.0)
        .center_y()
        .child(
            el().key("brand-mark")
                .size(26.0, 26.0)
                .radius(8.0)
                .fill(k.c.bg_accent)
                .center()
                .child(mark)
                .a11y_hidden(),
        )
        .child(
            col()
                .key("brand-words")
                .gap(0.0)
                .child(
                    text("Todiist")
                        .font(TextStyle::new(14.0, 600.0).lh(18.0))
                        .color(k.c.text_base),
                )
                .child(
                    text("Habits & todos")
                        .font(k.ty.small)
                        .color(k.c.text_faint),
                ),
        )
}

fn nav_row(k: &Kit, label: &str, route: Route, count: usize, selected: bool, key: &str) -> El {
    SidebarRow::new(label)
        .detail(count.to_string())
        .selected(selected)
        .on_select(move |s: &mut AppState, _: &mut rune::Tx| update(s, Msg::Navigate(route)))
        .build(k)
        .key(key.to_owned())
}

/// Builds the sidebar for the current state.
pub fn sidebar(s: &AppState, k: &Kit) -> El {
    let settings = SidebarRow::new("Settings")
        .detail("⌘,")
        .on_select(|s: &mut AppState, _: &mut rune::Tx| update(s, Msg::OpenSettings))
        .build(k)
        .key("nav-settings");

    let footer = col()
        .key("sidebar-footer")
        .w_full()
        .gap(4.0)
        .child(settings)
        .child(
            text("Local-first")
                .font(k.ty.small)
                .color(k.c.text_faint)
                .pl(8.0),
        );

    Sidebar::new()
        .label("Sections")
        .header_padding(4.0, 12.0)
        .header(brand(k))
        .child(nav_row(
            k,
            "Habits",
            Route::Habits,
            s.habits.len(),
            s.route == Route::Habits,
            "nav-habits",
        ))
        .child(nav_row(
            k,
            "Todos",
            Route::Todos,
            active_todos(&s.todos).len(),
            s.route == Route::Todos,
            "nav-todos",
        ))
        .child(nav_row(
            k,
            "Done",
            Route::Done,
            completed_todos(&s.todos).len(),
            s.route == Route::Done,
            "nav-done",
        ))
        .footer(footer)
        .build(k)
}
