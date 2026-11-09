//! Application state and the message/update layer.
//!
//! The view renders [`AppState`] and dispatches [`Msg`] values. [`update()`] is the
//! only place that mutates tracker data, settings, routing, scheduling and the
//! composers; every mutation that touches the database is pessimistic: the [`Store`]
//! write happens first and memory changes only when it succeeds. A failed write leaves
//! the in-memory state untouched and puts a human-readable message in
//! [`AppState::error`]. A failure to open the database is kept separately in
//! [`AppState::storage_error`] so a later successful in-memory write cannot hide it.

use std::path::{Path, PathBuf};
use std::time::Duration;

use jiff::civil::Date;
use rune::{TextEdit, Tx};
use uuid::Uuid;

use crate::domain::{
    Appearance, AppFontSettings, ColorTheme, Habit, NoteSettings, Settings, Todo,
    MAX_APP_FONT_SIZE, MIN_APP_FONT_SIZE,
};
use crate::notes::{self, NoteDocument, NoteMeta};
use crate::palette::{self, PaletteAction, PaletteItem, PaletteMode, PaletteState};
use crate::store::{Store, StoreError};
use crate::update::{self, UpdateEvent, UpdateService, UpdateState};

/// How long the focus-mode back arrow stays visible after the last pointer movement.
pub const FOCUS_CHROME_IDLE: Duration = Duration::from_millis(2_500);
/// How long after the last edit an open note is written to disk.
pub const NOTE_SAVE_DELAY: Duration = Duration::from_millis(500);

/// Which of the four top-level views is showing.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum Route {
    #[default]
    Habits,
    Todos,
    Done,
    Notes,
}

impl Route {
    /// The label shown in the sidebar and toolbar.
    pub const fn label(self) -> &'static str {
        match self {
            Self::Habits => "Habits",
            Self::Todos => "Todos",
            Self::Done => "Done",
            Self::Notes => "Notes",
        }
    }

    /// The stable key fragment used by navigation elements.
    pub const fn key(self) -> &'static str {
        match self {
            Self::Habits => "habits",
            Self::Todos => "todos",
            Self::Done => "done",
            Self::Notes => "notes",
        }
    }
}

/// Which page the Settings dialog is showing.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum SettingsSection {
    #[default]
    General,
    Editor,
    Help,
}

impl SettingsSection {
    pub const ALL: [Self; 3] = [Self::General, Self::Editor, Self::Help];

    pub const fn label(self) -> &'static str {
        match self {
            Self::General => "General",
            Self::Editor => "Editor",
            Self::Help => "Help",
        }
    }

    pub const fn key(self) -> &'static str {
        match self {
            Self::General => "general",
            Self::Editor => "editor",
            Self::Help => "help",
        }
    }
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

/// The note currently open in the editor.
#[derive(Debug)]
pub struct NoteEditor {
    pub path: PathBuf,
    /// The rendered date line from the new-note date pattern.
    pub date_line: String,
    pub headline: TextEdit,
    pub body: TextEdit,
    /// Set when the headline or body changed since the last successful write.
    pub dirty: bool,
}

impl NoteEditor {
    fn from_document(path: PathBuf, document: NoteDocument) -> Self {
        let mut body = TextEdit::new(document.body);
        body.focused = true;
        Self {
            path,
            date_line: document.date_line,
            headline: TextEdit::new(document.headline),
            body,
            dirty: false,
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
    /// The live text editors behind the two composers; the reducer reads and clears these.
    pub habit_input: TextEdit,
    pub todo_input: TextEdit,
    /// Note files in the configured folder, newest first.
    pub notes: Vec<NoteMeta>,
    /// The note currently being edited, if any.
    pub note_editor: Option<NoteEditor>,
    /// Why the notes folder could not be read, if it could not.
    pub notes_error: Option<String>,
    /// The Settings text fields for the notes folder, date pattern and font size.
    pub notes_folder_input: TextEdit,
    pub notes_pattern_input: TextEdit,
    pub notes_font_size_input: TextEdit,
    /// Installed families offered by every font picker, bundled names included.
    pub font_families: Vec<String>,
    /// The Editor font picker's open/filter state.
    pub note_font_combo: rune_kit::ComboboxState,
    /// The App font sans and mono pickers' open/filter state.
    pub app_font_sans_combo: rune_kit::ComboboxState,
    pub app_font_mono_combo: rune_kit::ComboboxState,
    /// The Settings UI-size text field.
    pub app_font_size_input: TextEdit,
    /// The Settings dialog page.
    pub settings_section: SettingsSection,
    /// Focus mode hides the shell and shows only the note editor and its back arrow.
    pub focus_mode: bool,
    /// Whether the back arrow is currently painted; it fades after inactivity.
    pub focus_chrome_visible: bool,
    /// Epoch milliseconds at which the back arrow fades out.
    pub focus_chrome_deadline_ms: Option<i64>,
    /// Epoch milliseconds at which the open note should be written.
    pub note_save_due_ms: Option<i64>,
    pub today: Date,
    pub settings_open: bool,
    /// A transient read/write error, cleared by the next successful write.
    pub error: Option<String>,
    /// A failure to open the on-disk database. Kept until the app is restarted.
    pub storage_error: Option<String>,
    /// The Cmd/Ctrl+K command palette.
    pub palette: PaletteState,
    /// The keyboard shortcuts dialog.
    pub hotkeys_open: bool,
    /// A key the next poll should scroll into view after a follow action.
    pub pending_reveal: Option<String>,
    /// Epoch milliseconds of the next local midnight the poll is waiting for.
    pub next_midnight_ms: Option<i64>,
    /// What the updater is doing, and what the banner and Settings show.
    pub update: UpdateState,
    /// Epoch milliseconds of the last check, if any.
    pub last_update_check_ms: Option<i64>,
    /// Epoch milliseconds of the next automatic check.
    pub next_update_check_ms: Option<i64>,
    update_service: Option<UpdateService>,
    store: Store,
    clock: Clock,
}

/// Every user action and external event the app responds to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Msg {
    Navigate(Route),
    SubmitHabit,
    SubmitTodo,
    ToggleHabitDay { habit_id: String, date: Date },
    DeleteHabit(String),
    CompleteTodo(String),
    DeleteTodo(String),
    SetAppearance(Appearance),
    SetColorTheme(ColorTheme),
    SetAppFontSans(String),
    SetAppFontMono(String),
    SetAppFontSize(u32),
    SetNotesFolder(String),
    SetNotesDatePattern(String),
    SetNotesCenterInFocus(bool),
    SetNotesFontFamily(String),
    SetNotesFontSize(u32),
    SelectSettingsSection(SettingsSection),
    NewNote,
    OpenNote(PathBuf),
    CloseNote,
    NoteHeadlineChanged,
    NoteBodyChanged,
    DeleteNote(PathBuf),
    EnterFocusMode,
    ExitFocusMode,
    RevealFocusChrome,
    OpenSettings,
    CloseSettings,
    TodayChanged(Date),
    ArmMidnight(Option<i64>),
    ClosePalette,
    TogglePalette,
    BulkAddForRoute,
    PaletteQueryChanged,
    PaletteMove(i32),
    PaletteHover(usize),
    PaletteChoose(usize),
    PaletteRun,
    BulkAddRow,
    BulkRemoveRow(usize),
    CloseHotkeys,
    SubmitBulk { follow: bool },
    Update(UpdateMsg),
}

/// The updater's UI messages. Worker events arrive as [`UpdateMsg::Event`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UpdateMsg {
    Check { manual: bool },
    Download,
    Install,
    Later,
    Event(Box<UpdateEvent>),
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

