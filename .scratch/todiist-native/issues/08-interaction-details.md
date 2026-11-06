# Interaction details and parity edge cases

Type: grilling
Status: open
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

<!-- filled on resolution -->
