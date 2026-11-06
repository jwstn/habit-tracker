# Rune UI building blocks

Research for ticket `01-rune-ui`, Todiist Native. Rune is pinned at
`d03349e25189ce1edc8c26ada6bf6d4aac72c826` (source at `/tmp/opencode/rune`).

## Recommendation

**Use `rune` + `rune-kit` from the same pinned rev, with `rune_kit::Kit::neutral(dark)`.**

- `rune-kit` is the component layer: `TextInput`, `Button`, `IconButton`, `Sidebar`,
  `SplitView`, `Toolbar`, `Dialog`, `List`, `Switch`, `Checkbox`, and a visible
  scroll bar. Every component already reports role, name, value, state and actions to
  Rune's accessibility tree (`crates/rune-kit/README.md:126-149`).
- Core `rune` remains the layout, scrolling, focus, text, animation and rendering engine.
  The 16-week graph and the app's custom habit/todo rows are core `El` code.
- Do **not** add `rune-theme-opencode` just for this app. `Kit::neutral` derives a complete
  neutral kit from `rune::tok` (`crates/rune-kit/src/neutral.rs:16-19`). If a custom palette
  is wanted later, `Kit::from_palette(PaletteSeed { bg, fg, accent })` is the seam
  (`crates/rune-kit/src/palette.rs:110-121`); that belongs to ticket 07, not here.

| | Core `rune` only | `rune` + `rune-kit` |
| --- | --- | --- |
| Dependencies | `rune` | `rune`, `rune-kit` (same rev) |
| Buttons / fields | hand-built `El` + `.hover`/`.press` | `Button`, `IconButton`, `TextInput` |
| Sidebar / shell | own `row`/`col` + focus code | `SplitView`, `Sidebar`, `Toolbar` |
| Settings dialog | `.modal` + own scrim/panel | `Dialog` (scrim, focus trap, Escape) |
| Accessibility | set role/label/state yourself | components report it |
| Cost | fewer deps, much more UI code | one pinned dep, less code |

Core-only would mean hand-building button skins, hover/press states, field plumbing,
sidebar focus behaviour, dialog scrim/focus-trap, scroll bars and accessibility state on
every custom control. That is a lot of duplicate surface for a three-screen app.

### Minimal `Cargo.toml`

```toml
[dependencies]
rune = { git = "https://github.com/anomalyco/rune", rev = "d03349e25189ce1edc8c26ada6bf6d4aac72c826" }
rune-kit = { git = "https://github.com/anomalyco/rune", rev = "d03349e25189ce1edc8c26ada6bf6d4aac72c826" }
```

`rune-kit` has no default features; `markdown` and `mermaid` are opt-in
(`crates/rune-kit/Cargo.toml:8-19`). It pulls only `rune`, `rune-motion` and
`unicode-segmentation`, so this is the minimal kit dependency set. The package resolves
from the pinned git rev as a workspace member (verified with `cargo generate-lockfile` in a
throwaway crate using exactly the two lines above; it locked `rune-kit 0.0.1` from that
rev). Keep `rune` on default features so accessibility and the native shell stay on.

## Component map

