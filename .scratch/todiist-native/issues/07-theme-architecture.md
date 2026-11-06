# Theme architecture and settings

Type: grilling
Status: open
Blocked by: 01, 06

## Question

Decide the theme architecture and settings behavior. Cover:

- representing appearance (System/Light/Dark) and a future named theme (Tokyo Night) without rewriting the UI
- token model: Rune `tok::theme`, `Theme::from_json`, or a custom registry
- how System mode follows the OS and reacts to OS changes at runtime
- how a theme choice is persisted in SQLite and applied at startup and on change
- settings dialog interaction: where it opens from, modal versus sheet, focus trap, Escape, live preview, close behavior
- what “custom themes later” must not preclude

Record the decision as an ADR if it meets the ADR bar.

## Answer

<!-- filled on resolution -->
