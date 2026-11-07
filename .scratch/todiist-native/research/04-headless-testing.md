# Headless testing in Rune

Research for ticket 04. Rune is pinned at
`d03349e25189ce1edc8c26ada6bf6d4aac72c826` (`/tmp/opencode/rune`); the
Foldkit tests are from `/home/jw/Code/todoist` (`scene.test.ts`,
`story.test.ts`).

## Short answer

Rune has a real headless runtime, not a DOM emulator. You construct
`Runtime<S>` with a state value and a view function, call `frame(dt)` to lay
out and paint, then inspect `elements()`, `accessibility_json()`, or send
pointer/key events. There is no built-in `scene(...)`/`story(...)` DSL, no
`role(...)`/`text(...)` query language, and no command/effect test harness.
Those are small helpers you write once.

The clean port is:

- **Scene tests** (`scene.test.ts`) become `Runtime` tests: seed `State`,
  `frame(0)`, assert the element/accessibility tree, click or type, assert
  state and view.
- **Story tests** (`story.test.ts`) should **not** go through the runtime at
  all. Put the transition logic in a pure `update(&mut State, Msg) -> Vec<Effect>`
  (or plain domain functions plus a `Store` seam) and test it directly,
  including effects. Reserve `Runtime` for view wiring.
- **Persistence** is tested with `rusqlite::Connection::open_in_memory()` when
  the code takes `&Connection`, or a `tempfile::tempdir()` file when the code
  owns a path or reopens connections.
- **Time** is injected as data (`today: String`, `now_ms: i64`, or a
  `fn() -> i64` in state), never read from the OS inside a handler.
  `rune::LocalTime::at_offset(ms, offset)` gives deterministic calendar fields.
- **PNG snapshots** use the `--snap` CLI path (with `AppSpec::scenes`) or a
  small `Gpu::headless()` render helper in a test. Element/accessibility
  assertions are more stable and should carry most of the suite.

## 1. The headless runtime

`Runtime::new` / `Runtime::with_text` build a runtime with no window, no
display and no event loop:

- `crates/rune/src/runtime.rs:798` `Runtime::new(state, view, viewport, env)`
- `crates/rune/src/runtime.rs:802` `Runtime::with_text(...)`
- `crates/rune/src/runtime/frame.rs:292` `frame(dt)` lays out, runs queued
  handlers, re-runs the view if state changed, and builds instances.
- `crates/rune/src/runtime/frame.rs:284` `settle_all()` lands every animation
  before the next frame; use it before asserting settled colours/rects or
  before a PNG.
- `crates/rune/src/runtime/frame.rs:116` `invalidate()` marks state changed
  outside a handler.
- `crates/rune/src/runtime/frame.rs:123` `update(|state, tx| ...)` changes
  state from outside a handler and marks the frame dirty.

The runtime's clock is virtual headless: `frame(dt)` advances it, and
`AppSpec::poll(state, clock, tx)` receives that clock (`crates/rune/README.md`
"App hooks", lines 415-421; `crates/rune/src/runtime.rs:400`). This is an
animation clock in seconds, **not** a wall-clock epoch, so calendar time must
come from the app (see §8).

`Runtime::new` uses `TextSystem::default()` (Inter). If the app supplies custom
fonts through `AppSpec::fonts`, build tests with
`App::new(spec).headless_runtime(size, env)`, which applies the spec's init,
fonts, `setup`, `poll` and `on_key` the way a headless render does
(`crates/rune/src/playground/testing.rs:13-31`; documented at
`crates/rune/README.md:2594-2611`). If tests need to inject a fake store or
clock and `AppSpec::init` is a plain `fn() -> S` (`crates/rune/src/tooling.rs:22`),
construct `Runtime` directly from a test-built `State` and assign
`rt.poll`/`rt.on_key` yourself.

A typical fixture:

```rust
use rune::{Cx, El, Env, Runtime};

fn runtime(state: State) -> Runtime<State> {
    let mut rt = Runtime::new(state, view, (1100.0, 720.0), Env::new(false, 1.0));
    rt.poll = Some(poll);
    rt.on_key = Some(on_key);
    rt.frame(0.0);
    rt.settle_all();
    rt.frame(0.0);
    rt
}
```

`Env::new(system_dark, scale)` is the OS appearance and pixel scale
(`crates/rune/src/runtime/cx.rs:5-12`). Headless tests normally use scale 1
for speed; snapshots often use 2 to match a Retina window.

The existing examples to copy are:

- `examples/hello/src/main.rs:34-55`: tap the `switch`, assert state and the
  knob's spring travel.
- `examples/todo/src/main.rs:21-64`: keyed rows, a progress bar, a scrolling
  list; the target app's shape is very close to this.
- `examples/settings/src/main.rs:45-59`: a pointer test that drags a slider
  and cancels with Escape.
- The starter's own test is `src/main.rs:67-90`: `Runtime::new`, `rt.find`,
  `pointer_down`/`pointer_up`, six frames, then a state assertion. It is the
  smallest working example for this repo.

## 2. Finding and asserting elements

Rune's element tree is `Runtime::elements() -> Vec<ElementInfo>`
(`crates/rune/src/runtime/elements.rs:196`). Each `ElementInfo` has
`key`, `path`, `role`, `label`, `text`, `rect`, `target`, `opacity`,
`focused`, `focusable`, `inert`, `expanded`, `item_selected`, `caret`, etc.
(`crates/rune/src/runtime/elements.rs:7-76`).

Useful lookups:

```rust
// Centre of the first element whose key is "settings" (or path suffix
// "habit-1/day-2026-07-26" when the string contains '/').
let (x, y) = rt.find("settings").expect("settings control");

// Drawn rect and effective opacity, by exact key.
let (rect, opacity) = rt.presented("theme-switch").unwrap();

// Full element list, for text/role/label assertions.
let row = rt.elements().into_iter()
    .find(|e| e.key.as_deref() == Some("habit-1"))
    .expect("habit row");

// Hit testing.
let picked = rt.element_at(x, y).and_then(|p| p.key().map(str::to_owned));
assert!(rt.contains("theme-switch", x, y));
```

