//! SQLite persistence for todoist Native.
//!
//! One long-lived [`Store`] owns one [`Connection`]. Every mutation is a small,
//! targeted statement (or a transaction when it spans rows); the whole snapshot is
//! never rewritten. The app keeps its own in-memory [`Snapshot`] and calls these
//! methods pessimistically: write first, then update memory.

use std::collections::{BTreeSet, HashMap};
use std::path::Path;
use std::time::Duration;

use jiff::civil::Date;
use rune::dirs::AppDirs;
use rusqlite::{Connection, TransactionBehavior, params};

use crate::domain::{Appearance, ColorTheme, Habit, Settings, Snapshot, Todo};

/// Reverse-DNS app id; also the folder name under the platform data directory.
pub const APP_ID: &str = "com.todoist.native";
/// Database file name inside the data directory.
pub const DB_FILE: &str = "todoist.sqlite3";

const SCHEMA_VERSION: i64 = 2;

const SCHEMA_V1: &str = "
CREATE TABLE habits (
  id TEXT PRIMARY KEY NOT NULL,
  title TEXT NOT NULL,
  created_at INTEGER NOT NULL
);

CREATE TABLE habit_completions (
  habit_id TEXT NOT NULL REFERENCES habits(id) ON DELETE CASCADE,
  date TEXT NOT NULL, -- local YYYY-MM-DD
  PRIMARY KEY (habit_id, date)
);

CREATE TABLE todos (
  id TEXT PRIMARY KEY NOT NULL,
  title TEXT NOT NULL,
  created_at INTEGER NOT NULL,
  completed_at INTEGER -- NULL = open
);

CREATE TABLE settings (
  id INTEGER PRIMARY KEY CHECK (id = 1),
  appearance TEXT NOT NULL DEFAULT 'system'
    CHECK (appearance IN ('system', 'light', 'dark'))
);

INSERT INTO settings (id, appearance) VALUES (1, 'system');
";

const SCHEMA_V2: &str = "
CREATE TABLE settings_v2 (
  id INTEGER PRIMARY KEY CHECK (id = 1),
  appearance TEXT NOT NULL DEFAULT 'system'
    CHECK (appearance IN ('system', 'light', 'dark')),
  color_theme TEXT NOT NULL DEFAULT 'default'
    CHECK (color_theme IN ('default', 'tokyo-night'))
);

INSERT INTO settings_v2 (id, appearance, color_theme)
  SELECT id, appearance, 'default' FROM settings;
DROP TABLE settings;
ALTER TABLE settings_v2 RENAME TO settings;
";

/// Everything that can go wrong while opening or using the store.
#[derive(Debug, thiserror::Error)]
pub enum StoreError {
    #[error("SQLite error: {0}")]
    Sqlite(#[from] rusqlite::Error),
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
    #[error("database schema version {found} was created by a newer version of todoist")]
    UnsupportedSchema { found: i64 },
    #[error("unknown appearance value {value:?}")]
    InvalidAppearance { value: String },
    #[error("unknown colour theme value {value:?}")]
    InvalidColorTheme { value: String },
    #[error("no data directory is available")]
    NoDataDirectory,
}

/// A handle to the app's SQLite database.
#[derive(Debug)]
pub struct Store {
    conn: Connection,
}

impl Store {
    /// Opens the database at `path`, configures the connection, and migrates it.
    pub fn open(path: impl AsRef<Path>) -> Result<Self, StoreError> {
        Self::from_connection(Connection::open(path)?)
    }

    /// Opens a fresh in-memory database. Intended for tests and headless scenes.
    ///
    /// In-memory databases cannot use WAL; the journal mode stays `memory`.
    pub fn open_in_memory() -> Result<Self, StoreError> {
        Self::from_connection(Connection::open_in_memory()?)
    }

    /// Opens `AppDirs::data()/todoist.sqlite3`, creating the data directory first.
    pub fn open_default() -> Result<Self, StoreError> {
        let dirs = AppDirs::new(APP_ID).ok_or(StoreError::NoDataDirectory)?;
        let data_dir = dirs.data();
        std::fs::create_dir_all(data_dir)?;
        Self::open(data_dir.join(DB_FILE))
    }