| Need | Use | API / source |
| --- | --- | --- |
| Add-habit / add-todo field | kit `TextInput` (or core `text_input`) | `TextInput::new(&s.edit).on_edit(..).on_submit(..).build(&k)` — `crates/rune-kit/src/text_input.rs:126-169,280-295`; core `text_input` at `crates/rune/src/el.rs:672` |
| Submit / Enter | `on_submit`, or root `default_button()` | `crates/rune/src/el/text.rs:466-475`; `crates/rune/src/el.rs:1046-1049` |
| Text button | kit `Button` | `Button::new("Add").variant(ButtonVariant::Contrast).on_press(..).build(&k)` — `crates/rune-kit/src/actions.rs:196-197,316` |
| Icon-only button | kit `IconButton` | `IconButton::new(&ICON).label("Add habit").help(..).build(&k)` — `crates/rune-kit/src/actions.rs:387-404,473` |
| Hover / press | kit paints it automatically; core uses `.hover`/`.press` | `crates/rune-kit/src/actions.rs:123-145`; `crates/rune/src/el/visuals.rs:231-239` |
| Sidebar + content | kit `SplitView` + `Sidebar` + `Toolbar` | `crates/rune-kit/src/shell/split.rs:134-173`; `crates/rune-kit/src/shell/sidebar.rs:34-106`; `crates/rune-kit/src/shell/toolbar.rs:16-48` |
| Scrolling list | core `.scroll(ScrollSpec)` (+ kit scroll bar) | `crates/rune/src/el/scroll.rs:10-17`; `crates/rune-kit/src/kit.rs:299-305` |
| Long list | core `virtual_rows` | `crates/rune/src/el/virtual_rows.rs:65-85` |
| Settings dialog | kit `Dialog` (or core `.modal`) | `crates/rune-kit/src/dialog.rs:5-40`; `crates/rune/src/el.rs:1096-1104` |
| Overlay layer | `rune_kit::root(body, layer)` | `crates/rune-kit/src/lib.rs:244-251` |
| Focus / keyboard | `.focusable`, `.focus_group`, `.modal`, `on_key` | `crates/rune/src/el.rs:987-1030,1096-1104`; README `crates/rune/README.md:200-227` |
| Accessibility | `.role`, `.label`, `.checked`, `.disabled`, `.a11y_hidden`, `.live_region` | `crates/rune/src/el/a11y.rs:105-195` |
| Runtime theme | `tok::theme(dark)` / `Kit::neutral(dark)` + `cx.system_dark()` | `crates/rune/src/tok.rs:166`; `crates/rune/src/runtime/cx.rs:95-97`; `crates/rune-kit/src/neutral.rs:16-19` |
| 16-week grid | core `equal_columns(16)` + 112 keyed cells | `crates/rune/src/el/layout.rs:243-255` |

## Text input and form submission

Keep one `TextEdit` per composer in app state. Rune owns caret, selection, undo, IME and
clipboard; the view binds it with `.on_edit(..)` and submits with `.on_submit(..)`.

Kit form:

```rust
struct State {
    new_habit: TextEdit,
    habits: Vec<Habit>,
}

TextInput::new(&s.new_habit)
    .placeholder("New habit")
    .label("New habit")
    .width(None)                       // fill the parent
    .on_edit(|s: &mut State| &mut s.new_habit)
    .on_submit(|s: &mut State, _| add_habit(s))
    .build(&k)
```

Core form:

```rust
text_input(&s.new_habit, type_::BODY)
    .key("new-habit")
    .single_line()
    .placeholder("New habit", t.text_secondary)
    .on_edit(|s: &mut State| &mut s.new_habit)
    .on_submit(|s: &mut State, _| add_habit(s))
```

Submit handler:

```rust
fn add_habit(s: &mut State) {
    let title = s.new_habit.text.trim().to_owned();
    if title.is_empty() { return; }
    s.habits.push(Habit::new(title));
    s.new_habit.clear(); // clears undo history, keeps focus (README:1190-1191)
}
```

Notes:

- `TextEdit::focused` is runtime-owned. Set it once to request focus; don't force it on
  every view rebuild (`crates/rune/README.md:1177-1185`).
- Fields are multi-line by default; call `.single_line()` (core) or use kit `TextInput`
  (single-line) for habit/todo titles.
- Return with `on_submit` submits. Without `on_submit`, Return presses the root
  `default_button()` (`crates/rune/README.md:240-245`). Use one pattern, not both.
- For an Add button whose enabled state depends on the field, `.on_change(|s, _| ..)` runs
  after text changes (`crates/rune-kit/src/text_input.rs:161-167`); otherwise keep it
  enabled and validate in the submit handler.

## Buttons, icon buttons, hover and press

Kit buttons carry the AppKit-like variants and states, and paint hover/press through the
runtime:

```rust
Button::new("Add")
    .variant(ButtonVariant::Contrast)
    .control_size(ControlSize::Regular)
    .on_press(|s: &mut State| add_habit(s))
    .build(&k)

IconButton::new(&PLUS)
    .variant(IconButtonVariant::Ghost)
    .label("Add habit")                 // required: an icon says nothing
    .help("Add a habit")
    .on_press(|s: &mut State| s.focus_composer())
    .build(&k)
```

`ButtonVariant` is `Neutral, Danger, Warning, Outline, Contrast, Submit, Ghost, GhostMuted,
GhostFaint, Loading` (`crates/rune-kit/src/actions.rs:27-39`). `IconButtonVariant` is
`Neutral, Contrast, Submit, Ghost, GhostMuted` (`:378-385`). At rest the runtime drives
`.hover(s.hover).press(..)`; forced states exist for galleries
(`crates/rune-kit/src/actions.rs:123-145`).