- `find` matches a key exactly, or a path/path suffix when the query contains
  `/`; exiting elements are treated as gone (`elements.rs:369-380`).
- `presented` matches an exact key and includes exiting elements
  (`elements.rs:382-387`).
- `element_at` is box geometry in paint order, not pixel/alpha picking
  (`elements.rs:389-403`).
- `find` does **not** search role or accessible name. There is no
  `find_by_role`/`find_by_name` API. Use the accessibility JSON (below) or
  filter `elements()` by `role`/`label`/`text`.

### Accessibility tree

Every window and headless runtime can produce the AccessKit tree without a
native accessibility client:

- `Runtime::accessibility_tree() -> accesskit::TreeUpdate`
  (`crates/rune/src/a11y/tree.rs:263`)
- `Runtime::accessibility_json() -> serde_json::Value`
  (`crates/rune/src/a11y/tree.rs:273`) — nested role, key, name, value,
  description, placeholder, states, actions, bounds, focus.
- `Runtime::accessibility_action(key, action, data)` runs the same handlers a
  pointer/keyboard user reaches (`crates/rune/src/a11y/actions.rs:121`). Use
  it for the accessibility path, e.g.
  `rt.accessibility_action("add-habit", rune::accesskit::Action::Click, None)`,
  or use pointer events when you want to exercise hit testing and focus.

This is the closest analogue to Foldkit's `role(...)`, `text(...)`,
`placeholder(...)` and `toExist`/`toBeAbsent`. A small helper module is all
that is missing:

```rust
use serde_json::Value;

fn walk<'a>(v: &'a Value, f: &mut impl FnMut(&'a Value)) {
    f(v);
    for c in v["children"].as_array().into_iter().flatten() {
        walk(c, f);
    }
}

fn find_key<'a>(v: &'a Value, key: &str) -> Option<&'a Value> {
    if v["key"] == key { return Some(v); }
    v["children"].as_array()?.iter().find_map(|c| find_key(c, key))
}

fn find_role_name<'a>(v: &'a Value, role: &str, name: &str) -> Option<&'a Value> {
    if v["role"] == role && v["name"] == name { return Some(v); }
    v["children"].as_array()?.iter().find_map(|c| find_role_name(c, role, name))
}

fn states(v: &Value) -> Vec<&str> {
    v["states"].as_array().map_or(Vec::new(), |s| s.iter().filter_map(Value::as_str).collect())
}
```

`accessibility_json()` returns `serde_json::Value`; add `serde_json = "1"` as a
dev-dependency so the helpers can name the type. (Rune depends on it already,
but does not re-export it.)

Then a scene assertion reads like Foldkit:

```rust
let tree = rt.accessibility_json();
assert!(find_role_name(&tree, "heading", "Habits").is_some());
assert!(find_role_name(&tree, "link", "Todos").is_some());
assert!(find_role_name(&tree, "link", "Done").is_some());
assert_eq!(find_key(&tree, "new-habit").unwrap()["placeholder"],
           "e.g. Drink 2L of water");
assert!(find_key(&tree, "theme-switch").is_some());
```

Rune's own tests are the model:

- `crates/rune/src/a11y/tests.rs:41-100` builds a form and asserts role, name,
  value, states, actions and bounds.
- `crates/rune/src/a11y/tests.rs:102-144` runs `accessibility_action` for
  click, context menu, expand, increment and set-value.
- `crates/rune/src/a11y/tests.rs:327-345` asserts a modal is named `dialog`,
  has state `modal`, and that the background leaves the tree.
- `crates/rune-kit/tests/a11y/support.rs:71-152` has the reusable helpers
  (`node`, `with_role`, `named`, `states`, `actions`, `tap`, `focused`).
- `crates/rune-kit/tests/a11y/overlays.rs:34-51` tests a dialog by clicking
  the opener, asserting `dialog`/`modal`, then Escape.

For role/name/placeholder queries, the accessibility tree is better than
`ElementInfo`: a button's accessible name is its label *or its inner text*
(`crates/rune/README.md:2255-2268`), which `ElementInfo::label` alone does not
compute.

### Tree snapshots (JSON)

`crates/rune-kit/tests/a11y/support.rs:166-202` shows a good golden pattern:
strip layout-dependent fields (`bounds`, `scroll`, `selection`, `shortcut`),
compare pretty JSON against `tests/a11y/golden/<name>.json`, and let
`RUNE_BLESS=1` rewrite the golden for review. This is much less brittle than
PNG goldens and is a good fit for "empty Habits", "Habits populated",
"settings dialog open", "Todos", and "Done".

The CLI equivalent is `--tree tree.json`, which writes both the element list
and the accessibility tree (`crates/rune/README.md:2327-2330`;
`crates/rune/src/tooling/trace.rs:292-380`). `crates/rune/tests/multi_state_windows.rs:19-38`
shows a test running an app with `--tree` and reading the JSON back.

## 3. Clicking and typing

### Pointer

`Runtime` has the real pointer path:

- `pointer_move(x, y)` — `crates/rune/src/runtime/input/pointer.rs:8`
- `pointer_down(x, y)` — `pointer.rs:152`
- `pointer_up(x, y)` — `pointer.rs:259`
- `wheel(x, y, dy)` — `pointer.rs:390`
- double-click is two down/up pairs inside `rt.double_click_interval`
  (`crates/rune/README.md:2336-2338`)

The standard coordinate helper is in `crates/rune/tests/support/mod.rs:22-27`;
the keyed wrapper you want in this app is:

```rust
fn click(rt: &mut Runtime<State>, key: &str) {
    let (x, y) = rt.find(key).unwrap_or_else(|| panic!("no element {key:?}"));
    rt.pointer_move(x, y);
    rt.pointer_down(x, y);
    rt.pointer_up(x, y);
    rt.frame(0.0);
}
```

