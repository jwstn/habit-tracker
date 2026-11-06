# Interaction details and parity edge cases

Type: grilling
Status: resolved
Blocked by: 06

## Question

Lock the interaction details and parity edge cases:

- habit delete: hover reveal, immediate delete, no confirmation or undo (as agreed)
- todo complete: one click, no undo; no todo delete or uncomplete
- habit graph: click today or a past day to toggle, future cells inert, hover/press/focus states
- list ordering: newest-first for habits and active todos, completed newest-first
- empty states and copy
- keyboard and focus order, accessibility labels and announcements
- midnight rollover and focus refresh behavior
- behavior when the SQLite read or write fails
- anything the Foldkit app does that the prototype should preserve or intentionally change

Use `~/Code/todiist/src/view.ts` and its tests as the behavior reference.

## Answer

- Sidebar fixed; nav rows text-only with live counts; Settings footer.
- Habits: composer with Enter/Add; trim; empty no-op; delete revealed on row hover, immediate, no confirmation or undo; day count; graph 16×7 Sunday–Saturday, future cells inert and unfocusable, today/past cells toggle on press; hover/press/focus states.
- Todos: composer; active rows newest-first; one-click Done; no delete or uncomplete.
- Done: completed newest-first by `completed_at`; strikethrough title; completion date like “Nov 6, 2026”; no actions.
- Empty states: “No habits yet. Add your first one above.”, “No open todos. Add one above.”, “Nothing completed yet.”
- Keyboard: Tab follows sidebar → composer → list; sidebar is one tab stop with arrows; Escape closes settings; Cmd+, opens it. Accessibility labels: `Delete {title}`, day cell `{date}, completed/not completed`, named nav rows.
- Midnight: `AppState::today` updates from the poll at local midnight and on focus; future-day toggles are rejected in `update`.
- SQLite failure: show the error banner; keep memory unchanged on failed writes; retry on the next action.
- Keep Foldkit behavior: immediate delete/complete, no undo, no editing or renaming, future days inert.
