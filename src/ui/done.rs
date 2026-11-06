//! The Done view: completed todos newest first, with a struck-through title.

use rune::{El, col, el, row, text};
use rune_kit::Kit;

use crate::app::AppState;
use crate::date::format_completed_at;
use crate::domain::{Todo, completed_todos};
use crate::ui::{empty_state, full_date, page_header, scroll_list};

fn done_row(todo: &Todo, k: &Kit) -> El {
    let c = &k.c;
    let completed = todo
        .completed_at
        .and_then(|ms| format_completed_at(ms).ok())
        .unwrap_or_default();

    row()
        .key(format!("done-{}", todo.id))
        .w_full()
        .gap(12.0)
        .center_y()
        .padding(14.0)
        .fill(c.layer_01)
        .radius(k.radius.lg)
        .border(1.0, c.border_muted)
        .child(
            el().key("done-mark")
                .size(18.0, 18.0)
                .radius(9.0)
                .fill(c.success.bg)
                .center()
                .child(text("✓").font(k.ty.small_medium).color(c.success.fg))
                .a11y_hidden(),
        )
        .child(
            col()
                .key("done-words")
                .grow(1.0)
                .min_w(0.0)
                .gap(1.0)
                .child(
                    text(todo.title.clone())
                        .font(k.ty.ui)
                        .color(c.text_muted)
                        .strike(0, todo.title.len(), None)
                        .truncate(),
                )
                .child(
                    text(format!("Completed {completed}"))
                        .font(k.ty.small)
                        .color(c.text_faint),
                ),
        )
}

/// Builds the Done view.
pub fn view(s: &AppState, k: &Kit) -> El {
    let done = completed_todos(&s.todos);
    let subtitle = format!(
        "{} · {} completed · newest first",
        full_date(s.today),
        done.len()
    );

    let rows: Vec<El> = if done.is_empty() {
        vec![empty_state(k, "done-empty", "✓", "Nothing completed yet.")]
    } else {
        done.iter().map(|todo| done_row(todo, k)).collect()
    };

    col()
        .key("done-view")
        .w_full()
        .h_full()
        .min_h(0.0)
        .padding(24.0)
        .gap(18.0)
        .child(page_header(k, "Done", subtitle))
        .child(scroll_list(k, "done-scroll", 8.0, rows))
}
