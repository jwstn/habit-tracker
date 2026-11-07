//! Platform-aware keyboard shortcut labels and the sections shown in the
//! in-app shortcuts table.

#[cfg(target_os = "macos")]
mod labels {
    pub const PALETTE: &str = "⌘K";
    pub const HABITS: &str = "⌘1";
    pub const TODOS: &str = "⌘2";
    pub const DONE: &str = "⌘3";
    pub const NEW: &str = "⌘N";
    pub const SETTINGS: &str = "⌘,";
    pub const FOLLOW: &str = "⌘⇧Enter";
}

#[cfg(not(target_os = "macos"))]
mod labels {
    pub const PALETTE: &str = "Ctrl+K";
    pub const HABITS: &str = "Ctrl+1";
    pub const TODOS: &str = "Ctrl+2";
    pub const DONE: &str = "Ctrl+3";
    pub const NEW: &str = "Ctrl+N";
    pub const SETTINGS: &str = "Ctrl+,";
    pub const FOLLOW: &str = "Ctrl+Shift+Enter";
}

pub use labels::{DONE, FOLLOW, HABITS, NEW, PALETTE, SETTINGS, TODOS};

pub const MOVE: &str = "↑ / ↓";
pub const PAGE: &str = "PageUp / PageDown";
pub const FIRST_LAST: &str = "Home / End";
pub const RUN: &str = "Enter";
pub const CLOSE: &str = "Esc";
pub const ADD_ITEM: &str = "Enter";
pub const SAVE_CLOSE: &str = "Ctrl+Enter";

const GENERAL: &[(&str, &str)] = &[
    ("Open command palette", PALETTE),
    ("Habits", HABITS),
    ("Todos", TODOS),
    ("Done", DONE),
    ("New habit or todo", NEW),
    ("Settings", SETTINGS),
    ("Close palette or dialog", CLOSE),
];

const PALETTE_KEYS: &[(&str, &str)] = &[
    ("Move selection", MOVE),
    ("Move by page", PAGE),
    ("First / last result", FIRST_LAST),
    ("Run or jump", RUN),
];

const BULK: &[(&str, &str)] = &[
    ("Add item", ADD_ITEM),
    ("Save and close", SAVE_CLOSE),
    ("Save, close and follow", FOLLOW),
];

/// The shortcut sections in display order.
pub fn sections() -> &'static [(&'static str, &'static [(&'static str, &'static str)])] {
    &[
        ("General", GENERAL),
        ("Palette", PALETTE_KEYS),
        ("Bulk add", BULK),
    ]
}
