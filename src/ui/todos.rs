//! The Todos view: composer, active rows newest first, one-click Done.

use rune::{El, Tx, col, el, row, text};
use rune_kit::{Button, ButtonVariant, ControlSize, Kit, TextInput};

use crate::app::{AppState, Msg, update};
use crate::domain::{Todo, active_todos, completed_todos};
use crate::ui::{empty_state, full_date, page_header, scroll_list};

fn submit_todo(s: &mut AppState) {
    let title = s.todo_input.text.clone();
    update(s, Msg::SetTodoTitle(title));
    update(s, Msg::SubmitTodo);
    if s.new_todo_title.is_empty() {
        s.todo_input.clear();
    }
}

fn todo_row(todo: &Todo, k: &Kit) -> El {
    let c = &k.c;
    let id = todo.id.clone();
    let done = Button::new("Done")
        .variant(ButtonVariant::Ghost)
        .control_size(ControlSize::Small)
        .on_press(move |s: &mut AppState| update(s, Msg::CompleteTodo(id.clone())))
        .help("Mark this todo complete")
        .build(k)
        .key(format!("complete-todo-{}", todo.id));

    row()
        .key(format!("todo-{}", todo.id))
        .w_full()
        .gap(12.0)
        .center_y()
        .padding(14.0)
        .fill(c.layer_01)
        .radius(k.radius.lg)
        .border(1.0, c.border_muted)
        .child(
            el().key("todo-mark")
                .size(14.0, 14.0)
                .radius(7.0)
                .border(1.5, c.border_strong)
                .a11y_hidden(),
        )
        .child(
            text(todo.title.clone())
                .font(k.ty.ui)
                .color(c.text_base)
                .truncate()
                .grow(1.0),
        )
        .child(done)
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
