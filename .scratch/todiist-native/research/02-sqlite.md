# SQLite persistence in Rune

Research for [ticket 02](../issues/02-sqlite.md). Rune is pinned at
`d03349e25189ce1edc8c26ada6bf6d4aac72c826`; the app is `rune-native-app` (Rust 1.99.1,
edition 2024).

**Verification.** The scratch project at `/tmp/opencode/sqlite-test` was moved from
`rusqlite 0.37` to `rusqlite 0.41` and run on this machine. Output:

```text
bundled sqlite: 3.54.1
journal_mode: wal
synchronous before: 2
synchronous after: 1
foreign_keys default: 1
after rolled-back migration: user_version=1, habit table=0
after committed migration: user_version=2
insert or ignore: first=1, duplicate=0
in-memory journal_mode: memory
files: ["app.sqlite3"]
```

That confirms `0.41` builds with this toolchain, `bundled` gives SQLite 3.54.1, WAL works,
a `user_version` bump rolls back with its DDL, an in-memory database cannot use WAL, and the
WAL sidecars are removed on a clean close.

## Verdict

Use **`rusqlite` with `bundled`**, one **long-lived `Connection` owned by the app's `State`**,
WAL with `synchronous=NORMAL`, migrations through **`PRAGMA user_version`**, and one SQLite
database for habits, todos and settings under `AppDirs::data()`.

For v1, synchronous database calls from Rune handlers are acceptable: the dataset is tiny,
writes happen on discrete user actions, and a WAL commit at `synchronous=NORMAL` does not
`fsync`. Keep a worker-thread escape hatch for migrations/backups/large imports and for any
write that profiling shows crossing the frame budget. Do **not** build a connection pool.

## 1. Crate choice and features

