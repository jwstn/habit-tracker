//! The Notes view, the Markdown editor and its full-window focus mode.

use rune::{
    El, Family, Icon, Key, KeyEvent, ScrollSpec, Spring, TextStyle, Tx, col, el, row, text,
    text_input,
};
use rune_kit::{Button, ButtonVariant, ControlSize, IconButton, IconButtonVariant, Kit};

use crate::app::{AppState, FOCUS_CHROME_IDLE, Msg, NOTE_SAVE_DELAY, NoteEditor, update};
use crate::domain::NoteSettings;
use crate::fonts;
use crate::notes::NoteMeta;
use crate::ui::{empty_state, full_date, page_header, scroll_list};

static BACK: Icon = Icon {
    name: "notes-back",
    view: 16.0,
    body: r#"<path d="M13 8H3M7.5 3.5L3 8L7.5 12.5" stroke="currentColor" stroke-linecap="round" stroke-linejoin="round"/>"#,
};

fn note_size(notes: &NoteSettings) -> f32 {
    notes.font_size.clamp(10, 32) as f32
}

fn note_family() -> Family {
    fonts::family(fonts::active())
}

fn note_style(notes: &NoteSettings) -> TextStyle {
    let size = note_size(notes);
    TextStyle::new(size, 400.0)
        .family(note_family())
        .lh((size * 1.6).round())
}

fn headline_style(notes: &NoteSettings) -> TextStyle {
    let size = note_size(notes) + 8.0;
    TextStyle::new(size, 600.0)
        .family(note_family())
        .lh((size * 1.3).round())
}

fn date_style(notes: &NoteSettings) -> TextStyle {
    let size = (note_size(notes) * 0.75).max(10.0);
    TextStyle::new(size, 500.0)
        .family(note_family())
        .lh((size * 1.4).round())
}

/// Builds the Notes list or the open note editor.
pub fn view(s: &AppState, k: &Kit) -> El {
    match &s.note_editor {
        Some(editor) => editor_view(s, k, editor),
        None => list_view(s, k),
    }
}

fn list_view(s: &AppState, k: &Kit) -> El {
    let folder = s.settings.notes.folder.trim();
    let subtitle = if folder.is_empty() {
        "Choose a notes folder in Settings to start writing".to_owned()
    } else {
        format!("{} · {} notes", full_date(s.today), s.notes.len())
    };

    let mut root = col()
        .key("notes-view")
        .w_full()
        .h_full()
        .min_h(0.0)
        .padding(24.0)
        .gap(18.0)
        .child(page_header(k, "Notes", subtitle));

    if let Some(error) = &s.notes_error {
        root = root.child(
            text(error.clone())
                .key("notes-error")
                .font(k.ty.small)
                .color(k.c.danger.fg)
                .wrap(),
        );
    }

    if folder.is_empty() {
        return root
            .child(empty_state(
                k,
                "notes-empty",
                "✎",
                "Choose a notes folder in Settings to start writing.",
            ))
            .child(
                Button::new("Open Settings")
                    .variant(ButtonVariant::Contrast)
                    .on_press(|s: &mut AppState| update(s, Msg::OpenSettings))
                    .build(k)
                    .key("notes-open-settings"),
            );
    }

    let new_note = Button::new("New note")
        .variant(ButtonVariant::Contrast)
        .on_press(|s: &mut AppState| update(s, Msg::NewNote))
        .build(k)
        .key("new-note");

    let rows: Vec<El> = if s.notes.is_empty() {
        vec![empty_state(
            k,
            "notes-empty",
            "✎",
            "No notes yet. Create your first one.",
        )]
    } else {
        s.notes.iter().map(|note| note_row(note, k)).collect()
    };

    root.child(
        row()
            .key("notes-actions")
            .w_full()
            .center_y()
            .child(el().grow(1.0))
            .child(new_note),
    )
    .child(scroll_list(k, "notes-scroll", 8.0, rows))
}

