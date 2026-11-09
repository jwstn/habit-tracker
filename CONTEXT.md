# todoist Native

A local-first habit and todo tracker with a native desktop UI.

## Language

**Habit**:
A recurring activity the user tracks across many days.
_Avoid_: routine, task

**Completion**:
A local calendar date on which a Habit was done. A Habit has at most one Completion per date.
_Avoid_: check-in, tick

**Todo**:
A one-off task that is either open or completed.
_Avoid_: task, item

**Done**:
A Todo that has a completion timestamp. “Done” is also the name of the view that lists completed Todos.
_Avoid_: completed list

**Today**:
The local calendar date that anchors the Habit graph. It refreshes at midnight and when the app regains focus.
_Avoid_: current day

**Contribution graph**:
The 16-week, Sunday-through-Saturday grid of day cells for one Habit. Future days are inert.
_Avoid_: heatmap, calendar

**Appearance**:
The user's choice of System, Light, Dark, or Tokyo Night. System follows the operating system.
_Avoid_: theme mode

**Theme**:
The concrete token set used to render the app for an Appearance. Tokyo Night is a Theme; future named themes can be added without changing the views.
_Avoid_: skin, palette

**Settings**:
The window for user preferences and app-level actions, split into General
(Appearance, Color theme, App font), Editor (Notes folder, date pattern, focus
column, Editor font family and size) and Help (keyboard shortcuts, update check).
_Avoid_: prefs, config

**Command palette**:
The `Cmd/Ctrl+K` modal for navigation, bulk add, search, settings and keyboard shortcuts.
_Avoid_: launcher, search box

**Keyboard shortcuts**:
The in-app table of every shortcut, shown in Settings and in its own dialog.
_Avoid_: hotkeys, key map

**Bulk add**:
Creating several Habits or Todos from one input per item in the palette.
_Avoid_: batch entry, quick add

**Follow**:
Closing the palette and navigating to the created or selected item.
_Avoid_: jump, open

**Note**:
A Markdown diary entry stored as its own `.md` file in the Notes folder. The
first line is the date; an optional headline names the file.
_Avoid_: journal entry, document

**Notes folder**:
The user-chosen directory that holds Note files. An absolute path, a `~/` path,
or a path relative to home is accepted; the stored value is absolute. Notes
change on disk as they are written, not inside SQLite.
_Avoid_: vault, workspace

**Editor font**:
The installed font family used by the Notes editor, plus its point size. A new
family takes effect on the next launch because Rune registers fonts at startup.
_Avoid_: font type, editor typeface

**App font**:
The installed sans and mono families and the UI point size used by the whole
app chrome — sidebar, headers, buttons, dialogs and command palette. Chosen in
Settings → General and applied immediately, without a restart. It is independent
of the Editor font: changing it never retargets the Notes editor's writing
surface.
_Avoid_: UI font, chrome typeface

**Date pattern**:
The literal-token pattern that renders a new Note's first line, such as
`YYYY-MM-DD` or `MMMM D, YYYY`.
_Avoid_: date format string, strftime

**Focus mode**:
The full-window Note editor that hides the shell, centres the writing column
when enabled and fades its single back arrow after the pointer rests.
_Avoid_: zen mode, distraction-free

**Tracker data**:
The Habits and Todos owned by the local user. Persisted locally; no account or sync.
_Avoid_: database, state