`examples/hello/src/main.rs:44-47` and `examples/settings/src/main.rs:48-58`
use exactly this shape. `crates/rune/src/runtime/on_key_tests.rs:61-65` is a
minimal version.

Clicking a text field focuses it through the normal pointer path
(`crates/rune/src/runtime/input/pointer.rs:212-214`); you can also set
`state.field.focused = true` before the first frame
(`crates/rune/tests/tx_blur.rs:24-33`, `crates/rune/tests/caret.rs:43-46`).

### Typing

There are two levels:

- `Runtime::key(KeyEvent { key: Key::Text(s), mods })` sends one logical key
  (`crates/rune/src/runtime/input/keys.rs:258`). `Key::Text` can carry a whole
  string (`crates/rune/src/edit/keys.rs:29-30`), and the editor inserts it, but
  a real window sends one character per key, and the headless `type` script
  expands to one key per character (`crates/rune/README.md:2426-2432`). Loop
  characters when fidelity matters.
- `Runtime::ime(Ime::Commit(s))` commits composed text
  (`crates/rune/src/runtime/input/keys.rs:276`; `crates/rune/tests/caret.rs:53`).
  Use this for CJK/emoji/dead-key style text, or when you want one event.
- `Runtime::paste(text)` routes through the paste path
  (`keys.rs:286`; headless scripts have `{"type": "paste", ...}`,
  `crates/rune/README.md:1236-1237`).

```rust
fn type_into(rt: &mut Runtime<State>, key: &str, text: &str) {
    click(rt, key); // focus the field through the pointer path
    for ch in text.chars() {
        rt.key(KeyEvent { key: Key::Text(ch.to_string()), mods: Mods::default() });
        rt.frame(0.0);
    }
}
```

For a form, either put `.on_submit(|s, tx| ...)` on the field
(`crates/rune/src/el/text.rs:470`) and send `Key::Enter`, or click the Add
button. `crates/rune/tests/tx_blur.rs:46-50` shows Enter running `on_submit`
and then blurring.

Keys for navigation: `Key::Tab`, `Key::Escape`, `Key::Enter`, arrows and Space
follow Rune's routing order (`crates/rune/README.md:210-260`). A focused
control is activated with Space/Enter; a modal handles Escape and traps Tab
(`crates/rune/README.md:200-208`).

### Scripts as an alternative

For visual/timeline tests, `--script` drives the same runtime with JSON events
(`crates/rune/README.md:2314-2380`). Events can target an element by key:
`{"t": 0.1, "type": "tap", "key": "sounds"}` (see
`examples/settings/scripts/toggle.json`). This is excellent for a reproducible
demo/video, but for assertions in `cargo test` the in-process `Runtime` API is
faster and gives you typed state.

## 4. Direct state versus input

Both are useful and they answer different questions.

**Direct state** asks "given this model, does the view show the right thing?"
Use `rt.update` or mutate `rt.state` and `invalidate`:

```rust
rt.update(|s, _| {
    s.habits = vec![habit("habit-1", "Drink water", &[])];
});
rt.frame(0.0);

// Or, if you mutate the field directly:
rt.state.habits.push(habit("habit-2", "Walk", &[]));
rt.invalidate();
rt.frame(0.0);
```

`examples/knobs/src/main.rs:126-130` uses the direct form
(`rt.state.knobs.set(...); rt.invalidate(); rt.frame(...)`).

**Input** asks "does the view wire the handler correctly?" Click/type through
`Runtime`, then assert state and view. Use this for one happy path per
control, not for every transition.

**Pure transitions** ask "is the update logic right?" Keep a reducer:

```rust
#[derive(Debug, PartialEq)]
enum Msg {
    SubmittedNewHabit,
    SucceededCreateHabit { habit: Habit },
    ClickedHabitDay { habit_id: String, date: String },
    // ...
}

#[derive(Debug, PartialEq)]
enum Effect {
    CreateHabit { title: String },
    PersistData { data: PersistedData },
}

fn update(state: &mut State, msg: Msg) -> Vec<Effect> { /* ... */ }
```

The view dispatches messages:

```rust
.on_press(move |s: &mut State| {
    for effect in update(s, Msg::ClickedDeleteHabit { habit_id: id.clone() }) {
        s.effects.push(effect); // or run it immediately
    }
})
```

Then the Foldkit story tests port almost line for line, with no `Runtime`:

```rust
#[test]
fn submitting_a_habit_creates_and_persists() {
    let mut s = base();
    s.new_habit_title = TextEdit::new("  Drink water  ");

    let fx = update(&mut s, Msg::SubmittedNewHabit);
    assert_eq!(s.new_habit_title.text, "");
    assert_eq!(fx, [Effect::CreateHabit { title: "Drink water".into() }]);

    let habit = habit("habit-1", "Drink water", &[]);
    let fx = update(&mut s, Msg::SucceededCreateHabit { habit: habit.clone() });
    assert_eq!(s.habits, [habit.clone()]);
    assert_eq!(fx, [Effect::PersistData { data: PersistedData { habits: vec![habit], todos: vec![] } }]);
}
```

That is the direct analogue of `given` / `message` / `model` /
`Command.expectHas` / `Command.resolve` in `story.test.ts`. If you do not want
a reducer, the fallback is a `Store` trait with a `MemoryStore` fake; handlers
write through it and tests assert the calls. Either way, do not make story
tests depend on pointer coordinates.

## 5. Porting `scene.test.ts`

Give every interactive/asserted element a stable key. Rune's `El::key` is the
automation id (`crates/rune/src/el.rs:1122`); `role`, `label`, `checked`,
`expanded` feed accessibility (`el.rs:1133-1137`, `el/a11y.rs:157`). Keys can
be path-qualified: a habit row key `habit-1` with day cell key
`day-2026-07-26` is addressable as `rt.find("habit-1/day-2026-07-26")`.

Mapping:

| Foldkit scene assertion | Rune port |
| --- | --- |
| `role('heading', { name: 'Habits' })` | `find_role_name(&tree, "heading", "Habits")` |
| `role('link', { name: 'Todos' })` | `find_role_name(&tree, "link", "Todos")` |
| `text('No habits yet. Add your first one above.')` | `find_role_name` / `ElementInfo::text` |
| `placeholder('e.g. Drink 2L of water')` | a11y JSON `placeholder` |
| `type(placeholder(...), 'Drink water')` | click field + `Key::Text` per char |
| `click(role('button', { name: 'Add' }))` | `click(rt, "add-habit")` or Enter on the field |
| `role('button', { name: '2026-07-26, completed' })` | day cell `.role("button").label("2026-07-26, completed")` |
| `click(role('button', { name: 'Delete Drink water' }))` | `.label("Delete Drink water")` + key `delete-habit-1` |
| `Command.expectHas(CreateHabit { title })` | reducer `Effect::CreateHabit { title }` |
| `Command.resolve(...)` | call `update` with the success `Msg` |

Concrete scene test skeleton:

```rust
fn base() -> State {
    State {
        route: Route::Habits,
        habits: vec![],
        todos: vec![],
        new_habit_title: TextEdit::default(),
        new_todo_title: TextEdit::default(),
        today: "2026-07-26".into(),
        ..State::default()
    }
}

#[test]
fn habits_view_renders_nav_and_empty_state() {
    let rt = runtime(base());
    let tree = rt.accessibility_json();
    assert!(find_role_name(&tree, "heading", "Habits").is_some());
    assert!(find_role_name(&tree, "link", "Todos").is_some());
    assert!(find_role_name(&tree, "link", "Done").is_some());
    assert!(find_key(&tree, "empty-habits").is_some());
    assert_eq!(find_key(&tree, "new-habit").unwrap()["placeholder"], "e.g. Drink 2L of water");
}

#[test]
fn adding_a_habit_from_the_form_creates_and_persists_it() {
    let mut rt = runtime(base());
    type_into(&mut rt, "new-habit", "Drink water");
    click(&mut rt, "add-habit");

    let habit = rt.state.habits.first().expect("habit created");
    assert_eq!(habit.title, "Drink water");
    assert!(rt.elements().iter().any(|e| e.text.as_deref() == Some("Drink water")));
    assert_eq!(rt.state.last_effect, Some(Effect::PersistData { /* ... */ }));
}

#[test]
fn clicking_today_toggles_the_day_cell() {
    let mut rt = runtime(base_with_habit("habit-1", "Drink water", &[]));
    click(&mut rt, "habit-1/day-2026-07-26");
    assert_eq!(rt.state.habits[0].completions, ["2026-07-26"]);
    assert!(find_role_name(&rt.accessibility_json(), "button", "2026-07-26, completed").is_some());
}
```

Future days should be inert: render them without `role("button")`/`on_press`,
so they do not appear as actionable nodes. The Foldkit `isFuture` rule is in
`todoist/src/date.ts:35-47` and the view uses a plain `span` for future days
(`todoist/src/view.ts:206-226`).

The day cell's accessible label must include the date and completed state, as
Foldkit does, because that is how the existing tests find it. Give the cell a
key path so two habits with the same date are distinguishable.

## 6. Porting `story.test.ts`

The story tests are pure model/command tests. Their Rune equivalents are:

- `given(Model)` → construct `State`.
- `message(Message.X)` → call `update(&mut state, Msg::X)`.
- `model(m => ...)` → assert `state` fields.
- `Command.expectHas` → assert the returned `Vec<Effect>` (or `Store` calls).
- `Command.resolve(cmd, msg)` → call `update` with the success message.
- `Command.expectNone()` → assert `effects.is_empty()`.

Example, from `story.test.ts:85-117`:

```rust
#[test]
fn clicking_a_day_toggles_its_completion_and_persists() {
    let mut s = base_with_habit("habit-1", "Drink water", &["2026-07-25"]);
    let fx = update(&mut s, Msg::ClickedHabitDay {
        habit_id: "habit-1".into(),
        date: "2026-07-26".into(),
    });
    assert_eq!(s.habits[0].completions, ["2026-07-25", "2026-07-26"]);
    assert_eq!(fx, [Effect::PersistData { data: persisted(&s) }]);
}
```

Empty-title no-op (`story.test.ts:76-83`):

```rust
#[test]
fn submitting_an_empty_habit_title_does_nothing() {
    let mut s = base();
    let fx = update(&mut s, Msg::SubmittedNewHabit);
    assert_eq!(fx, []);
}
```

Routing (`story.test.ts:215-227`) is a reducer message too; the Rune app has
no URL, so it becomes `Msg::Navigate(Route::Todos)` and a `state.route`
assertion. Loaded data (`story.test.ts:229-255`) becomes
`Msg::LoadedData { habits, todos }` and a state assertion.

## 7. SQLite: in-memory and temp-file tests

`rusqlite` (0.37 in this environment) provides:

- `Connection::open_in_memory()` — a fresh in-memory database
  (`~/.cargo/registry/src/index.crates.io-1949cf8c6b5b557f/rusqlite-0.37.0/src/lib.rs:425-430`)
- `Connection::open(path)` — a file database
  (`rusqlite-0.37.0/src/lib.rs:414-419`)
- its own persistence test opens a `tempfile::tempdir()` file, writes, drops
  the connection, reopens and reads
  (`rusqlite-0.37.0/src/lib.rs:1343-1355`)

Recommended split:

1. **Store API takes `&Connection`** (or `&mut Connection`). Then unit tests
   pass `Connection::open_in_memory()`. This is fastest and isolated.
2. **File/path code** (opening the app database, migrations, reopen) uses a
   `tempfile::tempdir()` and a path, exactly like rusqlite's `test_persistence`.
3. **UI/scene tests** use a `Store` trait with a `MemoryStore` (HashMap) or a
   `SqliteStore` over an in-memory connection. They should not need a real
   database file.