Core-only equivalent:

```rust
el().key("add")
    .role("button").label("Add")
    .focusable(true)
    .hover(t.hover).press(t.press)
    .on_press(|s: &mut State| add_habit(s))
    .child(text("Add").color(t.text))
```

`El::press_scale` is available for iOS-style tiles, but kit buttons deliberately don't use
it (`crates/rune/README.md:158-166`). Keep kit buttons consistent.

## Sidebar navigation and content layout

The kit shell is a desktop window frame: resizable/collapsible sidebar, main pane, toolbar,
optional inspector, window-drag band and traffic-light clearance. Put `PaneState` in app
state and three `SidebarRow`s in the sidebar; settings is a footer row.

```rust
struct State {
    section: Section,                  // Habits | Todos | Done
    sidebar: PaneState,                // PaneState::new(220.0).range(180.0, 320.0)
    settings_open: bool,
    // ...
}

fn nav_row(label: &str, section: Section, s: &State, k: &Kit) -> El {
    SidebarRow::new(label)
        .selected(s.section == section)
        .on_select(move |s: &mut State, _| s.section = section)
        .build(k)
        .key(format!("nav-{label}"))
}

let sidebar = Sidebar::new()
    .label("Sections")
    .header(SidebarRow::new("Todiist").height(32.0).build(&k).key("brand"))
    .child(nav_row("Habits", Section::Habits, s, &k))
    .child(nav_row("Todos", Section::Todos, s, &k))
    .child(nav_row("Done", Section::Done, s, &k))
    .footer(
        SidebarRow::new("Settings")
            .detail("⌘,")
            .on_select(|s: &mut State, _| s.settings_open = true)
            .build(&k)
            .key("settings"),
    );

SplitView::new(main)
    .sidebar(&s.sidebar, |s: &mut State| &mut s.sidebar, sidebar)
    .toolbar(Toolbar::new().title("Today"))
    .titlebar_inset(cx.titlebar_inset())
    .build(&k)
```

The sidebar list is one Tab stop: Up/Down move selection, Home/End jump, typing a row's
first letters jumps, Return presses (`crates/rune-kit/README.md:182-186`). That is exactly
the navigation behaviour this app needs. `SplitView`/`Sidebar`/`Toolbar` are demonstrated
in `crates/rune-kit/examples/shell.rs:305-325`; the same pattern is in
`crates/rune-kit/README.md:156-205`.

Core-only fallback is a `row()` with a fixed-width `col().w(220.0).h_full()` sidebar and a
`col().grow(1.0).min_h(0.0)` main pane. You would then hand-build row selection, focus and
hover. Not recommended.

## Scrolling lists

Core scroll viewports are runtime-owned: wheel, fling, fractional offset and
follow-the-end. The viewport needs a bounded height, and every flex column between the
bounded ancestor and the viewport needs `.min_h(0.0)`.

```rust
let rows = col().key("habit-rows").gap(8.0).children(
    s.habits.iter().map(|h| habit_row(h, &k))
);

col()
    .grow(1.0)
    .min_h(0.0)
    .child(
        col().key("scroll")
            .grow(1.0)
            .min_h(0.0)
            .scroll(ScrollSpec { stick_bottom: false })
            .child(rows),
    )
```

`examples/todo` uses the same shape with `stick_bottom: true` so new rows stay in view
(`examples/todo/src/main.rs:47-51`). For a visible macOS-style scroll bar, wrap the
viewport with `k.scroll_bar(viewport)` (`crates/rune-kit/src/kit.rs:299-305`); it follows
the system "Show scroll bars" preference and never rebuilds the view per scroll frame.

For long lists, use `virtual_rows` on a growth stack that is the scroll viewport's first
child:

```rust
col().scroll(ScrollSpec { stick_bottom: false }).grow(1.0).child(
    col().key("rows")
        .growth(GrowthSpec::default())
        .virtual_rows(
            s.habits.len(),
            96.0,
            |s: &State, i| Cow::Borrowed(s.habits[i].id.as_str()),
            |s: &State, i| habit_row(&s.habits[i], &k),
        ),
)
```

