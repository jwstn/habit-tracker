//! The fixed left sidebar: brand, live-count navigation, and the Settings footer.

use rune::{El, TextStyle, col, el, row, text};
use rune_kit::{Kit, shell::Sidebar, shell::SidebarRow};

use crate::app::{AppState, Msg, Route, update};
use crate::domain::{active_todos, completed_todos};
use crate::hotkeys;
use crate::theme;

fn brand(k: &Kit) -> El {
    let mark = text("T")
        .font(theme::scale_style(TextStyle::new(14.0, 700.0).lh(14.0), k))
        .color(k.c.text_contrast);
    row()
        .key("brand")
        .w_full()
        .gap(9.0)
        .center_y()
        .child(
            el().key("brand-mark")
                .size(26.0, 26.0)
                .radius(0.0)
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
                    text("todoist")
                        .font(theme::scale_style(TextStyle::new(14.0, 600.0).lh(18.0), k))
                        .color(k.c.text_base),
                )
                .child(
                    text("Habits & todos")
                        .font(k.ty.small)
                        .color(k.c.text_faint),
                ),
        )
}

fn nav_row(k: &Kit, route: Route, count: usize, selected: bool) -> El {
    SidebarRow::new(route.label())
        .detail(count.to_string())
        .selected(selected)
        .on_select(move |s: &mut AppState, _: &mut rune::Tx| update(s, Msg::Navigate(route)))
        .build(k)
        .key(format!("nav-{}", route.key()))
}

/// Builds the sidebar for the current state.
pub fn sidebar(s: &AppState, k: &Kit) -> El {
    let settings = SidebarRow::new("Settings")
        .detail(hotkeys::SETTINGS)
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
            Route::Habits,
            s.habits.len(),
            s.route == Route::Habits,
        ))
        .child(nav_row(
            k,
            Route::Todos,
            active_todos(&s.todos).len(),
            s.route == Route::Todos,
        ))
        .child(nav_row(
            k,
            Route::Done,
            completed_todos(&s.todos).len(),
            s.route == Route::Done,
        ))
        .child(nav_row(
            k,
            Route::Notes,
            s.notes.len(),
            s.route == Route::Notes,
        ))
        .footer(footer)
        .build(k)
}