```rust
use rusqlite::Connection;

fn test_db() -> Connection {
    let conn = Connection::open_in_memory().unwrap();
    migrate(&conn).unwrap();
    conn
}

#[test]
fn toggling_a_completion_persists() {
    let conn = test_db();
    insert_habit(&conn, &habit("habit-1", "Drink water", &[])).unwrap();

    toggle_completion(&conn, "habit-1", "2026-07-26").unwrap();

    let habits = load_habits(&conn).unwrap();
    assert_eq!(habits[0].completions, ["2026-07-26"]);
}

#[test]
fn settings_default_then_round_trip() {
    let conn = test_db();
    assert_eq!(load_settings(&conn).unwrap().appearance, Appearance::System);

    save_settings(&conn, &Settings { appearance: Appearance::Dark, ..Default::default() }).unwrap();
    assert_eq!(load_settings(&conn).unwrap().appearance, Appearance::Dark);
}
```

Temp-file round trip:

```rust
#[test]
fn data_survives_reopening_the_database() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("todoist.db");
    {
        let conn = Connection::open(&path).unwrap();
        migrate(&conn).unwrap();
        insert_habit(&conn, &habit("habit-1", "Drink water", &[])).unwrap();
    }
    let conn = Connection::open(&path).unwrap();
    assert_eq!(load_habits(&conn).unwrap()[0].title, "Drink water");
}
```

Important caveats:

- **An in-memory database belongs to one connection.** If the app opens a new
  connection per operation, an in-memory test sees an empty database each
  time. Either hold one connection in `State`, pass `&Connection` through the
  store, or use a temp file. SQLite's shared-cache URI
  (`file:memdb?mode=memory&cache=shared`) can share an in-memory DB, but a
  temp file is simpler and exercises the real open path.
- **WAL cannot be enabled on an in-memory database.** SQLite ignores a
  `journal_mode` change other than `MEMORY`/`OFF`; rusqlite documents this in
  its journal-mode test
  (`rusqlite-0.37.0/src/lib.rs:1710-1723`). If production uses WAL, test the
  pragma on a temp-file DB, not in-memory.
- **Migrations**: run `migrate(&conn)` twice and assert it is idempotent, and
  assert `PRAGMA user_version` after each step. Test a v0 → v1 upgrade on a
  temp file, not just a fresh DB.
- **Failure paths**: a `Store` fake returning `Err` is the clean way to test
  the UI's error state; a read-only temp file is a slower integration check.
- `Connection` is `Send` but not `Sync`. If the app writes on a worker thread
  (`rune::Latest`), do not share one connection across threads; open per
  worker or use a dedicated DB thread. Tests for the UI should use the fake
  store, not a cross-thread connection.

The target app currently has no `rusqlite` dependency; ticket 02 owns that
integration. Add `rusqlite = { version = "0.37", features = ["bundled"] }` and
`tempfile` as a dev-dependency when implementing.

## 8. Injecting a fixed date/clock

Rune does not expose a calendar `now()`. `LocalTime` is the calendar helper:

- `rune::LocalTime::at(epoch_ms)` reads the OS zone
  (`crates/rune/src/time/local.rs:29-31`)
- `rune::LocalTime::at_offset(epoch_ms, offset)` takes an explicit offset
  **"for stable output in tests and headless captures"**
  (`crates/rune/src/time/local.rs:33-57`)
- `rune::LocalTime` is re-exported at the crate root
  (`crates/rune/src/lib.rs:309`)

```rust
use rune::LocalTime;

fn date_key(ms: i64, offset_secs: i32) -> String {
    let t = LocalTime::at_offset(ms, offset_secs);
    format!("{:04}-{:02}-{:02}", t.year, t.month, t.day)
}

// 2026-07-26T12:00:00Z
const FIXED_MS: i64 = 1_785_067_200_000;
assert_eq!(date_key(FIXED_MS, 0), "2026-07-26");
```

The app should own time, not call `SystemTime::now()` in handlers:

```rust
type NowFn = fn() -> i64;

struct State {
    today: String,
    now: NowFn, // production: system_now_ms; tests: fixed_now_ms
    // ...
}

impl State {
    fn refresh_today(&mut self) -> bool {
        let next = date_key((self.now)(), LOCAL_OFFSET);
        if next == self.today { return false; }
        self.today = next;
        true
    }
}
```

Why a `fn` pointer in state: `AppSpec::init` and `AppSpec::poll` are plain
`fn` pointers (`crates/rune/src/tooling.rs:22`, `crates/rune/src/runtime.rs:400`),
so a test cannot capture a local clock in them. Putting `now` in `State`
lets tests swap `system_now_ms` for `fixed_now_ms` while production keeps the
same code path. A `Box<dyn Clock>` or a `Cell<i64>` also works; a `fn` pointer
is the smallest.

`today` as a plain `String` is the best test seam because it matches Foldkit's
`Model.today` (`todoist/src/main.ts:20-26`) and the scene tests set it
directly (`scene.test.ts:20-28`).

Midnight rollover and focus refresh:

```rust
fn poll(state: &mut State, _clock: f64, tx: &mut Tx) -> bool {
    if state.refresh_today() {
        tx.wake_after(Duration::from_secs(60)); // re-check next minute
        return true;
    }
    tx.wake_after(Duration::from_secs(60));
    false
}
```

- `Tx::wake_after` schedules the app's `poll` on the unscaled app clock, with
  no timer thread (`crates/rune/src/el/tx.rs:183`; `crates/rune/README.md:415-421`).
  Every due deadline collapses into one poll per frame.
- Focus refresh uses the root `.on_window_focus(...)`
  (`crates/rune/src/el.rs:726`); headless tests inject the same event with
  `Runtime::window_focus(true)` (`crates/rune/src/runtime/frame.rs:50`;
  `crates/rune/README.md:1135-1138`).

Test it:

```rust
#[test]
fn today_rolls_over_when_the_clock_crosses_midnight() {
    let mut s = State::new(fixed_now_day1(), 0);
    s.today = "2026-07-26".into();
    let mut rt = Runtime::new(s, view, (1100.0, 720.0), Env::new(false, 1.0));
    rt.poll = Some(poll);
    rt.frame(0.0);

    rt.state.now = fixed_now_day2; // fn pointer returning 2026-07-27
    rt.frame(1.0 / 60.0);

    assert_eq!(rt.state.today, "2026-07-27");
}
```

`rt.frame(dt)` advances the virtual clock; the poll runs before the frame
(`crates/rune/src/runtime/frame.rs:419-424`). If you need the test to advance
past a scheduled wake, keep calling `frame(dt)`.

## 9. Theme switching and the settings dialog

The Foldkit app has no settings UI; the native app adds one. Use
`examples/settings` as the model (`examples/settings/src/main.rs`):

- `Appearance { Auto, Light, Dark }`; resolve `dark` from `cx.system_dark()`
  for Auto (`examples/settings/src/main.rs:70-78`).
- Theme tokens via `tok::theme(dark)`; accent via `tok::accent(i, dark)`.
- Named scenes for snapshots (`examples/settings/src/main.rs:358-367`).

### Theme switching test

```rust
fn background(rt: &Runtime<State>) -> Color {
    rt.elements().into_iter()
        .find(|e| e.key.as_deref() == Some("app-root"))
        .expect("root").fill
}

#[test]
fn system_appearance_follows_the_os() {
    let mut rt = runtime(state_with(Appearance::System)); // Env::new(false, 1.0)
    assert_eq!(background(&rt), tok::theme(false).bg);

    rt.set_system_dark(true);
    rt.settle_all();
    rt.frame(0.0);
    assert_eq!(background(&rt), tok::theme(true).bg);
}
```

`Runtime::set_system_dark(bool)` changes what `Cx::system_dark()` reports and
marks the view dirty (`crates/rune/src/runtime/system_settings.rs:24-29`).
This is the headless stand-in for the OS appearance notification. The same
pattern applies to reduced motion: `set_system_reduced_motion(bool)`
(`system_settings.rs:65-70`).

Explicit Light/Dark selection:

```rust
#[test]
fn choosing_dark_in_settings_updates_the_theme() {
    let mut rt = runtime(state_with(Appearance::Light));
    click(&mut rt, "settings-open");
    click(&mut rt, "appearance-dark");

    assert_eq!(rt.state.appearance, Appearance::Dark);
    rt.settle_all();
    rt.frame(0.0);
    assert_eq!(background(&rt), tok::theme(true).bg);
}
```

If the view animates colours (`tx.color_motion`, springs), call
`rt.settle_all()` before comparing token fills; otherwise `ElementInfo::fill`
is the in-flight colour.

### Settings dialog test

If using core Rune, make the panel a modal:

```rust
el().key("settings-dialog")
    .role("dialog")
    .label("Settings")
    .modal(true, |s: &mut State| s.settings_open = false)
    .child(/* ... */)
```

`.modal(click_outside, close)` traps Tab, handles Escape, makes the
background inert and restores the opener (`crates/rune/README.md:200-208`;
`crates/rune/src/el.rs:1097`). Rune's focus tests cover the exact behaviour:
Escape closes and returns focus, and background controls are unreachable
(`crates/rune/src/runtime/input/focus.rs:680-760`). The accessibility tree
shows only the dialog and its ancestors while it is open
(`crates/rune/src/a11y/tests.rs:327-345`).

```rust
#[test]
fn settings_dialog_is_modal_and_escape_returns_focus() {
    let mut rt = runtime(base());
    click(&mut rt, "settings-open");
    assert!(rt.state.settings_open);

    let tree = rt.accessibility_json();
    let dialog = find_key(&tree, "settings-dialog").expect("dialog");
    assert_eq!(dialog["role"], "dialog");
    assert_eq!(dialog["name"], "Settings");
    assert!(states(dialog).contains(&"modal"));
    assert!(find_key(&tree, "nav-habits").is_none(), "background leaves the tree");

    rt.key(KeyEvent { key: Key::Escape, mods: Mods::default() });
    rt.frame(0.0);
    assert!(!rt.state.settings_open);
    assert!(rt.elements().iter().any(|e| e.focused && e.key.as_deref() == Some("settings-open")));
}
```

If using `rune-kit`, `Dialog::new("settings", "Settings").open(...).on_close(...)`
gives the same role/name/modal/Escape behaviour; the test shape is in
`crates/rune-kit/tests/a11y/overlays.rs:34-51` (click opener, assert
`dialog`/`modal`, Escape closes).

Persist the Appearance choice in SQLite and test it separately with the store
tests in §7: default is System when the row is absent, and a save/load round
trip returns Dark. Do not test persistence through the dialog and the real
database at the same time; use a `MemoryStore` for the UI test and a real
SQLite test for the store.

If the settings UI is a separate window instead of a modal, it is still
headless-testable: `crates/rune/tests/multi_state_windows.rs:19-38` shows a
multi-window app rendered with `--window KEY` and `--tree`, and
`crates/rune/tests/headless_place.rs` shows window placement. A modal is
simpler and gives focus trap/Escape for free.

## 10. PNG snapshots

There are two supported paths.

### CLI `--snap` (recommended for review and a few regression images)

`AppSpec` declares named scenes (`crates/rune/src/tooling.rs:17-40`,
`scenes` at 24-25). The headless runner applies a scene before the first frame
(`crates/rune/src/tooling.rs:278-292`) and writes a PNG:

```sh
cargo run -- --snap app.png
cargo run -- --snap app-light.png --scene light
cargo run -- --snap app-settings.png --scene settings-open --at 0.4
cargo run -- --tree tree.json
cargo run -- --list-scenes
```