`virtual_rows` builds only rows near the viewport and preserves the visible anchor. Rows
need unique keys and internal vertical padding, not margins/gaps; handlers must find items
by id, never by index (`crates/rune/src/el/virtual_rows.rs:65-85`; README
`crates/rune/README.md:308-318`). For v1's likely habit/todo counts, plain `.scroll` is
enough; add `virtual_rows` only when the list can exceed a few hundred rows. Do not
virtualize the 16-week graph itself — it is not a vertical growth stack.

## Settings dialog: modal or overlay

Use a **kit `Dialog`**, not a native overlay window.

```rust
fn view(s: &State, cx: &mut Cx<State>) -> El {
    let k = Kit::neutral(is_dark(s, cx));
    let mut layer = Vec::new();

    Dialog::new("settings", "Settings")
        .description("Appearance and preferences")
        .open(s.settings_open)
        .width(420.0)
        .fit()                             // short dialog; 368 pt otherwise
        .on_close(|s: &mut State| s.settings_open = false)
        .child(appearance_picker(s, &k))
        .build(&k, &mut layer);

    rune_kit::root(body, layer)
}
```

`Dialog` is explicitly a modal surface: Rune owns focus, dismissal and background
inertness (`crates/rune-kit/src/dialog.rs:1-2`). `on_close` installs
`.modal(true, ..)`, so Tab is trapped, Escape dismisses, the background leaves the
accessibility tree, and the opener is restored (`crates/rune-kit/src/dialog.rs:31-36`;
`crates/rune/src/el.rs:1096-1100`). It also pushes a scrim and the centered panel into the
overlay layer. If the body can grow taller than the window, put a scroll view inside it
(`crates/rune-kit/src/dialog.rs:26-29`).

Core-only equivalent: a full-window scrim plus a panel with
`el().modal(true, |s| s.settings_open = false)`. That gets the same focus trap/Escape
behaviour, but you own the scrim, panel, elevation and close button.

**Do not use `examples/overlay` for the settings dialog.** That example creates
transparent, borderless, always-on-top, click-through native windows per display
(`examples/overlay/README.md:1-6`; `crates/rune/src/windows.rs:118-124`). It is for HUDs
over other apps, not an in-window modal. The kit gallery's dialog stories are the right
reference: `examples/kit-gallery/src/stories.rs:251-264`.

## Focus, keyboard, Escape and accessibility

Rune routes keys itself (`crates/rune/README.md:210-245`):

- Tab / Shift-Tab move focus; `.tab_index(n)` overrides order (positive first, 0 document
  order, negative pointer-only) — `crates/rune/src/el.rs:987-996`.
- `.focus_group()` makes a set one Tab stop and roves with arrows; `.focus_selected(true)`
  sets the initial stop; `.focus_follows()` presses each item it reaches (source-list
  behaviour). `list`, `tree` and `grid` stop at their ends — `crates/rune/src/el.rs:997-1030`.
- Space/Enter activate non-text controls. Return presses the focused row/link or the
  `default_button()`.
- Escape dismisses the open modal. For non-modal popovers/sheets, handle `Key::Escape` in
  `AppSpec::on_key` and close your state.
- `.modal(click_outside, dismiss)` traps Tab, makes the background inert and restores the
  opener. Nested modals restore in stack order (`crates/rune/README.md:207-209`).

App-level shortcuts:

```rust
fn on_key(s: &mut State, ev: &KeyEvent, _: &mut Tx) -> bool {
    if ev.is_command(',') { s.settings_open = true; return true; }
    if shell::is_sidebar_toggle(ev) { s.sidebar.toggle(); return true; }
    if ev.key == Key::Escape && s.settings_open { s.settings_open = false; return true; }
    false
}

rune::App::new(AppSpec { on_key: Some(on_key), ..spec }).run();
```

`is_command(',')` matches ⌘, on macOS and Ctrl+, elsewhere
(`crates/rune/src/edit/keys.rs:117-123`). `shell::is_sidebar_toggle` is the kit's
⇧⌘B / ⌃⌘S matcher (`crates/rune-kit/src/shell/pane.rs:355`;
`crates/rune-kit/README.md:177-178`).

Accessibility is built from what the element already is; set the missing pieces:

```rust
// A habit row: the row is the control, its text is hidden from the tree.
row().key("habit-1").role("checkbox").label("Read 20 pages")
    .checked(done).focusable(true)
    .on_press(|s: &mut State| s.toggle_habit(1))
    .child(text("Read 20 pages").a11y_hidden())

// Icon-only buttons must be named.
IconButton::new(&SETTINGS_ICON).label("Settings").help("Open settings").build(&k)

// Announce changing counts politely.
text(format!("{done} of {total} done this week")).live_region(LiveRegion::Polite)
```

