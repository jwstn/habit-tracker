//! Domain types for todoist Native.
//!
//! These are the plain in-memory values the UI renders and the store loads. All
//! time-dependent behavior lives in the app layer: a [`Habit`] holds local calendar
//! dates, and a [`Todo`] holds epoch-millisecond timestamps.

use std::collections::BTreeSet;
use std::fmt;

use jiff::civil::Date;

/// The user's choice of System, Light, or Dark.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum Appearance {
    /// Follow the operating system.
    #[default]
    System,
    /// Always use the light theme.
    Light,
    /// Always use the dark theme.
    Dark,
}

impl Appearance {
    /// The choices, in the order the Settings picker shows them.
    pub const ALL: [Self; 3] = [Self::System, Self::Light, Self::Dark];

    /// The label shown in the Settings picker.
    pub const fn label(self) -> &'static str {
        match self {
            Self::System => "System",
            Self::Light => "Light",
            Self::Dark => "Dark",
        }
    }

    /// The picker index for this appearance.
    pub const fn index(self) -> usize {
        match self {
            Self::System => 0,
            Self::Light => 1,
            Self::Dark => 2,
        }
    }

    /// The appearance at a picker index, if it is in range.
    pub fn from_index(index: usize) -> Option<Self> {
        Self::ALL.get(index).copied()
    }

    /// The stable database value for this appearance.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::System => "system",
            Self::Light => "light",
            Self::Dark => "dark",
        }
    }

    /// Parses a stored appearance value, returning `None` for anything else.
    ///
    /// Matching is exact and case-sensitive; the database stores these values
    /// verbatim.
    #[allow(clippy::should_implement_trait)]
    pub fn from_str(value: &str) -> Option<Self> {
        match value {
            "system" => Some(Self::System),
            "light" => Some(Self::Light),
            "dark" => Some(Self::Dark),
            _ => None,
        }
    }
}

impl fmt::Display for Appearance {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// The colour palette applied on top of the appearance. Every theme has both a
/// light and a dark variant; the appearance chooses which one is used.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum ColorTheme {
    /// Rune's neutral token set.
    #[default]
    Default,
    /// The Tokyo Night palette.
    TokyoNight,
}

impl ColorTheme {
    /// The choices, in the order the Settings picker shows them.
    pub const ALL: [Self; 2] = [Self::Default, Self::TokyoNight];

    /// The label shown in the Settings picker.
    pub const fn label(self) -> &'static str {
        match self {
            Self::Default => "Default",
            Self::TokyoNight => "Tokyo Night",
        }
    }

    /// The picker index for this colour theme.
    pub const fn index(self) -> usize {
        match self {
            Self::Default => 0,
            Self::TokyoNight => 1,
        }
    }

    /// The colour theme at a picker index, if it is in range.
    pub fn from_index(index: usize) -> Option<Self> {
        Self::ALL.get(index).copied()
    }

    /// The stable database value for this colour theme.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Default => "default",
            Self::TokyoNight => "tokyo-night",
        }
    }

    /// Parses a stored colour theme value, returning `None` for anything else.
    #[allow(clippy::should_implement_trait)]
    pub fn from_str(value: &str) -> Option<Self> {
        match value {
            "default" => Some(Self::Default),
            "tokyo-night" => Some(Self::TokyoNight),
            _ => None,
        }
    }
}

impl fmt::Display for ColorTheme {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// The default tokens written at the start of a new note.
pub const DEFAULT_DATE_PATTERN: &str = "YYYY-MM-DD";

/// The default editor font size, in points.
pub const DEFAULT_NOTE_FONT_SIZE: u32 = 16;

/// The bundled sans family the app uses until another installed family is chosen.
pub const DEFAULT_NOTE_FONT_FAMILY: &str = crate::fonts::SANS;

/// The default App font sans family, mono family and UI point size.
pub const DEFAULT_APP_FONT_SANS: &str = crate::fonts::SANS;
pub const DEFAULT_APP_FONT_MONO: &str = crate::fonts::MONO;
pub const DEFAULT_APP_FONT_SIZE: u32 = 13;
pub const MIN_APP_FONT_SIZE: u32 = 10;
pub const MAX_APP_FONT_SIZE: u32 = 20;

/// The App font: the typeface and scale of the whole app chrome, independent of
/// the Notes editor's own Editor font.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AppFontSettings {
    /// Installed family behind the sans slot (general UI text).
    pub sans: String,
    /// Installed family behind the mono slot (inline and code text).
    pub mono: String,
    /// UI point size; the kit's typography is scaled from this base.
    pub size: u32,
}

impl Default for AppFontSettings {
    fn default() -> Self {
        Self {
            sans: DEFAULT_APP_FONT_SANS.to_owned(),
            mono: DEFAULT_APP_FONT_MONO.to_owned(),
            size: DEFAULT_APP_FONT_SIZE,
        }
    }
}

