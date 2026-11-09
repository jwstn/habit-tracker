//! Platform-aware keyboard shortcut labels and the sections shown in the
//! in-app shortcuts table.

#[cfg(target_os = "macos")]
mod labels {
    pub const PALETTE: &str = "⌘K";
    pub const HABITS: &str = "⌘1";
    pub const TODOS: &str = "⌘2";
    pub const DONE: &str = "⌘3";
    pub const NOTES: &str = "⌘4";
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
    pub const NOTES: &str = "Ctrl+4";
    pub const NEW: &str = "Ctrl+N";
    pub const SETTINGS: &str = "Ctrl+,";
    pub const FOLLOW: &str = "Ctrl+Shift+Enter";
}

pub use labels::{DONE, FOLLOW, HABITS, NEW, NOTES, PALETTE, SETTINGS, TODOS};

use rune::{Key, KeyEvent};

/// What Enter means in an open bulk-add panel.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BulkEnter {
    /// Save, close and follow the new items.
    Follow,
    /// Save and close.
    Save,
    /// Swallow a modifier chord that is not part of the bulk-add contract.
    Consume,
    /// Add another empty item input.
    AddItem,
    /// Not a bulk-add key.
    None,
}

/// Classifies Enter and its modifiers in a bulk-add panel. Both the app-level key
/// handler and the focused input use this so the contract lives in one place.
pub fn bulk_enter(event: &KeyEvent) -> BulkEnter {
    if event.key != Key::Enter {
        return BulkEnter::None;
    }
    let mods = event.mods;
    if mods.cmd && mods.shift {
        BulkEnter::Follow
    } else if mods.ctrl && !mods.shift {
        BulkEnter::Save
    } else if mods.cmd && !mods.shift {
        BulkEnter::Consume
    } else if !mods.cmd && !mods.ctrl && !mods.alt {
        BulkEnter::AddItem
    } else {
        BulkEnter::None
    }
}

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
    ("Notes", NOTES),
    ("New habit, todo or note", NEW),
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