fn note_row(note: &NoteMeta, k: &Kit) -> El {
    let path = note.path.clone();
    let delete_path = note.path.clone();
    let delete_key_path = note.path.clone();
    let title = note.title.clone();
    let key = note.key();

    let preview = note
        .body
        .lines()
        .map(str::trim)
        .find(|line| !line.is_empty())
        .unwrap_or_default();
    let detail = match (note.date_line.trim(), preview) {
        ("", "") => String::new(),
        ("", preview) => preview.to_owned(),
        (date, "") => date.to_owned(),
        (date, preview) => format!("{date} · {preview}"),
    };

    let remove = Button::new("Remove")
        .variant(ButtonVariant::GhostMuted)
        .control_size(ControlSize::Small)
        .on_press(move |s: &mut AppState| update(s, Msg::DeleteNote(delete_path.clone())))
        .help(format!("Delete {title}"))
        .build(k)
        .key(format!("delete-note-{key}"))
        .label(format!("Delete {title}"))
        .group_opacity(0.0, 1.0)
        .on_key(move |s: &mut AppState, event: &KeyEvent, _: &mut Tx| {
            if event.key == Key::Enter {
                update(s, Msg::DeleteNote(delete_key_path.clone()));
                true
            } else {
                false
            }
        });

    row()
        .key(format!("note-{key}"))
        .w_full()
        .gap(12.0)
        .center_y()
        .padding(14.0)
        .fill(k.c.layer_01)
        .radius(k.radius.lg)
        .border(1.0, k.c.border_muted)
        .hover_group()
        .role("button")
        .label(format!("Open {title}"))
        .on_press(move |s: &mut AppState| update(s, Msg::OpenNote(path.clone())))
        .child(
            col()
                .key("note-row-text")
                .gap(3.0)
                .grow(1.0)
                .min_w(0.0)
                .child(
                    text(title)
                        .font(k.ty.ui_medium)
                        .color(k.c.text_base)
                        .truncate(),
                )
                .child(
                    text(detail)
                        .font(k.ty.small)
                        .color(k.c.text_muted)
                        .truncate(),
                ),
        )
        .child(remove)
}

fn editor_view(s: &AppState, k: &Kit, editor: &NoteEditor) -> El {
    let header = row()
        .key("note-editor-header")
        .w_full()
        .center_y()
        .gap(8.0)
        .child(
            IconButton::new(&BACK)
                .variant(IconButtonVariant::GhostMuted)
                .label("Back to notes")
                .help("Back to notes")
                .on_press(|s: &mut AppState| update(s, Msg::CloseNote))
                .build(k)
                .key("note-back"),
        )
        .child(text("Notes").font(k.ty.ui_medium).color(k.c.text_muted))
        .child(el().grow(1.0))
        .child(
            Button::new("Focus mode")
                .variant(ButtonVariant::GhostMuted)
                .control_size(ControlSize::Small)
                .on_press_tx(|s: &mut AppState, tx: &mut Tx| {
                    update(s, Msg::EnterFocusMode);
                    if s.focus_mode {
                        tx.wake_after(FOCUS_CHROME_IDLE);
                    }
                })
                .build(k)
                .key("note-focus"),
        );

    col()
        .key("note-editor")
        .w_full()
        .h_full()
        .min_h(0.0)
        .padding(24.0)
        .gap(12.0)
        .child(header)
        .child(editor_content(s, k, editor, false))
}

