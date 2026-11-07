//! Command palette state, commands, search results and fuzzy scoring.

use rune::TextEdit;

use crate::app::{AppState, Route};
use crate::date;
use crate::domain::{Appearance, ColorTheme, active_todos, completed_todos};

#[cfg(target_os = "macos")]
mod shortcuts {
    pub const ONE: &str = "⌘1";
    pub const TWO: &str = "⌘2";
    pub const THREE: &str = "⌘3";
    pub const NEW: &str = "⌘N";
    pub const SETTINGS: &str = "⌘,";
}

#[cfg(not(target_os = "macos"))]
mod shortcuts {
    pub const ONE: &str = "Ctrl+1";
    pub const TWO: &str = "Ctrl+2";
    pub const THREE: &str = "Ctrl+3";
    pub const NEW: &str = "Ctrl+N";
    pub const SETTINGS: &str = "Ctrl+,";
}

/// What the palette is currently showing.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum PaletteMode {
    #[default]
    Commands,
    SearchHabits,
    SearchTodos,
    SearchDone,
    BulkHabits,
    BulkTodos,
}

impl PaletteMode {
    pub fn is_search(self) -> bool {
        matches!(
            self,
            Self::SearchHabits | Self::SearchTodos | Self::SearchDone
        )
    }

    pub fn is_bulk(self) -> bool {
        matches!(self, Self::BulkHabits | Self::BulkTodos)
    }

    pub fn title(self) -> &'static str {
        match self {
            Self::Commands => "Command palette",
            Self::SearchHabits => "Search habits",
            Self::SearchTodos => "Search todos",
            Self::SearchDone => "Search completed todos",
            Self::BulkHabits => "New habits",
            Self::BulkTodos => "New todos",
        }
    }

    pub fn description(self) -> &'static str {
        match self {
            Self::Commands => "Navigate, create, search and change settings",
            Self::SearchHabits => "Filter habits by title",
            Self::SearchTodos => "Filter open todos by title",
            Self::SearchDone => "Filter completed todos by title",
            Self::BulkHabits => "One habit per item",
            Self::BulkTodos => "One todo per item",
        }
    }
}

/// A command or search result.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PaletteAction {
    Navigate(Route),
    OpenBulk(PaletteMode),
    OpenSettings,
    SetAppearance(Appearance),
    SetColorTheme(ColorTheme),
    CheckUpdates,
    Search(PaletteMode),
    JumpHabit(String),
    JumpTodo(String),
    JumpDone(String),
}

#[derive(Debug, Clone)]
pub struct PaletteItem {
    pub key: String,
    pub group: &'static str,
    pub label: String,
    pub detail: Option<String>,
    pub shortcut: Option<&'static str>,
    pub action: PaletteAction,
}

impl PaletteItem {
    /// The element key used by the palette row and its active descendant.
    pub fn row_key(&self) -> String {
        format!("palette-{}", self.key)
    }
}

/// The palette's UI state. It lives in [`AppState`].
#[derive(Debug)]
pub struct PaletteState {
    pub open: bool,
    pub mode: PaletteMode,
    pub query: TextEdit,
    pub bulk_rows: Vec<TextEdit>,
    pub selected: usize,
}

impl Default for PaletteState {
    fn default() -> Self {
        Self {
            open: false,
            mode: PaletteMode::Commands,
            query: TextEdit::new(""),
            bulk_rows: initial_bulk_rows(),
            selected: 0,
        }
    }
}

/// Three empty item inputs, with the first focused.
fn initial_bulk_rows() -> Vec<TextEdit> {
    (0..3)
        .map(|index| {
            let mut edit = TextEdit::new("");
            edit.focused = index == 0;
            edit
        })
        .collect()
}

impl PaletteState {
    /// Opens on the command list with a fresh query.
    pub fn open_commands(&mut self) {
        self.open = true;
        self.mode = PaletteMode::Commands;
        self.query.text.clear();
        self.query.focused = true;
        self.unfocus_bulk_rows();
        self.selected = 0;
    }

