# Theme architecture and settings

Type: grilling
Status: resolved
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

Use `Appearance` as the only v1 setting. `theme::is_dark(appearance, system_dark)` resolves System through `cx.system_dark()`; `theme::kit(...)` returns `Kit::neutral(dark)` and `theme::tokens(...)` returns `tok::theme(dark)` for core elements. Persist through `Msg::SetAppearance` → `Store::set_appearance`; apply immediately in the same frame and call `tx.color_motion(motion::CALM)` for the transition.

Future themes: keep `Appearance` separate from a named `Theme`. A later `theme` setting selects a named token pack; the UI asks `theme::kit(appearance, system_dark, theme)` and the registry returns a `Kit`. Tokyo Night is data added to that registry, not a new code path.

Settings is a kit `Dialog`: open from the sidebar footer (and Cmd+,), segmented System/Light/Dark picker, live apply, Escape/backdrop/close button dismiss, focus restored to the opener. No ADR: the seam is small and reversible.
