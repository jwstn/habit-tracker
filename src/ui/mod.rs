//! The todoist window: shell, views, and the Settings dialog.
//!
//! Every interactive handler dispatches an [`app::Msg`](crate::app::Msg); the view never
//! mutates tracker data directly. Components come from rune-kit where one exists, and the
//! contribution graph is built from core Rune elements.

pub mod done;
pub mod habits;
pub mod hotkeys;
pub mod notes;
pub mod palette;
pub mod settings;
pub mod shell;
pub mod todos;
pub mod update;

use jiff::civil::Date;
use rune::{Cx, El, LiveRegion, ScrollSpec, TextStyle, col, el, row, text};
use rune_kit::{Kit, shell::Toolbar};

use crate::app::{AppState, Route};
use crate::theme;

/// Builds the whole window for one frame.
pub fn view(s: &AppState, cx: &mut Cx<AppState>) -> El {
    let appearance = s.settings.appearance;
    let color_theme = s.settings.color_theme;
    let system_dark = cx.system_dark();
    let k = theme::kit(appearance, system_dark, color_theme, s.settings.app_font.size);
    let t = theme::tokens(appearance, system_dark, color_theme);

    if s.focus_mode && s.note_editor.is_some() {
        let mut layer = Vec::new();
        settings::dialog(s, &k, &mut layer);
        palette::dialog(s, &k, &mut layer);
        hotkeys::dialog(s, &k, &mut layer);
        return rune_kit::root(notes::focus_view(s, &k, cx.titlebar_inset()), layer)
            .key("app-root")
            .fill(t.bg)
            .on_window_focus(on_window_focus);
    }

    let content = match s.route {
        Route::Habits => habits::view(s, &k),
        Route::Todos => todos::view(s, &k),
        Route::Done => done::view(s, &k),
        Route::Notes => notes::view(s, &k),
    };

    let mut banners = Vec::new();
    if let Some(error) = &s.storage_error {
        banners.push(error_banner(&k, "storage-error-banner", error));
    }
    if let Some(error) = &s.error {
        banners.push(error_banner(&k, "error-banner", error));
    }
    if let Some(banner) = update::banner(s, &k) {
        banners.push(banner);
    }

    let content = if banners.is_empty() {
        content
    } else {
        col()
            .key(if s.error.is_some() || s.storage_error.is_some() {
                "main-with-error"
            } else {
                "main-with-update"
            })
            .w_full()
            .h_full()
            .min_h(0.0)
            .gap(10.0)
            .padding(16.0)
            .children(banners)
            .child(content.grow(1.0).min_h(0.0))
    };

    let content = col()
        .key("main-content")
        .w_full()
        .h_full()
        .child(content.grow(1.0).min_h(0.0));

    let toolbar = Toolbar::new().title(s.route.label());
    let titlebar = cx.titlebar_inset();

    // A fixed-width sidebar: no grip, no collapse. The main pane owns the toolbar and
    // the scrolling content.
    let sidebar = col()
        .key("sidebar-pane")
        .w(216.0)
        .shrink()
        .h_full()
        .min_h(0.0)
        .pt(titlebar)
        .child(shell::sidebar(s, &k));
    let main = col()
        .key("main-pane")
        .grow(1.0)
        .min_w(0.0)
        .min_h(0.0)
        .pt(titlebar)
        .child(toolbar.build(&k))
        .child(content.grow(1.0).min_h(0.0));
    let shell = row()
        .key("shell")
        .w_full()
        .h_full()
        .min_h(0.0)
        .padding(8.0)
        .child(sidebar)
        .child(main);

    let mut layer = Vec::new();
    settings::dialog(s, &k, &mut layer);
    palette::dialog(s, &k, &mut layer);
    hotkeys::dialog(s, &k, &mut layer);

    rune_kit::root(shell, layer)
        .key("app-root")
        .fill(t.bg)
        .on_window_focus(on_window_focus)
}

fn on_window_focus(s: &mut AppState, focused: bool, tx: &mut rune::Tx) {
    if !focused {
        s.flush_note();
        return;
    }

    // A focus change is a cheap, reliable chance to pick up a date that rolled over while the
    // timer was asleep (or while the machine was suspended).
    if let Some(delay) = s.handle_focus() {
        tx.wake_after(delay);
    }
}

/// A page title and its one-line summary.
pub(crate) fn page_header(k: &Kit, title: &str, subtitle: String) -> El {
    col()
        .key("page-header")
        .w_full()
        .gap(3.0)
        .child(
            text(title.to_owned())
                .key("page-title")
                .role("heading")
                .font(theme::scale_style(TextStyle::new(22.0, 600.0).lh(28.0).tracking(-0.2), k))
                .color(k.c.text_base),
        )
        .child(
            text(subtitle)
                .font(k.ty.ui)
                .color(k.c.text_muted)
                .live_region(LiveRegion::Polite),
        )
}

/// A vertical scrolling list with the kit's scroll bar.
pub(crate) fn scroll_list(k: &Kit, key: &str, gap: f32, children: Vec<El>) -> El {
    let content = col()
        .key(format!("{key}-content"))
        .w_full()
        .gap(gap)
        .pb(8.0)
        .children(children);
    let viewport = col()
        .key(key)
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .scroll(ScrollSpec {
            stick_bottom: false,
        })
        .scroll_edge_fade(12.0)
        .child(content);
    k.scroll_bar(viewport)
}

/// The dashed empty state shared by all three views. `message` is the exact ticket copy.
pub(crate) fn empty_state(k: &Kit, key: &str, mark: &str, message: &str) -> El {
    col()
        .key(key)
        .w_full()
        .padding(30.0)
        .gap(8.0)
        .center()
        .fill(k.c.layer_01)
        .radius(k.radius.lg)
        .border(1.0, k.c.border_strong)
        .border_dash(5.0, 4.0)
        .child(
            el().key("empty-mark")
                .size(36.0, 36.0)
                .radius(0.0)
                .fill(k.c.layer_02)
                .center()
                .child(
                    text(mark.to_owned())
                        .font(theme::scale_style(TextStyle::new(17.0, 500.0).lh(18.0), k))
                        .color(k.c.text_faint),
                )
                .a11y_hidden(),
        )
        .child(
            text(message.to_owned())
                .key("empty-message")
                .font(k.ty.ui_medium)
                .color(k.c.text_muted)
                .max_w(380.0)
                .wrap(),
        )
}

/// A visible, dismiss-free banner for a failed read or write.
pub(crate) fn error_banner(k: &Kit, key: &str, message: &str) -> El {
    row()
        .key(key)
        .w_full()
        .gap(10.0)
        .center_y()
        .padding(10.0)
        .fill(k.c.danger.bg)
        .radius(k.radius.md)
        .border(1.0, k.c.danger.border)
        .child(
            text("Tracker data error")
                .font(k.ty.ui_medium)
                .color(k.c.danger.fg),
        )
        .child(
            text(message.to_owned())
                .font(k.ty.small)
                .color(k.c.danger.fg)
                .wrap()
                .grow(1.0),
        )
}

/// A full civil date such as `November 6, 2026`.
pub(crate) fn full_date(date: Date) -> String {
    date.strftime("%B %-d, %Y").to_string()
}

/// A compact date such as `Nov 6`.
pub(crate) fn short_date(date: Date) -> String {
    date.strftime("%b %-d").to_string()
}