    let notes_folder_input = TextEdit::new(settings.notes.folder.clone());
    let notes_pattern_input = TextEdit::new(settings.notes.date_pattern.clone());
    let notes_font_size_input = TextEdit::new(settings.notes.font_size.to_string());
    let app_font_size_input = TextEdit::new(settings.app_font.size.to_string());
    let mut font_families = crate::fonts::families().to_vec();
    for family in [
        &settings.notes.font_family,
        &settings.app_font.sans,
        &settings.app_font.mono,
    ] {
        if !font_families
            .iter()
            .any(|listed| listed.eq_ignore_ascii_case(family))
        {
            font_families.push(family.clone());
        }
    }
    font_families.sort_by_key(|family| family.to_lowercase());
    let mut state = AppState {
        route: Route::default(),
        habits,
        todos,
        settings,
        habit_input: TextEdit::new(""),
        todo_input: TextEdit::new(""),
        notes: Vec::new(),
        note_editor: None,
        notes_error: None,
        notes_folder_input,
        notes_pattern_input,
        notes_font_size_input,
        app_font_size_input,
        font_families,
        note_font_combo: rune_kit::ComboboxState::default(),
        app_font_sans_combo: rune_kit::ComboboxState::default(),
        app_font_mono_combo: rune_kit::ComboboxState::default(),
        settings_section: SettingsSection::General,
        focus_mode: false,
        focus_chrome_visible: true,
        focus_chrome_deadline_ms: None,
        note_save_due_ms: None,
        today,
        settings_open: false,
        error,
        storage_error: None,
        palette: PaletteState::default(),
        hotkeys_open: false,
        pending_reveal: None,
        next_midnight_ms: None,
        update: UpdateState::initial(),
        last_update_check_ms: None,
        next_update_check_ms: None,
        update_service: None,
        store,
        clock,
    };
    refresh_notes(&mut state);
    state
}

impl AppState {
    /// The current wall-clock time as epoch milliseconds.
    pub fn now_ms(&self) -> i64 {
        self.clock.now_ms()
    }

    /// Re-reads "today" from the clock, returning `true` when the calendar date changed.
    ///
    /// Production uses the system zone through [`crate::date::today_local`]. A fixed clock
    /// resolves through the same zone so tests can move the wall clock deterministically.
    pub fn refresh_today(&mut self) -> bool {
        let today = match self.clock {
            Clock::System => crate::date::today_local(),
            Clock::Fixed(ms) => match crate::date::local_date_at(ms) {
                Ok(date) => date,
                Err(_) => return false,
            },
        };

        if today == self.today {
            false
        } else {
            update(self, Msg::TodayChanged(today));
            true
        }
    }

    /// Refreshes today and re-arms the next midnight after the window regains focus.
    pub fn handle_focus(&mut self) -> Option<Duration> {
        self.refresh_today();
        update(self, Msg::ArmMidnight(None));
        self.arm_midnight()
    }

    /// The next local midnight as epoch milliseconds, if the clock can produce one.
    pub fn next_midnight(&self) -> Option<i64> {
        crate::date::next_local_midnight(self.clock.now_ms()).ok()
    }

    /// Records the next local midnight and returns the delay until it, clamped to at least one
    /// second so a wake scheduled exactly at midnight always arrives after it.
    pub fn arm_midnight(&mut self) -> Option<Duration> {
        let now = self.clock.now_ms();
        let next = crate::date::next_local_midnight(now).ok()?;
        update(self, Msg::ArmMidnight(Some(next)));
        Some(Duration::from_millis((next - now).max(1_000) as u64))
    }

    /// Starts the updater worker. Headless runs and unconfigured builds get no thread.
    pub fn start_updater(&mut self, waker: rune::Waker) {
        if self.update_service.is_some() || !update::CONFIG.is_configured() || rune::is_headless() {
            return;
        }
        self.update_service = Some(UpdateService::spawn(waker));
    }

    /// Asks the worker to check the feed. Manual checks bypass the 24-hour timer.
    pub fn check_for_updates(&mut self, manual: bool) {
        if !update::CONFIG.is_configured() {
            self.update = UpdateState::NotConfigured;
            return;
        }
        if !self.update.can_request_check() {
            return;
        }
        let now = self.now_ms();
        self.last_update_check_ms = Some(now);
        self.next_update_check_ms = Some(now + update::CHECK_INTERVAL.as_millis() as i64);

        let Some(service) = &self.update_service else {
            if manual {
                self.update = UpdateState::Failed {
                    message: "the updater is not running in this build".into(),
                    manual: true,
                };
            }
            return;
        };

        self.update = UpdateState::Checking { manual };
        if !service.check(manual) {
            self.update = UpdateState::Failed {
                message: "the updater stopped unexpectedly".into(),
                manual,
            };
        }
    }

    /// Starts downloading the available release into the cache folder.
    pub fn download_update(&mut self) {
        let Some(release) = self.update.available().cloned() else {
            return;
        };
        let total = release.artifact.size;
        let Some(service) = &self.update_service else {
            self.update = UpdateState::Failed {
                message: "the updater is not running in this build".into(),
                manual: true,
            };
            return;
        };

        self.update = UpdateState::Downloading {
            release: release.clone(),
            downloaded: 0,
            total,
        };
        if !service.download(release, update::download_dir()) {
            self.update = UpdateState::Failed {
                message: "the updater stopped unexpectedly".into(),
                manual: true,
            };
        }
    }

    /// Installs a verified artifact when this platform can self-update.
    pub fn install_update(&mut self) {
        let (release, artifact, can_self_install) = match &self.update {
            UpdateState::ReadyToInstall {
                release,
                artifact,
                can_self_install,
            } => (release.clone(), artifact.clone(), *can_self_install),
            _ => return,
        };
        if !can_self_install {
            return;
        }
        let Some(service) = &self.update_service else {
            self.update = UpdateState::Failed {
                message: "the updater is not running in this build".into(),
                manual: true,
            };
            return;
        };

        self.update = UpdateState::Installing {
            release: release.clone(),
        };
        if !service.install(release, artifact) {
            self.update = UpdateState::Failed {
                message: "the updater stopped unexpectedly".into(),
                manual: true,
            };
        }
    }