    fn from_connection(conn: Connection) -> Result<Self, StoreError> {
        // Configure before migrating: `journal_mode` cannot change inside a
        // transaction and `foreign_keys` is a no-op there.
        conn.busy_timeout(Duration::from_millis(250))?;
        // On an in-memory database this reports "memory"; on a network home it may
        // report "delete". Either way SQLite falls back safely, so the mode is not
        // enforced.
        let _journal_mode: String =
            conn.pragma_update_and_check(None, "journal_mode", "wal", |row| row.get(0))?;
        conn.pragma_update(None, "synchronous", "normal")?;
        conn.pragma_update(None, "foreign_keys", "on")?;

        let mut store = Self { conn };
        store.migrate()?;
        Ok(store)
    }

    /// Brings the database up to [`SCHEMA_VERSION`].
    ///
    /// Each step runs its DDL and `user_version` bump in one `IMMEDIATE`
    /// transaction, so a failure leaves both unchanged. A database created by a
    /// newer version is refused rather than run against old code.
    pub fn migrate(&mut self) -> Result<(), StoreError> {
        let mut version: i64 = self
            .conn
            .pragma_query_value(None, "user_version", |row| row.get(0))?;

        if version > SCHEMA_VERSION {
            return Err(StoreError::UnsupportedSchema { found: version });
        }

        while version < SCHEMA_VERSION {
            let tx = self
                .conn
                .transaction_with_behavior(TransactionBehavior::Immediate)?;
            match version {
                0 => tx.execute_batch(SCHEMA_V1)?,
                1 => tx.execute_batch(SCHEMA_V2)?,
                _ => unreachable!("no migration step for version {version}"),
            }
            tx.pragma_update(None, "user_version", version + 1)?;
            tx.commit()?;
            version += 1;
        }

        Ok(())
    }

    /// Loads all habits (with completions), todos, and settings.
    pub fn load(&self) -> Result<Snapshot, StoreError> {
        Ok(Snapshot {
            habits: self.load_habits()?,
            todos: self.load_todos()?,
            settings: self.load_settings()?,
        })
    }

    fn load_habits(&self) -> Result<Vec<Habit>, StoreError> {
        let mut completions: HashMap<String, BTreeSet<Date>> = HashMap::new();
        {
            let mut stmt = self
                .conn
                .prepare("SELECT habit_id, date FROM habit_completions ORDER BY habit_id, date")?;
            let rows = stmt.query_map([], |row| {
                Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
            })?;
            for row in rows {
                let (habit_id, date) = row?;
                completions
                    .entry(habit_id)
                    .or_default()
                    .insert(parse_date(&date)?);
            }
        }

        let mut stmt = self
            .conn
            .prepare("SELECT id, title, created_at FROM habits ORDER BY created_at DESC, id")?;
        let rows = stmt.query_map([], |row| {
            Ok(Habit {
                id: row.get(0)?,
                title: row.get(1)?,
                created_at: row.get(2)?,
                completions: BTreeSet::new(),
            })
        })?;

        let mut habits = Vec::new();
        for row in rows {
            let mut habit = row?;
            habit.completions = completions.remove(&habit.id).unwrap_or_default();
            habits.push(habit);
        }
        Ok(habits)
    }

    fn load_todos(&self) -> Result<Vec<Todo>, StoreError> {
        let mut stmt = self.conn.prepare(
            "SELECT id, title, created_at, completed_at FROM todos ORDER BY created_at DESC, id",
        )?;
        let rows = stmt.query_map([], |row| {
            Ok(Todo {
                id: row.get(0)?,
                title: row.get(1)?,
                created_at: row.get(2)?,
                completed_at: row.get(3)?,
            })
        })?;
        rows.collect::<Result<Vec<_>, _>>().map_err(Into::into)
    }

    fn load_settings(&self) -> Result<Settings, StoreError> {
        let (appearance_value, color_theme_value): (String, String) = self.conn.query_row(
            "SELECT appearance, color_theme FROM settings WHERE id = 1",
            [],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )?;
        let appearance = match Appearance::from_str(&appearance_value) {
            Some(appearance) => appearance,
            None => {
                return Err(StoreError::InvalidAppearance {
                    value: appearance_value,
                });
            }
        };
        let color_theme = match ColorTheme::from_str(&color_theme_value) {
            Some(color_theme) => color_theme,
            None => {
                return Err(StoreError::InvalidColorTheme {
                    value: color_theme_value,
                });
            }
        };
        Ok(Settings {
            appearance,
            color_theme,
        })
    }

    /// Inserts a habit and all of its completions atomically.
    pub fn create_habit(&mut self, habit: &Habit) -> Result<(), StoreError> {
        self.create_habits(std::slice::from_ref(habit))
    }

