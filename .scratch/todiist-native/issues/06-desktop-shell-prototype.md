# Desktop shell prototype

Type: prototype
Status: resolved
Blocked by: 01

## Question

Build a rough Rune prototype of the desktop shell to react to before implementation. Show:

- left sidebar with Habits, Todos, Done, and a settings entry
- Habits view: add form, habit rows, 16-week graph, day count, delete affordance
- Todos view: add form, active rows, complete action
- Done view: completed rows with completion dates
- settings dialog with System/Light/Dark options
- empty states and a representative populated state

Focus on layout, hierarchy, spacing, affordances, and desktop feel; use static data and rough styling. Link the prototype artifact from this ticket. The prototype is for reaction, not final code.

## Answer

Throwaway prototype: `/tmp/opencode/todiist-prototype` (not app source; static data, no SQLite or persistence).

Artifacts in `.scratch/todiist-native/`:

- `prototype.png` — populated Habits view, dark (the main thing to react to)
- `prototype-tree.json` — headless element/accessibility tree, 960×680
- `prototype-settings.png` — Settings dialog with System / Light / Dark
- `prototype-empty.png`, `prototype-empty-todos.png`, `prototype-empty-done.png` — empty states
- `prototype-todos.png`, `prototype-done.png` — Todos and Done views
- `prototype-light.png` — populated Habits view, light

What to look at: sidebar hierarchy (brand, Habits/Todos/Done with counts, Settings footer), the habit card composition (title, large day count, Delete, 16-week Sunday-start graph with weekday guides and inert future cells), the add composer, the Todos `Done` action, completed dates in Done, the modal appearance picker, and the dashed empty states. View switching, add/delete habit, add/complete todo, and the appearance picker all work against local in-memory state.

Regenerate: `cd /tmp/opencode/todiist-prototype && cargo run -- --snap <path>`; add `--scene empty|todos|done|settings|empty-todos|empty-done|light|dark` and `--theme light|dark`. Rough edges: `today` is fixed at 6 Nov 2026, appearance is not persisted, and the graph is a plain 7×16 core Rune grid (not virtualised).

## Resolution

Approved by the user on 2026-11-06: “This works perfectly fine! Looks really good already!” The final shell keeps the fixed sidebar, 960×680 layout, 16-week graph density, and segmented System/Light/Dark picker. Done rows use strikethrough for parity with the Foldkit app; the prototype only muted them.