    /// Drains worker events, expires "Later", and arms the automatic check.
    ///
    /// This runs on the UI thread and never blocks: the worker owns all I/O.
    pub fn poll_updates(&mut self, tx: &mut Tx) -> bool {
        let now = self.now_ms();
        let mut changed = false;
        let mut relaunched = false;

        let mut events = Vec::new();
        if let Some(service) = &self.update_service {
            while let Some(event) = service.try_recv() {
                events.push(event);
            }
        }
        for event in events {
            if matches!(
                &event,
                UpdateEvent::InstallFinished {
                    result: Ok(update::InstallOutcome::Relaunched)
                }
            ) {
                relaunched = true;
            }
            update(self, Msg::Update(UpdateMsg::Event(Box::new(event))));
            changed = true;
        }

        if self.update.wake_deferred(now) {
            changed = true;
            self.next_update_check_ms = Some(now + update::CHECK_INTERVAL.as_millis() as i64);
        }

        if update::CONFIG.is_configured() && self.update_service.is_some() {
            let next = match self.next_update_check_ms {
                Some(next) => next,
                None => {
                    let delay = if self.last_update_check_ms.is_none() {
                        update::FIRST_CHECK_DELAY
                    } else {
                        update::CHECK_INTERVAL
                    };
                    let next = now + delay.as_millis() as i64;
                    self.next_update_check_ms = Some(next);
                    next
                }
            };

            if now >= next {
                if self.update.can_check() {
                    self.check_for_updates(false);
                    changed = true;
                }
                self.next_update_check_ms = Some(now + update::CHECK_INTERVAL.as_millis() as i64);
            }

            if let Some(next) = self.next_update_check_ms {
                let remaining = (next - now).max(1_000) as u64;
                tx.wake_after(Duration::from_millis(remaining));
            }
        }

        if relaunched {
            tx.quit();
        }
        changed
    }

    /// Flushes a pending note save and fades the focus-mode back arrow when it is due.
    ///
    /// The poll keeps a wake armed while either timer is pending, so autosave happens
    /// shortly after typing stops and the back arrow returns on the next pointer movement.
    pub fn poll_note_timers(&mut self, tx: &mut Tx) -> bool {
        let now = self.now_ms();
        let mut changed = false;

        if let Some(due) = self.note_save_due_ms {
            if now >= due {
                self.note_save_due_ms = None;
                changed |= save_open_note(self);
            } else {
                tx.wake_after(Duration::from_millis((due - now).max(1) as u64));
            }
        }

        if self.focus_mode {
            match self.focus_chrome_deadline_ms {
                Some(deadline) if now >= deadline => {
                    self.focus_chrome_visible = false;
                    self.focus_chrome_deadline_ms = None;
                    changed = true;
                }
                Some(deadline) => {
                    tx.wake_after(Duration::from_millis((deadline - now).max(1) as u64));
                }
                None => {}
            }
        }

        changed
    }

    /// Writes the open note immediately, returning `true` when it changed.
    pub fn flush_note(&mut self) -> bool {
        self.note_save_due_ms = None;
        save_open_note(self)
    }
}

