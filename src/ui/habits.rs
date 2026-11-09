//! The Habits view: composer, habit cards, and the 16-week contribution graph.

use rune::{El, TextStyle, Tx, col, el, row, text};
use rune_kit::{Button, ButtonVariant, ControlSize, Kit, TextInput};

use crate::app::{AppState, Msg, update};
use crate::date::{GRAPH_WEEKS, Graph, build_graph};
use crate::domain::Habit;
use crate::theme;
use crate::ui::{empty_state, full_date, page_header, scroll_list, short_date};

/// Submits the live editor; the reducer reads and clears it.
fn submit_habit(s: &mut AppState) {
    update(s, Msg::SubmitHabit);
}

fn habit_graph(s: &AppState, weeks: &Graph, habit: &Habit, k: &Kit) -> El {
    let c = &k.c;

    let labels = col()
        .key("weekday-labels")
        .w(9.0)
        .gap(3.0)
        .children((0..7).map(|day| {
            let label = match day {
                1 => "M",
                3 => "W",
                5 => "F",
                _ => "",
            };
            text(label.to_owned())
                .font(theme::scale_style(TextStyle::new(9.0, 500.0).lh(11.0), k))
                .color(c.text_faint)
                .h(11.0)
        }));

    let mut grid = col()
        .key("graph-grid")
        .role("grid")
        .label(format!("{}, last 16 weeks", habit.title))
        .focus_group()
        .equal_columns(GRAPH_WEEKS)
        .gaps(3.0, 3.0);

    for day_of_week in 0..7 {
        for week in weeks {
            let day = week[day_of_week];
            let done = habit.is_completed(day.date);
            let mut cell = el()
                .key(format!("day-{}", day.date))
                .size(11.0, 11.0)
                .radius(0.0)
                .fill(if done {
                    c.bg_accent
                } else if day.is_future {
                    k.alpha(c.text_base, 0.05)
                } else {
                    k.alpha(c.text_base, 0.10)
                });

            if day.is_future {
                // Future days draw, but are inert and hidden from assistive tech: no role,
                // no press, no focus.
                cell = cell.inert().a11y_hidden();
            } else {
                let habit_id = habit.id.clone();
                let date = day.date;
                cell = cell
                    .role("checkbox")
                    .label(format!(
                        "{}, {}",
                        date,
                        if done { "completed" } else { "not completed" }
                    ))
                    .checked(done);
                cell = k
                    .interactive(cell)
                    .focusable(true)
                    .on_press(move |s: &mut AppState| {
                        update(
                            s,
                            Msg::ToggleHabitDay {
                                habit_id: habit_id.clone(),
                                date,
                            },
                        );
                    });
                if day.date == s.today {
                    cell = cell.focus_selected(true);
                }
            }

            if day.date == s.today && !done {
                cell = cell.outline(1.0, 1.0, c.border_focus);
            }

            grid = grid.child(cell);
        }
    }

    let range = format!(
        "{} – {}",
        short_date(weeks[0][0].date),
        short_date(weeks[GRAPH_WEEKS - 1][6].date)
    );

    col()
        .key("graph-wrap")
        .gap(6.0)
        .items_start()
        .child(text(range).font(k.ty.small).color(c.text_faint).h(12.0))
        .child(
            row()
                .key("graph-row")
                .gap(6.0)
                .items_start()
                .child(labels)
                .child(grid),
        )
}

fn habit_card(s: &AppState, weeks: &Graph, habit: &Habit, k: &Kit) -> El {
    let c = &k.c;
    let id = habit.id.clone();
    let title = habit.title.clone();
    let delete_id = id.clone();

    let delete = Button::new("Delete")
        .variant(ButtonVariant::GhostMuted)
        .control_size(ControlSize::Small)
        .on_press(move |s: &mut AppState| update(s, Msg::DeleteHabit(delete_id.clone())))
        .help(format!("Delete {title}"))
        .build(k)
        .key(format!("delete-habit-{id}"))
        .label(format!("Delete {title}"))
        // Keep a visible rest state so keyboard users can see the focused control;
        // hover brings it to full strength.
        .group_opacity(0.35, 1.0);

    let info = col()
        .key("habit-info")
        .grow(1.0)
        .min_w(0.0)
        .gap(4.0)
        .child(
            row()
                .key("habit-title-row")
                .w_full()
                .gap(8.0)
                .center_y()
                .child(
                    text(habit.title.clone())
                        .font(theme::scale_style(TextStyle::new(15.0, 600.0).lh(20.0).tracking(-0.1), k))
                        .color(c.text_base)
                        .truncate(),
                )
                .child(el().key("spacer").grow(1.0))
                .child(delete),
        )
        .child(
            row()
                .key("habit-count")
                .gap(4.0)
                .center_y()
                .child(
                    text(habit.completions.len().to_string())
                        .font(theme::scale_style(TextStyle::new(20.0, 600.0).lh(24.0).tracking(-0.2), k))
                        .color(c.text_base),
                )
                .child(text("days").font(k.ty.small).color(c.text_muted)),
        )
        .child(
            text("Last 16 weeks · Sunday start")
                .font(k.ty.small)
                .color(c.text_faint),
        );

    row()
        .key(format!("habit-{id}"))
        .w_full()
        .items_start()
        .gap(20.0)
        .padding(14.0)
        .fill(c.layer_01)
        .radius(k.radius.lg)
        .border(1.0, c.border_muted)
        .hover_group()
        .child(info)
        .child(habit_graph(s, weeks, habit, k))
}

/// Builds the Habits view.
pub fn view(s: &AppState, k: &Kit) -> El {
    let total: usize = s.habits.iter().map(|habit| habit.completions.len()).sum();
    let subtitle = format!(
        "{} · {} habits · {} completions",
        full_date(s.today),
        s.habits.len(),
        total
    );

    let input = TextInput::new(&s.habit_input)
        .placeholder("e.g. Drink 2L of water")
        .label("New habit")
        .width(None)
        .on_edit(|s: &mut AppState| &mut s.habit_input)
        .on_submit(|s: &mut AppState, _: &mut Tx| submit_habit(s))
        .build(k)
        .key("new-habit");

    let add = Button::new("Add")
        .variant(ButtonVariant::Contrast)
        .on_press(|s: &mut AppState| submit_habit(s))
        .build(k)
        .key("add-habit");

    let form = row()
        .key("habit-composer")
        .w_full()
        .gap(8.0)
        .center_y()
        .child(el().key("new-habit-slot").grow(1.0).min_w(0.0).child(input))
        .child(add);

    let rows = if s.habits.is_empty() {
        vec![empty_state(
            k,
            "habits-empty",
            "+",
            "No habits yet. Add your first one above.",
        )]
    } else {
        let weeks = build_graph(s.today);
        s.habits
            .iter()
            .map(|habit| habit_card(s, &weeks, habit, k))
            .collect()
    };

    col()
        .key("habits-view")
        .w_full()
        .h_full()
        .min_h(0.0)
        .padding(24.0)
        .gap(18.0)
        .child(page_header(k, "Habits", subtitle))
        .child(form)
        .child(scroll_list(k, "habits-scroll", 8.0, rows))
}
