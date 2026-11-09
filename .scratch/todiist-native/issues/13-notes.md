# Notes and focus mode

Type: task
Status: resolved
Blocked by:

## Question

Add a minimal Markdown diary to the app: notes stored as files in a folder the
user chooses, a date pattern for the line at the start of every note, an
optional headline that names the file, a full-window focus mode with a single
auto-fading back arrow, and Settings for the folder, date pattern, centred
column, font family and font size. The command palette must add, search, view
and delete note entries.

## Answer

Notes live as `.md` files in a user-chosen folder. A note starts with a date
line rendered from a small literal-token pattern (`YYYY`, `YY`, `MMMM`, `MMM`,
`MM`, `M`, `DD`, `D`, `dddd`, `ddd`; default `YYYY-MM-DD`), then an optional
`# Headline`, a blank line and the Markdown body. The headline names the file
(`morning-pages.md`); notes without one are `untitled.md`, with numeric suffixes
when that name is taken. Renaming the headline renames the file on save.

The Notes list is a new top-level route and sidebar entry (`Cmd/Ctrl+4`). The
editor is borderless: a plain Markdown text surface, a headline field and the
date, with autosave 500 ms after typing stops (plus on navigation, focus loss
and explicit actions). Focus mode hides the shell and fills the window; when
"Center text in focus mode" is on, the writing column is 66% of the window's
width and centred. A transparent ghost back arrow is the only chrome and fades
out after 2.5 s without pointer movement, returning on the next movement.

Settings is a sidebar with General (Appearance, Color theme), Editor (Notes
folder, date pattern, focus column, font family and size) and Help (update
check, keyboard shortcuts). The Notes folder accepts an absolute path, a `~/`
path, or a path relative to home; the stored value is absolute. The font picker
lists every installed family via `fontdb` plus the bundled Inter and IBM Plex
Mono. Rune registers fonts at startup, so a newly chosen family applies on the
next launch. Schema v4 adds free-text font families and migrates the earlier
'sans'/'mono'/'system-mono' values. The command palette gains Notes navigation,
New note, Search notes, Delete note and Focus mode.

`AGENTS.md` requires the `alignment_*` UI tests and a headless snapshot review
before presenting UI work.

The native folder picker enables Rune's `native-file-dialog` feature.