/// Applies one message to the state.
///
/// Messages that write to the store are applied pessimistically: the store call
/// happens first, and memory changes only when it returns `Ok`.
pub fn update(state: &mut AppState, msg: Msg) {
    match msg {
        Msg::Navigate(route) => {
            if !close_open_note(state) {
                return;
            }
            state.route = route;
            if route == Route::Notes {
                refresh_notes(state);
            }
            state.palette.close();
        }

        Msg::SubmitHabit => {
            let title = state.habit_input.text.trim().to_owned();
            if title.is_empty() {
                return;
            }

            let habit = Habit::new(Uuid::new_v4().to_string(), title, state.clock.now_ms());
            let result = state.store.create_habit(&habit);
            if record_write(state, result) {
                state.habit_input.text.clear();
                state.habits.insert(0, habit);
            }
        }

        Msg::SubmitTodo => {
            let title = state.todo_input.text.trim().to_owned();
            if title.is_empty() {
                return;
            }

            let todo = Todo::new(Uuid::new_v4().to_string(), title, state.clock.now_ms());
            let result = state.store.create_todo(&todo);
            if record_write(state, result) {
                state.todo_input.text.clear();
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

        Msg::DeleteTodo(todo_id) => {
            let result = state.store.delete_todo(&todo_id);
            if record_write(state, result) {
                state.todos.retain(|todo| todo.id != todo_id);
            }
        }

        Msg::SetAppearance(appearance) => {
            let result = state.store.set_appearance(appearance);
            if record_write(state, result) {
                state.settings.appearance = appearance;
            }
        }

        Msg::SetColorTheme(color_theme) => {
            let result = state.store.set_color_theme(color_theme);
            if record_write(state, result) {
                state.settings.color_theme = color_theme;
            }
        }

        Msg::SetAppFontSans(sans) => {
            let mut next = state.settings.app_font.clone();
            if next.sans == sans {
                return;
            }
            next.sans = sans;
            write_app_font(state, next);
        }

        Msg::SetAppFontMono(mono) => {
            let mut next = state.settings.app_font.clone();
            if next.mono == mono {
                return;
            }
            next.mono = mono;
            write_app_font(state, next);
        }

        Msg::SetAppFontSize(size) => {
            let size = size.clamp(MIN_APP_FONT_SIZE, MAX_APP_FONT_SIZE);
            let mut next = state.settings.app_font.clone();
            if next.size == size {
                return;
            }
            next.size = size;
            if write_app_font(state, next) {
                state.app_font_size_input.text = state.settings.app_font.size.to_string();
            }
        }

        Msg::SetNotesFolder(folder) => {
            let folder = notes::normalize_folder(&folder);
            if folder == state.settings.notes.folder {
                return;
            }
            if !close_open_note(state) {
                return;
            }
            let mut next = state.settings.notes.clone();
            next.folder = folder;
            if write_note_settings(state, next) {
                state.notes_folder_input.text = state.settings.notes.folder.clone();
                state.notes_folder_input.focused = false;
                refresh_notes(state);
            }
        }

        Msg::SetNotesDatePattern(pattern) => {
            let pattern = pattern.trim().to_owned();
            if pattern.is_empty() || pattern == state.settings.notes.date_pattern {
                return;
            }
            let mut next = state.settings.notes.clone();
            next.date_pattern = pattern;
            write_note_settings(state, next);
        }

        Msg::SetNotesCenterInFocus(center) => {
            let mut next = state.settings.notes.clone();
            next.center_in_focus = center;
            write_note_settings(state, next);
        }

        Msg::SetNotesFontFamily(font_family) => {
            let mut next = state.settings.notes.clone();
            next.font_family = font_family;
            write_note_settings(state, next);
        }

        Msg::SetNotesFontSize(size) => {
            let mut next = state.settings.notes.clone();
            next.font_size = size.clamp(10, 32);
            write_note_settings(state, next);
        }

        Msg::NewNote => new_note(state),
        Msg::OpenNote(path) => open_note(state, &path),
        Msg::CloseNote => {
            if close_open_note(state) {
                refresh_notes(state);
            }
        }
        Msg::NoteHeadlineChanged | Msg::NoteBodyChanged => {
            if let Some(editor) = &mut state.note_editor {
                editor.dirty = true;
                state.note_save_due_ms = Some(state.now_ms() + NOTE_SAVE_DELAY.as_millis() as i64);
            }
        }
        Msg::DeleteNote(path) => delete_note(state, &path),
        Msg::EnterFocusMode => {
            if state.note_editor.is_some() {
                state.focus_mode = true;
                state.focus_chrome_visible = true;
                state.focus_chrome_deadline_ms =
                    Some(state.now_ms() + FOCUS_CHROME_IDLE.as_millis() as i64);
                state.palette.close();
                state.settings_open = false;
                state.hotkeys_open = false;
            }
        }
        Msg::ExitFocusMode => {
            save_open_note(state);
            state.focus_mode = false;
            state.focus_chrome_visible = true;
            state.focus_chrome_deadline_ms = None;
        }
        Msg::RevealFocusChrome => {
            if state.focus_mode {
                state.focus_chrome_visible = true;
                state.focus_chrome_deadline_ms =
                    Some(state.now_ms() + FOCUS_CHROME_IDLE.as_millis() as i64);
            }
        }

        Msg::SelectSettingsSection(section) => {
            state.settings_section = section;
            close_font_combos(state);
        }
        Msg::OpenSettings => {
            state.palette.close();
            state.hotkeys_open = false;
            state.settings_open = true;
        }
        Msg::CloseSettings => {
            state.settings_open = false;
            close_font_combos(state);
        }
        Msg::CloseHotkeys => state.hotkeys_open = false,
        Msg::TodayChanged(today) => state.today = today,
        Msg::ArmMidnight(next) => state.next_midnight_ms = next,

        Msg::ClosePalette => state.palette.close(),
        Msg::TogglePalette => {
            if state.palette.open {
                state.palette.close();
            } else {
                state.settings_open = false;
                state.hotkeys_open = false;
                refresh_notes(state);
                state.palette.open_commands();
                reveal_palette_selection(state);
            }
        }
        Msg::BulkAddForRoute => {
            state.palette.close();
            state.settings_open = false;
            state.hotkeys_open = false;
            if state.route == Route::Notes {
                new_note(state);
                return;
            }
            let mode = match state.route {
                Route::Habits => PaletteMode::BulkHabits,
                Route::Todos | Route::Done => PaletteMode::BulkTodos,
                Route::Notes => unreachable!("handled above"),
            };
            state.palette.open_bulk(mode);
        }
        Msg::PaletteQueryChanged => {
            state.palette.selected = 0;
            reveal_palette_selection(state);
        }
        Msg::PaletteMove(delta) => {
            let len = palette::items(state).len();
            if len == 0 {
                state.palette.selected = 0;
            } else {
                // Wide arithmetic: `delta` can be `i32::MIN`/`i32::MAX` for Home/End.
                let next = state.palette.selected as i64 + delta as i64;
                state.palette.selected = next.clamp(0, len as i64 - 1) as usize;
            }
            reveal_palette_selection(state);
        }
        Msg::PaletteHover(index) => {
            if index < palette::items(state).len() {
                state.palette.selected = index;
            }
        }
        Msg::PaletteChoose(index) => {
            if let Some(action) = palette::items(state)
                .get(index)
                .map(|item| item.action.clone())
            {
                run_palette_action(state, action);
            }
        }
        Msg::PaletteRun => {
            let items = palette::items(state);
            if let Some(action) = items
                .get(state.palette.selected_index(items.len()))
                .map(|item| item.action.clone())
            {
                run_palette_action(state, action);
            }
        }
        Msg::BulkAddRow => {
            state.palette.add_bulk_row();
            state.pending_reveal = Some(format!(
                "bulk-row-wrap-{}",
                state.palette.bulk_rows.len() - 1
            ));
        }
        Msg::BulkRemoveRow(index) => state.palette.remove_bulk_row(index),
        Msg::SubmitBulk { follow } => submit_bulk(state, follow),

        Msg::Update(msg) => apply_update(state, msg),
    }
}

fn close_font_combos(state: &mut AppState) {
    state.note_font_combo.close();
    state.app_font_sans_combo.close();
    state.app_font_mono_combo.close();
}

fn write_app_font(state: &mut AppState, next: AppFontSettings) -> bool {
    let result = state.store.set_app_font(&next);
    if record_write(state, result) {
        state.settings.app_font = next;
        true
    } else {
        false
    }
}

fn write_note_settings(state: &mut AppState, next: NoteSettings) -> bool {
    let result = state.store.set_note_settings(&next);
    if record_write(state, result) {
        state.settings.notes = next;
        true
    } else {
        false
    }
}

/// Reads the notes folder into `AppState::notes`, reporting an unreadable folder.
fn refresh_notes(state: &mut AppState) {
    let folder = state.settings.notes.folder.trim();
    if folder.is_empty() {
        state.notes.clear();
        state.notes_error = None;
        return;
    }

    match notes::scan(Path::new(folder)) {
        Ok(list) => {
            state.notes = list;
            state.notes_error = None;
        }
        Err(err) => {
            state.notes.clear();
            state.notes_error = Some(err.to_string());
        }
    }
}

/// Saves and closes the open note. Returns `false` when a dirty note could not be saved,
/// leaving the editor open so the edit is not lost.
fn close_open_note(state: &mut AppState) -> bool {
    if !ensure_open_note_saved(state) {
        return false;
    }
    state.note_editor = None;
    state.focus_mode = false;
    state.note_save_due_ms = None;
    true
}

fn open_note_is_dirty(state: &AppState) -> bool {
    state
        .note_editor
        .as_ref()
        .is_some_and(|editor| editor.dirty)
}

/// Writes the open note if it has unsaved edits. Returns `true` when a write happened.
fn save_open_note(state: &mut AppState) -> bool {
    let Some(editor) = &state.note_editor else {
        return false;
    };
    if !editor.dirty {
        return false;
    }

    let path = editor.path.clone();
    let date_line = editor.date_line.clone();
    let headline = editor.headline.text.trim().to_owned();
    let body = editor.body.text.clone();
    match notes::save_note(&path, &date_line, &headline, &body) {
        Ok(path) => {
            if let Some(editor) = &mut state.note_editor {
                editor.path = path;
                editor.dirty = false;
            }
            refresh_notes(state);
            true
        }
        Err(err) => {
            state.error = Some(format!("Could not save note: {err}"));
            false
        }
    }
}

/// Saves the open note when it is dirty. Returns `false` when the save failed.
fn ensure_open_note_saved(state: &mut AppState) -> bool {
    if open_note_is_dirty(state) {
        save_open_note(state)
    } else {
        true
    }
}

fn new_note(state: &mut AppState) {
    let folder = state.settings.notes.folder.trim().to_owned();
    if folder.is_empty() {
        state.settings_open = true;
        state.error = Some("Choose a notes folder in Settings before creating a note.".into());
        return;
    }
    if !ensure_open_note_saved(state) {
        return;
    }

    let date_line = notes::format_date(state.today, &state.settings.notes.date_pattern);
    match notes::create_note(Path::new(&folder), &date_line, "") {
        Ok(path) => {
            let mut editor = NoteEditor::from_document(
                path,
                NoteDocument {
                    date_line,
                    headline: String::new(),
                    body: String::new(),
                },
            );
            editor.body.focused = false;
            editor.headline.focused = true;
            state.note_editor = Some(editor);
            state.route = Route::Notes;
            state.focus_mode = false;
            state.note_save_due_ms = None;
            refresh_notes(state);
        }
        Err(err) => state.error = Some(format!("Could not create note: {err}")),
    }
}

fn open_note(state: &mut AppState, path: &Path) {
    if !ensure_open_note_saved(state) {
        return;
    }
    match notes::read_note(path) {
        Ok(document) => {
            state.note_editor = Some(NoteEditor::from_document(path.to_path_buf(), document));
            state.route = Route::Notes;
            state.focus_mode = false;
            state.note_save_due_ms = None;
        }
        Err(err) => state.error = Some(format!("Could not open note: {err}")),
    }
}

fn delete_note(state: &mut AppState, path: &Path) {
    let is_current = state
        .note_editor
        .as_ref()
        .is_some_and(|editor| editor.path == path);
    if !is_current {
        save_open_note(state);
    }

    match notes::delete_note(path) {
        Ok(()) => {
            if is_current {
                state.note_editor = None;
                state.focus_mode = false;
                state.note_save_due_ms = None;
            }
            refresh_notes(state);
        }
        Err(err) => state.error = Some(format!("Could not delete note: {err}")),
    }
}

fn reveal_palette_selection(state: &mut AppState) {
    let items = palette::items(state);
    state.pending_reveal = items
        .get(state.palette.selected_index(items.len()))
        .map(PaletteItem::row_key);
}

fn run_palette_action(state: &mut AppState, action: PaletteAction) {
    match action {
        PaletteAction::Navigate(route) => update(state, Msg::Navigate(route)),
        PaletteAction::OpenBulk(mode) => state.palette.open_bulk(mode),
        PaletteAction::OpenSettings => update(state, Msg::OpenSettings),
        PaletteAction::SetAppearance(appearance) => {
            let result = state.store.set_appearance(appearance);
            if record_write(state, result) {
                state.settings.appearance = appearance;
                state.palette.close();
            }
        }
        PaletteAction::SetColorTheme(color_theme) => {
            let result = state.store.set_color_theme(color_theme);
            if record_write(state, result) {
                state.settings.color_theme = color_theme;
                state.palette.close();
            }
        }
        PaletteAction::CheckUpdates => {
            state.palette.close();
            state.check_for_updates(true);
        }
        PaletteAction::OpenHotkeys => {
            state.palette.close();
            state.settings_open = false;
            state.hotkeys_open = true;
        }
        PaletteAction::Search(mode) => {
            state.palette.enter_search(mode);
            if mode == PaletteMode::SearchNotes || mode == PaletteMode::DeleteNote {
                refresh_notes(state);
            }
            reveal_palette_selection(state);
        }
        PaletteAction::NewNote => {
            state.palette.close();
            update(state, Msg::NewNote);
        }
        PaletteAction::JumpNote(path) => {
            state.palette.close();
            update(state, Msg::OpenNote(path));
        }
        PaletteAction::DeleteNote(path) => {
            update(state, Msg::DeleteNote(path));
            reveal_palette_selection(state);
        }
        PaletteAction::EnterFocusMode => {
            state.palette.close();
            update(state, Msg::EnterFocusMode);
        }
        PaletteAction::JumpHabit(id) => {
            state.palette.close();
            state.route = Route::Habits;
            state.pending_reveal = Some(format!("habit-{id}"));
        }
        PaletteAction::JumpTodo(id) => {
            state.palette.close();
            state.route = Route::Todos;
            state.pending_reveal = Some(format!("todo-{id}"));
        }
        PaletteAction::JumpDone(id) => {
            state.palette.close();
            state.route = Route::Done;
            state.pending_reveal = Some(format!("done-{id}"));
        }
    }
}

fn submit_bulk(state: &mut AppState, follow: bool) {
    let is_habits = match state.palette.mode {
        PaletteMode::BulkHabits => true,
        PaletteMode::BulkTodos => false,
        _ => return,
    };

    let lines = state.palette.bulk_texts();
    if lines.is_empty() {
        return;
    }
    if lines.len() > 100 {
        state.error = Some("Bulk add is limited to 100 items; nothing was added.".into());
        return;
    }

    let now = state.clock.now_ms();
    let count = lines.len();

    if is_habits {
        let habits: Vec<Habit> = lines
            .into_iter()
            .enumerate()
            .map(|(index, title)| {
                Habit::new(
                    Uuid::new_v4().to_string(),
                    title,
                    now + (count - 1 - index) as i64,
                )
            })
            .collect();
        let first_key = format!("habit-{}", habits[0].id);
        let result = state.store.create_habits(&habits);
        if record_write(state, result) {
            state.habits.splice(0..0, habits);
            state.palette.close();
            state.pending_reveal = None;
            if follow {
                state.route = Route::Habits;
                state.pending_reveal = Some(first_key);
            }
        }
    } else {
        let todos: Vec<Todo> = lines
            .into_iter()
            .enumerate()
            .map(|(index, title)| {
                Todo::new(
                    Uuid::new_v4().to_string(),
                    title,
                    now + (count - 1 - index) as i64,
                )
            })
            .collect();
        let first_key = format!("todo-{}", todos[0].id);
        let result = state.store.create_todos(&todos);
        if record_write(state, result) {
            state.todos.splice(0..0, todos);
            state.palette.close();
            state.pending_reveal = None;
            if follow {
                // New todos are active, so follow lands in Todos even when bulk add
                // was opened from Done.
                state.route = Route::Todos;
                state.pending_reveal = Some(first_key);
            }
        }
    }
}

/// Applies one updater message. Worker events are the only ones that arrive
/// off the UI thread, and they arrive through `poll_updates`.
fn apply_update(state: &mut AppState, msg: UpdateMsg) {
    match msg {
        UpdateMsg::Check { manual } => state.check_for_updates(manual),
        UpdateMsg::Download => state.download_update(),
        UpdateMsg::Install => state.install_update(),
        UpdateMsg::Later => {
            let now = state.now_ms();
            match &state.update {
                UpdateState::Available { release, .. }
                | UpdateState::ReadyToInstall { release, .. } => {
                    let until_ms = now + update::DEFER_INTERVAL.as_millis() as i64;
                    state.update = UpdateState::Deferred {
                        release: release.clone(),
                        until_ms,
                    };
                    state.next_update_check_ms = Some(until_ms);
                }
                UpdateState::UpToDate { .. } | UpdateState::Failed { .. } => {
                    state.update = UpdateState::Idle;
                }
                _ => {}
            }
        }
        UpdateMsg::Event(event) => state.update.apply(*event, state.now_ms()),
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

    fn sample_release() -> crate::update::Release {
        crate::update::Release {
            version: "0.2.0".parse().unwrap(),
            pub_date: None,
            notes: None,
            notes_url: None,
            mandatory: false,
            artifact: crate::update::Artifact {
                url: "https://releases.todoist.app/todoist.AppImage".into(),
                signature: Some("untrusted comment: test\n".into()),
                sha256: "a".repeat(64),
                size: 10,
                install: crate::update::InstallKind::AppImage,
            },
        }
    }

    #[test]
    fn later_defers_an_available_update_for_a_day() {
        let mut state = base();
        state.update = UpdateState::Available {
            release: sample_release(),
            manual: true,
        };

        update(&mut state, Msg::Update(UpdateMsg::Later));

        assert!(matches!(
            state.update,
            UpdateState::Deferred { until_ms, .. }
                if until_ms == 1_000 + crate::update::DEFER_INTERVAL.as_millis() as i64
        ));
        assert_eq!(
            state.next_update_check_ms,
            Some(1_000 + crate::update::DEFER_INTERVAL.as_millis() as i64)
        );
    }

    #[test]
    fn an_unconfigured_manual_check_never_starts_a_worker() {
        let mut state = base();
        assert_eq!(state.update, UpdateState::NotConfigured);

        update(&mut state, Msg::Update(UpdateMsg::Check { manual: true }));

        assert_eq!(state.update, UpdateState::NotConfigured);
        assert_eq!(state.last_update_check_ms, None);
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
        let path = dir.path().join("todoist.sqlite3");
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
        state.habit_input.text = "  Drink water  ".into();
        update(&mut state, Msg::SubmitHabit);

        assert_eq!(state.habit_input.text, "");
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
        state.habit_input.text = "   ".into();
        update(&mut state, Msg::SubmitHabit);

        assert!(state.habits.is_empty());
        assert_eq!(state.habit_input.text, "   ");
        assert!(state.store.load().unwrap().habits.is_empty());
    }

    #[test]
    fn adding_a_todo_trims_the_title_and_persists() {
        let mut state = base();
        state.todo_input.text = "  Ship it ".into();
        update(&mut state, Msg::SubmitTodo);

        assert_eq!(state.todo_input.text, "");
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
        state.todo_input.text = " \t ".into();
        update(&mut state, Msg::SubmitTodo);

        assert!(state.todos.is_empty());
        assert_eq!(state.todo_input.text, " \t ");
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
    fn deleting_a_todo_removes_it() {
        let mut state = state_with_todo();

        update(&mut state, Msg::DeleteTodo("todo-1".into()));

        assert!(state.todos.is_empty());
        assert!(state.store.load().unwrap().todos.is_empty());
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

        update(&mut state, Msg::SetColorTheme(ColorTheme::TokyoNight));
        assert_eq!(state.settings.color_theme, ColorTheme::TokyoNight);
        assert_eq!(
            state.store.load().unwrap().settings.color_theme,
            ColorTheme::TokyoNight
        );
    }

    #[test]
    fn choosing_app_font_persists_all_three_choices_and_clamps_size() {
        let mut state = base();

        update(&mut state, Msg::SetAppFontSans("Liberation Serif".into()));
        update(&mut state, Msg::SetAppFontMono("DejaVu Sans Mono".into()));
        update(&mut state, Msg::SetAppFontSize(99));

        assert_eq!(state.settings.app_font.sans, "Liberation Serif");
        assert_eq!(state.settings.app_font.mono, "DejaVu Sans Mono");
        assert_eq!(state.settings.app_font.size, MAX_APP_FONT_SIZE);
        assert_eq!(state.app_font_size_input.text, MAX_APP_FONT_SIZE.to_string());
        let persisted = state.store.load().unwrap().settings.app_font;
        assert_eq!(persisted.sans, "Liberation Serif");
        assert_eq!(persisted.mono, "DejaVu Sans Mono");
        assert_eq!(persisted.size, MAX_APP_FONT_SIZE);
    }

    #[test]
    fn app_font_choices_do_not_touch_the_editor_font() {
        let mut state = base();
        update(&mut state, Msg::SetNotesFontFamily("IBM Plex Mono".into()));
        update(&mut state, Msg::SetNotesFontSize(22));

        update(&mut state, Msg::SetAppFontSans("Liberation Serif".into()));
        update(&mut state, Msg::SetAppFontSize(18));

        assert_eq!(state.settings.notes.font_family, "IBM Plex Mono");
        assert_eq!(state.settings.notes.font_size, 22);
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

    #[test]
    fn refresh_today_moves_when_the_clock_crosses_midnight() {
        let now = 1_793_966_400_000; // 2026-11-06T00:00:00Z
        let today = crate::date::local_date_at(now).unwrap();
        let mut state = init(Store::open_in_memory().unwrap(), today, Clock::Fixed(now));

        assert!(!state.refresh_today(), "the date has not changed yet");

        state.clock = Clock::Fixed(now + 86_400_000);
        let tomorrow = crate::date::local_date_at(now + 86_400_000).unwrap();

        assert_ne!(tomorrow, today);
        assert!(state.refresh_today());
        assert_eq!(state.today, tomorrow);
        assert!(!state.refresh_today(), "a second read is a no-op");
    }

    #[test]
    fn a_storage_error_survives_a_successful_write() {
        let mut state = base();
        state.storage_error = Some("the data directory is unavailable".into());
        state.habit_input.text = "Read".into();

        update(&mut state, Msg::SubmitHabit);

        assert_eq!(state.habits.len(), 1);
        assert_eq!(
            state.storage_error.as_deref(),
            Some("the data directory is unavailable")
        );
        assert!(state.error.is_none());
    }

    #[test]
    fn arm_midnight_sets_and_clears_the_target() {
        let mut state = base();

        update(&mut state, Msg::ArmMidnight(Some(42)));
        assert_eq!(state.next_midnight_ms, Some(42));

        update(&mut state, Msg::ArmMidnight(None));
        assert_eq!(state.next_midnight_ms, None);
    }

    #[test]
    fn focus_refreshes_today_and_rearms_midnight() {
        let now = 1_793_966_400_000; // 2026-11-06T00:00:00Z
        let today = crate::date::local_date_at(now).unwrap();
        let yesterday = today
            .checked_sub(jiff::Span::new().days(1))
            .expect("a valid date");

        let mut state = init(
            Store::open_in_memory().unwrap(),
            yesterday,
            Clock::Fixed(now),
        );
        let delay = state.handle_focus().expect("a next midnight");

        assert_eq!(state.today, today);
        assert!(delay.as_secs() >= 1);
        assert!(state.next_midnight_ms.is_some());
    }

    #[test]
    fn arming_midnight_records_a_target_and_a_positive_delay() {
        let now = 1_793_966_400_000; // 2026-11-06T00:00:00Z
        let mut state = init(
            Store::open_in_memory().unwrap(),
            crate::date::local_date_at(now).unwrap(),
            Clock::Fixed(now),
        );

        let delay = state.arm_midnight().expect("a next midnight");

        assert!(delay.as_secs() >= 1);
        assert!(delay.as_secs() <= 25 * 60 * 60);
        assert_eq!(state.next_midnight_ms, state.next_midnight());
        assert_eq!(
            state.next_midnight_ms.unwrap() - now,
            delay.as_millis() as i64
        );
    }

    #[test]
    fn palette_opens_filters_and_runs_settings() {
        let mut state = base();
        update(&mut state, Msg::TogglePalette);
        assert!(state.palette.open);

        state.palette.query.text = "settings".into();
        update(&mut state, Msg::PaletteQueryChanged);
        update(&mut state, Msg::PaletteRun);

        assert!(state.settings_open);
        assert!(!state.palette.open);
    }

    #[test]
    fn palette_arrow_navigation_runs_a_command() {
        let mut state = base();
        update(&mut state, Msg::TogglePalette);
        update(&mut state, Msg::PaletteMove(2));
        update(&mut state, Msg::PaletteRun);

        assert_eq!(state.route, Route::Done);
        assert!(!state.palette.open);
    }

    #[test]
    fn palette_move_clamps_to_the_results() {
        let mut state = base();
        update(&mut state, Msg::TogglePalette);

        update(&mut state, Msg::PaletteMove(-5));
        assert_eq!(state.palette.selected, 0);

        update(&mut state, Msg::PaletteMove(999));
        let len = crate::palette::items(&state).len();
        assert_eq!(state.palette.selected, len - 1);
    }

    #[test]
    fn palette_home_and_end_do_not_overflow_the_selection() {
        let mut state = base();
        update(&mut state, Msg::TogglePalette);
        let len = crate::palette::items(&state).len();

        // `End` after a move used to overflow `i32` and panic on debug builds.
        update(&mut state, Msg::PaletteMove(1));
        update(&mut state, Msg::PaletteMove(i32::MAX));
        assert_eq!(state.palette.selected, len - 1);

        update(&mut state, Msg::PaletteMove(i32::MIN));
        assert_eq!(state.palette.selected, 0);
    }

    #[test]
    fn palette_toggle_closes_settings_and_opens_commands() {
        let mut state = base();
        update(&mut state, Msg::OpenSettings);
        update(&mut state, Msg::TogglePalette);

        assert!(state.palette.open);
        assert!(!state.settings_open);

        update(&mut state, Msg::TogglePalette);
        assert!(!state.palette.open);
    }

    #[test]
    fn new_for_route_opens_the_right_bulk_mode() {
        let mut state = base();
        update(&mut state, Msg::BulkAddForRoute);
        assert!(state.palette.open);
        assert_eq!(state.palette.mode, PaletteMode::BulkHabits);

        update(&mut state, Msg::ClosePalette);
        update(&mut state, Msg::Navigate(Route::Todos));
        update(&mut state, Msg::BulkAddForRoute);
        assert_eq!(state.palette.mode, PaletteMode::BulkTodos);

        update(&mut state, Msg::ClosePalette);
        update(&mut state, Msg::Navigate(Route::Done));
        update(&mut state, Msg::BulkAddForRoute);
        assert_eq!(state.palette.mode, PaletteMode::BulkTodos);
    }

    #[test]
    fn bulk_add_opens_with_one_empty_row_and_the_first_focused() {
        let mut state = base();
        update(&mut state, Msg::BulkAddForRoute);

        assert_eq!(state.palette.bulk_rows.len(), 1);
        assert!(
            state
                .palette
                .bulk_rows
                .iter()
                .all(|row| row.text.is_empty())
        );
        assert_eq!(
            state.palette.bulk_rows.iter().position(|row| row.focused),
            Some(0)
        );
    }

    #[test]
    fn adding_a_bulk_row_requests_scrolling_to_it() {
        let mut state = base();
        update(&mut state, Msg::BulkAddForRoute);
        update(&mut state, Msg::BulkAddRow);

        assert_eq!(state.pending_reveal.as_deref(), Some("bulk-row-wrap-1"));
    }

    #[test]
    fn bulk_rows_add_and_remove_but_keep_one() {
        let mut state = base();
        update(&mut state, Msg::BulkAddForRoute);

        update(&mut state, Msg::BulkAddRow);
        assert_eq!(state.palette.bulk_rows.len(), 2);
        assert!(state.palette.bulk_rows[1].focused);

        update(&mut state, Msg::BulkRemoveRow(1));
        assert_eq!(state.palette.bulk_rows.len(), 1);
        assert!(state.palette.bulk_rows[0].focused);

        update(&mut state, Msg::BulkRemoveRow(0));
        update(&mut state, Msg::BulkRemoveRow(99));
        assert_eq!(state.palette.bulk_rows.len(), 1);
    }

    #[test]
    fn bulk_habits_submit_closes_and_persists_in_item_order() {
        let mut state = base();
        update(&mut state, Msg::BulkAddForRoute);
        update(&mut state, Msg::BulkAddRow);
        update(&mut state, Msg::BulkAddRow);
        state.palette.bulk_rows[0].text = "Read".into();
        state.palette.bulk_rows[1].text = "Walk".into();
        state.palette.bulk_rows[2].text = "Meditate".into();

        update(&mut state, Msg::SubmitBulk { follow: false });

        assert!(!state.palette.open);
        assert_eq!(
            state
                .habits
                .iter()
                .map(|habit| habit.title.as_str())
                .collect::<Vec<_>>(),
            ["Read", "Walk", "Meditate"]
        );
        let stored: Vec<String> = state
            .store
            .load()
            .unwrap()
            .habits
            .into_iter()
            .map(|habit| habit.title)
            .collect();
        assert_eq!(stored, ["Read", "Walk", "Meditate"]);
        assert!(state.pending_reveal.is_none());
    }

    #[test]
    fn bulk_todos_follow_closes_and_sets_pending_reveal() {
        let mut state = base();
        update(&mut state, Msg::Navigate(Route::Todos));
        update(&mut state, Msg::BulkAddForRoute);
        update(&mut state, Msg::BulkAddRow);
        state.palette.bulk_rows[0].text = "Renew passport".into();
        state.palette.bulk_rows[1].text = "Draft Q4 goals".into();

        update(&mut state, Msg::SubmitBulk { follow: true });

        assert!(!state.palette.open);
        assert_eq!(state.route, Route::Todos);
        assert_eq!(state.todos.len(), 2);
        assert!(
            state
                .pending_reveal
                .as_deref()
                .unwrap()
                .starts_with("todo-")
        );
        assert_eq!(state.store.load().unwrap().todos.len(), 2);
    }

    #[test]
    fn palette_search_habits_and_completed_todos() {
        let mut state = state_with_habit(&[]);
        update(&mut state, Msg::TogglePalette);
        run_palette_action(&mut state, PaletteAction::Search(PaletteMode::SearchHabits));
        assert_eq!(state.palette.mode, PaletteMode::SearchHabits);
        assert_eq!(state.palette.query.text, "");

        state.palette.query.text = "rea".into();
        update(&mut state, Msg::PaletteQueryChanged);
        update(&mut state, Msg::PaletteRun);

        assert_eq!(state.route, Route::Habits);
        assert_eq!(state.pending_reveal.as_deref(), Some("habit-habit-1"));
        assert!(!state.palette.open);

        let mut state = state_with_todo();
        update(&mut state, Msg::CompleteTodo("todo-1".into()));
        update(&mut state, Msg::TogglePalette);
        run_palette_action(&mut state, PaletteAction::Search(PaletteMode::SearchDone));
        state.palette.query.text = "ship".into();
        update(&mut state, Msg::PaletteQueryChanged);
        update(&mut state, Msg::PaletteRun);

        assert_eq!(state.route, Route::Done);
        assert_eq!(state.pending_reveal.as_deref(), Some("done-todo-1"));
    }

    #[test]
    fn bulk_add_rejects_more_than_one_hundred_items() {
        let mut state = base();
        update(&mut state, Msg::TogglePalette);
        update(&mut state, Msg::BulkAddForRoute);
        state.palette.bulk_rows = (1..=101)
            .map(|index| TextEdit::new(format!("Habit {index}")))
            .collect();

        update(&mut state, Msg::SubmitBulk { follow: false });

        assert!(state.habits.is_empty());
        assert!(state.palette.open);
        assert!(
            state
                .error
                .as_deref()
                .is_some_and(|error| error.contains("100 items"))
        );
    }

    #[test]
    fn palette_opens_the_keyboard_shortcuts_dialog() {
        let mut state = base();
        update(&mut state, Msg::TogglePalette);
        state.palette.query.text = "keyboard".into();
        update(&mut state, Msg::PaletteQueryChanged);
        update(&mut state, Msg::PaletteRun);

        assert!(state.hotkeys_open);
        assert!(!state.palette.open);

        update(&mut state, Msg::CloseHotkeys);
        assert!(!state.hotkeys_open);
    }

    #[test]
    fn a_new_note_is_written_and_autosave_renames_it_from_the_headline() {
        let dir = tempfile::tempdir().unwrap();
        let folder = dir.path().join("journal");
        let mut state = base();
        state.settings.notes.folder = folder.display().to_string();

        update(&mut state, Msg::NewNote);
        let editor = state.note_editor.as_ref().expect("a new note editor");
        assert_eq!(editor.path.file_name().unwrap(), "untitled.md");
        assert_eq!(editor.date_line, "2026-07-26");
        assert!(editor.headline.focused);
        assert!(editor.path.exists());
        assert!(
            std::fs::read_to_string(&editor.path)
                .unwrap()
                .starts_with("2026-07-26\n")
        );
        assert_eq!(state.route, Route::Notes);

        state.note_editor.as_mut().unwrap().headline.text = "Morning pages".into();
        state.note_editor.as_mut().unwrap().body.text = "Hello **world**".into();
        update(&mut state, Msg::NoteHeadlineChanged);
        state.clock = Clock::Fixed(5_000);
        let mut tx = Tx::default();
        state.poll_note_timers(&mut tx);

        let path = state.note_editor.as_ref().unwrap().path.clone();
        assert_eq!(path.file_name().unwrap(), "morning-pages.md");
        let content = std::fs::read_to_string(&path).unwrap();
        assert!(content.contains("# Morning pages"));
        assert!(content.contains("Hello **world**"));
        assert_eq!(state.notes.len(), 1);
        assert_eq!(state.notes[0].title, "Morning pages");
    }

    #[test]
    fn deleting_the_open_note_removes_the_file_and_editor() {
        let dir = tempfile::tempdir().unwrap();
        let mut state = base();
        state.settings.notes.folder = dir.path().display().to_string();

        update(&mut state, Msg::NewNote);
        let path = state.note_editor.as_ref().unwrap().path.clone();
        assert!(path.exists());

        update(&mut state, Msg::DeleteNote(path.clone()));

        assert!(!path.exists());
        assert!(state.note_editor.is_none());
        assert!(state.notes.is_empty());
    }

    #[test]
    fn focus_mode_fades_its_back_arrow_and_brings_it_back_on_activity() {
        let mut state = base();
        state.note_editor = Some(NoteEditor {
            path: PathBuf::from("/notes/morning-pages.md"),
            date_line: "2026-07-26".into(),
            headline: TextEdit::new("Morning pages"),
            body: TextEdit::new("Body"),
            dirty: false,
        });

        update(&mut state, Msg::EnterFocusMode);
        assert!(state.focus_mode);
        assert!(state.focus_chrome_visible);
        assert_eq!(
            state.focus_chrome_deadline_ms,
            Some(1_000 + FOCUS_CHROME_IDLE.as_millis() as i64)
        );

        state.clock = Clock::Fixed(10_000);
        let mut tx = Tx::default();
        assert!(state.poll_note_timers(&mut tx));
        assert!(!state.focus_chrome_visible);
        assert_eq!(state.focus_chrome_deadline_ms, None);

        update(&mut state, Msg::RevealFocusChrome);
        assert!(state.focus_chrome_visible);
        assert_eq!(
            state.focus_chrome_deadline_ms,
            Some(10_000 + FOCUS_CHROME_IDLE.as_millis() as i64)
        );

        update(&mut state, Msg::ExitFocusMode);
        assert!(!state.focus_mode);
    }

    #[test]
    fn setting_a_notes_folder_persists_and_scans_it() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("first.md"), "2026-07-26\n# First\n\nBody\n").unwrap();
        let mut state = base();

        update(
            &mut state,
            Msg::SetNotesFolder(dir.path().display().to_string()),
        );

        assert_eq!(
            state.settings.notes.folder,
            dir.path().display().to_string()
        );
        assert_eq!(state.notes.len(), 1);
        assert_eq!(state.notes[0].title, "First");
        assert_eq!(
            state.store.load().unwrap().settings.notes.folder,
            dir.path().display().to_string()
        );
    }

    #[test]
    fn palette_theme_commands_persist() {
        let mut state = base();
        update(&mut state, Msg::TogglePalette);
        run_palette_action(&mut state, PaletteAction::SetAppearance(Appearance::Dark));
        assert_eq!(state.settings.appearance, Appearance::Dark);
        assert!(!state.palette.open);

        update(&mut state, Msg::TogglePalette);
        run_palette_action(
            &mut state,
            PaletteAction::SetColorTheme(ColorTheme::TokyoNight),
        );
        assert_eq!(state.settings.color_theme, ColorTheme::TokyoNight);
        assert!(!state.palette.open);

        let stored = state.store.load().unwrap().settings;
        assert_eq!(stored.appearance, Appearance::Dark);
        assert_eq!(stored.color_theme, ColorTheme::TokyoNight);
    }
}