The free defaults cover role, label from text, key as automation id, focus, checked,
selected, expanded, modal dialogs and text-field value/caret. Builders cover
`description`, `a11y_value`, `range_value`/`range_step`, `checked_mixed`, `disabled`,
`read_only`, `invalid`, `sorted`, `a11y_hidden`, `live_region`, `position_in_set`,
`shortcut_hint` and `active_descendant` (`crates/rune/README.md:2243-2284`;
`crates/rune/src/el/a11y.rs:105-195`). Verify with `--tree` or
`Runtime::accessibility_json`; `examples/hello` shows the minimal role/label/checked
pattern (`examples/hello/src/main.rs:18-23`).

## Runtime theme switching: System / Light / Dark

Keep `Appearance` in app state and resolve it to a boolean each view:

```rust
#[derive(Clone, Copy, PartialEq, Eq)]
enum Appearance { System, Light, Dark }

fn is_dark(s: &State, cx: &Cx<State>) -> bool {
    match s.appearance {
        Appearance::System => cx.system_dark(),
        Appearance::Light => false,
        Appearance::Dark => true,
    }
}

fn view(s: &State, cx: &mut Cx<State>) -> El {
    let k = Kit::neutral(is_dark(s, cx));
    // ...
}
```

System mode is live. The shell turns the OS `ThemeChanged` event into
`Runtime::set_system_dark`, which marks the view dirty and re-runs it
(`crates/rune/src/window/events.rs:344-348`;
`crates/rune/src/runtime/system_settings.rs:23-29`). `Cx::system_dark()` reads that value
(`crates/rune/src/runtime/cx.rs:95-97`). Light/Dark simply force `false`/`true`; OS
changes still re-run the view but produce the same result.

Animate the switch with the calm spring, as `examples/settings` does:

```rust
.on_press_tx(|s: &mut State, tx| {
    s.appearance = Appearance::Dark;
    tx.color_motion(motion::CALM);       // colours spring, text leads background
})
```

Reference: `examples/settings/src/main.rs:70-79` resolves `Appearance` to `tok::theme(dark)`;
`:200-223` is the segmented control with `tx.color_motion(motion::CALM)`. Kit is the same
idea with `Kit::neutral(dark)` (`crates/rune-kit/src/neutral.rs:16-19`) or
`rune_theme_opencode::kit(cx.system_dark())` in `examples/kit-gallery/src/main.rs:100-108`.
Rebuilding the `Kit` each view is fine; cache it per appearance only if profiling says
otherwise (the gallery uses `OnceLock`).

## Rendering the 16-week habit grid

The graph is 7 rows (Sunday–Saturday) × 16 columns (weeks) = 112 cells. That is small:
build all 112 cells and let Rune's keyed diff update them. **No virtualization.**

```rust
fn graph(s: &Habit, k: &Kit) -> El {
    let cell = 14.0;
    let mut grid = col()
        .key(format!("graph-{}", s.id))
        .role("grid")
        .label(format!("{}, last 16 weeks", s.name))
        .focus_group()                 // one Tab stop; arrows rove
        .equal_columns(16)             // 16 equal columns, children auto-flow rows
        .gaps(3.0, 3.0);

    for day in 0..7 {                  // Sunday..Saturday
        for week in 0..16 {
            let date = s.weeks[week][day];       // precomputed local dates
            let done = s.completions.contains(&date);
            let future = date > s.today;

            let mut c = el()
                .key(format!("{}:{}", s.id, date))
                .role("checkbox")
                .label(format!("{} {}", date, if done { "done" } else { "not done" }))
                .checked(done)
                .disabled(future)                 // inert, out of Tab order
                .size(cell, cell)
                .radius(3.0)
                .fill(if done { k.c.bg_accent } else { k.c.layer_03 });

            if !future {
                let id = s.id.clone();
                c = k.interactive(c)               // kit hover/press tint
                    .focusable(true)
                    .on_press(move |s: &mut State| s.toggle_completion(id, date));
            }
            if date == s.today {
                c = c.focus_selected(true);        // initial Tab stop
            }
            grid = grid.child(c);
        }
    }
    grid
}
```

Why this is efficient and correct:

- `equal_columns(16)` is a Taffy grid with `grid-template-columns: repeat(16, 1fr)`; 112
  children auto-place row-major into 7 rows (`crates/rune/src/el/layout.rs:243-248`;
  `crates/rune-taffy/src/style/setters.rs:241-245`). Each cell is one small element; 112 is
  far below any concern.
- Precompute the 112 `(week, day)` dates and a `HashSet<NaiveDate>` of completions per
  habit in state (or one set for the visible habit). Each cell is then O(1); the view does
  no date arithmetic and no database work.
- Key every cell (`habit:date`). Toggling one day retargets one cell's fill; Rune keeps the
  other 111 nodes and does not rebuild their layout (`crates/rune/README.md:1-15`).
- `role("grid")` + `.focus_group()` makes the graph one Tab stop with arrow-key roving;
  `focus_selected(true)` on today gives it a sensible initial stop. `role("checkbox")` +
  `.checked(done)` is the right semantics for a completion cell.
- Future cells use `.disabled(true)` and **no** `on_press`, so they are inert and out of the
  Tab order (`crates/rune/src/el/a11y.rs:166-171`). Decide whether to keep them visible
  (recommended: disabled, announced as dimmed) or `.a11y_hidden()` if the product wants
  them silent.
- Do not use `.cache()` on the graph: it changes on every toggle, and Rune's keyed diff is
  already cheap. Do not use `.virtualize()` on the grid; it only windows vertical growth
  stacks. If the number of *habits* grows large, virtualize the habit rows (each row
  contains its own 112-cell graph) with `virtual_rows`, not the cells.

If the graph should fill the content width instead of a fixed 14 pt cell, replace
`.size(cell, cell)` with `.w_full().aspect_ratio(1.0)`; `aspect_ratio` is core
(`crates/rune/src/el/layout.rs:22-33`). Fixed cells give predictable hit targets and keep
the graph compact; that is the safer v1 choice.

## Suggested shape

```text
src/main.rs        AppSpec, State, init, view, on_key
src/theme.rs       Appearance -> dark bool -> Kit::neutral (or tok::theme)
src/ui/shell.rs    Sidebar + SplitView + Toolbar
src/ui/habits.rs   habit list + graph
src/ui/todos.rs    todo list
src/ui/settings.rs Dialog with Appearance picker
```

The view stays a pure function of state; handlers mutate state and Rune re-runs the view.
Keep `TextEdit`, `PaneState`, scroll position and data in `State` (not in the view).

## Caveats

- `rune-kit` is 0.0.1 and follows the pinned dev rev. Add it at the same rev and update the
  two revs together. Do not mix a crates.io `rune` with a git `rune-kit`.
- Kit keys are part of one namespace (`label`, `value`, `control`, …). Scope app keys with
  a path or prefix, e.g. `habit-1/graph`, to avoid collisions
  (`crates/rune/README.md:130-135`).
- The kit `Sidebar` is a source-list control, not a generic tree. Three flat rows are
  ideal; if the app later needs nested habits, use `SidebarSection`/`SidebarHeader` or a
  custom list.
- `Dialog::build` does nothing if `.on_close(..)` was not called. Always supply it.
- Verify accessibility on the actual platform with `--tree`; the graph's
  `grid` + `checkbox` combination is the one place worth checking against the OS tree.

## Sources

Primary source, Rune repo at `/tmp/opencode/rune`, rev
`d03349e25189ce1edc8c26ada6bf6d4aac72c826`:

- `crates/rune/README.md:1-15` — view/diff model, keyed nodes, animation.
- `crates/rune/README.md:200-227` — focus, modals, key routing, Escape/Tab/Return.
- `crates/rune/README.md:308-318` — scrolling, virtual rows, scroll-into-view.
- `crates/rune/README.md:409-411` — `text_input`, `on_edit`, `on_submit`.
- `crates/rune/README.md:1177-1191` — `TextEdit` focus ownership, undo, `clear()`.
- `crates/rune/README.md:2243-2284` — accessibility tree, roles, labels, actions, tools.
- `crates/rune/src/el.rs:672-707` — `text_input`.
- `crates/rune/src/el/text.rs:302-315,347-352,460-475` — single-line, placeholder,
  `on_edit`, `on_submit`.
- `crates/rune/src/edit.rs:46-95,147,420,540-542` — `TextEdit`, `new`, `replace_text`,
  `clear`.
- `crates/rune/src/el.rs:987-1030` — `focusable`, `tab_index`, `focus_group`,
  `focus_selected`, `focus_follows`.