    /// Opens a bulk-add panel with fresh item inputs.
    pub fn open_bulk(&mut self, mode: PaletteMode) {
        debug_assert!(mode.is_bulk());
        self.open = true;
        self.mode = mode;
        self.reset_bulk_rows();
        self.query.focused = false;
        self.selected = 0;
    }

    /// Switches from commands into a search scope with a fresh query.
    pub fn enter_search(&mut self, mode: PaletteMode) {
        debug_assert!(mode.is_search());
        self.mode = mode;
        self.query.text.clear();
        self.query.focused = true;
        self.unfocus_bulk_rows();
        self.selected = 0;
    }

    /// Resets the bulk editor to three empty rows, with the first focused.
    pub fn reset_bulk_rows(&mut self) {
        self.bulk_rows = initial_bulk_rows();
    }

    /// Appends a focused empty row.
    pub fn add_bulk_row(&mut self) {
        self.unfocus_bulk_rows();
        let mut edit = TextEdit::new("");
        edit.focused = true;
        self.bulk_rows.push(edit);
    }

    /// Removes a row, keeping at least one and moving focus to a neighbour.
    pub fn remove_bulk_row(&mut self, index: usize) {
        if self.bulk_rows.len() <= 1 || index >= self.bulk_rows.len() {
            return;
        }
        self.bulk_rows.remove(index);
        let focus = index.min(self.bulk_rows.len() - 1);
        for (row_index, row) in self.bulk_rows.iter_mut().enumerate() {
            row.focused = row_index == focus;
        }
    }

    /// Non-empty trimmed item texts, in row order.
    pub fn bulk_texts(&self) -> Vec<String> {
        self.bulk_rows
            .iter()
            .map(|row| row.text.trim().to_owned())
            .filter(|text| !text.is_empty())
            .collect()
    }

    fn unfocus_bulk_rows(&mut self) {
        for row in &mut self.bulk_rows {
            row.focused = false;
        }
    }

    pub fn close(&mut self) {
        self.open = false;
    }

    /// The selected index clamped to a result list of `len`.
    pub fn selected_index(&self, len: usize) -> usize {
        self.selected.min(len.saturating_sub(1))
    }
}

/// The items the palette should show for the current mode and query.
pub fn items(state: &AppState) -> Vec<PaletteItem> {
    match state.palette.mode {
        PaletteMode::Commands => command_items(state),
        PaletteMode::SearchHabits => habit_items(state),
        PaletteMode::SearchTodos => todo_items(state, false),
        PaletteMode::SearchDone => todo_items(state, true),
        PaletteMode::BulkHabits | PaletteMode::BulkTodos => Vec::new(),
    }
}

