//! Application state and the message/update layer.
//!
//! The view renders [`AppState`] and dispatches [`Msg`] values. [`update`] is the
//! only place that mutates state, and every mutation that touches the database is
//! pessimistic: the [`Store`] write happens first and memory changes only when it
//! succeeds. A failed write leaves the in-memory state untouched and puts a
//! human-readable message in [`AppState::error`].

use jiff::civil::Date;
use uuid::Uuid;

use crate::domain::{Appearance, Habit, Settings, Todo};
use crate::store::{Store, StoreError};

/// Which of the three top-level views is showing.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum Route {
    #[default]
    Habits,
    Todos,
    Done,
}

/// The source of wall-clock time used for `created_at` and `completed_at`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Clock {
    /// The operating system clock.
    System,
    /// A frozen epoch-millisecond value, for tests and headless scenes.
    Fixed(i64),
}

impl Clock {
    /// The current time as epoch milliseconds.
    pub fn now_ms(&self) -> i64 {
        match *self {
            Self::System => jiff::Timestamp::now().as_millisecond(),
            Self::Fixed(ms) => ms,
        }
    }
}

/// Everything the view needs, plus the store and clock it must not see.
#[derive(Debug)]
pub struct AppState {
    pub route: Route,
    pub habits: Vec<Habit>,
    pub todos: Vec<Todo>,
    pub settings: Settings,
    pub new_habit_title: String,
    pub new_todo_title: String,
    pub today: Date,
    pub settings_open: bool,
    pub error: Option<String>,
    store: Store,
    clock: Clock,
}

/// Every user action and external event the app responds to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Msg {
    Navigate(Route),
    SetHabitTitle(String),
    SetTodoTitle(String),
    SubmitHabit,
    SubmitTodo,
    ToggleHabitDay { habit_id: String, date: Date },
    DeleteHabit(String),
    CompleteTodo(String),
    SetAppearance(Appearance),
    OpenSettings,
    CloseSettings,
    TodayChanged(Date),
}

/// Loads the persisted snapshot into a fresh state.
///
/// A failed load leaves the app usable with empty tracker data and the default
/// settings, and reports the failure through [`AppState::error`].
pub fn init(store: Store, today: Date, clock: Clock) -> AppState {
    let (habits, todos, settings, error) = match store.load() {
        Ok(snapshot) => (snapshot.habits, snapshot.todos, snapshot.settings, None),
        Err(err) => (
            Vec::new(),
            Vec::new(),
            Settings::default(),
            Some(err.to_string()),
        ),
    };

    AppState {
        route: Route::default(),
        habits,
        todos,
        settings,
        new_habit_title: String::new(),
        new_todo_title: String::new(),
        today,
        settings_open: false,
        error,
        store,
        clock,
    }
}

/// Applies one message to the state.
///
/// Messages that write to the store are applied pessimistically: the store call
/// happens first, and memory changes only when it returns `Ok`.
pub fn update(state: &mut AppState, msg: Msg) {
    match msg {
        Msg::Navigate(route) => state.route = route,

        Msg::SetHabitTitle(title) => state.new_habit_title = title,
        Msg::SetTodoTitle(title) => state.new_todo_title = title,

        Msg::SubmitHabit => {
            let title = state.new_habit_title.trim();
            if title.is_empty() {
                return;
            }

            let habit = Habit::new(Uuid::new_v4().to_string(), title, state.clock.now_ms());
            let result = state.store.create_habit(&habit);
            if record_write(state, result) {
                state.new_habit_title.clear();
                state.habits.insert(0, habit);
            }
        }

        Msg::SubmitTodo => {
            let title = state.new_todo_title.trim();
            if title.is_empty() {
                return;
            }

            let todo = Todo::new(Uuid::new_v4().to_string(), title, state.clock.now_ms());
            let result = state.store.create_todo(&todo);
            if record_write(state, result) {
                state.new_todo_title.clear();
                state.todos.insert(0, todo);
            }
        }

        Msg::ToggleHabitDay { habit_id, date } => {
            // Future days are inert: the view does not offer them and the update
            // layer refuses them so no completion can be recorded ahead of time.
            if date > state.today {
                return;
            }

            let Some(index) = state.habits.iter().position(|habit| habit.id == habit_id) else {
                return;
            };

            let done = !state.habits[index].is_completed(date);
            let result = state.store.set_habit_completion(&habit_id, date, done);
            if record_write(state, result) {
                state.habits[index].toggle_completion(date);
            }
        }

        Msg::DeleteHabit(habit_id) => {
            let result = state.store.delete_habit(&habit_id);
            if record_write(state, result) {
                state.habits.retain(|habit| habit.id != habit_id);
            }
        }

        Msg::CompleteTodo(todo_id) => {
            let Some(index) = state.todos.iter().position(|todo| todo.id == todo_id) else {
                return;
            };
            // Completing is one-way and keeps the first timestamp.
            if state.todos[index].is_complete() {
                return;
            }

            let completed_at = state.clock.now_ms();
            let result = state.store.complete_todo(&todo_id, completed_at);
            if record_write(state, result) {
                state.todos[index].complete(completed_at);
            }
        }

        Msg::SetAppearance(appearance) => {
            let result = state.store.set_appearance(appearance);
            if record_write(state, result) {
                state.settings.appearance = appearance;
            }
        }

        Msg::OpenSettings => state.settings_open = true,
        Msg::CloseSettings => state.settings_open = false,
        Msg::TodayChanged(today) => state.today = today,
    }
}

