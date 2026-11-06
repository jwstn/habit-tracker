//! Resolving an [`Appearance`] to the concrete theme the view paints with.
//!
//! Appearance is the user's System/Light/Dark choice; a future named Theme (Tokyo Night) can
//! be added beside it without changing this seam. The view asks for one [`Kit`] for rune-kit
//! components and one core [`Theme`] for raw Rune elements.

use rune::tok::{self, Theme};
use rune_kit::Kit;

use crate::domain::Appearance;

/// Whether `appearance` resolves to the dark token set.
pub fn is_dark(appearance: Appearance, system_dark: bool) -> bool {
    match appearance {
        Appearance::System => system_dark,
        Appearance::Light => false,
        Appearance::Dark => true,
    }
}

/// The rune-kit component tokens for one resolved appearance.
pub fn kit(dark: bool) -> Kit {
    Kit::neutral(dark)
}

/// The core Rune tokens for one resolved appearance.
pub fn tokens(dark: bool) -> Theme {
    tok::theme(dark)
}