/// The notes folder and Markdown editor preferences.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NoteSettings {
    /// Absolute path to the folder that holds the note files, or empty when unset.
    pub folder: String,
    /// The tokens that render the date line at the start of a new note.
    pub date_pattern: String,
    /// Limit the writing column to 66% and centre it in focus mode.
    pub center_in_focus: bool,
    /// The installed font family the editor uses after the next launch.
    pub font_family: String,
    /// Editor point size.
    pub font_size: u32,
}

impl Default for NoteSettings {
    fn default() -> Self {
        Self {
            folder: String::new(),
            date_pattern: DEFAULT_DATE_PATTERN.to_owned(),
            center_in_focus: false,
            font_family: DEFAULT_NOTE_FONT_FAMILY.to_owned(),
            font_size: DEFAULT_NOTE_FONT_SIZE,
        }
    }
}

/// User preferences persisted with the app's data.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Settings {
    pub appearance: Appearance,
    pub color_theme: ColorTheme,
    pub app_font: AppFontSettings,
    pub notes: NoteSettings,
}

/// A recurring activity tracked across local calendar dates.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Habit {
    pub id: String,
    pub title: String,
    /// Epoch milliseconds.
    pub created_at: i64,
    /// Local calendar dates on which the habit was done.
    pub completions: BTreeSet<Date>,
}

impl Habit {
    /// A habit with no completions.
    pub fn new(id: impl Into<String>, title: impl Into<String>, created_at: i64) -> Self {
        Self {
            id: id.into(),
            title: title.into(),
            created_at,
            completions: BTreeSet::new(),
        }
    }

    /// A habit with the given completions.
    pub fn with_completions(
        id: impl Into<String>,
        title: impl Into<String>,
        created_at: i64,
        completions: impl IntoIterator<Item = Date>,
    ) -> Self {
        Self {
            id: id.into(),
            title: title.into(),
            created_at,
            completions: completions.into_iter().collect(),
        }
    }

    /// Whether this habit was done on `date`.
    pub fn is_completed(&self, date: Date) -> bool {
        self.completions.contains(&date)
    }

    /// Adds or removes a completion for `date`, returning `true` when the habit
    /// is completed afterwards.
    pub fn toggle_completion(&mut self, date: Date) -> bool {
        if self.completions.remove(&date) {
            false
        } else {
            self.completions.insert(date);
            true
        }
    }
}

/// A one-off task that is either open or done.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Todo {
    pub id: String,
    pub title: String,
    /// Epoch milliseconds.
    pub created_at: i64,
    /// Epoch milliseconds, or `None` while the todo is open.
    pub completed_at: Option<i64>,
}

impl Todo {
    /// An open todo.
    pub fn new(id: impl Into<String>, title: impl Into<String>, created_at: i64) -> Self {
        Self {
            id: id.into(),
            title: title.into(),
            created_at,
            completed_at: None,
        }
    }

    /// A todo that is already done.
    pub fn completed(
        id: impl Into<String>,
        title: impl Into<String>,
        created_at: i64,
        completed_at: i64,
    ) -> Self {
        Self {
            id: id.into(),
            title: title.into(),
            created_at,
            completed_at: Some(completed_at),
        }
    }

    /// Whether the todo has a completion timestamp.
    pub fn is_complete(&self) -> bool {
        self.completed_at.is_some()
    }

    /// Marks the todo done at `completed_at`, returning `true` when it changed.
    ///
    /// Completing an already-done todo keeps its original timestamp.
    pub fn complete(&mut self, completed_at: i64) -> bool {
        if self.completed_at.is_some() {
            false
        } else {
            self.completed_at = Some(completed_at);
            true
        }
    }
}

/// All tracker data and settings loaded from the store.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Snapshot {
    /// Newest first, then by id.
    pub habits: Vec<Habit>,
    /// Newest first, then by id.
    pub todos: Vec<Todo>,
    pub settings: Settings,
}

/// Open todos, newest first, then by id.
pub fn active_todos(todos: &[Todo]) -> Vec<&Todo> {
    let mut active: Vec<&Todo> = todos.iter().filter(|todo| !todo.is_complete()).collect();
    active.sort_by(|a, b| {
        b.created_at
            .cmp(&a.created_at)
            .then_with(|| a.id.cmp(&b.id))
    });
    active
}

/// Done todos, most recently completed first, then by id.
pub fn completed_todos(todos: &[Todo]) -> Vec<&Todo> {
    let mut done: Vec<&Todo> = todos.iter().filter(|todo| todo.is_complete()).collect();
    done.sort_by(|a, b| {
        b.completed_at
            .cmp(&a.completed_at)
            .then_with(|| a.id.cmp(&b.id))
    });
    done
}

