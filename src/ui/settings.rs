//! The Settings dialog, split into General, Editor and Help pages.

use rune::tok::motion;
use rune::{El, FileDialogOptions, ScrollSpec, Tx, col, el, row, text};
use rune_kit::{
    Button, ButtonVariant, Combobox, ComboboxOption, ControlSize, Dialog, Divider, Kit,
    SegmentedControl, SidebarRow, Switch, TextInput,
};

use crate::app::{AppState, Msg, SettingsSection, update};
use crate::domain::{Appearance, ColorTheme};
use crate::{fonts, notes};

fn settings_body(s: &AppState, k: &Kit, popups: &mut Vec<El>) -> El {
    let nav = col()
        .key("settings-nav")
        .w(150.0)
        .shrink()
        .gap(2.0)
        .children(SettingsSection::ALL.map(|section| {
            SidebarRow::new(section.label())
                .selected(s.settings_section == section)
                .on_select(move |s: &mut AppState, _: &mut Tx| {
                    update(s, Msg::SelectSettingsSection(section));
                })
                .build(k)
                .key(format!("settings-nav-{}", section.key()))
        }));

    let content = match s.settings_section {
        SettingsSection::General => general_section(s, k),
        SettingsSection::Editor => editor_section(s, k, popups),
        SettingsSection::Help => help_section(s, k),
    };
    let content = k.scroll_bar(
        col()
            .key("settings-scroll")
            .w_full()
            .grow(1.0)
            .min_h(0.0)
            .scroll(ScrollSpec {
                stick_bottom: false,
            })
            .child(content),
    );

    row()
        .key("settings-body")
        .w_full()
        .h(520.0)
        .min_h(0.0)
        .gap(16.0)
        .px(16.0)
        .pb(16.0)
        .child(nav)
        .child(content)
}

fn field(k: &Kit, label_key: &str, label: &str, description: &str, control: El) -> El {
    let mut labels = col().w(150.0).shrink().gap(2.0).child(
        text(label.to_owned())
            .key(label_key)
            .font(k.ty.ui_medium)
            .color(k.c.text_base),
    );
    if !description.is_empty() {
        labels = labels.child(
            text(description.to_owned())
                .font(k.ty.small)
                .color(k.c.text_muted)
                .wrap(),
        );
    }

    row()
        .w_full()
        .gap(16.0)
        .items_start()
        .child(labels)
        .child(col().grow(1.0).min_w(0.0).child(control))
}

fn general_section(s: &AppState, k: &Kit) -> El {
    let appearance_labels = Appearance::ALL.map(Appearance::label);
    let appearance_picker =
        SegmentedControl::new(&appearance_labels, Some(s.settings.appearance.index()))
            .label("Appearance")
            .width(None)
            .on_pick(|s: &mut AppState, index, tx: &mut Tx| {
                if let Some(appearance) = Appearance::from_index(index) {
                    update(s, Msg::SetAppearance(appearance));
                    tx.color_motion(motion::CALM);
                }
            })
            .build(k)
            .key("appearance-picker");

    let theme_labels = ColorTheme::ALL.map(ColorTheme::label);
    let theme_picker = SegmentedControl::new(&theme_labels, Some(s.settings.color_theme.index()))
        .label("Color theme")
        .width(None)
        .on_pick(|s: &mut AppState, index, tx: &mut Tx| {
            if let Some(theme) = ColorTheme::from_index(index) {
                update(s, Msg::SetColorTheme(theme));
                tx.color_motion(motion::CALM);
            }
        })
        .build(k)
        .key("color-theme-picker");

    col()
        .key("settings-general")
        .w_full()
        .gap(14.0)
        .child(field(
            k,
            "settings-appearance-label",
            "Appearance",
            "System follows your desktop's light or dark setting.",
            appearance_picker,
        ))
        .child(Divider::horizontal().build(k))
        .child(field(
            k,
            "settings-theme-label",
            "Color theme",
            "Each theme has light and dark variants; Appearance chooses which one.",
            theme_picker,
        ))
        .child(
            text("The window updates immediately. Both choices are remembered in Settings.")
                .font(k.ty.small)
                .color(k.c.text_faint)
                .wrap(),
        )
}

