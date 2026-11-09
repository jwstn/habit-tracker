//! todoist Native: the Rune desktop app.
//!
//! `cargo run` opens the window. `cargo run -- --snap app.png` renders it headlessly,
//! `cargo run -- --tree tree.json` dumps the element/accessibility tree, and `--scene NAME`
//! selects one of the named states below.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::path::PathBuf;

use jiff::Span;
use jiff::civil::Date;
use rune::{AppSpec, KeyEvent, TextEdit, Tx};

use rune_native_app::app::{
    self, AppState, Clock, Msg, NoteEditor, Route, SettingsSection, update,
};
use rune_native_app::domain::{Appearance, ColorTheme, Habit, Todo};
use rune_native_app::notes::NoteMeta;
use rune_native_app::palette::PaletteMode;
use rune_native_app::store::Store;
use rune_native_app::update::{Artifact, InstallKind, Release, UpdateState};
use rune_native_app::{date, hotkeys, ui};

/// Reads the persisted App font and Note editor families before the window's
/// fonts are registered.
fn startup_fonts() -> rune_native_app::fonts::StartupFonts {
    let settings = Store::open_default()
        .and_then(|store| store.load_settings())
        .unwrap_or_default();
    rune_native_app::fonts::StartupFonts::new(
        &settings.app_font.sans,
        &settings.app_font.mono,
        &settings.notes.font_family,
    )
}

/// Opens the real database, falling back to memory with a visible banner if it cannot.
fn init() -> AppState {
    let today = date::today_local();
    match Store::open_default() {
        Ok(store) => app::init(store, today, Clock::System),
        Err(err) => {
            let store = Store::open_in_memory().expect("an in-memory SQLite database");
            let mut state = app::init(store, today, Clock::System);
            state.storage_error = Some(format!("Could not open the data file: {err}"));
            state
        }
    }
}

/// Refreshes "today" at local midnight and re-arms the next wake.
fn poll(s: &mut AppState, _clock: f64, tx: &mut Tx) -> bool {
    let now = s.now_ms();
    let mut changed = false;

    if let Some(key) = s.pending_reveal.take() {
        tx.scroll_center(key);
        changed = true;
    }

    changed |= s.poll_note_timers(tx);

    if s.next_midnight_ms.is_some_and(|next| now >= next) {
        changed |= s.refresh_today();
        update(s, Msg::ArmMidnight(None));
    }

    if s.next_midnight_ms.is_none()
        && let Some(delay) = s.arm_midnight()
    {
        tx.wake_after(delay);
    }

    changed | s.poll_updates(tx)
}

/// Starts the updater worker. It wakes the event loop when it has a result.
fn setup(s: &mut AppState, waker: rune::Waker) {
    s.start_updater(waker);
}

/// Writes any pending note edit before the window goes away.
fn on_close(s: &mut AppState, _tx: &mut Tx) {
    s.flush_note();
}

/// Global hotkeys. The palette, Settings and keyboard shortcuts dialogs handle Escape themselves.
fn on_key(s: &mut AppState, event: &KeyEvent, _tx: &mut Tx) -> bool {
    if s.focus_mode && event.key == rune::Key::Escape {
        update(s, Msg::ExitFocusMode);
        return true;
    }
    if s.palette.open && s.palette.mode.is_bulk() {
        match hotkeys::bulk_enter(event) {
            hotkeys::BulkEnter::Follow => {
                update(s, Msg::SubmitBulk { follow: true });
                return true;
            }
            hotkeys::BulkEnter::Save => {
                update(s, Msg::SubmitBulk { follow: false });
                return true;
            }
            _ => {}
        }
    }
    if event.is_command('k') {
        update(s, Msg::TogglePalette);
        return true;
    }
    if event.is_command('1') {
        update(s, Msg::Navigate(Route::Habits));
        return true;
    }
    if event.is_command('2') {
        update(s, Msg::Navigate(Route::Todos));
        return true;
    }
    if event.is_command('3') {
        update(s, Msg::Navigate(Route::Done));
        return true;
    }
    if event.is_command('4') {
        update(s, Msg::Navigate(Route::Notes));
        return true;
    }
    if event.is_command('n') {
        update(s, Msg::BulkAddForRoute);
        return true;
    }
    if event.is_command(',') {
        update(s, Msg::OpenSettings);
        return true;
    }
    false
}

// ---------------------------------------------------------------------------
// Snapshot scenes
// ---------------------------------------------------------------------------

fn snapshot_today() -> Date {
    "2026-11-06"
        .parse()
        .expect("the fixed snapshot date is valid")
}

fn days_before(today: Date, days: i64) -> Date {
    today
        .checked_sub(Span::new().days(days))
        .expect("a date within jiff's range")
}

fn completions(today: Date, max_offset: i64, rule: impl Fn(i64) -> bool) -> Vec<Date> {
    (0..=max_offset)
        .filter(|offset| rule(*offset))
        .map(|offset| days_before(today, offset))
        .collect()
}

fn noon_ms(date: Date) -> i64 {
    date.to_zoned(jiff::tz::TimeZone::system())
        .expect("a valid local date")
        .timestamp()
        .as_millisecond()
        + 12 * 60 * 60 * 1_000
}

fn populate(s: &mut AppState) {
    let today = snapshot_today();
    s.today = today;
    s.route = Route::Habits;
    s.settings_open = false;
    s.settings.appearance = Appearance::System;
    s.settings.color_theme = ColorTheme::Default;
    s.settings.app_font = Default::default();
    s.settings.notes = Default::default();
    s.notes_folder_input.text.clear();
    s.notes_pattern_input.text = s.settings.notes.date_pattern.clone();
    s.notes_font_size_input.text = s.settings.notes.font_size.to_string();
    s.app_font_size_input.text = s.settings.app_font.size.to_string();
    s.notes.clear();
    s.note_editor = None;
    s.notes_error = None;
    s.focus_mode = false;
    s.settings_section = SettingsSection::General;
    s.habits = vec![
        Habit::with_completions(
            "habit-read",
            "Read 20 pages",
            1_700_000_000_000,
            completions(today, 104, |offset| offset == 0 || (offset * 5 + 1) % 7 < 4),
        ),
        Habit::with_completions(
            "habit-walk",
            "Morning walk",
            1_700_000_001_000,
            completions(today, 78, |offset| (offset * 3 + 2) % 5 < 3),
        ),
        Habit::with_completions(
            "habit-meditate",
            "Meditate",
            1_700_000_002_000,
            completions(today, 54, |offset| (offset * 2 + 1) % 6 < 3),
        ),
    ];
    s.todos = vec![
        Todo::new("todo-passport", "Renew passport", 3_000),
        Todo::new("todo-goals", "Draft Q4 goals", 2_000),
        Todo::new("todo-cleaning", "Pick up dry cleaning", 1_000),
        Todo::completed(
            "todo-dentist",
            "Book dentist appointment",
            900,
            noon_ms(days_before(today, 2)),
        ),
        Todo::completed(
            "todo-tax",
            "Send tax receipts to Priya",
            800,
            noon_ms(days_before(today, 7)),
        ),
    ];
}

