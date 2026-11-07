# SQLite persistence in Rune

Type: research
Status: resolved
Blocked by:

## Question

How should the app integrate SQLite with Rune? Cover:

- `rusqlite` with `bundled` versus alternatives (`sqlx`, `libsql`, `redb`) for a local single-window app
- connection ownership and lifecycle in Rune's `State`/`Cx` model: one connection, a pool, or open per operation
- where the database file lives (`rune::dirs::AppDirs`, app id)
- schema migrations (`PRAGMA user_version`), transactions, and atomic writes
- error handling and user-visible failure states
- test strategy: in-memory database, temp directories, deterministic setup
- whether blocking database calls in UI handlers are acceptable or need a worker thread
- using SQLite for settings as well as habits and todos (the user chose one store for all persisted data)

Cite primary sources: `rusqlite` docs/source, Rune's `dirs`/`prefs` source, and relevant Rune examples.

## Answer

- Crate: `rusqlite 0.41` with `bundled` (SQLite 3.54.1); no async runtime or pool.
- Ownership: one long-lived `Connection` in `State`, opened in `AppSpec::init`; `Cx` is view-only.
- Path: `AppDirs::data()/todiist.sqlite3` (or `state()` on Windows if `%APPDATA%` roams); freeze the app id (`com.todiist.native`); create the folder.
- Pragmas: WAL, `synchronous=NORMAL`, `foreign_keys=ON`, ~250 ms `busy_timeout`.
- Migrations: `PRAGMA user_version`, one `IMMEDIATE` transaction per step; refuse newer databases.
- Store: habits, todos and settings in one database; single-row `settings` table for `appearance`.
- I/O: synchronous handlers are fine for v1; use one worker (`Waker` + `poll` / `AppHandle::update`) for long work or measured jank.
- Errors/tests: fatal vs banner, write DB before memory, never delete a corrupt DB; in-memory/temp DB tests with `AppDirs::rooted`/`from_env`.

Research: [research/02-sqlite.md](../research/02-sqlite.md)