fn editor_section(s: &AppState, k: &Kit, popups: &mut Vec<El>) -> El {
    let folder = TextInput::new(&s.notes_folder_input)
        .placeholder("~/Notes")
        .label("Notes folder")
        .width(None)
        .on_edit(|s: &mut AppState| &mut s.notes_folder_input)
        .on_submit(|s: &mut AppState, _: &mut Tx| {
            let folder = s.notes_folder_input.text.clone();
            update(s, Msg::SetNotesFolder(folder));
        })
        .build(k)
        .key("notes-folder-input");

    let choose = Button::new("Choose…")
        .variant(ButtonVariant::Neutral)
        .control_size(ControlSize::Small)
        .on_press_tx(|_: &mut AppState, tx: &mut Tx| {
            let options = FileDialogOptions {
                title: "Choose notes folder".into(),
                ..Default::default()
            };
            tx.open_folder(options, |s: &mut AppState, result, _| match result {
                Ok(Some(path)) => update(s, Msg::SetNotesFolder(path.display().to_string())),
                Ok(None) => {}
                Err(err) => s.error = Some(err.to_string()),
            });
        })
        .build(k)
        .key("notes-folder-pick");

    let folder_control = col()
        .gap(4.0)
        .child(
            row()
                .key("notes-folder-row")
                .w_full()
                .gap(8.0)
                .center_y()
                .child(el().grow(1.0).min_w(0.0).child(folder))
                .child(choose),
        )
        .child(
            text("Absolute paths and paths relative to your home folder are accepted. Press Enter to apply.")
                .font(k.ty.small)
                .color(k.c.text_faint)
                .wrap(),
        );

    let pattern = TextInput::new(&s.notes_pattern_input)
        .placeholder("YYYY-MM-DD")
        .label("Date pattern")
        .width(None)
        .on_edit(|s: &mut AppState| &mut s.notes_pattern_input)
        .on_change(|s: &mut AppState, _: &mut Tx| {
            let pattern = s.notes_pattern_input.text.clone();
            update(s, Msg::SetNotesDatePattern(pattern));
        })
        .on_submit(|s: &mut AppState, _: &mut Tx| {
            let pattern = s.notes_pattern_input.text.clone();
            update(s, Msg::SetNotesDatePattern(pattern));
        })
        .build(k)
        .key("notes-pattern-input");

    let preview = if s.notes_pattern_input.text.trim().is_empty() {
        "A date pattern is required; the saved pattern stays active.".to_owned()
    } else {
        format!(
            "Preview: {}",
            notes::format_date(s.today, &s.notes_pattern_input.text)
        )
    };
    let pattern_control = col().gap(4.0).child(pattern).child(
        text(preview)
            .key("notes-pattern-preview")
            .font(k.ty.small)
            .color(k.c.text_muted)
            .wrap(),
    );

    let center = Switch::new(s.settings.notes.center_in_focus)
        .label("Center text in focus mode")
        .hide_label()
        .on_toggle(|s: &mut AppState| {
            update(
                s,
                Msg::SetNotesCenterInFocus(!s.settings.notes.center_in_focus),
            );
        })
        .build(k)
        .key("notes-center-toggle");

    let options: Vec<ComboboxOption> = s
        .note_font_families
        .iter()
        .map(|family| ComboboxOption {
            id: family.clone(),
            label: family.clone(),
            detail: if family.eq_ignore_ascii_case(fonts::SANS)
                || family.eq_ignore_ascii_case(fonts::MONO)
            {
                "Bundled".into()
            } else if fonts::is_installed(family) {
                "Installed".into()
            } else {
                "Not installed".into()
            },
            disabled: false,
        })
        .collect();
    let font = Combobox::new(
        "note-font",
        &s.note_font_combo,
        &options,
        |s: &mut AppState| &mut s.note_font_combo,
    )
    .label("Editor font")
    .current(Some(s.settings.notes.font_family.as_str()))
    .placeholder("Choose a font…")
    .search_placeholder("Search installed fonts…")
    .width(360.0)
    .max_height(220.0)
    .on_choose(|s: &mut AppState, family: &str, _: &mut Tx| {
        update(s, Msg::SetNotesFontFamily(family.to_owned()));
    })
    .build(k, popups);

    let size = TextInput::new(&s.notes_font_size_input)
        .label("Font size")
        .width(Some(72.0))
        .on_edit(|s: &mut AppState| &mut s.notes_font_size_input)
        .on_change(|s: &mut AppState, _: &mut Tx| {
            if let Ok(size) = s.notes_font_size_input.text.trim().parse::<u32>()
                && (10..=32).contains(&size)
            {
                update(s, Msg::SetNotesFontSize(size));
            }
        })
        .on_submit(|s: &mut AppState, _: &mut Tx| {
            if let Ok(size) = s.notes_font_size_input.text.trim().parse::<u32>() {
                update(s, Msg::SetNotesFontSize(size));
                s.notes_font_size_input.text = s.settings.notes.font_size.to_string();
            }
        })
        .build(k)
        .key("notes-font-size-input");

    col()
        .key("settings-editor")
        .w_full()
        .gap(14.0)
        .child(
            text(
                "Notes are Markdown files in the folder below. Each new note starts with the date pattern; an optional headline names the file.",
            )
            .font(k.ty.small)
            .color(k.c.text_muted)
            .wrap(),
        )
        .child(field(
            k,
            "notes-folder-label",
            "Notes folder",
            "Where the Markdown files live.",
            folder_control,
        ))
        .child(Divider::horizontal().build(k))
        .child(field(
            k,
            "notes-center-label",
            "Focus mode",
            "Centre the writing column at 66% of the window width.",
            center,
        ))
        .child(Divider::horizontal().build(k))
        .child(field(
            k,
            "notes-pattern-label",
            "Date pattern",
            "Tokens: YYYY, YY, MMMM, MMM, MM, M, DD, D, dddd, ddd.",
            pattern_control,
        ))
        .child(Divider::horizontal().build(k))
        .child(field(
            k,
            "notes-font-label",
            "Font",
            "Any family installed on this machine. A new choice applies after restart.",
            font,
        ))
        .child(Divider::horizontal().build(k))
        .child(field(
            k,
            "notes-font-size-label",
            "Font size",
            "Between 10 and 32 points.",
            row()
                .gap(6.0)
                .center_y()
                .child(size)
                .child(text("pt").font(k.ty.small).color(k.c.text_faint)),
        ))
}

fn help_section(s: &AppState, k: &Kit) -> El {
    col()
        .key("settings-help")
        .w_full()
        .gap(14.0)
        .child(super::update::update_section(s, k))
        .child(Divider::horizontal().build(k))
        .child(
            text("Keyboard shortcuts")
                .font(k.ty.ui_medium)
                .color(k.c.text_base),
        )
        .child(super::hotkeys::table(k))
}

/// Appends the modal overlay to `layer` when Settings is open.
pub fn dialog(s: &AppState, k: &Kit, layer: &mut Vec<El>) {
    if !s.settings_open {
        return;
    }

    let mut popups = Vec::new();
    let body = settings_body(s, k, &mut popups);
    Dialog::new("settings", "Settings")
        .description("General, editor and help")
        .open(true)
        .width(760.0)
        .fit()
        .on_close(|s: &mut AppState| update(s, Msg::CloseSettings))
        .child(body)
        .build(k, layer);
    // The font picker's popover belongs above the dialog it opens from.
    layer.extend(popups);
}