fn command_items(state: &AppState) -> Vec<PaletteItem> {
    let query = state.palette.query.text.trim().to_lowercase();
    let new_habit_shortcut = (state.route == Route::Habits).then_some(shortcuts::NEW);
    let new_todo_shortcut = (state.route != Route::Habits).then_some(shortcuts::NEW);

    let mut items = vec![
        command(
            "nav-habits",
            "Navigation",
            "Habits",
            Some(shortcuts::ONE),
            PaletteAction::Navigate(Route::Habits),
        ),
        command(
            "nav-todos",
            "Navigation",
            "Todos",
            Some(shortcuts::TWO),
            PaletteAction::Navigate(Route::Todos),
        ),
        command(
            "nav-done",
            "Navigation",
            "Done",
            Some(shortcuts::THREE),
            PaletteAction::Navigate(Route::Done),
        ),
        command(
            "create-habit",
            "Create",
            "New habit",
            new_habit_shortcut,
            PaletteAction::OpenBulk(PaletteMode::BulkHabits),
        ),
        command(
            "create-todo",
            "Create",
            "New todo",
            new_todo_shortcut,
            PaletteAction::OpenBulk(PaletteMode::BulkTodos),
        ),
        command(
            "search-habits",
            "Search",
            "Search habits",
            None,
            PaletteAction::Search(PaletteMode::SearchHabits),
        ),
        command(
            "search-todos",
            "Search",
            "Search todos",
            None,
            PaletteAction::Search(PaletteMode::SearchTodos),
        ),
        command(
            "search-done",
            "Search",
            "Search completed todos",
            None,
            PaletteAction::Search(PaletteMode::SearchDone),
        ),
        command(
            "open-settings",
            "Settings",
            "Open Settings",
            Some(shortcuts::SETTINGS),
            PaletteAction::OpenSettings,
        ),
    ];

    for appearance in Appearance::ALL {
        items.push(command(
            &format!("appearance-{}", appearance.as_str()),
            "Settings",
            &format!("Appearance: {}", appearance.label()),
            None,
            PaletteAction::SetAppearance(appearance),
        ));
    }
    for theme in ColorTheme::ALL {
        items.push(command(
            &format!("theme-{}", theme.as_str()),
            "Settings",
            &format!("Color theme: {}", theme.label()),
            None,
            PaletteAction::SetColorTheme(theme),
        ));
    }
    items.push(command(
        "check-updates",
        "Settings",
        "Check for updates",
        None,
        PaletteAction::CheckUpdates,
    ));

    if query.is_empty() {
        items
    } else {
        items
            .into_iter()
            .filter(|item| score(&query, &item.label).is_some())
            .collect()
    }
}

fn command(
    key: &str,
    group: &'static str,
    label: &str,
    shortcut: Option<&'static str>,
    action: PaletteAction,
) -> PaletteItem {
    PaletteItem {
        key: key.to_owned(),
        group,
        label: label.to_owned(),
        detail: None,
        shortcut,
        action,
    }
}

fn habit_items(state: &AppState) -> Vec<PaletteItem> {
    let query = state.palette.query.text.trim().to_lowercase();
    let mut matches: Vec<(PaletteItem, i32, i64)> = state
        .habits
        .iter()
        .filter_map(|habit| {
            let score = if query.is_empty() {
                0
            } else {
                score(&query, &habit.title)?
            };
            Some((
                PaletteItem {
                    key: format!("habit-{}", habit.id),
                    group: "Habits",
                    label: habit.title.clone(),
                    detail: Some(format!("{} days", habit.completions.len())),
                    shortcut: None,
                    action: PaletteAction::JumpHabit(habit.id.clone()),
                },
                score,
                habit.created_at,
            ))
        })
        .collect();
    matches.sort_by(|a, b| {
        b.1.cmp(&a.1)
            .then_with(|| b.2.cmp(&a.2))
            .then_with(|| a.0.key.cmp(&b.0.key))
    });
    matches.into_iter().map(|(item, _, _)| item).collect()
}

fn todo_items(state: &AppState, done: bool) -> Vec<PaletteItem> {
    let query = state.palette.query.text.trim().to_lowercase();
    let todos = if done {
        completed_todos(&state.todos)
    } else {
        active_todos(&state.todos)
    };
    let group = if done {
        "Completed todos"
    } else {
        "Open todos"
    };

    let mut matches: Vec<(PaletteItem, i32, i64)> = todos
        .into_iter()
        .filter_map(|todo| {
            let score = if query.is_empty() {
                0
            } else {
                score(&query, &todo.title)?
            };
            let detail = if done {
                todo.completed_at
                    .and_then(|ms| date::format_completed_at(ms).ok())
                    .unwrap_or_else(|| "Completed".into())
            } else {
                "Open".into()
            };
            let action = if done {
                PaletteAction::JumpDone(todo.id.clone())
            } else {
                PaletteAction::JumpTodo(todo.id.clone())
            };
            Some((
                PaletteItem {
                    key: if done {
                        format!("done-{}", todo.id)
                    } else {
                        format!("todo-{}", todo.id)
                    },
                    group,
                    label: todo.title.clone(),
                    detail: Some(detail),
                    shortcut: None,
                    action,
                },
                score,
                todo.created_at,
            ))
        })
        .collect();
    matches.sort_by(|a, b| {
        b.1.cmp(&a.1)
            .then_with(|| b.2.cmp(&a.2))
            .then_with(|| a.0.key.cmp(&b.0.key))
    });
    matches.into_iter().map(|(item, _, _)| item).collect()
}