    /// Inserts several habits and their completions in one transaction.
    pub fn create_habits(&mut self, habits: &[Habit]) -> Result<(), StoreError> {
        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        {
            let mut habit_stmt =
                tx.prepare("INSERT INTO habits (id, title, created_at) VALUES (?1, ?2, ?3)")?;
            let mut completion_stmt =
                tx.prepare("INSERT INTO habit_completions (habit_id, date) VALUES (?1, ?2)")?;
            for habit in habits {
                habit_stmt.execute(params![habit.id, habit.title, habit.created_at])?;
                for date in &habit.completions {
                    completion_stmt.execute(params![habit.id, date.to_string()])?;
                }
            }
        }
        tx.commit()?;
        Ok(())
    }

    /// Deletes a habit; its completions cascade.
    pub fn delete_habit(&mut self, id: &str) -> Result<(), StoreError> {
        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        tx.execute("DELETE FROM habits WHERE id = ?1", [id])?;
        tx.commit()?;
        Ok(())
    }

    /// Sets one habit completion. Setting an existing completion, or clearing a
    /// missing one, is a no-op.
    pub fn set_habit_completion(
        &mut self,
        habit_id: &str,
        date: Date,
        done: bool,
    ) -> Result<(), StoreError> {
        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        if done {
            tx.execute(
                "INSERT OR IGNORE INTO habit_completions (habit_id, date) VALUES (?1, ?2)",
                params![habit_id, date.to_string()],
            )?;
        } else {
            tx.execute(
                "DELETE FROM habit_completions WHERE habit_id = ?1 AND date = ?2",
                params![habit_id, date.to_string()],
            )?;
        }
        tx.commit()?;
        Ok(())
    }

    /// Inserts a todo in the state it was given.
    pub fn create_todo(&mut self, todo: &Todo) -> Result<(), StoreError> {
        self.create_todos(std::slice::from_ref(todo))
    }

    /// Inserts several todos in one transaction.
    pub fn create_todos(&mut self, todos: &[Todo]) -> Result<(), StoreError> {
        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        {
            let mut stmt = tx.prepare(
                "INSERT INTO todos (id, title, created_at, completed_at) VALUES (?1, ?2, ?3, ?4)",
            )?;
            for todo in todos {
                stmt.execute(params![
                    todo.id,
                    todo.title,
                    todo.created_at,
                    todo.completed_at
                ])?;
            }
        }
        tx.commit()?;
        Ok(())
    }

    /// Marks a todo done at `completed_at`. Already-done todos keep their first
    /// timestamp, and an unknown id is a no-op.
    pub fn complete_todo(&mut self, id: &str, completed_at: i64) -> Result<(), StoreError> {
        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        tx.execute(
            "UPDATE todos SET completed_at = ?1 WHERE id = ?2 AND completed_at IS NULL",
            params![completed_at, id],
        )?;
        tx.commit()?;
        Ok(())
    }

    /// Replaces the persisted appearance choice.
    pub fn set_appearance(&mut self, appearance: Appearance) -> Result<(), StoreError> {
        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        tx.execute(
            "UPDATE settings SET appearance = ?1 WHERE id = 1",
            [appearance.as_str()],
        )?;
        tx.commit()?;
        Ok(())
    }

