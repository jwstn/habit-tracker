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
The window for user preferences and app-level actions: currently the Appearance choice and a manual update check.
_Avoid_: prefs, config

**Tracker data**:
The Habits and Todos owned by the local user. Persisted locally; no account or sync.
_Avoid_: database, state