| Option | Model | Fit for this app |
| --- | --- | --- |
| `rusqlite` | Synchronous, SQL, thin wrapper over SQLite; `bundled` compiles SQLite in | **Best.** Matches Rune's synchronous handlers; no async runtime; one file; SQL for the graph/settings queries |
| `sqlx` | Async SQL toolkit with pools and compile-time-checked query macros | Overkill. Its SQLite driver is runtime-agnostic, but `SqlitePool` requires a Tokio/async-std runtime for timeouts and management tasks ([sqlx docs](https://docs.rs/sqlx/0.9.0/sqlx/)); Rune has no async runtime |
| `libsql` | Async SQLite fork with embedded replicas and remote databases | Overkill and async (`Builder::build().await`, `conn.execute(..).await`); its default feature set includes replication/remote support and their async stack ([libsql docs](https://docs.rs/libsql/0.10.0/libsql/)) |
| `redb` | Pure-Rust embedded ACID **key-value** store, MVCC, no SQL | Wrong shape. It is a `BTreeMap`-like KV store, not SQL ([redb docs](https://docs.rs/redb/4.5.0/redb/)); the app would hand-roll tables, indexes and queries |

**Recommendation**

```toml
rusqlite = { version = "0.41", features = ["bundled"] }
```

- `bundled` removes the system-SQLite dependency and gives the same SQLite on macOS, Windows
  and Linux. The cost is a C compile at build time and a slightly larger binary; acceptable
  for a desktop app.
- Do not enable `bundled-full`/`modern-full`; they pull in `chrono`, `csv`, `uuid`, etc. Add
  `backup` later only if the app gets an export/backup feature. In `0.41`, `cache` is a default
  feature, so `prepare_cached` is available without opting in.
- `rusqlite 0.41.1` (28 Oct 2026) requires Rust 1.89.0; the app's 1.99.1 is fine.
- **Version caveat:** the locally cached `rusqlite 0.37.0` bundles SQLite **3.50.2**
  (`libsqlite3-sys-0.35.0/sqlite3/sqlite3.h:149`). `0.41.1` bundles **3.54.1**
  ([libsqlite3-sys 0.39.1 source](https://docs.rs/crate/libsqlite3-sys/0.39.1/source/sqlite3/sqlite3.h)).
  SQLite's WAL-reset bug affected 3.7.0 through 3.51.2 and is fixed in **3.51.3**
  ([WAL §11](https://www.sqlite.org/wal.html#walresetbug)). It only occurs with **two or more
  connections** writing/checkpointing at the same instant. A single-connection app on 0.37 is
  therefore safe, but prefer `0.41` so the bundled engine includes the fix.

## 2. Connection ownership and lifecycle in Rune's `State`/`Cx` model

**Recommendation: one `Connection` in `State`; no pool; never open per operation.**

- `Cx<S>` is only the view context (environment, titlebar insets, caret, layout reads); it has
  no state storage and is rebuilt for views (`crates/rune/src/runtime/cx.rs:33-49`). Do not put
  the database there.
- `State` is the app's `S`: `Runtime<S>` owns `pub state: S`
  (`crates/rune/src/runtime.rs:365-366`), and handlers receive `&mut S`
  (`crates/rune/src/states.rs:23-28`, `:56-58`). Views receive `&S`; that is where DB-backed
  data is read.
- The state lives with the **app**, not the window: closing a window keeps it, and reopening
  shows the same UI (`crates/rune/src/app.rs:1-7`). A connection opened once therefore survives
  window close/reopen and closes when the app quits. That is the right lifetime.
- `rusqlite::Connection` is `Send` but **not `Sync`**
  ([docs.rs 0.41 Connection](https://docs.rs/rusqlite/0.41.1/rusqlite/struct.Connection.html);
  local `rusqlite-0.37.0/src/lib.rs:351` has the `unsafe impl Send`). It cannot be shared across
  threads by reference. A pool would need a `Mutex<Connection>` (which serializes anyway) or one
  connection per thread; neither buys anything for a single-window, single-UI-thread app.
- Opening per operation is worse: it re-parses the schema, re-establishes WAL state, discards
  the prepared-statement cache, and adds a file open to every click.

Open once during state construction, before the first frame:

- `AppSpec::init` is `fn() -> S` (`crates/rune/src/tooling.rs:22`). It runs once when the app's
  state is built (`crates/rune/src/app.rs:520-527`), before the window exists. Good place to
  resolve `AppDirs`, open the connection, migrate and load the in-memory model. (The dev
  playground may build fresh state per scene; that is not a production path.)
- `AppSpec::setup` is a plain `fn(&mut S, Waker)` called once per runtime after the state exists
  (`crates/rune/src/tooling.rs:31-32`, `:146-148`). Use it only to install a waker/spawn a
  worker, not to open the DB.
- If the app needs an `AppHandle` in `State` (for a worker), use `App::init`, which can capture
  values (`crates/rune/src/app.rs:274-277`), plus `App::handle()` before `run`
  (`crates/rune/src/app.rs:445-451`). The launcher example does exactly this
  (`examples/launcher/src/main.rs:34-39`, `:137-142`).

Because `init` cannot return a `Result`, model open/migrate failure **in** the state:

```rust
struct State {
    db: Option<Db>,          // None when open/migrate failed
    fatal: Option<DbError>,
    data: Data,              // habits, todos, settings in memory
    banner: Option<String>,  // transient save failure
}
```

Load the data into plain Rust fields at startup and after each successful write. **Never query
the database from `view`**: the view re-runs on every commit, so a query there runs on every
frame and can block rendering. The todo example shows the intended shape: handlers mutate
`&mut State`, views only read (`examples/todo/src/main.rs:21-52`).

If a second window is added later, give each window's state its own connection or, better, keep
one worker connection behind a channel (§6). Multiple SQLite connections are legal, but the
WAL-reset caveat above makes a single writer preferable.

## 3. Database path via `rune::dirs::AppDirs`

`AppDirs` names the platform folders and deliberately **does not touch the disk**; whoever
writes creates the folder (`crates/rune/src/dirs.rs:1-28`). The layout is:

| Folder | macOS / iOS | Windows | Linux / XDG |
| --- | --- | --- | --- |
| config | `~/Library/Application Support/<id>` | `%APPDATA%\<id>` | `$XDG_CONFIG_HOME/<id>` (`~/.config`) |
| data | `~/Library/Application Support/<id>` | `%APPDATA%\<id>` | `$XDG_DATA_HOME/<id>` (`~/.local/share`) |
| cache | `~/Library/Caches/<id>` | `%LOCALAPPDATA%\<id>\Cache` | `$XDG_CACHE_HOME/<id>` |
| state | `~/Library/Application Support/<id>` | `%LOCALAPPDATA%\<id>` | `$XDG_STATE_HOME/<id>` |
| logs | `~/Library/Logs/<id>` | `%LOCALAPPDATA%\<id>\Logs` | `$XDG_STATE_HOME/<id>/logs` |

Source: `crates/rune/src/dirs.rs:10-16`.

**Recommendation**

```rust
const APP_ID: &str = "com.todoist.native";
const DB_FILE: &str = "todoist.sqlite3";

fn open() -> Result<Db, DbError> {
    let dirs = AppDirs::new(APP_ID).ok_or(DbError::NoHome)?;
    std::fs::create_dir_all(dirs.data()).map_err(DbError::Io)?;
    let mut conn = Connection::open(dirs.data().join(DB_FILE)).map_err(DbError::Sqlite)?;
    // ...
}
```

Then, inside `open` after the `Connection::open` line, configure the connection before
migrating:

```rust
conn.busy_timeout(Duration::from_millis(250)).map_err(DbError::Sqlite)?;
let mode: String = conn
    .pragma_update_and_check(None, "journal_mode", "wal", |r| r.get(0))
    .map_err(DbError::Sqlite)?;
if mode != "wal" {
    // WAL unavailable (e.g. a network home); log it and stay in rollback mode.
}
conn.pragma_update(None, "synchronous", "normal").map_err(DbError::Sqlite)?;
conn.pragma_update(None, "foreign_keys", "on").map_err(DbError::Sqlite)?;
migrate(&mut conn)?;
```

`bundled` compiles SQLite with `SQLITE_DEFAULT_FOREIGN_KEYS=1`
(`libsqlite3-sys-0.35.0/build.rs:126`), so foreign keys happen to be on by default here; still
set `PRAGMA foreign_keys=ON` explicitly, because system SQLite defaults to OFF and the pragma is
per connection ([pragma foreign_keys](https://www.sqlite.org/pragma.html#pragma_foreign_keys)).

- **Use `data()`, not `config()`.** The database is the user's records; on Linux `data` is
  `~/.local/share` and `config` is `~/.config`. Settings live in the same database, so they
  belong with the data too. On Windows both map to `%APPDATA%`, which roams with the profile.
  `Prefs` is the thing that uses `config()` (`crates/rune/src/prefs.rs:10-12`).
- **Windows caveat:** `data()` is `%APPDATA%`, which can be a roaming or redirected profile.
  SQLite/WAL must not live on a network share. If roaming profiles matter, use
  `AppDirs::state()` on Windows (`%LOCALAPPDATA%`) and `data()` elsewhere, or at minimum check
  that `PRAGMA journal_mode=WAL` actually returned `wal` and fall back to `DELETE` with a
  warning. `state()` is the same folder as `data()` on macOS and `~/.local/state` on Linux.
- `AppDirs::new` returns `Option`; it is `None` on the web or when no home folder is found
  (`crates/rune/src/dirs.rs:50-55`, `:198-199`). Native should treat `None` as a fatal startup
  error, not silently write to the current directory.
- **Freeze the app id now.** It becomes the folder name; changing it later makes existing data
  appear lost. `map.md:35` still lists "App identity: final bundle id" as open, so choose the
  eventual reverse-DNS id (recommend `com.todoist.native`) before shipping v1. If the bundle id
  must change later, copy/migrate the old `<old-id>` folder to `<new-id>`.
- The id is sanitized by `prefs::sanitize` (`crates/rune/src/dirs.rs:164`;
  `crates/rune/src/prefs.rs:147-153`), but use a clean id with no separators.
- WAL adds `todoist.sqlite3-wal` and `-shm` beside the database while it is open; they are part
  of the persistent state and must be copied with the database, or use SQLite's backup API /
  `VACUUM INTO` for a consistent copy ([WAL §4](https://www.sqlite.org/wal.html#the-wal-file),
  [backup API](https://www.sqlite.org/backup.html)).
- For tests and isolated runs, `RUNE_DIRS_ROOT=<root>` moves every folder under
  `<root>/{config,data,cache,state,logs}/<id>` (`crates/rune/src/dirs.rs:22-26`, `:35`,
  `:192-194`), and `AppDirs::rooted(root, id)` / `AppDirs::from_env(id, lookup)` inject the
  location directly (`crates/rune/src/dirs.rs:57-68`). Prefer those over mutating process env
  in tests (see §9).

## 4. Schema migrations with `PRAGMA user_version`

`PRAGMA user_version` is an application-owned integer in the database header (offset 60);
SQLite itself does not use it ([pragma docs](https://www.sqlite.org/pragma.html#pragma_user_version)).
Use it. Do **not** use `schema_version`: SQLite maintains it for schema changes, and the docs
warn that changing it can cause incorrect results or corruption
([pragma docs](https://www.sqlite.org/pragma.html#pragma_schema_version)).

rusqlite exposes `pragma_query_value(None, "user_version", |row| row.get(0))` and
`pragma_update(None, "user_version", n)` (`rusqlite-0.37.0/src/pragma.rs:143-159`, `:222-243`;
same API on 0.41). `pragma_update` is safe for values: it builds and escapes the PRAGMA rather
than string-formatting SQL.

**Runner**

```rust
const SCHEMA_VERSION: i64 = 1;

fn migrate(conn: &mut Connection) -> Result<(), DbError> {
    let mut version: i64 = conn
        .pragma_query_value(None, "user_version", |r| r.get(0))
        .map_err(DbError::Sqlite)?;

    if version > SCHEMA_VERSION {
        return Err(DbError::NewerSchema { found: version });
    }

    while version < SCHEMA_VERSION {
        let tx = conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(DbError::Sqlite)?;
        match version {
            0 => tx.execute_batch(SCHEMA_V1).map_err(DbError::Sqlite)?,
            _ => unreachable!(),
        }
        tx.pragma_update(None, "user_version", version + 1)
            .map_err(DbError::Sqlite)?;
        tx.commit().map_err(DbError::Sqlite)?;
        version += 1;
    }
    Ok(())
}
```

Rules:

- Set `journal_mode`, `synchronous` and `foreign_keys` **before** the migration transaction.
  `PRAGMA foreign_keys` is a no-op inside a transaction, and `journal_mode=WAL` cannot be set
  inside one ([pragma foreign_keys](https://www.sqlite.org/pragma.html#pragma_foreign_keys),
  [pragma journal_mode](https://www.sqlite.org/pragma.html#pragma_journal_mode)).
- Put the DDL **and** the `user_version` bump in the same transaction. The scratch run confirmed
  that a rolled-back migration leaves both the old schema and the old `user_version` in place
  (`/tmp/opencode/sqlite-test/src/main.rs`).
- Never edit an applied step; add a new step and bump the target. A downgrade (database version
  greater than the app's) is a fatal error: show "created by a newer version", do not run old
  code against a newer schema.
- `execute_batch` runs multiple statements; a failure rolls the whole transaction back. Use it
  for DDL, not for user input.

**v1 schema** (matches the todoist domain: string ids, epoch-millisecond timestamps, date-only
completions; see `~/Code/todiist/src/domain.ts:4-24`):

```sql
CREATE TABLE habit (
    id         TEXT PRIMARY KEY,
    title      TEXT NOT NULL,
    created_at INTEGER NOT NULL
) STRICT;

CREATE TABLE completion (
    habit_id TEXT NOT NULL REFERENCES habit(id) ON DELETE CASCADE,
    date     TEXT NOT NULL,              -- local calendar date, 'YYYY-MM-DD'
    PRIMARY KEY (habit_id, date)
) STRICT;

CREATE INDEX completion_date ON completion(date);

CREATE TABLE todo (
    id           TEXT PRIMARY KEY,
    title        TEXT NOT NULL,
    created_at   INTEGER NOT NULL,
    completed_at INTEGER                 -- NULL = open; epoch ms when done
) STRICT;

CREATE INDEX todo_open ON todo(created_at) WHERE completed_at IS NULL;
CREATE INDEX todo_done ON todo(completed_at) WHERE completed_at IS NOT NULL;

CREATE TABLE settings (
    id         INTEGER PRIMARY KEY CHECK (id = 1),
    appearance TEXT NOT NULL DEFAULT 'system'
               CHECK (appearance IN ('system', 'light', 'dark'))
) STRICT;

INSERT INTO settings (id) VALUES (1);
```

- `STRICT` gives real column types and rejects wrong-typed inserts; available since SQLite
  3.37.0 ([STRICT tables](https://www.sqlite.org/stricttables.html)). Bundled 3.54.1 supports it.
- The `completion` primary key enforces "at most one Completion per date" at the storage layer,
  not just in UI code.
- Store `created_at`/`completed_at` as `INTEGER` epoch milliseconds to match todoist's
  `Schema.Number` fields. Store completion dates as `TEXT` `YYYY-MM-DD` because "Today" is a
  local calendar date, not an instant. Format it with Rune's `LocalTime::at(now_ms)` fields
  (`crates/rune/src/time/local.rs:5-35`) rather than adding `chrono`.
- Optional: set `PRAGMA application_id` to a unique 32-bit id so `file(1)` and other tools
  recognize the database ([application_id](https://www.sqlite.org/pragma.html#pragma_application_id)).
- Optional: add `uuid = { version = "1", features = ["v4"] }` if ids must be generated in Rust
  as strings; integer ids are the leaner alternative if web-data import is never added.

## 5. Transactions and atomic writes

- **One transaction per user action.** Begin with `TransactionBehavior::Immediate` for writes,
  do all statements, then `tx.commit()`. `Transaction` rolls back on drop by default
  (`rusqlite-0.37.0/src/transaction.rs:39-45`, `:242-247`;
  [docs.rs 0.41 Transaction](https://docs.rs/rusqlite/0.41.1/rusqlite/struct.Transaction.html)).
  `IMMEDIATE` takes the write lock up front and fails fast instead of hitting `SQLITE_BUSY`
  mid-transaction when a deferred transaction upgrades
  ([SQLite transactions §2.2](https://www.sqlite.org/lang_transaction.html#deferred_immediate_and_exclusive_transactions)).
- **Never hold a transaction across frames or UI events.** A long-lived read transaction blocks
  WAL checkpoints and can make the WAL grow; a long write transaction blocks other writers
  ([WAL §2.2, §6](https://www.sqlite.org/wal.html)).
- **Do not query in `view`.** Scope prepared statements and collect rows before mutating:
  `Connection::transaction` takes `&mut self`, so an outstanding `Statement`/`Rows` borrowing
  `&Connection` will not compile alongside it. Write repository methods that collect into a
  `Vec` and drop the statement before starting a write transaction.
- **Idempotent completion toggle** (single transaction, unique key does the work):

```rust
fn toggle_completion(&mut self, habit_id: &str, date: &str) -> Result<bool, DbError> {
    let tx = self.conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let removed = tx.execute(
        "DELETE FROM completion WHERE habit_id = ?1 AND date = ?2",
        params![habit_id, date],
    )?;
    let done = if removed == 0 {
        tx.execute(
            "INSERT INTO completion (habit_id, date) VALUES (?1, ?2)",
            params![habit_id, date],
        )?;
        true
    } else {
        false
    };
    tx.commit()?;
    Ok(done)
}
```

  `INSERT OR IGNORE` also works and returns 1 then 0 for a duplicate (verified in the scratch
  project), but the delete/insert form expresses the toggle directly.
- **Todo completion** is an idempotent update: `UPDATE todo SET completed_at = ?1 WHERE id = ?2
  AND completed_at IS NULL`; do not overwrite an existing timestamp (matches todoist's
  `completeTodo`, `~/Code/todiist/src/domain.ts:37-46`).
- **Habit delete** is one `DELETE FROM habit WHERE id = ?1`; `ON DELETE CASCADE` removes its
  completions because `foreign_keys=ON`.
- **Settings** is one `UPDATE settings SET appearance = ?1 WHERE id = 1` (SQLite wraps a single
  statement in an implicit transaction). If a settings change must be atomic with data, put both
  in the same explicit transaction.
- **Durability:** WAL + `synchronous=NORMAL` is atomic and consistent, and transactions survive
  application crashes; a power loss can lose the last transaction(s) but does not corrupt the
  database. `FULL` syncs every commit and adds durability at the cost of an `fsync` per write.
  SQLite calls NORMAL "the best balance" for WAL ([pragma synchronous](https://www.sqlite.org/pragma.html#pragma_synchronous),
  [WAL §2.3](https://www.sqlite.org/wal.html#performance_considerations)). Use NORMAL for v1;
  switch to FULL if losing the last action on power loss is unacceptable.
- **Backups/exports** should use `Connection::backup` (feature `backup`) or `VACUUM INTO`,
  never a plain file copy while WAL is active ([backup API](https://www.sqlite.org/backup.html),
  [WAL §4](https://www.sqlite.org/wal.html#the-wal-file)).

## 6. Blocking I/O vs a worker thread

**Verdict: synchronous calls in handlers are acceptable for v1, with guardrails; use a worker
for long operations and as the measured escape hatch.**

Why acceptable:

- The dataset is a personal habit/todo list: hundreds to low thousands of rows. Indexed reads
  and single-row writes are sub-millisecond in SQLite.
- Writes happen on discrete actions (add, toggle, complete, delete), not per keystroke or per
  frame. A frame at 120 Hz is ~8 ms; a WAL commit at `synchronous=NORMAL` does not `fsync`
  ([WAL §2.3](https://www.sqlite.org/wal.html#performance_considerations)), so a tiny commit is
  far below that.
- Rune handlers run synchronously on the UI thread; there is no async runtime to bridge to.
  `AppSpec::init`/`init` and handlers are plain functions (`crates/rune/src/tooling.rs:17-40`,
  `examples/todo/src/main.rs:21-52`).

Guardrails:

- Set `busy_timeout` short (e.g. 250 ms). rusqlite's default is 5000 ms
  ([docs.rs 0.41 busy_timeout](https://docs.rs/rusqlite/0.41.1/rusqlite/struct.Connection.html#method.busy_timeout));
  a second process holding the DB should not freeze the UI for five seconds. Fail fast and show
  "another copy may be open".
- Leave WAL auto-checkpoint at its default (1000 pages). An occasional commit that triggers a
  checkpoint can be slower ([WAL §2.3](https://www.sqlite.org/wal.html#performance_considerations));
  with a tiny database it is rare. If it shows up in traces, run a `PASSIVE` checkpoint in
  `poll` when idle.
- Never run `integrity_check`, a migration of a large database, a backup/export or a bulk import
  in a handler. Do migrations at startup before the window (they are small for v1); do the rest
  on a worker.
- Measure before adding machinery. If a write exceeds the frame budget, move writes off-thread.

**Worker pattern that fits Rune** (the same shape as Rune's image decoder,
`crates/rune/src/image.rs:145-175`):

1. Keep the already-open `Db` in `State` as `Option<Db>` during `init`; do the initial load
   synchronously.
2. `AppSpec::setup(s, waker)` takes the connection, creates `mpsc` channels, and spawns one
   named thread. `Connection` is `Send`, so it can move into the thread; it is not `Sync`, so it
   stays owned by exactly one thread.
3. `State` keeps `db_tx: mpsc::Sender<DbCommand>` and `db_rx: mpsc::Receiver<DbEvent>`.
4. The worker executes each command, sends an event, then calls `waker()`.
5. `AppSpec::poll(s, t, tx) -> bool` drains `db_rx` with `try_recv`, applies events, and returns
   `true` when state changed. Rune's `poll` runs each frame and its return value says whether to
   re-run the view (`crates/rune/src/tooling.rs:33-35`; example:
   `examples/video-player/src/main.rs:33-45`). The waker wakes the event loop so `poll` runs even
   while the window is hidden (`crates/rune/src/app.rs:545-549`).

```rust
fn setup(s: &mut State, waker: rune::Waker) {
    let conn = s.db.take().expect("opened in init").conn;
    let (tx, rx) = std::sync::mpsc::channel::<DbCommand>();
    let (event_tx, event_rx) = std::sync::mpsc::channel::<DbEvent>();
    std::thread::Builder::new()
        .name("todoist-db".into())
        .spawn(move || {
            for cmd in rx {
                let event = run(conn, cmd); // owns the connection
                let _ = event_tx.send(event);
                waker();
            }
        })
        .expect("db worker");
    s.db_tx = tx;
    s.db_rx = event_rx;
}

fn poll(s: &mut State, _t: f64, _tx: &mut Tx) -> bool {
    let mut changed = false;
    while let Ok(event) = s.db_rx.try_recv() {
        s.apply(event);
        changed = true;
    }
    changed
}
```

Alternative: `AppHandle::update` runs a `Send + 'static` closure on the UI thread, in call order
(`crates/rune/src/app.rs:641-650`), and `AppHandle` is `Send + Sync` even when `S` is not
(`crates/rune/src/app.rs:860-864`). It is convenient for one-shot results but requires obtaining
the handle before state creation (`App::handle()`, `crates/rune/src/app.rs:445-451`) and storing
it in `State` (launcher pattern, `examples/launcher/src/main.rs:34-39`, `:137-142`). The
waker + `poll` pattern avoids that plumbing and matches `ImageCache`.

Do not add a pool. One worker with one connection serializes writes exactly as SQLite does, with
no `Mutex` and no connection churn.

## 7. Error handling and user-visible failure states

Wrap `rusqlite::Error` in an app error type; `rusqlite::Error` is `#[non_exhaustive]`
(`rusqlite-0.37.0/src/error.rs:13-14`), so never match it exhaustively. Classify
`Error::SqliteFailure(err, msg)` by `err.code` (`ErrorCode` is re-exported at
`rusqlite-0.37.0/src/lib.rs:83`; variants in `libsqlite3-sys-0.35.0/src/error.rs:8-47`).

```rust
enum DbError {
    NoHome,
    Io(std::io::Error),
    Sqlite(rusqlite::Error),
    NewerSchema { found: i64 },
}

impl From<rusqlite::Error> for DbError {
    fn from(e: rusqlite::Error) -> Self { DbError::Sqlite(e) }
}
impl From<std::io::Error> for DbError {
    fn from(e: std::io::Error) -> Self { DbError::Io(e) }
}
```

Suggested user-visible states:

| Failure | Detection | UX |
| --- | --- | --- |
| No home / no writable data folder | `AppDirs::new` returns `None`, `create_dir_all`/`CannotOpen`/`PermissionDenied` | Fatal startup screen with the attempted path; Quit. Do **not** fall back to an in-memory DB, which would silently lose data |
| Migration failed | any error inside `migrate` | Fatal: "todoist couldn't upgrade its data. Your existing data is unchanged." (the transaction rolled back); Retry/Quit |
| Database newer than app | `user_version > SCHEMA_VERSION` | Fatal: "This data was created by a newer version of todoist." |
| Locked/busy | `DatabaseBusy` / `DatabaseLocked` | Banner: "Another copy of todoist may be open." Retry; short `busy_timeout` prevents a long freeze |
| Disk full / I/O error | `DiskFull` / `SystemIoFailure` / `ReadOnly` | Banner with the cause; keep the in-memory model unchanged; allow Retry |
| Corrupt / not a database | `DatabaseCorrupt` / `NotADatabase` | Fatal, keep the file and show its path; offer Quit. Never auto-delete or auto-replace it |
| Constraint violation | `ConstraintViolation` | Treat as a bug: log it, show a generic "Couldn't save that change"; do not crash |
| Anything else | wildcard | Log the full error; generic banner |

The fatal screen can quit from a handler with `Tx::quit`
(`crates/rune/src/el/tx.rs:193`) or from outside with `AppHandle::quit`
(`crates/rune/src/app.rs:618`). A Retry button can call the same open/migrate path again and
replace the fatal state on success.

Two rules matter:

1. **Write pessimistically.** Execute the database write first; only update the in-memory model
   after it commits. On error, leave the UI showing the old value and surface the banner. Rune's
   `Prefs` does the opposite (it sets the value in memory even when the save fails,
   `crates/rune/src/prefs.rs:92-97`); that is fine for a settings cache but wrong when SQLite is
   the source of truth.
2. **Do not copy `Prefs`' corrupt-file recovery.** `Prefs` moves an unparseable file to
   `.bad` and starts empty (`crates/rune/src/prefs.rs:115-125`). For the database, that silently
   discards the user's habits and todos. Keep the file, show the error, and let the user decide.

Log the full error (with path and SQLite code) to `AppDirs::logs()`
(`crates/rune/src/dirs.rs:92`); show a short message in the UI. The logs folder is not created
for you, so `create_dir_all` it before the first write. On the error screen, fall back to the
system appearance so the app can render before settings are readable.

## 8. Settings in the same SQLite store

The user chose one store for all persisted data, so do **not** keep product settings in
`rune::prefs::Prefs` (JSON in the config folder, separate from the database;
`crates/rune/src/prefs.rs:1-20`). Use the `settings` table above.

- v1 needs only `appearance` (`system`/`light`/`dark`). A single-row table with a `CHECK`
  constraint is simpler and type-safe than a generic key/value table. If settings proliferate,
  either `ALTER TABLE settings ADD COLUMN ...` in a migration or switch to
  `setting(key TEXT PRIMARY KEY, value TEXT NOT NULL)` with typed parsing.
- Read settings immediately after migration, before the first view. If the DB failed to open,
  use `Appearance::System` for the error screen.
- In the view, resolve `System` through Rune's environment, not a stored boolean:
  `Cx::system_dark()` reports the OS appearance and a change marks the runtime dirty, so the
  view re-runs (`crates/rune/src/runtime/cx.rs:95-97`;
  `crates/rune/src/runtime/system_settings.rs:24-29`). `Light`/`Dark` override it. This keeps the
  persisted choice (System) distinct from the resolved theme, matching the glossary in
  `CONTEXT.md`.
- Write a settings change in the same pessimistic order: DB update, then in-memory value, then
  the view re-runs. A failed write keeps the old Appearance and shows a banner.
- Window geometry is still "not yet specified" (`map.md`); if added later it can live in the
  same `settings` table or a small `window_state` table. `Prefs` remains fine for dev-only state
  such as Rune playground folds (`crates/rune/README.md:2525`).

## 9. Testing with in-memory and temp databases

Design for testability by separating path resolution from connection opening:

```rust
impl Db {
    fn open() -> Result<Db, DbError> { Db::open_at(&data_dir()?.join(DB_FILE)) }
    fn open_at(path: &Path) -> Result<Db, DbError> { /* pragmas + migrate */ }
}
```

- **Repository tests** use `Connection::open_in_memory()` (`rusqlite-0.37.0/src/lib.rs:425`),
  run `migrate`, and exercise the repository functions. In-memory databases report
  `journal_mode = memory` (or `off`), and WAL cannot be enabled on them
  ([pragma journal_mode](https://www.sqlite.org/pragma.html#pragma_journal_mode);
  `rusqlite-0.37.0/src/lib.rs:1700-1717`; verified). Do not assert WAL in these tests.
- **File-backed tests** use a per-test temp directory. `tempfile::tempdir()` is the simplest
  (dev-dependency); Rune's own tests use a process-id-named `std::env::temp_dir()` directory
  with a `Drop` cleanup (`crates/rune/src/prefs.rs:166-174`). File tests are where you assert
  WAL, close/reopen persistence, and sidecar behavior.
- **Path tests** use `AppDirs::rooted(dir.path().to_path_buf(), APP_ID)` or
  `AppDirs::from_env(APP_ID, |k| ...)` with a fake environment
  (`crates/rune/src/dirs.rs:57-68`). Do **not** call `std::env::set_var` in tests: the app is
  edition 2024, tests run in parallel, and the process environment is shared. `RUNE_DIRS_ROOT`
  is useful for a whole isolated test run (`crates/rune/src/dirs.rs:22-26`, `:35`).
- **Rune headless UI tests** construct `Runtime::new(State::for_test(), view, size, env)`
  (`crates/rune/src/runtime.rs:798-800`), call `frame`, use `find`/`pointer_down`/`pointer_up`,
  and assert `rt.state` (`pub state`, `crates/rune/src/runtime.rs:365-366`). The app's existing
  switch test is the pattern (`src/main.rs:67-90`). `State::for_test()` should use an in-memory
  DB so tests never touch the user's real `AppDirs`.
- **Deterministic time:** pass `now_ms` and `today` into repository methods instead of reading
  the clock inside them. For tests, derive the date with `LocalTime::at_offset(now_ms, 0)`
  (`crates/rune/src/time/local.rs:33-35`) so the result does not depend on the machine's zone.
  This also makes "Today" refresh logic testable at midnight.
- **Deterministic ordering:** every list query should `ORDER BY created_at, id` (or an explicit
  position); SQLite does not guarantee row order otherwise.
- **Test list:**
  - fresh DB migrates 0 → 1; re-running `migrate` is a no-op; `user_version` is 1.
  - a failing migration leaves `user_version` and schema unchanged (the scratch project verifies
    this behavior).
  - `user_version > SCHEMA_VERSION` is refused.
  - duplicate completion insert is idempotent; toggling removes it.
  - deleting a habit cascades its completions; foreign keys are on.
  - todo completion is idempotent and does not overwrite `completed_at`.
  - settings round-trip; invalid appearance is rejected/defaulted.
  - close/reopen a file DB preserves rows; WAL sidecars exist while open and disappear on clean
    close (verified in the scratch project).
  - a read-only/unopenable path produces the fatal state, not a panic or an in-memory fallback.
  - a headless UI click toggles a habit and writes the DB.

## 10. Recommended integration shape

```text
src/main.rs          AppSpec, State, view, App::init/State::new
src/db/mod.rs        Db::open/open_at, pragmas, DbError, migrations
src/db/migrate.rs    SCHEMA_V1, migrate()
src/db/habits.rs     load_habits, add_habit, delete_habit, toggle_completion
src/db/todos.rs      load_todos, add_todo, complete_todo
src/db/settings.rs   get_appearance, set_appearance
src/model.rs         Habit, Todo, Data, Appearance
```

- `State::new()` resolves `AppDirs`, opens/migrates the DB, loads `Data`, and stores either the
  ready state or a fatal error.
- Handlers call repository methods on `&mut State`, write first, then mutate the in-memory
  `Data`.
- `view` reads only `Data` and `Cx` (`cx.system_dark()` for System appearance).
- `AppSpec::setup` is unused in v1; add it only if a worker is introduced.
- Keep `rusqlite` calls out of `view` and out of `Drop` impls that run during rendering.

## Risks and open questions

- **App id must be frozen** before real users have data. `map.md:35` still lists it as open.
- **Network home directories:** WAL does not work over network filesystems
  ([WAL §1](https://www.sqlite.org/wal.html#overview)). `AppDirs::new` uses the home folder, so a
  corporate network home could return a non-`wal` mode. Check the return of
  `PRAGMA journal_mode=WAL`; if it is not `wal`, continue in rollback mode (`DELETE`) and log it,
  rather than failing startup.
- **Windows roaming profiles:** `%APPDATA%` (`data()`) can be redirected to a network share.
  Prefer `AppDirs::state()` (`%LOCALAPPDATA%`) on Windows if roaming profiles are supported, or
  verify WAL and fall back to `DELETE` with a warning.
- **Durability:** `synchronous=NORMAL` can lose the last transaction on power loss. If that is
  unacceptable, use `FULL` and accept an `fsync` per write.
- **Second app instance:** SQLite permits multiple processes, but the app's UI assumes one
  writer. A short `busy_timeout` plus a "close the other copy" banner is enough for v1; a
  single-instance guard is a later decision.
- **Backup/repair UX** is out of scope for this ticket (`map.md`), but the file layout and
  `user_version` make it straightforward later.
- **Bundled SQLite version** should be kept current enough to include the WAL-reset fix
  (3.51.3+). `0.41.1` bundles 3.54.1.

## Sources

Rune (pinned `d03349e25189ce1edc8c26ada6bf6d4aac72c826`, local checkout `/tmp/opencode/rune`):

- `crates/rune/src/dirs.rs:1-28` — folder layout, `RUNE_DIRS_ROOT`, "nothing touches the disk".
- `crates/rune/src/dirs.rs:35`, `:50-68`, `:79-102`, `:162-174`, `:189-199` — `AppDirs::new`,
  `from_env`, `rooted`, `data()`/`config()`, sanitization, root resolution, web `None`.
- `crates/rune/src/prefs.rs:1-20`, `:34-51`, `:60-78`, `:86-97`, `:108-145`, `:147-153`,
  `:166-174` — `Prefs` JSON-in-config, atomic temp+rename, corrupt `.bad`, test temp-dir pattern.
- `crates/rune/src/tooling.rs:17-40`, `:114-150` — `AppSpec` fields (`init`, `view`, `setup`,
  `poll`), `set_app_id`, `runtime_for` calling `setup` with the waker.
- `crates/rune/src/app.rs:1-17`, `:274-277`, `:445-451`, `:520-527`, `:531-549`, `:641-650`,
  `:860-864` — state lifetime, `App::init`, `App::handle`, `into_parts`, `AppHandle::wake`,
  `AppHandle::update`, `AppHandle` `Send + Sync`.
- `crates/rune/src/runtime.rs:365-366`, `:798-800` — `Runtime.state`, `Runtime::new` for tests.
- `crates/rune/src/runtime/cx.rs:33-49`, `:95-97` — `Cx` fields (no state), `Cx::system_dark`.
- `crates/rune/src/runtime/system_settings.rs:24-29` — `set_system_dark` marks the runtime dirty.
- `crates/rune/src/states.rs:23-28`, `:56-58` — handlers get `&mut S`.
- `crates/rune/src/image.rs:145-175` — worker threads + `Waker` pattern.
- `crates/rune/src/time/local.rs:5-35` — `LocalTime` fields, `at`, `at_offset`.
- `examples/todo/src/main.rs:21-52`, `:62-64` — handlers mutate `&mut State`, view reads.
- `examples/video-player/src/main.rs:33-45`, `:76` — `setup`/`poll` with a waker.
- `examples/launcher/src/main.rs:34-39`, `:137-142` — `AppHandle` stored in state.
- `crates/rune/README.md:2525` — `Prefs` used for playground folds.
- `changelog/unreleased/2026-11-07-app-dirs.md:1-9` — `AppDirs` summary.

rusqlite / SQLite:

- `rusqlite 0.37.0` local source at
  `~/.cargo/registry/src/index.crates.io-*/rusqlite-0.37.0`:
  `src/lib.rs:83`, `:345-351`, `:425`, `:440`, `:523`, `:595`, `:659`, `:789`, `:1156-1157`,
  `:1224-1231`, `:1700-1717`; `src/busy.rs:20-26`; `src/pragma.rs:143-159`, `:222-243`;
  `src/transaction.rs:8-19`, `:39-45`, `:106-125`, `:242-247`, `:415-430`, `:465`;
  `src/error.rs:13-14`, `:401`.
- `libsqlite3-sys 0.35.0` local source: `src/error.rs:8-47`; `build.rs:126`
  (`-DSQLITE_DEFAULT_FOREIGN_KEYS=1`); `sqlite3/sqlite3.h:149` (SQLite 3.50.2).
- rusqlite 0.41.1 API and auto traits:
  <https://docs.rs/rusqlite/0.41.1/rusqlite/struct.Connection.html>
  (`Send`, `!Sync`, `busy_timeout`, `pragma_update`, `transaction`),
  <https://docs.rs/rusqlite/0.41.1/rusqlite/struct.Transaction.html>,
  <https://docs.rs/rusqlite/0.41.1/rusqlite/enum.Error.html>.
- libsqlite3-sys 0.39.1 bundled SQLite 3.54.1:
  <https://docs.rs/crate/libsqlite3-sys/0.39.1/source/sqlite3/sqlite3.h>.
- SQLite, "Appropriate Uses For SQLite": <https://www.sqlite.org/whentouse.html>.
- SQLite, "Write-Ahead Logging": <https://www.sqlite.org/wal.html> (advantages, one writer,
  checkpoints, NORMAL, sidecar files, WAL-reset bug §11).
- SQLite PRAGMA docs: <https://www.sqlite.org/pragma.html#pragma_user_version>,
  <https://www.sqlite.org/pragma.html#pragma_journal_mode>,
  <https://www.sqlite.org/pragma.html#pragma_synchronous>,
  <https://www.sqlite.org/pragma.html#pragma_foreign_keys>,
  <https://www.sqlite.org/pragma.html#pragma_schema_version>,
  <https://www.sqlite.org/pragma.html#pragma_application_id>.
- SQLite, "Transactions": <https://www.sqlite.org/lang_transaction.html>.
- SQLite, "STRICT Tables": <https://www.sqlite.org/stricttables.html>.
- SQLite, "Backup API": <https://www.sqlite.org/backup.html>.

Alternatives:

- sqlx 0.9.0: <https://docs.rs/sqlx/0.9.0/sqlx/> (async toolkit; runtime support; SQLite pool
  needs a runtime).
- libsql 0.10.0: <https://docs.rs/libsql/0.10.0/libsql/> (async builder/execute; embedded
  replicas and remote databases).
- redb 4.5.0: <https://docs.rs/redb/4.5.0/redb/> (pure-Rust ACID embedded key-value store).

Scratch verification:

- `/tmp/opencode/sqlite-test/src/main.rs` — WAL, `synchronous`, `foreign_keys`, transactional
  `user_version`, idempotent insert, in-memory journal mode, sidecar cleanup.
- `/tmp/opencode/sqlite-test/Cargo.toml` — `rusqlite = { version = "0.41", features = ["bundled"] }`.
