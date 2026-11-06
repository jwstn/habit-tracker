# Rune UI building blocks

Type: research
Status: resolved
Blocked by:

## Question

Which Rune APIs and components should this app use for its UI? Cover:

- text input and form submission (habits and todos)
- buttons, icon buttons, hover and press states
- sidebar navigation and content layout
- scrolling lists
- modal or overlay for the settings dialog
- focus, keyboard navigation, Escape, and accessibility roles/labels
- runtime theme switching between System, Light and Dark
- rendering the 16-week habit grid (7 rows × 16 columns) efficiently

Compare using core `rune` only against adding `rune-kit` and its neutral kit. Identify the minimal dependency set, the recommended patterns, and concrete code examples from the Rune repo (`examples/hello`, `examples/settings`, `examples/todo`, `examples/kit-gallery`, `crates/rune/README.md`, `crates/rune-kit/README.md`).

## Answer

Use core `rune` **plus** `rune-kit` pinned to the same rev, with `Kit::neutral(dark)`; do not add the OpenCode theme crate. Kit supplies `TextInput`/`Button`/`IconButton`, `Sidebar`/`SplitView`/`Toolbar`, `Dialog` (focus trap + Escape), and accessible states; core supplies layout, scrolling, focus and the graph. Add habits/todos with `TextInput::on_submit` (core `text_input(...).on_submit`), scroll lists with `.scroll(ScrollSpec)` and `.min_h(0.0)`, and open Settings with kit `Dialog` — not the native `examples/overlay` window. Switch themes by resolving `Appearance` to `cx.system_dark()` or a forced bool, rebuilding `Kit::neutral(dark)`, and calling `tx.color_motion(motion::CALM)`. Render the 16-week grid with core `equal_columns(16)` and 112 keyed `role("checkbox")` cells, future cells `.disabled(true)`; no virtualization.

Details, API names, snippets and sources: [01-rune-ui.md](../research/01-rune-ui.md).