This is documented in `crates/rune/README.md:2314-2330` and in this repo's
`README.md:32-46`. `--at 0.4` is important for a scene with motion: a snap with
no script and no `--at` happens at t=0
(`crates/rune/src/tooling/headless.rs:544-552`), before springs settle.
`--snap` needs a GPU but **not** a display or the XKB library
(`crates/rune/README.md:2312`); on a headless CI box use a software Vulkan
driver (`crates/rune/README.md:2302-2308`).

In a test, the same path is available by running the app with arguments, as
`crates/rune/tests/radial_srgb.rs:33-63` does:

```rust
fn snap_app(app: App<State>, name: &str, extra: &[&str]) -> Vec<u8> {
    let dir = std::env::temp_dir().join(format!("todoist-{name}-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let png = dir.join("snap.png");
    let mut args = vec!["--snap".into(), png.to_str().unwrap().into(), "--scale".into(), "1".into()];
    args.extend(extra.iter().map(|s| s.to_string()));
    app.args(args).run();
    let bytes = std::fs::read(&png).unwrap();
    std::fs::remove_dir_all(&dir).unwrap();
    bytes
}
```

Factor `fn spec() -> AppSpec<State>` and `fn app() -> App<State>` out of
`main` so tests and the binary use the same scenes.

### In-process GPU render (recommended for pixel assertions)

If you want to inspect pixels without spawning the app, render the runtime
directly with `rune::render`:

```rust
use rune::render::{Gpu, OFFSCREEN_FORMAT, Offscreen, Renderer};

fn render(rt: &mut Runtime<State>, w: u32, h: u32) -> Vec<u8> {
    let gpu = Gpu::headless();
    let mut renderer = Renderer::new(&gpu.device, OFFSCREEN_FORMAT);
    let target = Offscreen::new(&gpu.device, w, h);
    renderer.upload_images(&gpu.device, &gpu.queue, &mut rt.images);
    renderer.prepare(&gpu.device, &gpu.queue, &mut rt.text.atlas, &rt.instances, (w, h));
    let mut enc = gpu.device.create_command_encoder(&Default::default());
    renderer.draw(&mut enc, &target.view, rt.clear_color());
    target.copy(&mut enc);
    gpu.queue.submit([enc.finish()]);
    target.read(&gpu.device)
}
```

This is the pattern in `crates/rune/tests/backdrop_blur.rs:10-20`,
`crates/rune/tests/dim_browser.rs:11-29`, and
`crates/rune/src/runtime/tests/secure_text.rs:588-665`. `Gpu::headless()` is
`crates/rune/src/render.rs:491`; `write_png` is `render.rs:1251`;
`OFFSCREEN_FORMAT` is `render.rs:1174`.

What to snapshot for this app:

- `habits-empty`
- `habits-populated` (a few habits, some completions, today marked)
- `todos-active`
- `done-completed`
- `settings-open` with Light, Dark, and System (system-dark true/false)
- maybe `habits-light` / `habits-dark`

Keep PNG goldens to a small set and compare with a tolerance or perceptual
hash. Prefer JSON accessibility goldens (§2) and element assertions for
behaviour; PNGs catch layout/colour regressions but are brittle across GPU
drivers and font versions.

## 11. Headless versus a real window

| Concern | Headless | Needs a real window/session |
| --- | --- | --- |
| Pure reducer/domain logic | Yes, no `Runtime` | No |
| View layout, element tree, accessibility tree | Yes, `Runtime::new` + `frame` | No |
| Pointer, keyboard, IME injection | Yes (`pointer_*`, `key`, `ime`, `window_focus`) | No |
| SQLite in-memory/temp file | Yes | No |
| PNG snapshot | Yes, needs a GPU (`Gpu::headless`/`--snap`) | No display needed |
| Named scenes / `--tree` / `--script` | Yes | No |
| OS accessibility clients (VoiceOver, NVDA, Orca, UIA) | Tree is assertable, but not exposed to the OS | Yes; Rune's own test gates on `RUNE_GUI_TESTS=1` (`crates/rune/tests/accessibility_windows.rs:1-6,64-68`) |
| Native menus, tray, global shortcuts | Some are scriptable (`menu-pick`, `shortcut`), but OS registration needs a session | Yes |
| Native file dialogs | Scripted fixtures / `Runtime::resolve_file_dialog` work headlessly (`crates/rune/README.md:1483-1526`) | Yes for the real dialog |
| System clipboard writes | Requests are recorded; headless never writes the system clipboard (`crates/rune/README.md:407`) | Yes to verify the real pasteboard |
| Drag out / drop from other apps | Scripted drag/drop can exercise handlers | Yes for the OS session |
| Window chrome, traffic lights, drag regions | `--chrome` paints approximations (`crates/rune/README.md:970`) | Yes to verify real AppKit/Win32/X11 chrome |
| OS theme-change notification | Simulate with `set_system_dark(bool)` | Yes to verify the platform notification path |
| Real IME composition | Inject `Ime::Preedit`/`Commit` headlessly | Yes for a real input method |
| Presentation/refresh timing | Virtual clock | Yes; `--native --trace` on a display (`crates/rune/README.md:2460-2472`) |

So: the entire scene/story suite, including the settings dialog, theme
switching, SQLite, and PNG snapshots, can run headlessly. Reserve real-window
tests for OS integration (AccessKit adapters, menus/dialogs/clipboard, chrome,
real IME), and keep them opt-in with an environment gate like Rune does.

## 12. Recommended test layout for this app

```text
src/
  main.rs          // spec()/app(), main, scenes
  state.rs         // State, Route, Appearance, Settings
  update.rs        // Msg, Effect, update(), domain helpers
  view.rs          // view(), keys, roles, labels
  store.rs         // Store trait, SqliteStore, MemoryStore, migrations
  clock.rs         // date_key(), system_now_ms(), LocalTime use
tests/
  scene.rs         // Runtime tests: habits/todos/done/settings
  story.rs         // pure update() tests: messages/effects
  sqlite.rs        // in-memory + temp-file store tests
  snapshots.rs     // a few PNG goldens, ignored unless a GPU is present
  support.rs       // runtime(), click(), type_into(), tree helpers
```

