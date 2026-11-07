# Tokyo Night theme

Type: task
Status: resolved
Blocked by:

## Question

Add a Tokyo Night colour theme to the app, selectable from Settings alongside
System, Light and Dark, and persisted with the existing appearance setting.

## Answer

Implemented as `ColorTheme::TokyoNight` (`color_theme = 'tokyo-night'`), separate
from `Appearance` (System/Light/Dark). Settings now has two pickers: appearance
and color theme. `theme::kit` and `theme::tokens` resolve the pair to a custom
Tokyo Night `Kit`/`Theme`; every theme has a dark and a light variant, so Tokyo
Night follows the appearance choice.

Dark palette: bg `#1a1b26`, fg `#c0caf5`, blue `#7aa2f7`, green `#9ece6a`,
yellow `#e0af68`, red `#f7768e`, cyan `#7dcfff`. Light palette: bg `#e1e2e7`,
fg `#3760bf`, blue `#2e7de9`, green `#587539`, yellow `#8c6c3e`, red `#f52a65`,
cyan `#007197`.

Schema v2 rebuilds the `settings` table with an `appearance` CHECK
(`system`/`light`/`dark`) and a new `color_theme` CHECK
(`default`/`tokyo-night`); existing v1 databases migrate on open and keep their
appearance with the default colour theme.