    /// Replaces the persisted colour theme.
    pub fn set_color_theme(&mut self, color_theme: ColorTheme) -> Result<(), StoreError> {
        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        tx.execute(
            "UPDATE settings SET color_theme = ?1 WHERE id = 1",
            [color_theme.as_str()],
        )?;
        tx.commit()?;
        Ok(())
    }
}

fn parse_date(value: &str) -> Result<Date, StoreError> {
    value.parse().map_err(|err| {
        StoreError::Sqlite(rusqlite::Error::FromSqlConversionFailure(
            0,
            rusqlite::types::Type::Text,
            Box::new(err),
        ))
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::{Appearance, Habit, Todo, active_todos, completed_todos};
    use jiff::civil::Date;
    use rusqlite::Connection;

    fn date(key: &str) -> Date {
        key.parse().expect("a valid date key")
    }

    fn habit(id: &str, title: &str, created_at: i64) -> Habit {
        Habit::new(id, title, created_at)
    }

    fn todo(id: &str, title: &str, created_at: i64) -> Todo {
        Todo::new(id, title, created_at)
    }

    fn user_version(store: &Store) -> i64 {
        store
            .conn
            .pragma_query_value(None, "user_version", |row| row.get(0))
            .unwrap()
    }

    #[test]
    fn fresh_database_migrates_to_the_current_version() {
        let mut store = Store::open_in_memory().unwrap();

        assert_eq!(user_version(&store), 2);
        let tables: i64 = store
            .conn
            .query_row(
                "SELECT COUNT(*) FROM sqlite_master
                 WHERE type = 'table'
                   AND name IN ('habits', 'habit_completions', 'todos', 'settings')",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(tables, 4);

        store.migrate().unwrap();
        assert_eq!(user_version(&store), 2);

        let snapshot = store.load().unwrap();
        assert!(snapshot.habits.is_empty());
        assert!(snapshot.todos.is_empty());
        assert_eq!(snapshot.settings.appearance, Appearance::System);
        assert_eq!(snapshot.settings.color_theme, ColorTheme::Default);
    }

    #[test]
    fn version_one_migrates_and_keeps_the_appearance() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("todoist.sqlite3");
        {
            let conn = Connection::open(&path).unwrap();
            conn.execute_batch(SCHEMA_V1).unwrap();
            conn.pragma_update(None, "user_version", 1).unwrap();
            conn.execute("UPDATE settings SET appearance = 'dark' WHERE id = 1", [])
                .unwrap();
        }

        let store = Store::open(&path).unwrap();
        assert_eq!(user_version(&store), 2);
        assert_eq!(store.load().unwrap().settings.appearance, Appearance::Dark);
    }

    #[test]
    fn newer_schema_is_refused() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("todoist.sqlite3");
        {
            let conn = Connection::open(&path).unwrap();
            conn.pragma_update(None, "user_version", 3).unwrap();
        }

        match Store::open(&path) {
            Err(StoreError::UnsupportedSchema { found }) => assert_eq!(found, 3),
            Err(err) => panic!("expected UnsupportedSchema, got {err:?}"),
            Ok(_) => panic!("expected UnsupportedSchema, but the store opened"),
        }
    }

    #[test]
    fn habits_round_trip_and_delete_cascades_completions() {
        let mut store = Store::open_in_memory().unwrap();
        let read = Habit::with_completions(
            "habit-1",
            "Read",
            1_000,
            [date("2026-07-25"), date("2026-07-26")],
        );

        store.create_habit(&read).unwrap();
        let snapshot = store.load().unwrap();
        assert_eq!(snapshot.habits, vec![read]);

        store.delete_habit("habit-1").unwrap();
        assert!(store.load().unwrap().habits.is_empty());

        let completions: i64 = store
            .conn
            .query_row("SELECT COUNT(*) FROM habit_completions", [], |row| {
                row.get(0)
            })
            .unwrap();
        assert_eq!(completions, 0);
    }

    #[test]
    fn completion_writes_are_idempotent() {
        let mut store = Store::open_in_memory().unwrap();
        store
            .create_habit(&habit("habit-1", "Read", 1_000))
            .unwrap();

        store
            .set_habit_completion("habit-1", date("2026-07-26"), true)
            .unwrap();
        store
            .set_habit_completion("habit-1", date("2026-07-26"), true)
            .unwrap();
        assert_eq!(store.load().unwrap().habits[0].completions.len(), 1);

        store
            .set_habit_completion("habit-1", date("2026-07-26"), false)
            .unwrap();
        store
            .set_habit_completion("habit-1", date("2026-07-26"), false)
            .unwrap();
        assert!(store.load().unwrap().habits[0].completions.is_empty());
    }

    #[test]
    fn todo_completion_is_idempotent() {
        let mut store = Store::open_in_memory().unwrap();
        store.create_todo(&todo("todo-1", "Ship it", 100)).unwrap();

        store.complete_todo("todo-1", 500).unwrap();
        store.complete_todo("todo-1", 900).unwrap();
        assert_eq!(store.load().unwrap().todos[0].completed_at, Some(500));

        store.complete_todo("missing", 1_000).unwrap();
        assert_eq!(store.load().unwrap().todos.len(), 1);
    }

    #[test]
    fn appearance_round_trips() {
        let mut store = Store::open_in_memory().unwrap();
        assert_eq!(
            store.load().unwrap().settings.appearance,
            Appearance::System
        );

        store.set_appearance(Appearance::Dark).unwrap();
        assert_eq!(store.load().unwrap().settings.appearance, Appearance::Dark);

        store.set_appearance(Appearance::Light).unwrap();
        assert_eq!(store.load().unwrap().settings.appearance, Appearance::Light);

        store.set_color_theme(ColorTheme::TokyoNight).unwrap();
        assert_eq!(
            store.load().unwrap().settings.color_theme,
            ColorTheme::TokyoNight
        );

        store.set_color_theme(ColorTheme::Default).unwrap();
        assert_eq!(
            store.load().unwrap().settings.color_theme,
            ColorTheme::Default
        );
    }

    #[test]
    fn unknown_appearance_is_rejected() {
        let store = Store::open_in_memory().unwrap();
        store
            .conn
            .execute_batch(
                "PRAGMA ignore_check_constraints = ON;
                 UPDATE settings SET appearance = 'neon' WHERE id = 1;",
            )
            .unwrap();

        let err = store.load().unwrap_err();
        assert!(
            matches!(err, StoreError::InvalidAppearance { ref value } if value == "neon"),
            "expected InvalidAppearance, got {err:?}"
        );
    }

    #[test]
    fn unknown_color_theme_is_rejected() {
        let store = Store::open_in_memory().unwrap();
        store
            .conn
            .execute_batch(
                "PRAGMA ignore_check_constraints = ON;
                 UPDATE settings SET color_theme = 'neon' WHERE id = 1;",
            )
            .unwrap();

        let err = store.load().unwrap_err();
        assert!(
            matches!(err, StoreError::InvalidColorTheme { ref value } if value == "neon"),
            "expected InvalidColorTheme, got {err:?}"
        );
    }

    #[test]
    fn loaded_habits_are_ordered_newest_first_with_id_tiebreak() {
        let mut store = Store::open_in_memory().unwrap();
        store.create_habit(&habit("b", "Older", 10)).unwrap();
        store.create_habit(&habit("a", "Newest", 20)).unwrap();
        store.create_habit(&habit("c", "Same time", 20)).unwrap();

        let ids: Vec<String> = store
            .load()
            .unwrap()
            .habits
            .into_iter()
            .map(|h| h.id)
            .collect();
        assert_eq!(ids, ["a", "c", "b"]);
    }

    #[test]
    fn loaded_todos_are_ordered_newest_first() {
        let mut store = Store::open_in_memory().unwrap();
        store.create_todo(&todo("a", "Old", 10)).unwrap();
        store.create_todo(&todo("b", "New", 30)).unwrap();
        store.create_todo(&todo("c", "Tie", 30)).unwrap();

        let todos = store.load().unwrap().todos;
        assert_eq!(
            active_todos(&todos)
                .iter()
                .map(|t| t.id.as_str())
                .collect::<Vec<_>>(),
            ["b", "c", "a"]
        );

        store.complete_todo("a", 100).unwrap();
        store.complete_todo("b", 300).unwrap();
        store.complete_todo("c", 300).unwrap();
        let todos = store.load().unwrap().todos;
        assert_eq!(
            completed_todos(&todos)
                .iter()
                .map(|t| t.id.as_str())
                .collect::<Vec<_>>(),
            ["b", "c", "a"]
        );
    }

    #[test]
    fn file_database_uses_wal_and_survives_reopening() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("todoist.sqlite3");

        {
            let mut store = Store::open(&path).unwrap();
            let journal_mode: String = store
                .conn
                .pragma_query_value(None, "journal_mode", |row| row.get(0))
                .unwrap();
            assert_eq!(journal_mode, "wal");

            store
                .create_habit(&Habit::with_completions(
                    "habit-1",
                    "Read",
                    100,
                    [date("2026-07-26")],
                ))
                .unwrap();
            store
                .create_todo(&Todo::completed("todo-1", "Ship it", 200, 300))
                .unwrap();
            store.set_appearance(Appearance::Dark).unwrap();
            store.set_color_theme(ColorTheme::TokyoNight).unwrap();
        }

        let store = Store::open(&path).unwrap();
        let snapshot = store.load().unwrap();
        assert_eq!(snapshot.habits.len(), 1);
        assert_eq!(snapshot.habits[0].title, "Read");
        assert_eq!(snapshot.habits[0].completions, [date("2026-07-26")].into());
        assert_eq!(snapshot.todos.len(), 1);
        assert_eq!(snapshot.todos[0].completed_at, Some(300));
        assert_eq!(snapshot.settings.appearance, Appearance::Dark);
        assert_eq!(snapshot.settings.color_theme, ColorTheme::TokyoNight);
    }
}