/// Records the outcome of a store write, returning `true` when memory should be
/// updated. A failure becomes the visible error banner; a later success clears it.
fn record_write(state: &mut AppState, result: Result<(), StoreError>) -> bool {
    match result {
        Ok(()) => {
            state.error = None;
            true
        }
        Err(err) => {
            state.error = Some(err.to_string());
            false
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::{Habit, Settings, Todo};
    use uuid::Uuid;

    fn date(key: &str) -> Date {
        key.parse().expect("a valid date key")
    }

    fn base() -> AppState {
        init(
            Store::open_in_memory().unwrap(),
            date("2026-07-26"),
            Clock::Fixed(1_000),
        )
    }

    fn state_with_habit(completions: &[&str]) -> AppState {
        let mut store = Store::open_in_memory().unwrap();
        store
            .create_habit(&Habit::with_completions(
                "habit-1",
                "Read",
                10,
                completions.iter().map(|key| date(key)),
            ))
            .unwrap();
        init(store, date("2026-07-26"), Clock::Fixed(1_000))
    }

    fn state_with_todo() -> AppState {
        let mut store = Store::open_in_memory().unwrap();
        store
            .create_todo(&Todo::new("todo-1", "Ship it", 10))
            .unwrap();
        init(store, date("2026-07-26"), Clock::Fixed(1_000))
    }

    #[test]
    fn init_loads_the_snapshot() {
        let mut store = Store::open_in_memory().unwrap();
        store
            .create_habit(&Habit::with_completions(
                "habit-1",
                "Read",
                10,
                [date("2026-07-25")],
            ))
            .unwrap();
        store
            .create_todo(&Todo::completed("todo-1", "Ship it", 20, 30))
            .unwrap();
        store.set_appearance(Appearance::Dark).unwrap();

        let state = init(store, date("2026-07-26"), Clock::Fixed(1_000));

        assert_eq!(state.route, Route::Habits);
        assert_eq!(state.habits.len(), 1);
        assert_eq!(state.habits[0].title, "Read");
        assert_eq!(state.habits[0].completions, [date("2026-07-25")].into());
        assert_eq!(state.todos.len(), 1);
        assert_eq!(state.todos[0].completed_at, Some(30));
        assert_eq!(state.settings.appearance, Appearance::Dark);
        assert_eq!(state.today, date("2026-07-26"));
        assert!(!state.settings_open);
        assert_eq!(state.error, None);
    }

    #[test]
    fn init_reports_a_failed_load_and_stays_usable() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("todiist.sqlite3");
        let store = Store::open(&path).unwrap();
        {
            let conn = rusqlite::Connection::open(&path).unwrap();
            conn.execute_batch(
                "PRAGMA ignore_check_constraints = ON;
                 UPDATE settings SET appearance = 'neon' WHERE id = 1;",
            )
            .unwrap();
        }

        let state = init(store, date("2026-07-26"), Clock::Fixed(1_000));

        assert!(state.error.is_some());
        assert!(state.habits.is_empty());
        assert!(state.todos.is_empty());
        assert_eq!(state.settings, Settings::default());
    }

    #[test]
    fn adding_a_habit_trims_the_title_and_persists() {
        let mut state = base();
        update(&mut state, Msg::SetHabitTitle("  Drink water  ".into()));
        update(&mut state, Msg::SubmitHabit);

        assert_eq!(state.new_habit_title, "");
        assert_eq!(state.habits.len(), 1);
        let habit = &state.habits[0];
        assert_eq!(habit.title, "Drink water");
        assert_eq!(habit.created_at, 1_000);
        assert!(habit.completions.is_empty());
        assert_eq!(Uuid::parse_str(&habit.id).unwrap().get_version_num(), 4);

        assert_eq!(state.store.load().unwrap().habits, state.habits);
    }

    #[test]
    fn an_empty_habit_title_does_nothing() {
        let mut state = base();
        update(&mut state, Msg::SetHabitTitle("   ".into()));
        update(&mut state, Msg::SubmitHabit);

        assert!(state.habits.is_empty());
        assert_eq!(state.new_habit_title, "   ");
        assert!(state.store.load().unwrap().habits.is_empty());
    }

    #[test]
    fn adding_a_todo_trims_the_title_and_persists() {
        let mut state = base();
        update(&mut state, Msg::SetTodoTitle("  Ship it ".into()));
        update(&mut state, Msg::SubmitTodo);

        assert_eq!(state.new_todo_title, "");
        assert_eq!(state.todos.len(), 1);
        let todo = &state.todos[0];
        assert_eq!(todo.title, "Ship it");
        assert_eq!(todo.created_at, 1_000);
        assert_eq!(todo.completed_at, None);
        assert_eq!(Uuid::parse_str(&todo.id).unwrap().get_version_num(), 4);

        assert_eq!(state.store.load().unwrap().todos, state.todos);
    }

    #[test]
    fn an_empty_todo_title_does_nothing() {
        let mut state = base();
        update(&mut state, Msg::SetTodoTitle(" \t ".into()));
        update(&mut state, Msg::SubmitTodo);

        assert!(state.todos.is_empty());
        assert_eq!(state.new_todo_title, " \t ");
        assert!(state.store.load().unwrap().todos.is_empty());
    }

    #[test]
    fn toggling_today_and_past_days_persists() {
        let mut state = state_with_habit(&[]);

        update(
            &mut state,
            Msg::ToggleHabitDay {
                habit_id: "habit-1".into(),
                date: date("2026-07-26"),
            },
        );
        assert!(state.habits[0].is_completed(date("2026-07-26")));
        assert_eq!(
            state.store.load().unwrap().habits[0].completions,
            [date("2026-07-26")].into()
        );

        update(
            &mut state,
            Msg::ToggleHabitDay {
                habit_id: "habit-1".into(),
                date: date("2026-07-20"),
            },
        );
        assert!(state.habits[0].is_completed(date("2026-07-20")));
        assert_eq!(state.store.load().unwrap().habits[0].completions.len(), 2);

        update(
            &mut state,
            Msg::ToggleHabitDay {
                habit_id: "habit-1".into(),
                date: date("2026-07-26"),
            },
        );
        assert!(!state.habits[0].is_completed(date("2026-07-26")));
        assert_eq!(
            state.store.load().unwrap().habits[0].completions,
            [date("2026-07-20")].into()
        );
    }

    #[test]
    fn toggling_a_future_day_is_rejected() {
        let mut state = state_with_habit(&[]);

        update(
            &mut state,
            Msg::ToggleHabitDay {
                habit_id: "habit-1".into(),
                date: date("2026-07-27"),
            },
        );

        assert!(!state.habits[0].is_completed(date("2026-07-27")));
        assert!(state.store.load().unwrap().habits[0].completions.is_empty());
        assert_eq!(state.error, None);
    }

    #[test]
    fn deleting_a_habit_removes_it_and_its_completions() {
        let mut state = state_with_habit(&["2026-07-25"]);

        update(&mut state, Msg::DeleteHabit("habit-1".into()));

        assert!(state.habits.is_empty());
        assert!(state.store.load().unwrap().habits.is_empty());
    }

    #[test]
    fn completing_a_todo_is_idempotent() {
        let mut state = state_with_todo();

        update(&mut state, Msg::CompleteTodo("todo-1".into()));
        assert_eq!(state.todos[0].completed_at, Some(1_000));
        assert_eq!(
            state.store.load().unwrap().todos[0].completed_at,
            Some(1_000)
        );

        state.clock = Clock::Fixed(9_000);
        update(&mut state, Msg::CompleteTodo("todo-1".into()));
        assert_eq!(state.todos[0].completed_at, Some(1_000));
        assert_eq!(
            state.store.load().unwrap().todos[0].completed_at,
            Some(1_000)
        );
    }

    #[test]
    fn choosing_an_appearance_persists_it() {
        let mut state = base();

        update(&mut state, Msg::SetAppearance(Appearance::Dark));

        assert_eq!(state.settings.appearance, Appearance::Dark);
        assert_eq!(
            state.store.load().unwrap().settings.appearance,
            Appearance::Dark
        );
    }

    #[test]
    fn navigation_and_settings_toggle_in_memory() {
        let mut state = base();

        update(&mut state, Msg::Navigate(Route::Todos));
        assert_eq!(state.route, Route::Todos);

        update(&mut state, Msg::OpenSettings);
        assert!(state.settings_open);

        update(&mut state, Msg::CloseSettings);
        assert!(!state.settings_open);
    }

    #[test]
    fn today_changed_updates_the_anchor_date() {
        let mut state = base();

        update(&mut state, Msg::TodayChanged(date("2026-07-27")));

        assert_eq!(state.today, date("2026-07-27"));
    }
}