/// The full-window focus mode: no shell, one auto-fading back arrow.
pub fn focus_view(s: &AppState, k: &Kit, titlebar: f32) -> El {
    let Some(editor) = &s.note_editor else {
        return col().key("note-focus-empty").w_full().h_full();
    };

    let back = IconButton::new(&BACK)
        .variant(IconButtonVariant::Ghost)
        .label("Back to note")
        .help("Back to note")
        .disabled(!s.focus_chrome_visible)
        .on_press(|s: &mut AppState| update(s, Msg::ExitFocusMode))
        .build(k)
        .key("note-focus-back")
        .absolute(24.0, 16.0)
        .raise()
        .opacity(if s.focus_chrome_visible { 1.0 } else { 0.0 })
        .opacity_motion(Spring::new(0.25, 0.0));

    let mut root = col()
        .key("note-focus")
        .w_full()
        .h_full()
        .min_h(0.0)
        .pt(titlebar)
        .on_pointer_move_local(|s: &mut AppState, _event, tx: &mut Tx| {
            update(s, Msg::RevealFocusChrome);
            tx.wake_after(FOCUS_CHROME_IDLE);
        })
        .child(editor_content(s, k, editor, true))
        .child(back);

    let mut errors = Vec::new();
    if let Some(error) = &s.error {
        errors.push(super::error_banner(k, "error-banner", error));
    }
    if let Some(error) = &s.storage_error {
        errors.push(super::error_banner(k, "storage-error-banner", error));
    }
    if !errors.is_empty() {
        root = root.child(
            col()
                .key("focus-errors")
                .pin(Some(24.0), None, Some(24.0), Some(24.0))
                .gap(8.0)
                .raise()
                .children(errors),
        );
    }
    root
}

fn editor_content(s: &AppState, k: &Kit, editor: &NoteEditor, focus: bool) -> El {
    let notes = &s.settings.notes;
    let body_style = note_style(notes);
    let headline_style = headline_style(notes);
    let date_style = date_style(notes);

    let date = text(editor.date_line.clone())
        .key("note-date")
        .font(date_style)
        .color(k.c.text_faint);

    let headline = text_input(&editor.headline, headline_style)
        .key("note-headline")
        .w_full()
        .single_line()
        .label("Headline")
        .placeholder("Headline (optional)", k.c.text_faint)
        .caret(k.c.text_base, k.selection())
        .on_edit(|s: &mut AppState| {
            &mut s
                .note_editor
                .as_mut()
                .expect("the editor view has an open note")
                .headline
        })
        .on_input_change(|s: &mut AppState, tx: &mut Tx| {
            update(s, Msg::NoteHeadlineChanged);
            tx.wake_after(NOTE_SAVE_DELAY);
        })
        .on_submit(|s: &mut AppState, _: &mut Tx| {
            if let Some(editor) = &mut s.note_editor {
                editor.headline.focused = false;
                editor.body.focused = true;
            }
        });

    let body = text_input(&editor.body, body_style)
        .key("note-body")
        .w_full()
        .label("Note body")
        .placeholder("Start writing in Markdown…", k.c.text_faint)
        .caret(k.c.text_base, k.selection())
        .on_edit(|s: &mut AppState| {
            &mut s
                .note_editor
                .as_mut()
                .expect("the editor view has an open note")
                .body
        })
        .on_input_change(|s: &mut AppState, tx: &mut Tx| {
            update(s, Msg::NoteBodyChanged);
            tx.wake_after(NOTE_SAVE_DELAY);
        })
        .on_submit(|s: &mut AppState, tx: &mut Tx| {
            if let Some(editor) = &mut s.note_editor {
                editor.body.insert("\n");
            }
            update(s, Msg::NoteBodyChanged);
            tx.wake_after(NOTE_SAVE_DELAY);
        });

    let body = col()
        .key("note-body-scroll")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .scroll(ScrollSpec {
            stick_bottom: false,
        })
        .child(body.min_h(if focus { 480.0 } else { 320.0 }));

    let mut content = col()
        .key("note-editor-content")
        .h_full()
        .min_h(0.0)
        .gap(if focus { 10.0 } else { 12.0 })
        .pt(if focus { 48.0 } else { 0.0 })
        .child(date)
        .child(headline)
        .child(body);

    if focus && notes.center_in_focus {
        content = content.w_frac(0.66);
        col()
            .key("note-focus-center")
            .w_full()
            .h_full()
            .min_h(0.0)
            .items_center()
            .child(content)
    } else if focus {
        content.w_full().px(24.0)
    } else {
        content.w_full()
    }
}