`tests/support.rs` should contain the helpers from §1-§3:

- `runtime(state) -> Runtime<State>` (or `App::new(spec()).headless_runtime`)
- `click(rt, key)`
- `type_into(rt, key, text)`
- `find_key`, `find_role_name`, `states`, `actions`
- `settle(rt)` (`frame(0)`, `settle_all()`, two `frame(dt)`s)
- `golden(name, &tree)` with `RUNE_BLESS=1`, copied from
  `crates/rune-kit/tests/a11y/support.rs:166-202`

One test file can hold all `Runtime` tests; Rune's own test binaries are
single-crate integration tests. Keep pure reducer tests in a separate file so
they run without GPU/font setup and fail fast.

## Sources

Rune (`/tmp/opencode/rune`, rev `d03349e25189ce1edc8c26ada6bf6d4aac72c826`):

- `crates/rune/README.md`: "Accessibility" 2243-2283; "Agent tooling"
  2314-2472; "Text fields" 1177-1237; "Focus and modals" 200-208; "App hooks"
  408-421; "Window focus" 1135-1138; "Testing stories" 2594-2611; headless
  `--snap` needs no display 2312; native file dialog fixtures 1483-1526;
  clipboard 407; reduced motion 1126-1134.
- `crates/rune/src/tooling.rs`: `AppSpec` 17-40; `run` 183; `initial_state`
  278-292; headless runtime construction 135-150.
- `crates/rune/src/runtime.rs`: `Runtime::new` 798; `with_text` 802; `poll`
  field 400; `clock` 402; `on_key` 410.
- `crates/rune/src/runtime/frame.rs`: `window_focus` 50; `invalidate` 116;
  `update` 123; `update_if` 137; `settle_all` 284; `frame` 292; poll 419-424.
- `crates/rune/src/runtime/elements.rs`: `ElementInfo` 7-76; `elements` 196;
  `find` 373; `presented` 384; `element_at` 401; `contains` 455.
- `crates/rune/src/runtime/input/pointer.rs`: `pointer_move` 8; `pointer_down`
  152; `pointer_up` 259; `wheel` 390.
- `crates/rune/src/runtime/input/keys.rs`: `key` 258; `ime` 276; `paste` 286.
- `crates/rune/src/runtime/system_settings.rs`: `set_system_dark` 24;
  `set_system_reduced_motion` 65.
- `crates/rune/src/a11y/tree.rs`: `accessibility_tree` 263;
  `accessibility_json` 273.
- `crates/rune/src/a11y/actions.rs`: `accessibility_action` 121.
- `crates/rune/src/a11y/tests.rs`: role/name/value/action test 70-144; modal
  test 327-345; text field test 259-287.
- `crates/rune/src/a11y/dump.rs`: JSON shape 24-80.
- `crates/rune/src/time/local.rs`: `LocalTime::at` 29; `at_offset` 33-57.
- `crates/rune/src/el.rs`: `key` 1122; `role` 1133; `label` 1137;
  `on_window_focus` 726; `modal` 1097; `text_input` 672.
- `crates/rune/src/el/text.rs`: `on_submit` 470; `placeholder` 347.
- `crates/rune/src/el/a11y.rs`: `checked` 157.
- `crates/rune/src/el/tx.rs`: `wake_after` 183.
- `crates/rune/src/render.rs`: `Gpu::headless` 491; `OFFSCREEN_FORMAT` 1174;
  `Offscreen` 1165; `write_png` 1251.
- `crates/rune/src/playground/testing.rs`: `App::headless_runtime` 13-31.
- `examples/hello/src/main.rs`: view 12-25; test 34-55.
- `examples/todo/src/main.rs`: keyed rows, progress, scroll 21-64.
- `examples/settings/src/main.rs`: appearance resolution 70-78; slider test
  45-59; segmented control 203-250; scenes 358-367.
- `examples/knobs/src/main.rs`: direct state + playground tests 80-140.
- `crates/rune/tests/support/mod.rs`: click/drag/command helpers 1-40.
- `crates/rune/tests/caret.rs`: typing via `Ime` and keys 41-108.
- `crates/rune/tests/tx_blur.rs`: focus + `on_submit` + typing 24-60.
- `crates/rune/tests/auto_grow.rs`: multi-line typing 30-60.
- `crates/rune/tests/backdrop_blur.rs`: GPU render helper 10-20.
- `crates/rune/tests/dim_browser.rs`: GPU render helper 11-29.
- `crates/rune/tests/radial_srgb.rs`: `--snap` helper 13-63.
- `crates/rune/src/runtime/tests/secure_text.rs`: GPU snapshot 588-665.
- `crates/rune/tests/multi_state_windows.rs`: `--tree` from a test 19-38.
- `crates/rune/tests/accessibility_windows.rs`: real-window gate 1-6, 64-68.
- `crates/rune-kit/tests/a11y/support.rs`: query/tap/golden helpers 71-202.
- `crates/rune-kit/tests/a11y/overlays.rs`: dialog test 34-51.

rusqlite (`~/.cargo/registry/src/index.crates.io-1949cf8c6b5b557f/rusqlite-0.37.0`):

- `src/lib.rs`: `Connection::open` 414-419; `open_in_memory` 425-430;
  `test_persistence` 1343-1355; in-memory journal-mode caveat 1710-1723.
- `README.md`: usage example 40-60.

Foldkit app (`/home/jw/Code/todoist`, commit `cd2fa27`):

- `src/scene.test.ts`: 1-163.
- `src/story.test.ts`: 1-255.
- `src/domain.ts`: Habit/Todo/toggle/complete 1-54.
- `src/main.ts`: Model/Message/update/commands 1-280.
- `src/date.ts`: `dateKey`/`buildGraph` 1-55.
- `src/view.ts`: nav, forms, graph, todos, done 1-347.
- `src/storage.ts`: localStorage persistence 1-24.