#[cfg(test)]
mod tests {
    use super::*;
    use jiff::civil::Date;

    fn date(key: &str) -> Date {
        key.parse().expect("a valid date key")
    }

    #[test]
    fn appearance_round_trips_and_rejects_unknown_values() {
        for (appearance, key) in [
            (Appearance::System, "system"),
            (Appearance::Light, "light"),
            (Appearance::Dark, "dark"),
        ] {
            assert_eq!(appearance.as_str(), key);
            assert_eq!(Appearance::from_str(key), Some(appearance));
            assert_eq!(appearance.to_string(), key);
        }

        assert_eq!(Appearance::from_str("neon"), None);
        assert_eq!(Appearance::from_str("Dark"), None);
        assert_eq!(Appearance::from_str(""), None);
    }

    #[test]
    fn color_theme_round_trips_and_rejects_unknown_values() {
        for (theme, key) in [
            (ColorTheme::Default, "default"),
            (ColorTheme::TokyoNight, "tokyo-night"),
        ] {
            assert_eq!(theme.as_str(), key);
            assert_eq!(ColorTheme::from_str(key), Some(theme));
            assert_eq!(theme.to_string(), key);
        }

        assert_eq!(ColorTheme::from_str("neon"), None);
        assert_eq!(ColorTheme::from_str("Tokyo Night"), None);
        assert_eq!(ColorTheme::from_str(""), None);
    }

    #[test]
    fn settings_default_to_system_appearance_and_default_theme() {
        assert_eq!(Settings::default().appearance, Appearance::System);
        assert_eq!(Settings::default().color_theme, ColorTheme::Default);
        assert_eq!(Settings::default().notes, NoteSettings::default());
        assert_eq!(Settings::default().notes.folder, "");
        assert_eq!(Settings::default().notes.date_pattern, DEFAULT_DATE_PATTERN);
        assert_eq!(
            Settings::default().notes.font_family,
            DEFAULT_NOTE_FONT_FAMILY
        );
        assert_eq!(Settings::default().notes.font_size, DEFAULT_NOTE_FONT_SIZE);
        assert_eq!(Settings::default().app_font, AppFontSettings::default());
        assert_eq!(Settings::default().app_font.sans, DEFAULT_APP_FONT_SANS);
        assert_eq!(Settings::default().app_font.mono, DEFAULT_APP_FONT_MONO);
        assert_eq!(Settings::default().app_font.size, DEFAULT_APP_FONT_SIZE);
        assert_eq!(Snapshot::default().settings.appearance, Appearance::System);
        assert_eq!(
            Snapshot::default().settings.color_theme,
            ColorTheme::Default
        );
        assert!(Snapshot::default().habits.is_empty());
        assert!(Snapshot::default().todos.is_empty());
    }

    #[test]
    fn habit_toggle_adds_then_removes_a_completion() {
        let mut habit = Habit::new("habit-1", "Read", 1_000);
        assert!(!habit.is_completed(date("2026-07-26")));
        assert!(habit.completions.is_empty());

        assert!(habit.toggle_completion(date("2026-07-26")));
        assert!(habit.is_completed(date("2026-07-26")));
        assert_eq!(habit.completions.len(), 1);

        assert!(!habit.toggle_completion(date("2026-07-26")));
        assert!(!habit.is_completed(date("2026-07-26")));
        assert!(habit.completions.is_empty());
    }

    #[test]
    fn todo_completion_keeps_the_first_timestamp() {
        let mut todo = Todo::new("todo-1", "Ship it", 1_000);
        assert!(!todo.is_complete());
        assert_eq!(todo.completed_at, None);

        assert!(todo.complete(2_000));
        assert!(todo.is_complete());
        assert_eq!(todo.completed_at, Some(2_000));

        assert!(!todo.complete(3_000));
        assert_eq!(todo.completed_at, Some(2_000));

        let done = Todo::completed("todo-2", "Done", 1_000, 2_000);
        assert!(done.is_complete());
        assert_eq!(done.completed_at, Some(2_000));
    }

    #[test]
    fn todo_views_are_sorted_newest_first_with_id_tiebreak() {
        let todos = vec![
            Todo::new("a", "Old open", 10),
            Todo::new("b", "New open", 30),
            Todo::new("c", "Open tie", 30),
            Todo::completed("d", "Done old", 5, 100),
            Todo::completed("e", "Done new", 6, 200),
            Todo::completed("f", "Done tie", 7, 200),
        ];

        let active: Vec<&str> = active_todos(&todos).iter().map(|t| t.id.as_str()).collect();
        assert_eq!(active, ["b", "c", "a"]);

        let done: Vec<&str> = completed_todos(&todos)
            .iter()
            .map(|t| t.id.as_str())
            .collect();
        assert_eq!(done, ["e", "f", "d"]);
    }
}
