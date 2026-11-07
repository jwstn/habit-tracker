//! The Todos view: composer and active rows newest first.

use rune::{El, Key, KeyEvent, Tx, col, el, row, text};
use rune_kit::{Button, ButtonVariant, ControlSize, Kit, TextInput};

use crate::app::{AppState, Msg, update};
use crate::domain::{Todo, active_todos, completed_todos};
use crate::ui::{empty_state, full_date, page_header, scroll_list};

fn submit_todo(s: &mut AppState) {
    update(s, Msg::SubmitTodo);
}

fn todo_row(todo: &Todo, k: &Kit) -> El {
    let c = &k.c;
    let complete_id = todo.id.clone();
    let remove_id = todo.id.clone();
    let remove_key_id = todo.id.clone();
    let title = todo.title.clone();

    let mark = k
        .interactive(
            el().key(format!("complete-todo-{}", todo.id))
                .size(14.0, 14.0)
                .radius(0.0)
                .border(1.5, c.border_strong)
                .role("checkbox")
                .label(format!("Mark {title} complete"))
                .checked(false),
        )
        .focusable(true)
        .on_press(move |s: &mut AppState| update(s, Msg::CompleteTodo(complete_id.clone())));

    let remove = Button::new("Remove")
        .variant(ButtonVariant::GhostMuted)
        .control_size(ControlSize::Small)
        .on_press(move |s: &mut AppState| update(s, Msg::DeleteTodo(remove_id.clone())))
        .help(format!("Remove {title}"))
        .build(k)
        .key(format!("remove-todo-{}", todo.id))
        .label(format!("Remove {title}"))
        .group_opacity(0.0, 1.0)
        .on_key(move |s: &mut AppState, event: &KeyEvent, _: &mut Tx| {
            if event.key == Key::Enter {
                update(s, Msg::DeleteTodo(remove_key_id.clone()));
                true
            } else {
                false
            }
        });

    row()
        .key(format!("todo-{}", todo.id))
        .w_full()
        .gap(12.0)
        .center_y()
        .padding(14.0)
        .fill(c.layer_01)
        .radius(k.radius.lg)
        .border(1.0, c.border_muted)
        .hover_group()
        .child(mark)
        .child(
            text(todo.title.clone())
                .font(k.ty.ui)
                .color(c.text_base)
                .truncate()
                .grow(1.0),
        )
        .child(remove)
}

/// Builds the Todos view.
pub fn view(s: &AppState, k: &Kit) -> El {
    let active = active_todos(&s.todos);
    let done = completed_todos(&s.todos).len();
    let subtitle = format!(
        "{} · {} open · {} done",
        full_date(s.today),
        active.len(),
        done
    );

    let input = TextInput::new(&s.todo_input)
        .placeholder("What needs doing?")
        .label("New todo")
        .width(None)
        .on_edit(|s: &mut AppState| &mut s.todo_input)
        .on_submit(|s: &mut AppState, _: &mut Tx| submit_todo(s))
        .build(k)
        .key("new-todo");

    let add = Button::new("Add")
        .variant(ButtonVariant::Contrast)
        .on_press(|s: &mut AppState| submit_todo(s))
        .build(k)
        .key("add-todo");

    let form = row()
        .key("todo-composer")
        .w_full()
        .gap(8.0)
        .center_y()
        .child(el().key("new-todo-slot").grow(1.0).min_w(0.0).child(input))
        .child(add);

    let rows: Vec<El> = if active.is_empty() {
        vec![empty_state(
            k,
            "todos-empty",
            "✓",
            "No open todos. Add one above.",
        )]
    } else {
        active.iter().map(|todo| todo_row(todo, k)).collect()
    };

    col()
        .key("todos-view")
        .w_full()
        .h_full()
        .min_h(0.0)
        .padding(24.0)
        .gap(18.0)
        .child(page_header(k, "Todos", subtitle))
        .child(form)
        .child(scroll_list(k, "todos-scroll", 8.0, rows))
}