/// Case-insensitive subsequence matching; contiguous matches and word starts rank first.
pub fn score(query: &str, value: &str) -> Option<i32> {
    let needle: Vec<_> = query.chars().collect();
    let mut n = 0;
    let mut score = 0;
    let mut previous = false;
    let mut boundary = true;
    for c in value.to_lowercase().chars() {
        if n < needle.len() && c == needle[n] {
            score += 10 + if previous { 12 } else { 0 } + if boundary { 8 } else { 0 };
            previous = true;
            n += 1;
        } else {
            previous = false;
            score -= 1;
        }
        boundary = !c.is_alphanumeric();
    }
    (n == needle.len()).then_some(score)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::{Clock, init};
    use crate::domain::{Habit, Todo};
    use crate::store::Store;
    use jiff::civil::Date;

    fn date(key: &str) -> Date {
        key.parse().expect("a valid date key")
    }

    fn state() -> AppState {
        let mut store = Store::open_in_memory().unwrap();
        store
            .create_habit(&Habit::with_completions(
                "habit-read",
                "Read 20 pages",
                10,
                [date("2026-07-26")],
            ))
            .unwrap();
        store
            .create_todo(&Todo::new("todo-passport", "Renew passport", 20))
            .unwrap();
        store
            .create_todo(&Todo::completed(
                "todo-dentist",
                "Book dentist appointment",
                30,
                40,
            ))
            .unwrap();
        init(store, date("2026-07-26"), Clock::Fixed(1_000))
    }

    #[test]
    fn score_prefers_contiguous_and_word_starts() {
        assert!(
            score("rea", "Read 20 pages").unwrap() > score("rea", "A really big read").unwrap()
        );
        assert!(score("zzz", "Read 20 pages").is_none());
    }

    #[test]
    fn command_filter_keeps_group_order_and_matches_labels() {
        let mut state = state();
        state.palette.query.text = "settings".into();
        let filtered = items(&state);
        assert_eq!(filtered.len(), 1);
        assert_eq!(filtered[0].label, "Open Settings");

        state.palette.query.text.clear();
        let mut groups = Vec::new();
        for item in items(&state) {
            if groups.last() != Some(&item.group) {
                groups.push(item.group);
            }
        }
        assert_eq!(
            groups,
            ["Navigation", "Create", "Search", "Settings"],
            "group order is stable"
        );
    }

    #[test]
    fn habit_search_finds_matching_titles() {
        let mut state = state();
        state.palette.enter_search(PaletteMode::SearchHabits);
        state.palette.query.text = "rea".into();
        let items = items(&state);
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].label, "Read 20 pages");
        assert!(matches!(items[0].action, PaletteAction::JumpHabit(ref id) if id == "habit-read"));
    }

    #[test]
    fn todo_search_separates_open_and_completed() {
        let mut state = state();
        state.palette.enter_search(PaletteMode::SearchTodos);
        assert_eq!(items(&state).len(), 1);
        assert_eq!(items(&state)[0].label, "Renew passport");

        state.palette.enter_search(PaletteMode::SearchDone);
        assert_eq!(items(&state).len(), 1);
        assert_eq!(items(&state)[0].label, "Book dentist appointment");
    }

    #[test]
    fn empty_query_shows_everything_in_scope() {
        let mut state = state();
        state.palette.enter_search(PaletteMode::SearchHabits);
        assert_eq!(items(&state).len(), 1);
        state.palette.query.text = "zzz".into();
        assert!(items(&state).is_empty());
    }
}
