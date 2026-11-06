//! Rune Native App: a minimal Rune starter.
//!
//! `cargo run` opens the window. `cargo run -- --snap app.png` renders it headlessly,
//! and `cargo run -- --tree` dumps the element tree.

use rune::tok::{self, motion, type_};
use rune::{AppSpec, Cx, El, col, el, row, text};

struct State {
    dark: bool,
}

impl Default for State {
    fn default() -> Self {
        Self { dark: true }
    }
}

fn view(s: &State, _: &mut Cx<State>) -> El {
    let t = tok::theme(s.dark);
    let title = text("Rune Native App").font(type_::TITLE).color(t.text);
    let subtitle = text("Native, GPU-rendered Rust UI.")
        .font(type_::BODY)
        .color(t.text_secondary);
    let label = text("Dark mode").font(type_::LABEL).color(t.text_secondary);
    let knob = el()
        .key("knob")
        .size(18.0, 18.0)
        .radius(9.0)
        .fill(t.knob)
        .absolute(if s.dark { 18.0 } else { 2.0 }, 2.0);
    let switch = el()
        .key("theme-switch")
        .role("switch")
        .label("Dark mode")
        .checked(s.dark)
        .focusable(true)
        .size(38.0, 22.0)
        .radius(11.0)
        .fill(if s.dark {
            tok::accent(0, s.dark)
        } else {
            t.control_off
        })
        .motion(motion::SNAPPY)
        .on_press(|s: &mut State| s.dark = !s.dark)
        .child(knob);

    col()
        .w_full()
        .h_full()
        .center()
        .gap(12.0)
        .fill(t.bg)
        .child(title)
        .child(subtitle)
        .child(row().gap(10.0).center_y().child(label).child(switch))
}

fn main() {
    rune::run(AppSpec {
        scenes: &[("light", |s: &mut State| s.dark = false)],
        ..AppSpec::new("Rune Native App", (420.0, 280.0), State::default, view)
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use rune::{Env, Runtime};

    #[test]
    fn the_switch_flips_the_theme() {
        let env = Env {
            system_dark: true,
            scale: 2.0,
        };
        let mut rt = Runtime::new(State::default(), view, (420.0, 280.0), env);
        rt.frame(0.0);
        assert!(rt.state.dark);

        let (x, y) = rt.find("theme-switch").unwrap();
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        for _ in 0..6 {
            rt.frame(1.0 / 60.0);
        }

        assert!(!rt.state.dark);
    }
}
