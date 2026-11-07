# SQLite schema and data model

Type: grilling
Status: resolved
Blocked by: 02, 03

## Question

Lock the SQLite schema and data model for v1. Decide:

- tables and columns for habits, habit completions, todos, and settings; keys, indexes, foreign keys, cascade behavior
- ID strategy (UUID v4 versus other), `created_at`, `completed_at`, and habit completion date representation
- ordering rules for habits, active todos, and completed todos
- whether to keep in-memory state and write granular SQL, or write whole-snapshot transactions
- schema versioning and migration strategy (`PRAGMA user_version`)
- how settings (appearance/theme) are stored and read
- the error-handling contract for failed reads and writes

Propose a concrete schema and migration plan for review. Keep parity with the Foldkit domain in `~/Code/todiist/src/domain.ts`.

## Answer

Locked schema v1. `rusqlite` 0.41 with `bundled`, one long-lived `Connection` in `State`, DB at `AppDirs::data()/todoist.sqlite3` (app id `com.todoist.native`). WAL, `synchronous=NORMAL`, `foreign_keys=ON`, `busy_timeout=250ms`.

```sql
PRAGMA user_version = 1;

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
```

- IDs: UUID v4 strings (`uuid` crate).
- Timestamps: epoch millis `INTEGER` (`jiff::Timestamp`).
- Habit completions: local `YYYY-MM-DD` `TEXT`; `BTreeSet<jiff::civil::Date>` in memory.
- Ordering: habits `created_at DESC, id`; active todos `created_at DESC, id`; completed todos `completed_at DESC, id`.
- Keep in-memory state and apply granular SQL per mutation in a transaction. Load all rows on startup; no whole-snapshot rewrites.
- Migrations: read `PRAGMA user_version`; v0 → v1 runs the DDL and version bump in one `IMMEDIATE` transaction; refuse `user_version > 1` with `StoreError::UnsupportedSchema`. Future versions append steps.
- Settings: single row `id = 1`; `appearance` is `system`, `light`, or `dark`. A future `theme` column arrives by migration.
- Errors: `StoreError` enum; open failure falls back to an in-memory store and a visible banner; write failure keeps memory and shows a banner; never delete a corrupt DB; return errors to the caller.
- Tests: in-memory DB for store tests; `tempfile::tempdir()` for reopen, migration, and WAL tests; `AppDirs::rooted`/`from_env` for path tests.
- Schema v2 (Tokyo Night): rebuilds `settings` so the CHECK also accepts `tokyo-night`; v1 databases migrate on open and keep their current appearance. `SCHEMA_VERSION` is now 2.
