# Headless testing in Rune

Type: research
Status: resolved
Blocked by:

## Question

How should we port the Foldkit scene/story tests to Rune? Cover:

- `Runtime` APIs for typing into text fields, clicking, finding elements by key/role/name, asserting the element or accessibility tree, and snapshotting PNGs
- how to drive state transitions directly versus through input
- how to test SQLite persistence with an in-memory or temp-file database
- how to inject a fixed local date/clock
- how to test theme switching and the settings dialog
- what can be tested headlessly versus what needs a window
- concrete examples from Rune's own tests and examples

Cite the Rune repo's test/example code and `crates/rune/README.md`.

## Answer

Port the scene tests to Rune's headless `Runtime`: seed `State`, call `rt.frame(0.0)`, assert `rt.elements()` / `rt.accessibility_json()` by key/role/name, then drive input with `pointer_down`/`pointer_up` and `Key::Text`/`Key::Enter` (or `Ime::Commit`). Port the story tests to a pure `update(&mut State, Msg) -> Vec<Effect>` and assert effects directly; use `Runtime` only to verify view wiring.

Test SQLite through a `Store` seam: `Connection::open_in_memory()` for store unit tests, `tempfile::tempdir()` for reopen/migration/WAL tests. Inject `today`/`now` in `State` (a `String` plus `fn() -> i64`), derive dates with `rune::LocalTime::at_offset`, and test midnight/focus refresh through `poll` and `window_focus(true)`.

Theme switching is headless: click the segment or set state, use `set_system_dark(bool)` for System, and `settle_all()` before comparing token fills. Test the settings dialog as a `.modal` (role `dialog`, state `modal`, background absent, Escape closes and restores focus) or `rune_kit::Dialog`. PNGs use `--snap --scene`/`--at` or `Gpu::headless`; only OS accessibility clients, native menus/dialogs/clipboard, real IME and window chrome need a real window.

Full findings and code examples: [research/04-headless-testing.md](../research/04-headless-testing.md)