fn scene_populated(s: &mut AppState) {
    populate(s);
}

fn scene_empty(s: &mut AppState) {
    s.today = snapshot_today();
    s.route = Route::Habits;
    s.settings_open = false;
    s.settings.appearance = Appearance::System;
    s.habits.clear();
    s.todos.clear();
}

fn scene_todos(s: &mut AppState) {
    populate(s);
    s.route = Route::Todos;
}

fn scene_done(s: &mut AppState) {
    populate(s);
    s.route = Route::Done;
}

fn scene_settings(s: &mut AppState) {
    populate(s);
    s.settings_open = true;
}

fn scene_settings_editor(s: &mut AppState) {
    populate(s);
    s.settings_open = true;
    s.settings_section = SettingsSection::Editor;
    s.notes = sample_notes();
    s.settings.notes.folder = "/home/you/Notes".into();
    s.notes_folder_input.text = s.settings.notes.folder.clone();
    s.notes_pattern_input.text = s.settings.notes.date_pattern.clone();
    s.notes_font_size_input.text = s.settings.notes.font_size.to_string();
}

fn scene_settings_help(s: &mut AppState) {
    populate(s);
    s.settings_open = true;
    s.settings_section = SettingsSection::Help;
}

fn scene_settings_font_picker(s: &mut AppState) {
    scene_settings_editor(s);
    s.note_font_combo.open = true;
    s.note_font_combo.search.focused = true;
    s.note_font_combo.active = Some("IBM Plex Mono".into());
}

fn scene_settings_app_font_picker(s: &mut AppState) {
    scene_settings(s);
    s.app_font_sans_combo.open = true;
    s.app_font_sans_combo.search.focused = true;
    s.app_font_sans_combo.active = Some("IBM Plex Mono".into());
}

fn scene_settings_app_font_large(s: &mut AppState) {
    scene_settings(s);
    s.settings.app_font.size = 16;
    s.app_font_size_input.text = "16".into();
}

fn scene_empty_todos(s: &mut AppState) {
    populate(s);
    s.route = Route::Todos;
    s.todos.clear();
}

fn scene_empty_done(s: &mut AppState) {
    populate(s);
    s.route = Route::Done;
    s.todos.clear();
}

fn scene_light(s: &mut AppState) {
    populate(s);
    s.settings.appearance = Appearance::Light;
}

fn scene_dark(s: &mut AppState) {
    populate(s);
    s.settings.appearance = Appearance::Dark;
}

fn scene_tokyo_night(s: &mut AppState) {
    populate(s);
    s.settings.appearance = Appearance::Dark;
    s.settings.color_theme = ColorTheme::TokyoNight;
}

fn scene_tokyo_night_light(s: &mut AppState) {
    populate(s);
    s.settings.appearance = Appearance::Light;
    s.settings.color_theme = ColorTheme::TokyoNight;
}

fn scene_tokyo_night_settings(s: &mut AppState) {
    populate(s);
    s.settings.appearance = Appearance::Dark;
    s.settings.color_theme = ColorTheme::TokyoNight;
    s.settings_open = true;
}

fn scene_palette(s: &mut AppState) {
    populate(s);
    s.palette.open_commands();
}

fn scene_palette_bulk(s: &mut AppState) {
    populate(s);
    s.palette.open_bulk(PaletteMode::BulkTodos);
    s.palette.bulk_rows[0].text = "Renew passport".into();
}

fn scene_palette_search(s: &mut AppState) {
    populate(s);
    s.palette.open_commands();
    s.palette.enter_search(PaletteMode::SearchHabits);
    s.palette.query.text = "rea".into();
}

fn scene_hotkeys(s: &mut AppState) {
    populate(s);
    s.hotkeys_open = true;
}

fn sample_notes() -> Vec<NoteMeta> {
    vec![
        NoteMeta {
            path: PathBuf::from("/home/you/Notes/morning-pages.md"),
            title: "Morning pages".into(),
            headline: "Morning pages".into(),
            date_line: "2026-11-06".into(),
            body: "A quiet start.\n\nThe focus mode is a nice place to write.".into(),
            modified_ms: 2_000,
        },
        NoteMeta {
            path: PathBuf::from("/home/you/Notes/reading-log.md"),
            title: "Reading log".into(),
            headline: "Reading log".into(),
            date_line: "2026-11-05".into(),
            body: "Finished chapter four.".into(),
            modified_ms: 1_000,
        },
        NoteMeta {
            path: PathBuf::from("/home/you/Notes/untitled.md"),
            title: "untitled".into(),
            headline: String::new(),
            date_line: "2026-11-04".into(),
            body: "Loose thoughts.".into(),
            modified_ms: 500,
        },
    ]
}

fn sample_note_editor() -> NoteEditor {
    let mut body = TextEdit::new(
        "A quiet start.\n\nThe focus mode is a nice place to write.\n\n- [x] Markdown source\n- [ ] Center the column",
    );
    body.focused = true;
    NoteEditor {
        path: PathBuf::from("/home/you/Notes/morning-pages.md"),
        date_line: "2026-11-06".into(),
        headline: TextEdit::new("Morning pages"),
        body,
        dirty: false,
    }
}

fn scene_notes(s: &mut AppState) {
    populate(s);
    s.route = Route::Notes;
    s.settings.notes.folder = "/home/you/Notes".into();
    s.notes = sample_notes();
}

fn scene_note_editor(s: &mut AppState) {
    scene_notes(s);
    s.note_editor = Some(sample_note_editor());
}

fn scene_note_focus(s: &mut AppState) {
    scene_note_editor(s);
    s.focus_mode = true;
    s.focus_chrome_visible = true;
}

fn scene_note_focus_center(s: &mut AppState) {
    scene_note_focus(s);
    s.settings.notes.center_in_focus = true;
}

fn sample_release() -> Release {
    Release {
        version: "0.2.0".parse().expect("a valid snapshot version"),
        pub_date: Some("2026-11-06T18:00:00Z".into()),
        notes: Some("Fix habit graph rollover; add a Settings update check.".into()),
        notes_url: Some("https://todoist.app/releases/0.2.0".into()),
        mandatory: false,
        artifact: Artifact {
            url: "https://releases.todoist.app/0.2.0/todoist-0.2.0-x86_64.AppImage".into(),
            signature: Some("untrusted comment: snapshot\n".into()),
            sha256: "0".repeat(64),
            size: 24_576_000,
            install: InstallKind::AppImage,
        },
    }
}

fn scene_update_available(s: &mut AppState) {
    populate(s);
    s.update = UpdateState::Available {
        release: sample_release(),
        manual: true,
    };
}

fn scene_update_downloading(s: &mut AppState) {
    populate(s);
    s.update = UpdateState::Downloading {
        release: sample_release(),
        downloaded: 9_400_000,
        total: 24_576_000,
    };
}

fn scene_update_settings(s: &mut AppState) {
    populate(s);
    s.settings_open = true;
    s.settings_section = SettingsSection::Help;
    s.update = UpdateState::Checking { manual: true };
}

