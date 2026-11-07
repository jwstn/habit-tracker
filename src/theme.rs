//! Resolving an appearance and a colour theme to the concrete tokens the view
//! paints with.
//!
//! `Appearance` chooses light, dark, or the system setting; `ColorTheme` chooses
//! the palette. Every palette has both a light and a dark variant, so the two
//! choices compose.

use rune::Color;
use rune::color::hex;
use rune::tok::{self, Theme};
use rune_kit::{Kit, PaletteSeed, Radius, StateColors};

use crate::domain::{Appearance, ColorTheme};

/// Whether `appearance` resolves to the dark variant.
pub fn is_dark(appearance: Appearance, system_dark: bool) -> bool {
    match appearance {
        Appearance::System => system_dark,
        Appearance::Light => false,
        Appearance::Dark => true,
    }
}

/// The rune-kit component tokens for one appearance and colour theme.
pub fn kit(appearance: Appearance, system_dark: bool, color_theme: ColorTheme) -> Kit {
    let dark = is_dark(appearance, system_dark);
    let mut kit = match color_theme {
        ColorTheme::Default => Kit::neutral(dark),
        ColorTheme::TokyoNight => tokyo_night_kit(dark),
    };
    kit.radius = Radius {
        xs: 0.0,
        sm: 0.0,
        md: 0.0,
        lg: 0.0,
        xl: 0.0,
    };
    kit
}

/// The core Rune tokens for one appearance and colour theme.
pub fn tokens(appearance: Appearance, system_dark: bool, color_theme: ColorTheme) -> Theme {
    let dark = is_dark(appearance, system_dark);
    match color_theme {
        ColorTheme::Default => tok::theme(dark),
        ColorTheme::TokyoNight => tokyo_night_tokens(dark),
    }
}

fn color(value: &str) -> Color {
    hex(value).expect("a valid Tokyo Night colour")
}

fn tokyo_night_kit(dark: bool) -> Kit {
    let (bg, fg, accent) = if dark {
        (color("#1a1b26"), color("#c0caf5"), color("#7aa2f7"))
    } else {
        (color("#e1e2e7"), color("#3760bf"), color("#2e7de9"))
    };

    let mut k = Kit::from_palette(PaletteSeed { bg, fg, accent });

    if dark {
        k.c.bg_deep = color("#16161e");
        k.c.layer_01 = color("#1f2335");
        k.c.layer_02 = color("#24283b");
        k.c.layer_03 = color("#292e42");
        k.c.layer_04 = color("#3b4261");
        k.c.border_muted = color("#3b4261").alpha(0.7);
        k.c.border_base = color("#3b4261");
        k.c.border_strong = color("#545c7e");
        k.c.text_muted = color("#a9b1d6");
        k.c.text_faint = color("#565f89");
        k.c.icon_muted = color("#a9b1d6");
        k.c.icon_faint = color("#565f89");
        k.c.knob = fg;
        k.c.knob_on = fg;
        set_state(&mut k.c.success, color("#9ece6a"));
        set_state(&mut k.c.warning, color("#e0af68"));
        set_state(&mut k.c.danger, color("#f7768e"));
        set_state(&mut k.c.info, color("#7dcfff"));
    } else {
        k.c.bg_deep = color("#d0d5e3");
        k.c.layer_01 = color("#d0d5e3");
        k.c.layer_02 = color("#c4c8da");
        k.c.layer_03 = color("#b7c1e3");
        k.c.layer_04 = color("#a8b2d1");
        k.c.border_muted = color("#c4c8da").alpha(0.8);
        k.c.border_base = color("#c4c8da");
        k.c.border_strong = color("#a8b2d1");
        k.c.text_muted = color("#6172b0");
        k.c.text_faint = color("#848cb5");
        k.c.icon_muted = color("#6172b0");
        k.c.icon_faint = color("#848cb5");
        k.c.knob = Color::WHITE;
        k.c.knob_on = Color::WHITE;
        set_state(&mut k.c.success, color("#587539"));
        set_state(&mut k.c.warning, color("#8c6c3e"));
        set_state(&mut k.c.danger, color("#f52a65"));
        set_state(&mut k.c.info, color("#007197"));
    }

    k.c.bg_button_neutral = k.c.layer_01;
    k.c.border_focus = accent;
    k.c.hover = fg.alpha(0.06);
    k.c.pressed = fg.alpha(0.12);
    k
}

fn set_state(role: &mut StateColors, fg: Color) {
    role.fg = fg;
    role.icon = fg;
}

fn tokyo_night_tokens(dark: bool) -> Theme {
    let mut t = tok::theme(dark);

    if dark {
        t.bg = color("#1a1b26");
        t.card = color("#1f2335");
        t.card_border = color("#3b4261").alpha(0.8);
        t.text = color("#c0caf5");
        t.text_secondary = color("#a9b1d6");
        t.separator = color("#3b4261");
        t.control_track = color("#292e42");
        t.control_off = color("#414868");
        t.indicator = color("#7aa2f7");
        t.knob = color("#c0caf5");
        t.hover = color("#c0caf5").alpha(0.06);
        t.press = color("#c0caf5").alpha(0.12);
        t.shadow = Color::BLACK.alpha(0.5);
        t.shadow_soft = Color::BLACK.alpha(0.35);
        t.edge = Color::BLACK.alpha(0.4);
        t.knob_shadow = Color::BLACK.alpha(0.35);
    } else {
        t.bg = color("#e1e2e7");
        t.card = color("#f0f1f5");
        t.card_border = color("#c4c8da").alpha(0.8);
        t.text = color("#3760bf");
        t.text_secondary = color("#6172b0");
        t.separator = color("#c4c8da");
        t.control_track = color("#d0d5e3");
        t.control_off = color("#b7c1e3");
        t.indicator = color("#2e7de9");
        t.knob = Color::WHITE;
        t.hover = color("#3760bf").alpha(0.06);
        t.press = color("#3760bf").alpha(0.12);
        t.shadow = Color::BLACK.alpha(0.12);
        t.shadow_soft = Color::BLACK.alpha(0.08);
        t.edge = Color::BLACK.alpha(0.1);
        t.knob_shadow = Color::BLACK.alpha(0.1);
    }

    t
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::{Appearance, ColorTheme};

    #[test]
    fn every_kit_has_square_corners() {
        for theme in [ColorTheme::Default, ColorTheme::TokyoNight] {
            for appearance in [Appearance::Light, Appearance::Dark] {
                let k = kit(appearance, false, theme);
                assert_eq!(
                    [
                        k.radius.xs,
                        k.radius.sm,
                        k.radius.md,
                        k.radius.lg,
                        k.radius.xl
                    ],
                    [0.0; 5]
                );
            }
        }
    }
}