- `crates/rune/src/el.rs:1046-1049` — `default_button`.
- `crates/rune/src/el.rs:1096-1104` — `modal`, `modal_click_outside`.
- `crates/rune/src/el/a11y.rs:105-195` — accessibility builders.
- `crates/rune/src/el/visuals.rs:231-245` — `hover`, `press`, `press_scale`.
- `crates/rune/src/el/scroll.rs:10-17` — `.scroll(ScrollSpec)`.
- `crates/rune/src/el/virtual_rows.rs:65-85` — `virtual_rows`.
- `crates/rune/src/el/layout.rs:22-33,243-255` — `aspect_ratio`, `equal_columns`,
  `grid_cell`.
- `crates/rune-taffy/src/style/setters.rs:241-245` — grid template implementation.
- `crates/rune/src/tok.rs:166` — `tok::theme(dark)`.
- `crates/rune/src/runtime/cx.rs:95-97` — `Cx::system_dark`.
- `crates/rune/src/runtime/system_settings.rs:23-29` — `Runtime::set_system_dark`.
- `crates/rune/src/window/events.rs:344-348` — `WindowEvent::ThemeChanged`.
- `crates/rune/src/edit/keys.rs:29-72,112-123` — `Key`, `KeyEvent`, `is_command`.
- `crates/rune/src/windows.rs:118-124` — `WindowOptions::overlay` semantics.

Kit source and docs:

- `crates/rune-kit/README.md:9-20` — core/kit/theme split.
- `crates/rune-kit/README.md:23-80` — use, `Kit::from_palette`, build/layer/root.
- `crates/rune-kit/README.md:82-124` — components, `TextInput`, `Button`, `IconButton`.
- `crates/rune-kit/README.md:126-149` — component accessibility.
- `crates/rune-kit/README.md:151-205` — app shell, `SplitView`, `Sidebar`, `Toolbar`.
- `crates/rune-kit/Cargo.toml:8-19` — minimal dependencies and optional features.
- `crates/rune-kit/src/neutral.rs:16-19` — `Kit::neutral(dark)`.
- `crates/rune-kit/src/palette.rs:110-121` — `Kit::from_palette`.
- `crates/rune-kit/src/actions.rs:27-39,123-145,196-197,316,387-404,473` — buttons,
  variants, hover/press, builds.
- `crates/rune-kit/src/text_input.rs:126-169,280-295` — `TextInput` builders.
- `crates/rune-kit/src/dialog.rs:1-40` — `Dialog`, modal semantics, `fit`, `on_close`.
- `crates/rune-kit/src/list.rs:33-94` — `List`.
- `crates/rune-kit/src/kit.rs:237-246,299-305` — `interactive`, `scroll_bar`.
- `crates/rune-kit/src/scroll_bar.rs:452-485` — `ScrollBar` trait and `scroll_bar`.
- `crates/rune-kit/src/shell/split.rs:134-173` — `SplitView`.
- `crates/rune-kit/src/shell/sidebar.rs:34-106,131-145,329-470` — `Sidebar`,
  `SidebarRow`, selection.
- `crates/rune-kit/src/shell/toolbar.rs:16-48` — `Toolbar`.
- `crates/rune-kit/src/shell/pane.rs:46-77` — `PaneState`.
- `crates/rune-kit/src/lib.rs:132-139,244-251` — re-exports and `root`.

Examples:

- `examples/hello/src/main.rs:12-24` — minimal core switch with role/label/checked.
- `examples/settings/src/main.rs:70-79` — `Appearance` → `cx.system_dark()` → `tok::theme`.
- `examples/settings/src/main.rs:200-223` — segmented control, `tx.color_motion(motion::CALM)`.
- `examples/todo/src/main.rs:35-51` — keyed rows, `.scroll(ScrollSpec { stick_bottom: true })`,
  `.min_h(0.0)`.
- `examples/kit-gallery/src/main.rs:100-108` — `Kit::neutral`/kit selection and
  `rune_kit::root(body, overlays)`.
- `examples/kit-gallery/src/stories.rs:251-264` — `Dialog` stories.
- `crates/rune-kit/examples/shell.rs:305-325` — `SplitView` + `Sidebar` + `Toolbar`.
- `examples/overlay/README.md:1-6` and `examples/overlay/src/main.rs:69-87` — native
  always-on-top overlay windows; not an in-window modal.