type Scene = (&'static str, fn(&mut AppState));

const SCENES: &[Scene] = &[
    ("populated", scene_populated),
    ("empty", scene_empty),
    ("todos", scene_todos),
    ("done", scene_done),
    ("settings", scene_settings),
    ("settings-editor", scene_settings_editor),
    ("settings-font-picker", scene_settings_font_picker),
    ("settings-app-font-picker", scene_settings_app_font_picker),
    ("settings-app-font-large", scene_settings_app_font_large),
    ("settings-help", scene_settings_help),
    ("empty-todos", scene_empty_todos),
    ("empty-done", scene_empty_done),
    ("light", scene_light),
    ("dark", scene_dark),
    ("tokyo-night", scene_tokyo_night),
    ("tokyo-night-light", scene_tokyo_night_light),
    ("tokyo-night-settings", scene_tokyo_night_settings),
    ("notes", scene_notes),
    ("note-editor", scene_note_editor),
    ("note-focus", scene_note_focus),
    ("note-focus-center", scene_note_focus_center),
    ("palette", scene_palette),
    ("palette-bulk", scene_palette_bulk),
    ("palette-search", scene_palette_search),
    ("hotkeys", scene_hotkeys),
    ("update-available", scene_update_available),
    ("update-downloading", scene_update_downloading),
    ("update-settings", scene_update_settings),
];

fn main() {
    rune::set_app_id(rune_native_app::store::APP_ID);
    let startup = startup_fonts();
    let app_fonts = rune_native_app::fonts::app_fonts(&startup);
    rune::App::new(AppSpec {
        title: "todoist",
        size: (960.0, 680.0),
        scenes: SCENES,
        fonts: app_fonts,
        families: (
            rune_native_app::fonts::intern(&startup.sans),
            rune_native_app::fonts::intern(&startup.mono),
        ),
        setup: Some(setup),
        poll: Some(poll),
        on_key: Some(on_key),
        ..AppSpec::new("todoist", (960.0, 680.0), init, ui::view)
    })
    .on_close(on_close)
    .run();
}

#[cfg(test)]
mod tests {
    use super::*;
    use rune::{Env, Key, KeyEvent, Mods, Runtime};
    use serde_json::Value;

    use rune_native_app::domain::MAX_APP_FONT_SIZE;
    use rune_native_app::palette::PaletteMode;
    use rune_native_app::theme;

    fn date(key: &str) -> Date {
        key.parse().expect("a valid date key")
    }

    fn base() -> AppState {
        app::init(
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
        app::init(store, date("2026-07-26"), Clock::Fixed(1_000))
    }

    fn state_with_todo() -> AppState {
        let mut store = Store::open_in_memory().unwrap();
        store
            .create_todo(&Todo::new("todo-1", "Ship it", 10))
            .unwrap();
        app::init(store, date("2026-07-26"), Clock::Fixed(1_000))
    }

    fn runtime(state: AppState) -> Runtime<AppState> {
        let mut rt = Runtime::new(state, ui::view, (960.0, 680.0), Env::new(false, 1.0));
        // Match the window's AppSpec.families, which Runtime::new does not read.
        rt.set_font_families(
            rune_native_app::fonts::SANS,
            rune_native_app::fonts::MONO,
        );
        rt.poll = Some(poll);
        rt.on_key = Some(on_key);
        rt.frame(0.0);
        rt.settle_all();
        rt.frame(0.0);
        rt
    }

    fn settle(rt: &mut Runtime<AppState>) {
        for _ in 0..40 {
            rt.frame(1.0 / 60.0);
        }
    }

    fn click(rt: &mut Runtime<AppState>, key: &str) {
        let (x, y) = rt.find(key).unwrap_or_else(|| panic!("no element {key:?}"));
        rt.pointer_move(x, y);
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        rt.frame(0.0);
    }

    fn type_into(rt: &mut Runtime<AppState>, key: &str, text: &str) {
        click(rt, key);
        for ch in text.chars() {
            rt.key(KeyEvent {
                key: Key::Text(ch.to_string()),
                mods: Mods::default(),
            });
            rt.frame(0.0);
        }
    }

    fn type_focused(rt: &mut Runtime<AppState>, text: &str) {
        for ch in text.chars() {
            rt.key(KeyEvent {
                key: Key::Text(ch.to_string()),
                mods: Mods::default(),
            });
            rt.frame(0.0);
        }
    }

    fn walk<'a>(v: &'a Value, f: &mut impl FnMut(&'a Value)) {
        f(v);
        for child in v["children"].as_array().into_iter().flatten() {
            walk(child, f);
        }
    }

    fn find_key<'a>(v: &'a Value, key: &str) -> Option<&'a Value> {
        if v["key"] == key {
            return Some(v);
        }
        v["children"]
            .as_array()?
            .iter()
            .find_map(|child| find_key(child, key))
    }

    fn find_role_name<'a>(v: &'a Value, role: &str, name: &str) -> Option<&'a Value> {
        if v["role"] == role && v["name"] == name {
            return Some(v);
        }
        v["children"]
            .as_array()?
            .iter()
            .find_map(|child| find_role_name(child, role, name))
    }

    fn find_text<'a>(v: &'a Value, text: &str) -> Option<&'a Value> {
        if v["name"] == text {
            return Some(v);
        }
        v["children"]
            .as_array()?
            .iter()
            .find_map(|child| find_text(child, text))
    }

    fn states(v: &Value) -> Vec<&str> {
        v["states"].as_array().map_or(Vec::new(), |states| {
            states.iter().filter_map(Value::as_str).collect()
        })
    }

    fn root_fill(rt: &Runtime<AppState>) -> rune::Color {
        rt.elements()
            .into_iter()
            .find(|element| element.key.as_deref() == Some("app-root"))
            .expect("the app root")
            .fill
    }

    #[test]
    fn navigation_switches_views_and_keeps_live_counts() {
        let mut rt = runtime(state_with_habit(&[]));

        let tree = rt.accessibility_json();
        assert!(find_role_name(&tree, "heading", "Habits").is_some());
        assert!(find_role_name(&tree, "list-item", "Habits").is_some());
        assert!(find_role_name(&tree, "list-item", "Todos").is_some());
        assert!(find_role_name(&tree, "list-item", "Done").is_some());
        // The page subtitle is the polite live region; counts change on add/delete.
        assert!(find_text(&tree, "July 26, 2026 · 1 habits · 0 completions").is_some());

        click(&mut rt, "nav-todos");
        assert_eq!(rt.state.route, Route::Todos);
        click(&mut rt, "nav-done");
        assert_eq!(rt.state.route, Route::Done);
        click(&mut rt, "nav-habits");
        assert_eq!(rt.state.route, Route::Habits);
    }

    #[test]
    fn adding_a_habit_and_a_todo_updates_the_lists() {
        let mut rt = runtime(base());

        type_into(&mut rt, "new-habit/value/input", "Drink water");
        click(&mut rt, "add-habit");
        assert_eq!(rt.state.habits.len(), 1);
        assert_eq!(rt.state.habits[0].title, "Drink water");
        assert!(rt.state.habit_input.text.is_empty());

        click(&mut rt, "nav-todos");
        settle(&mut rt);
        type_into(&mut rt, "new-todo/value/input", "Ship it");
        click(&mut rt, "add-todo");
        assert_eq!(rt.state.todos.len(), 1);
        assert_eq!(rt.state.todos[0].title, "Ship it");
        assert!(rt.state.todo_input.text.is_empty());
    }

    #[test]
    fn clicking_today_toggles_the_day_and_delete_removes_the_habit() {
        let mut rt = runtime(state_with_habit(&[]));
        assert!(
            find_role_name(&rt.accessibility_json(), "button", "Delete Read").is_some(),
            "the delete action names the habit"
        );

        let today_cell = "habit-habit-1/graph-wrap/graph-row/graph-grid/day-2026-07-26";
        click(&mut rt, today_cell);
        assert!(rt.state.habits[0].is_completed(date("2026-07-26")));
        assert!(
            find_role_name(
                &rt.accessibility_json(),
                "check-box",
                "2026-07-26, completed"
            )
            .is_some()
        );

        click(&mut rt, today_cell);
        assert!(!rt.state.habits[0].is_completed(date("2026-07-26")));

        // Future cells are inert and cannot take focus.
        let future = rt
            .elements()
            .into_iter()
            .find(|element| {
                element.key.as_deref() == Some("day-2026-07-27")
                    && element.path.contains("habit-habit-1")
            })
            .expect("the future cell");
        assert!(future.inert);
        assert!(!future.focusable);
        assert!(
            find_role_name(
                &rt.accessibility_json(),
                "check-box",
                "2026-07-27, not completed"
            )
            .is_none(),
            "future days are not exposed as toggles"
        );

        let (x, y) = rt.find("habit-habit-1").expect("the habit card");
        rt.pointer_move(x, y);
        rt.frame(0.0);
        click(&mut rt, "delete-habit-habit-1");
        assert!(rt.state.habits.is_empty());
    }

    #[test]
    fn completing_a_todo_moves_it_to_done() {
        let mut rt = runtime(state_with_todo());

        click(&mut rt, "nav-todos");
        settle(&mut rt);
        assert!(
            find_role_name(
                &rt.accessibility_json(),
                "check-box",
                "Mark Ship it complete"
            )
            .is_some(),
            "the todo box is the completion control"
        );
        click(&mut rt, "complete-todo-todo-1");
        assert!(rt.state.todos[0].is_complete());

        click(&mut rt, "nav-done");
        settle(&mut rt);
        let tree = rt.accessibility_json();
        assert!(find_key(&tree, "done-todo-1").is_some());
        assert!(find_text(&tree, "Ship it").is_some());
    }

    #[test]
    fn todo_remove_appears_on_hover_and_deletes() {
        let mut rt = runtime(state_with_todo());
        click(&mut rt, "nav-todos");
        settle(&mut rt);

        let remove = |rt: &Runtime<AppState>| {
            rt.elements()
                .into_iter()
                .find(|element| element.key.as_deref() == Some("remove-todo-todo-1"))
                .expect("the todo remove action")
        };
        assert_eq!(remove(&rt).opacity, 0.0);

        let (x, y) = rt.find("todo-todo-1").expect("the todo row");
        rt.pointer_move(x, y);
        settle(&mut rt);
        assert!(remove(&rt).opacity > 0.5);

        click(&mut rt, "remove-todo-todo-1");
        settle(&mut rt);
        assert!(rt.state.todos.is_empty());
    }

    #[test]
    fn enter_removes_a_todo_when_remove_has_focus() {
        let mut rt = runtime(state_with_todo());
        click(&mut rt, "nav-todos");
        settle(&mut rt);

        let mut focused = None;
        for _ in 0..12 {
            rt.key(KeyEvent {
                key: Key::Tab,
                mods: Mods::default(),
            });
            rt.frame(0.0);
            focused = rt
                .elements()
                .into_iter()
                .find(|element| element.focused)
                .and_then(|element| element.key);
            if focused.as_deref() == Some("remove-todo-todo-1") {
                break;
            }
        }
        assert_eq!(focused.as_deref(), Some("remove-todo-todo-1"));

        rt.key(KeyEvent {
            key: Key::Enter,
            mods: Mods::default(),
        });
        settle(&mut rt);

        assert!(rt.state.todos.is_empty());
    }

    #[test]
    fn enter_removes_a_bulk_row_when_remove_has_focus() {
        let mut rt = runtime(base());
        rt.key(KeyEvent {
            key: Key::Command('n'),
            mods: Mods::default(),
        });
        settle(&mut rt);
        click(&mut rt, "bulk-add-row");
        settle(&mut rt);
        type_into(&mut rt, "bulk-row-1", "Walk");

        rt.key(KeyEvent {
            key: Key::Tab,
            mods: Mods::default(),
        });
        rt.frame(0.0);
        rt.key(KeyEvent {
            key: Key::Enter,
            mods: Mods::default(),
        });
        settle(&mut rt);

        assert_eq!(rt.state.palette.bulk_rows.len(), 1);
        assert!(rt.state.palette.bulk_rows[0].focused);
    }

    #[test]
    fn settings_applies_appearance_live_and_escape_restores_focus() {
        let mut rt = runtime(base());

        click(&mut rt, "nav-settings");
        settle(&mut rt);
        assert!(rt.state.settings_open);

        let tree = rt.accessibility_json();
        let dialog = find_key(&tree, "settings-dialog").expect("the dialog");
        assert_eq!(dialog["role"], "dialog");
        assert_eq!(dialog["name"], "Settings");
        assert!(states(dialog).contains(&"modal"));
        assert!(
            find_key(&tree, "nav-habits").is_none(),
            "the background leaves the accessibility tree"
        );

        click(&mut rt, "appearance-picker/segment1");
        settle(&mut rt);
        assert_eq!(rt.state.settings.appearance, Appearance::Light);
        assert_eq!(
            root_fill(&rt),
            theme::tokens(Appearance::Light, false, ColorTheme::Default).bg
        );

        click(&mut rt, "appearance-picker/segment2");
        settle(&mut rt);
        assert_eq!(rt.state.settings.appearance, Appearance::Dark);
        assert_eq!(
            root_fill(&rt),
            theme::tokens(Appearance::Dark, true, ColorTheme::Default).bg
        );

        click(&mut rt, "color-theme-picker/segment1");
        settle(&mut rt);
        assert_eq!(rt.state.settings.color_theme, ColorTheme::TokyoNight);
        assert_eq!(
            root_fill(&rt),
            theme::tokens(Appearance::Dark, true, ColorTheme::TokyoNight).bg
        );

        rt.key(KeyEvent {
            key: Key::Escape,
            mods: Mods::default(),
        });
        settle(&mut rt);
        assert!(!rt.state.settings_open);
        assert!(
            rt.elements()
                .iter()
                .any(|element| element.focused && element.key.as_deref() == Some("nav-settings")),
            "focus returns to the opener"
        );
    }

    #[test]
    fn command_comma_opens_settings() {
        let mut rt = runtime(base());

        rt.key(KeyEvent {
            key: Key::Command(','),
            mods: Mods::default(),
        });
        settle(&mut rt);

        assert!(rt.state.settings_open);
    }

    #[test]
    fn accessibility_tree_has_the_composer_and_exact_empty_copy() {
        let rt = runtime(base());
        let tree = rt.accessibility_json();

        assert!(find_key(&tree, "new-habit").is_some());
        let field = find_role_name(&tree, "text-input", "New habit").expect("the habit composer");
        assert_eq!(field["placeholder"], "e.g. Drink 2L of water");
        assert!(find_key(&tree, "habits-empty").is_some());
        assert!(find_text(&tree, "No habits yet. Add your first one above.").is_some());

        let mut placeholder = false;
        walk(&tree, &mut |node| {
            if node["placeholder"] == "e.g. Drink 2L of water" {
                placeholder = true;
            }
        });
        assert!(placeholder, "the habit placeholder is exposed");
    }

    #[test]
    fn an_available_update_renders_a_non_modal_banner() {
        let mut state = base();
        state.update = UpdateState::Available {
            release: sample_release(),
            manual: true,
        };

        let rt = runtime(state);
        let tree = rt.accessibility_json();

        assert!(find_key(&tree, "update-banner").is_some());
        assert!(find_text(&tree, "Update available").is_some());
        assert!(find_role_name(&tree, "button", "Download").is_some());
        assert!(find_role_name(&tree, "button", "Later").is_some());
        assert!(
            find_key(&tree, "settings-dialog").is_none(),
            "the banner is not a modal"
        );
    }

    #[test]
    fn settings_shows_the_checking_state_and_current_version() {
        let mut state = base();
        state.settings_open = true;
        state.settings_section = SettingsSection::Help;
        state.update = UpdateState::Checking { manual: true };

        let rt = runtime(state);
        let tree = rt.accessibility_json();

        assert!(find_key(&tree, "settings-updates").is_some());
        assert!(find_key(&tree, "check-for-updates").is_some());
        assert!(find_text(&tree, "Checking for updates…").is_some());
        assert!(
            find_text(
                &tree,
                &format!("todoist Native {}", env!("CARGO_PKG_VERSION"))
            )
            .is_some()
        );
    }

    #[test]
    fn a_store_error_shows_the_banner() {
        let mut state = base();
        state.error = Some("the disk is full".into());

        let rt = runtime(state);
        let tree = rt.accessibility_json();

        assert!(find_key(&tree, "error-banner").is_some());
        assert!(find_text(&tree, "the disk is full").is_some());
    }

    #[test]
    fn a_storage_error_and_a_write_error_get_distinct_banners() {
        let mut state = base();
        state.storage_error = Some("the data directory is unavailable".into());
        state.error = Some("the disk is full".into());

        let rt = runtime(state);
        let tree = rt.accessibility_json();

        assert!(find_key(&tree, "storage-error-banner").is_some());
        assert!(find_key(&tree, "error-banner").is_some());
        assert!(find_text(&tree, "the data directory is unavailable").is_some());
        assert!(find_text(&tree, "the disk is full").is_some());
    }

    #[test]
    fn poll_refreshes_today_after_the_armed_midnight() {
        let now = 1_793_966_400_000; // 2026-11-06T00:00:00Z
        let today = date::local_date_at(now).unwrap();
        let yesterday = today.checked_sub(Span::new().days(1)).unwrap();
        let mut state = app::init(
            Store::open_in_memory().unwrap(),
            yesterday,
            Clock::Fixed(now),
        );
        state.next_midnight_ms = Some(now - 1);

        let mut rt = Runtime::new(state, ui::view, (960.0, 680.0), Env::new(false, 1.0));
        rt.poll = Some(poll);
        rt.frame(0.0);

        assert_eq!(rt.state.today, today);
        assert!(rt.state.next_midnight_ms.is_some_and(|next| next > now));
    }

    #[test]
    fn empty_states_use_the_ticket_copy() {
        let mut rt = runtime(base());
        click(&mut rt, "nav-todos");
        settle(&mut rt);
        assert!(find_text(&rt.accessibility_json(), "No open todos. Add one above.").is_some());

        click(&mut rt, "nav-done");
        settle(&mut rt);
        assert!(find_text(&rt.accessibility_json(), "Nothing completed yet.").is_some());
    }

    #[test]
    fn command_k_opens_the_palette_and_escape_closes_it() {
        let mut rt = runtime(base());
        rt.key(KeyEvent {
            key: Key::Command('k'),
            mods: Mods::default(),
        });
        settle(&mut rt);

        assert!(rt.state.palette.open);
        let tree = rt.accessibility_json();
        assert!(find_key(&tree, "palette-dialog").is_some());
        assert!(find_key(&tree, "palette-input").is_some());
        assert!(find_role_name(&tree, "list-box", "Commands").is_some());
        assert!(find_role_name(&tree, "group", "Navigation").is_some());
        assert!(
            find_key(&tree, "nav-habits").is_none(),
            "the background leaves the accessibility tree"
        );

        rt.key(KeyEvent {
            key: Key::Escape,
            mods: Mods::default(),
        });
        settle(&mut rt);
        assert!(!rt.state.palette.open);
    }

    #[test]
    fn palette_arrows_and_enter_navigate() {
        let mut rt = runtime(base());
        rt.key(KeyEvent {
            key: Key::Command('k'),
            mods: Mods::default(),
        });
        settle(&mut rt);

        rt.key(KeyEvent {
            key: Key::Down,
            mods: Mods::default(),
        });
        rt.key(KeyEvent {
            key: Key::Down,
            mods: Mods::default(),
        });
        settle(&mut rt);
        rt.key(KeyEvent {
            key: Key::Enter,
            mods: Mods::default(),
        });
        settle(&mut rt);

        assert_eq!(rt.state.route, Route::Done);
        assert!(!rt.state.palette.open);
    }

    #[test]
    fn command_1_2_3_switch_views() {
        let mut rt = runtime(base());
        for (key, route) in [
            ('2', Route::Todos),
            ('3', Route::Done),
            ('1', Route::Habits),
        ] {
            rt.key(KeyEvent {
                key: Key::Command(key),
                mods: Mods::default(),
            });
            settle(&mut rt);
            assert_eq!(rt.state.route, route);
        }
    }

    #[test]
    fn command_n_opens_bulk_and_ctrl_enter_closes() {
        let mut rt = runtime(base());
        rt.key(KeyEvent {
            key: Key::Command('n'),
            mods: Mods::default(),
        });
        settle(&mut rt);
        assert!(rt.state.palette.open);
        assert_eq!(rt.state.palette.mode, PaletteMode::BulkHabits);
        assert_eq!(rt.state.palette.bulk_rows.len(), 1);
        assert!(rt.state.palette.bulk_rows[0].focused);

        type_into(&mut rt, "bulk-row-0", "Read");
        rt.key(KeyEvent {
            key: Key::Enter,
            mods: Mods::default(),
        });
        rt.frame(0.0);
        assert_eq!(rt.state.palette.bulk_rows.len(), 2);
        assert!(rt.state.palette.bulk_rows[1].focused);
        type_focused(&mut rt, "Walk");
        rt.key(KeyEvent {
            key: Key::Enter,
            mods: Mods {
                ctrl: true,
                ..Mods::default()
            },
        });
        settle(&mut rt);

        assert_eq!(rt.state.habits.len(), 2);
        assert!(!rt.state.palette.open);
    }

    #[test]
    fn ctrl_enter_closes_while_a_bulk_button_has_focus() {
        let mut rt = runtime(base());
        rt.key(KeyEvent {
            key: Key::Command('n'),
            mods: Mods::default(),
        });
        settle(&mut rt);
        type_into(&mut rt, "bulk-row-0", "Read");
        click(&mut rt, "bulk-add-row");
        settle(&mut rt);

        rt.key(KeyEvent {
            key: Key::Enter,
            mods: Mods {
                ctrl: true,
                ..Mods::default()
            },
        });
        settle(&mut rt);

        assert_eq!(rt.state.habits.len(), 1);
        assert!(!rt.state.palette.open);
    }

    #[test]
    fn bulk_rows_can_be_added_and_removed() {
        let mut rt = runtime(base());
        rt.key(KeyEvent {
            key: Key::Command('n'),
            mods: Mods::default(),
        });
        settle(&mut rt);
        assert_eq!(rt.state.palette.bulk_rows.len(), 1);

        let tree = rt.accessibility_json();
        assert!(
            find_role_name(&tree, "text-input", "Habit 1").is_some(),
            "the first item has a named input"
        );
        assert!(
            find_role_name(&tree, "button", "Remove habit 1").is_none(),
            "a single item has no remove action"
        );

        click(&mut rt, "bulk-add-row");
        settle(&mut rt);
        assert_eq!(rt.state.palette.bulk_rows.len(), 2);
        assert!(rt.state.palette.bulk_rows[1].focused);
        assert!(
            find_role_name(&rt.accessibility_json(), "text-input", "Habit 2").is_some(),
            "the added item is focusable and named"
        );
        assert!(
            find_role_name(&rt.accessibility_json(), "button", "Remove habit 1").is_some(),
            "multiple items have remove actions"
        );

        click(&mut rt, "bulk-remove-1");
        settle(&mut rt);
        assert_eq!(rt.state.palette.bulk_rows.len(), 1);
        assert!(rt.state.palette.bulk_rows[0].focused);
        assert!(
            find_role_name(&rt.accessibility_json(), "button", "Remove habit 1").is_none(),
            "the remove action disappears when only one item remains"
        );
    }

    #[test]
    fn bulk_save_buttons_close_and_follow() {
        let mut rt = runtime(base());
        rt.key(KeyEvent {
            key: Key::Command('n'),
            mods: Mods::default(),
        });
        settle(&mut rt);
        type_into(&mut rt, "bulk-row-0", "Read");
        click(&mut rt, "bulk-save");
        settle(&mut rt);
        assert_eq!(rt.state.habits.len(), 1);
        assert!(!rt.state.palette.open);

        click(&mut rt, "nav-done");
        settle(&mut rt);
        rt.key(KeyEvent {
            key: Key::Command('n'),
            mods: Mods::default(),
        });
        settle(&mut rt);
        type_into(&mut rt, "bulk-row-0", "Ship it");
        click(&mut rt, "bulk-save-follow");
        settle(&mut rt);
        assert_eq!(rt.state.todos.len(), 1);
        assert_eq!(rt.state.route, Route::Todos);
        assert!(!rt.state.palette.open);
    }

    #[test]
    fn cmd_shift_enter_closes_and_follows() {
        let mut rt = runtime(base());
        rt.key(KeyEvent {
            key: Key::Command('n'),
            mods: Mods::default(),
        });
        settle(&mut rt);

        type_into(&mut rt, "bulk-row-0", "Read");
        rt.key(KeyEvent {
            key: Key::Enter,
            mods: Mods {
                cmd: true,
                shift: true,
                ..Mods::default()
            },
        });
        settle(&mut rt);

        assert_eq!(rt.state.habits.len(), 1);
        assert!(!rt.state.palette.open);
        assert_eq!(rt.state.route, Route::Habits);
    }

    #[test]
    fn bulk_habits_follow_sets_pending_reveal() {
        let mut state = base();
        update(&mut state, Msg::BulkAddForRoute);
        state.palette.bulk_rows[0].text = "Read".into();

        update(&mut state, Msg::SubmitBulk { follow: true });

        assert!(!state.palette.open);
        assert_eq!(state.route, Route::Habits);
        assert!(
            state
                .pending_reveal
                .as_deref()
                .is_some_and(|key| key.starts_with("habit-"))
        );
    }

    #[test]
    fn palette_search_jumps_to_a_habit() {
        let mut rt = runtime(state_with_habit(&[]));
        rt.key(KeyEvent {
            key: Key::Command('k'),
            mods: Mods::default(),
        });
        settle(&mut rt);

        type_into(&mut rt, "palette-input", "search habits");
        settle(&mut rt);
        rt.key(KeyEvent {
            key: Key::Enter,
            mods: Mods::default(),
        });
        settle(&mut rt);
        assert_eq!(rt.state.palette.mode, PaletteMode::SearchHabits);

        type_into(&mut rt, "palette-input", "rea");
        settle(&mut rt);
        rt.key(KeyEvent {
            key: Key::Enter,
            mods: Mods::default(),
        });
        settle(&mut rt);

        assert_eq!(rt.state.route, Route::Habits);
        assert!(!rt.state.palette.open);
    }

    #[test]
    fn palette_theme_command_applies_and_closes() {
        let mut rt = runtime(base());
        rt.key(KeyEvent {
            key: Key::Command('k'),
            mods: Mods::default(),
        });
        settle(&mut rt);

        type_into(&mut rt, "palette-input", "appearance: dark");
        settle(&mut rt);
        rt.key(KeyEvent {
            key: Key::Enter,
            mods: Mods::default(),
        });
        settle(&mut rt);

        assert_eq!(rt.state.settings.appearance, Appearance::Dark);
        assert!(!rt.state.palette.open);
    }

    #[test]
    fn sidebar_settings_hint_uses_the_platform_shortcut() {
        let rt = runtime(base());
        let tree = rt.accessibility_json();
        let settings = find_key(&tree, "nav-settings").expect("the Settings row");
        assert_eq!(
            settings["description"].as_str(),
            Some(rune_native_app::hotkeys::SETTINGS)
        );
    }

    #[test]
    fn notes_navigate_into_the_editor_and_focus_mode_hides_the_shell() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(
            dir.path().join("first.md"),
            "2026-11-06\n# First note\n\nA body line.\n",
        )
        .unwrap();
        let mut state = base();
        state.settings.notes.folder = dir.path().display().to_string();
        let mut rt = runtime(state);

        click(&mut rt, "nav-notes");
        settle(&mut rt);
        assert_eq!(rt.state.route, Route::Notes);
        let tree = rt.accessibility_json();
        assert!(find_role_name(&tree, "button", "Open First note").is_some());

        click(&mut rt, "note-first");
        settle(&mut rt);
        let editor = rt.state.note_editor.as_ref().expect("the note editor");
        assert_eq!(editor.headline.text, "First note");
        assert!(editor.body.text.contains("A body line."));
        let tree = rt.accessibility_json();
        assert!(find_key(&tree, "note-headline").is_some());
        assert!(find_key(&tree, "note-body").is_some());

        click(&mut rt, "note-focus");
        settle(&mut rt);
        assert!(rt.state.focus_mode);
        let tree = rt.accessibility_json();
        assert!(find_key(&tree, "note-focus-back").is_some());
        assert!(
            find_key(&tree, "nav-habits").is_none(),
            "focus mode hides the shell"
        );

        click(&mut rt, "note-focus-back");
        settle(&mut rt);
        assert!(!rt.state.focus_mode);
        assert!(find_key(&rt.accessibility_json(), "nav-habits").is_some());
    }

    fn left_of(rt: &Runtime<AppState>, key: &str) -> f32 {
        rt.elements()
            .into_iter()
            .find(|element| element.key.as_deref() == Some(key))
            .unwrap_or_else(|| panic!("no element {key:?}"))
            .rect[0]
    }

    fn assert_left_aligned(rt: &Runtime<AppState>, keys: &[&str]) {
        let first = left_of(rt, keys[0]);
        for key in &keys[1..] {
            let left = left_of(rt, key);
            assert!(
                (left - first).abs() < 0.5,
                "{key} starts at {left}, expected {first} (aligned with {})",
                keys[0]
            );
        }
    }

    #[test]
    fn alignment_settings_sidebar_and_editor_labels_share_columns() {
        let mut rt = runtime(base());
        click(&mut rt, "nav-settings");
        settle(&mut rt);

        assert_left_aligned(
            &rt,
            &[
                "settings-nav-general",
                "settings-nav-editor",
                "settings-nav-help",
            ],
        );
        assert_left_aligned(&rt, &["appearance-picker", "color-theme-picker"]);

        click(&mut rt, "settings-nav-editor");
        settle(&mut rt);
        assert_left_aligned(
            &rt,
            &[
                "notes-folder-label",
                "notes-center-label",
                "notes-pattern-label",
                "notes-font-label",
                "notes-font-size-label",
            ],
        );
        assert_left_aligned(
            &rt,
            &[
                "notes-folder-row",
                "notes-center-toggle",
                "notes-pattern-input",
                "note-font-trigger",
                "notes-font-size-input",
            ],
        );
    }

    fn state_with_open_note() -> AppState {
        let mut state = base();
        state.route = Route::Notes;
        state.note_editor = Some(NoteEditor {
            path: PathBuf::from("/notes/morning-pages.md"),
            date_line: "2026-07-26".into(),
            headline: TextEdit::new("Morning pages"),
            body: TextEdit::new("A body line."),
            dirty: false,
        });
        state
    }

    #[test]
    fn alignment_note_editor_date_headline_and_body_share_the_writing_column() {
        let rt = runtime(state_with_open_note());
        assert_left_aligned(&rt, &["note-date", "note-headline", "note-body"]);
    }

    #[test]
    fn alignment_focus_mode_keeps_the_writing_column_padded() {
        let mut state = state_with_open_note();
        state.focus_mode = true;
        let rt = runtime(state);
        assert_left_aligned(&rt, &["note-date", "note-headline", "note-body"]);
        assert!(
            left_of(&rt, "note-date") >= 20.0,
            "focus content should not touch the window edge"
        );
    }

    #[test]
    fn settings_sidebar_switches_between_general_editor_and_help() {
        let mut rt = runtime(base());
        click(&mut rt, "nav-settings");
        settle(&mut rt);

        let tree = rt.accessibility_json();
        assert!(find_key(&tree, "settings-nav-general").is_some());
        assert!(find_key(&tree, "settings-nav-editor").is_some());
        assert!(find_key(&tree, "settings-nav-help").is_some());
        assert!(find_key(&tree, "appearance-picker").is_some());
        assert!(find_key(&tree, "notes-folder-input").is_none());

        click(&mut rt, "settings-nav-editor");
        settle(&mut rt);
        let tree = rt.accessibility_json();
        assert!(find_key(&tree, "settings-editor").is_some());
        assert!(find_key(&tree, "notes-folder-input").is_some());
        assert!(find_key(&tree, "notes-folder-pick").is_some());
        assert!(find_key(&tree, "notes-pattern-input").is_some());
        assert!(find_role_name(&tree, "switch", "Center text in focus mode").is_some());
        assert!(find_key(&tree, "note-font-trigger").is_some());
        assert!(find_key(&tree, "notes-font-size-input").is_some());

        click(&mut rt, "settings-nav-help");
        settle(&mut rt);
        let tree = rt.accessibility_json();
        assert!(find_key(&tree, "settings-help").is_some());
        assert!(find_key(&tree, "hotkeys-table").is_some());
        assert!(find_key(&tree, "check-for-updates").is_some());
    }

    #[test]
    fn focus_mode_still_shows_write_errors() {
        let mut state = state_with_open_note();
        state.focus_mode = true;
        state.error = Some("the disk is full".into());
        let rt = runtime(state);

        let tree = rt.accessibility_json();
        assert!(find_key(&tree, "focus-errors").is_some());
        assert!(find_key(&tree, "error-banner").is_some());
        assert!(find_text(&tree, "the disk is full").is_some());
    }

    #[test]
    fn settings_font_picker_lists_and_selects_families() {
        let mut rt = runtime(base());
        click(&mut rt, "nav-settings");
        settle(&mut rt);
        click(&mut rt, "settings-nav-editor");
        settle(&mut rt);

        click(&mut rt, "note-font-trigger");
        settle(&mut rt);
        assert!(rt.state.note_font_combo.open, "the font picker opens");
        let tree = rt.accessibility_json();
        assert!(find_role_name(&tree, "list-box-option", "Inter").is_some());
        assert!(find_role_name(&tree, "list-box-option", "IBM Plex Mono").is_some());

        type_focused(&mut rt, "IBM Plex Mono");
        rt.key(KeyEvent {
            key: Key::Enter,
            mods: Mods::default(),
        });
        settle(&mut rt);
        assert_eq!(rt.state.settings.notes.font_family, "IBM Plex Mono");

        // The popup is anchored to its trigger, so a pointer choice lands on a filtered row.
        click(&mut rt, "note-font-trigger");
        settle(&mut rt);
        assert!(rt.state.note_font_combo.open);
        type_focused(&mut rt, "Inter");
        settle(&mut rt);
        click(&mut rt, "note-font-option-Inter");
        settle(&mut rt);
        assert_eq!(rt.state.settings.notes.font_family, "Inter");
    }

    #[test]
    fn alignment_general_app_font_labels_and_controls_share_columns() {
        let mut rt = runtime(base());
        click(&mut rt, "nav-settings");
        settle(&mut rt);

        assert_left_aligned(
            &rt,
            &[
                "settings-appearance-label",
                "settings-theme-label",
                "settings-app-font-label",
                "settings-app-font-mono-label",
                "settings-app-font-size-label",
            ],
        );
        assert_left_aligned(
            &rt,
            &[
                "appearance-picker",
                "color-theme-picker",
                "app-font-sans-trigger",
                "app-font-mono-trigger",
                "app-font-size-input",
            ],
        );
    }

    #[test]
    fn alignment_general_controls_stay_aligned_at_the_largest_ui_size() {
        let mut state = base();
        state.settings.app_font.size = MAX_APP_FONT_SIZE;
        state.app_font_size_input.text = MAX_APP_FONT_SIZE.to_string();
        let mut rt = runtime(state);
        click(&mut rt, "nav-settings");
        settle(&mut rt);

        assert_left_aligned(
            &rt,
            &[
                "settings-appearance-label",
                "settings-app-font-label",
                "settings-app-font-mono-label",
                "settings-app-font-size-label",
            ],
        );
        assert_left_aligned(
            &rt,
            &[
                "appearance-picker",
                "app-font-sans-trigger",
                "app-font-mono-trigger",
                "app-font-size-input",
            ],
        );
        // Every control is still present in the tree at the largest size; the
        // settings body scrolls, so none is clipped away.
        let tree = rt.accessibility_json();
        for key in [
            "app-font-sans-trigger",
            "app-font-mono-trigger",
            "app-font-size-input",
        ] {
            assert!(find_key(&tree, key).is_some(), "{key} must remain present");
        }
    }

    #[test]
    fn general_settings_exposes_the_three_app_font_controls() {
        let mut rt = runtime(base());
        click(&mut rt, "nav-settings");
        settle(&mut rt);
        let tree = rt.accessibility_json();
        assert!(find_key(&tree, "app-font-sans-trigger").is_some());
        assert!(find_key(&tree, "app-font-mono-trigger").is_some());
        assert!(find_key(&tree, "app-font-size-input").is_some());
    }

    #[test]
    fn choosing_an_app_font_family_swaps_the_slots_live() {
        let mut rt = runtime(base());
        click(&mut rt, "nav-settings");
        settle(&mut rt);
        assert_eq!(rt.font_families(), ("Inter", "IBM Plex Mono"));

        click(&mut rt, "app-font-sans-trigger");
        settle(&mut rt);
        assert!(rt.state.app_font_sans_combo.open, "the App font picker opens");
        type_focused(&mut rt, "IBM Plex Mono");
        rt.key(KeyEvent {
            key: Key::Enter,
            mods: Mods::default(),
        });
        settle(&mut rt);

        assert_eq!(rt.state.settings.app_font.sans, "IBM Plex Mono");
        assert_eq!(
            rt.font_families(),
            ("IBM Plex Mono", "IBM Plex Mono"),
            "the sans slot swaps in the running window without a restart"
        );
        assert_eq!(
            rt.state.settings.notes.font_family,
            rune_native_app::domain::DEFAULT_NOTE_FONT_FAMILY,
            "the Editor font is untouched"
        );
    }

    #[test]
    fn a_live_app_font_swap_resolves_an_installed_family() {
        use rune::TextStyle;
        use rune::text::TextSystem;
        use rune_native_app::fonts::{self, StartupFonts, MONO, SANS};

        // Hosts with no installed families beyond the bundled faces have nothing to prove.
        let Some(family) = fonts::families()
            .iter()
            .find(|f| *f != SANS && *f != MONO && fonts::is_installed(f))
            .cloned()
        else {
            return;
        };

        let bytes = fonts::app_fonts(&StartupFonts::new(SANS, MONO, SANS));
        let mut ts = TextSystem::new(bytes, (SANS, MONO));
        let style = TextStyle::new(16.0, 400.0);
        let fonts_of = |ts: &mut TextSystem| {
            ts.layout_rich("Hamburgefonstiv 0123", &[], style, 1.0, None)
                .lines()
                .flat_map(|l| l.runs())
                .map(|r| r.font().data.len())
                .collect::<Vec<usize>>()
        };
        let before = fonts_of(&mut ts);
        ts.set_families(&family, &family);
        let after = fonts_of(&mut ts);
        assert_ne!(
            before, after,
            "swapping to {family:?} must resolve a different registered face"
        );
    }

    #[test]
    fn choosing_a_mono_family_swaps_the_mono_slot_live() {
        let mut rt = runtime(base());
        click(&mut rt, "nav-settings");
        settle(&mut rt);

        click(&mut rt, "app-font-mono-trigger");
        settle(&mut rt);
        assert!(rt.state.app_font_mono_combo.open, "the Mono font picker opens");
        type_focused(&mut rt, "Inter");
        rt.key(KeyEvent {
            key: Key::Enter,
            mods: Mods::default(),
        });
        settle(&mut rt);

        assert_eq!(rt.state.settings.app_font.mono, "Inter");
        assert_eq!(rt.font_families(), ("Inter", "Inter"));
    }

    #[test]
    fn typing_a_ui_size_applies_it_live() {
        let mut rt = runtime(base());
        click(&mut rt, "nav-settings");
        settle(&mut rt);
        click(&mut rt, "app-font-size-input");
        rt.key(KeyEvent {
            key: Key::Command('a'),
            mods: Mods::default(),
        });
        rt.frame(0.0);
        type_focused(&mut rt, "18");
        settle(&mut rt);

        assert_eq!(rt.state.settings.app_font.size, 18);
        assert_eq!(rt.state.app_font_size_input.text, "18");
    }

    #[test]
    fn settings_and_palette_show_the_shortcuts_overview() {
        let mut rt = runtime(base());
        click(&mut rt, "nav-settings");
        settle(&mut rt);
        click(&mut rt, "settings-nav-help");
        settle(&mut rt);
        let tree = rt.accessibility_json();
        assert!(find_key(&tree, "hotkeys-table").is_some());
        assert!(find_role_name(&tree, "table", "Keyboard shortcuts").is_some());
        assert!(find_text(&tree, "Open command palette").is_some());

        rt.key(KeyEvent {
            key: Key::Escape,
            mods: Mods::default(),
        });
        settle(&mut rt);
        assert!(!rt.state.settings_open);

        rt.key(KeyEvent {
            key: Key::Command('k'),
            mods: Mods::default(),
        });
        settle(&mut rt);
        type_into(&mut rt, "palette-input", "keyboard");
        settle(&mut rt);
        rt.key(KeyEvent {
            key: Key::Enter,
            mods: Mods::default(),
        });
        settle(&mut rt);

        assert!(rt.state.hotkeys_open);
        let tree = rt.accessibility_json();
        assert!(find_key(&tree, "hotkeys-dialog").is_some());
        assert!(find_key(&tree, "hotkeys-table").is_some());

        rt.key(KeyEvent {
            key: Key::Escape,
            mods: Mods::default(),
        });
        settle(&mut rt);
        assert!(!rt.state.hotkeys_open);
    }
}
