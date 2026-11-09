//! Note files: formatting date lines, naming Markdown files, and reading and writing
//! the notes a user keeps in a folder they choose.
//!
//! A note starts with a date line rendered from the configured pattern. An optional
//! Markdown H1 headline follows it, then a blank line and the body. The headline also
//! names the file (`morning-pages.md`); a note without one is `untitled.md`.

use std::fs;
use std::path::{Path, PathBuf};

use jiff::civil::Date;

/// A note file discovered in the notes folder.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NoteMeta {
    pub path: PathBuf,
    /// The headline, or the file stem when the note has none.
    pub title: String,
    pub headline: String,
    pub date_line: String,
    /// The Markdown body; kept so the palette can search note text without reopening files.
    pub body: String,
    /// Last modification time as epoch milliseconds.
    pub modified_ms: i64,
}

impl NoteMeta {
    /// The stable element-key fragment for this note.
    pub fn key(&self) -> String {
        file_key(&self.path)
    }
}

/// The parts of one note file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NoteDocument {
    pub date_line: String,
    pub headline: String,
    pub body: String,
}

/// Everything that can go wrong while reading or writing notes.
#[derive(Debug, thiserror::Error)]
pub enum NotesError {
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
    #[error("notes folder {0:?} does not exist")]
    MissingFolder(String),
}

/// The date tokens accepted by the setting, longest first.
const DATE_TOKENS: &[(&str, &str)] = &[
    ("YYYY", "%Y"),
    ("MMMM", "%B"),
    ("dddd", "%A"),
    ("MMM", "%b"),
    ("ddd", "%a"),
    ("YY", "%y"),
    ("MM", "%m"),
    ("DD", "%d"),
    ("M", "%-m"),
    ("D", "%-d"),
];

/// The tokens the Settings help lists.
pub const DATE_TOKEN_HELP: &str = "YYYY, YY, MMMM, MMM, MM, M, DD, D, dddd, ddd";

/// Renders `date` with the literal-token date pattern, such as `YYYY-MM-DD`.
pub fn format_date(date: Date, pattern: &str) -> String {
    if pattern.is_empty() {
        return String::new();
    }

    let mut format = String::new();
    let mut index = 0;
    while index < pattern.len() {
        let rest = &pattern[index..];
        if let Some((token, specifier)) = DATE_TOKENS
            .iter()
            .find(|(token, _)| rest.starts_with(*token))
        {
            format.push_str(specifier);
            index += token.len();
            continue;
        }

        let character = rest
            .chars()
            .next()
            .expect("a non-empty remainder has a character");
        if character == '%' {
            format.push_str("%%");
        } else {
            format.push(character);
        }
        index += character.len_utf8();
    }

    date.strftime(&format).to_string()
}

/// Lowercases a headline into a safe file stem. Anything that is not a letter or digit
/// becomes one dash; an empty result is `untitled`.
pub fn slugify(value: &str) -> String {
    let mut slug = String::new();
    let mut dash = false;
    for character in value.trim().chars() {
        if character.is_alphanumeric() {
            for lower in character.to_lowercase() {
                slug.push(lower);
            }
            dash = false;
        } else if !dash && !slug.is_empty() {
            slug.push('-');
            dash = true;
        }
    }
    let slug = slug.trim_end_matches('-');
    let slug: String = slug.chars().take(80).collect();
    let slug = slug.trim_end_matches('-');
    if slug.is_empty() {
        "untitled".to_owned()
    } else {
        slug.to_owned()
    }
}

/// The file name for a headline, such as `morning-pages.md` or `untitled.md`.
pub fn file_name(headline: &str) -> String {
    format!("{}.md", slugify(headline))
}

/// A key-safe form of a note's file stem, used by palette rows and element keys.
pub fn file_key(path: &Path) -> String {
    let stem = path
        .file_stem()
        .map(|stem| stem.to_string_lossy().into_owned())
        .unwrap_or_else(|| "untitled".to_owned());
    let key = slugify(&stem);
    if key == "untitled" {
        // Keep distinct untitled files (`untitled`, `untitled-2`) distinct.
        let raw = stem.to_lowercase();
        let raw: String = raw
            .chars()
            .map(|c| if c.is_alphanumeric() { c } else { '-' })
            .collect();
        let raw = raw.trim_matches('-');
        if raw.is_empty() {
            "note".to_owned()
        } else {
            raw.to_owned()
        }
    } else {
        key
    }
}

/// The path a new note with `headline` should use, avoiding files already in `folder`.
pub fn unique_note_path(folder: &Path, headline: &str, current: Option<&Path>) -> PathBuf {
    let name = slugify(headline);
    let first = folder.join(format!("{name}.md"));
    if current == Some(first.as_path()) || !first.exists() {
        return first;
    }
    for suffix in 2..=9_999 {
        let candidate = folder.join(format!("{name}-{suffix}.md"));
        if current == Some(candidate.as_path()) || !candidate.exists() {
            return candidate;
        }
    }
    folder.join(format!("{name}-{}.md", std::process::id()))
}

/// Splits Markdown file content into its date line, optional headline and body.
pub fn parse(content: &str) -> NoteDocument {
    let mut lines = content.lines();
    let date_line = lines.next().unwrap_or_default().trim_end().to_owned();
    let rest: Vec<&str> = lines.collect();
    let mut headline = String::new();
    let mut index = 0;

    if let Some(line) = rest.first()
        && let Some(value) = line.strip_prefix("# ")
    {
        headline = value.trim().to_owned();
        index = 1;
    }
    if rest.get(index).is_some_and(|line| line.trim().is_empty()) {
        index += 1;
    }

    let mut body = rest[index..].join("\n");
    if content.ends_with('\n') && !body.is_empty() {
        body.push('\n');
    }
    NoteDocument {
        date_line,
        headline,
        body,
    }
}

/// Renders a note in the format [`parse`] reads back.
pub fn render(document: &NoteDocument) -> String {
    let mut content = String::new();
    content.push_str(document.date_line.trim_end());
    content.push('\n');
    let headline = document.headline.trim();
    if !headline.is_empty() {
        content.push_str("# ");
        content.push_str(headline);
        content.push('\n');
    }
    content.push('\n');
    content.push_str(&document.body);
    if !content.ends_with('\n') {
        content.push('\n');
    }
    content
}

/// Reads one note file.
pub fn read_note(path: &Path) -> Result<NoteDocument, NotesError> {
    Ok(parse(&fs::read_to_string(path)?))
}

/// Writes one note file.
pub fn write_note(path: &Path, document: &NoteDocument) -> Result<(), NotesError> {
    fs::write(path, render(document))?;
    Ok(())
}

/// Creates a new note and returns its path. Missing parent folders are created.
pub fn create_note(folder: &Path, date_line: &str, headline: &str) -> Result<PathBuf, NotesError> {
    fs::create_dir_all(folder)?;
    let path = unique_note_path(folder, headline, None);
    write_note(
        &path,
        &NoteDocument {
            date_line: date_line.to_owned(),
            headline: headline.to_owned(),
            body: String::new(),
        },
    )?;
    Ok(path)
}

/// Saves a note, renaming its file when the headline changed.
///
/// The body is written first, so a failed rename never loses the edit.
pub fn save_note(
    path: &Path,
    date_line: &str,
    headline: &str,
    body: &str,
) -> Result<PathBuf, NotesError> {
    let folder = path.parent().unwrap_or_else(|| Path::new("."));
    let target = unique_note_path(folder, headline, Some(path));
    write_note(
        path,
        &NoteDocument {
            date_line: date_line.to_owned(),
            headline: headline.to_owned(),
            body: body.to_owned(),
        },
    )?;
    if target != path {
        fs::rename(path, &target)?;
    }
    Ok(target)
}

/// Removes a note file. A missing file is already deleted.
pub fn delete_note(path: &Path) -> Result<(), NotesError> {
    match fs::remove_file(path) {
        Ok(()) => Ok(()),
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(err) => Err(err.into()),
    }
}

/// Reads every `.md` file in `folder`, newest first.
pub fn scan(folder: &Path) -> Result<Vec<NoteMeta>, NotesError> {
    if !folder.is_dir() {
        return Err(NotesError::MissingFolder(folder.display().to_string()));
    }

    let mut notes = Vec::new();
    for entry in fs::read_dir(folder)? {
        let entry = entry?;
        let path = entry.path();
        if !path.is_file()
            || !path
                .extension()
                .is_some_and(|extension| extension.eq_ignore_ascii_case("md"))
        {
            continue;
        }
        // An unreadable file still appears (with no text) so it can be found and
        // deleted instead of silently disappearing from the folder.
        let document = parse(&fs::read_to_string(&path).unwrap_or_default());
        let title = if document.headline.trim().is_empty() {
            path.file_stem()
                .map(|stem| stem.to_string_lossy().into_owned())
                .filter(|stem| !stem.is_empty())
                .unwrap_or_else(|| "Untitled".to_owned())
        } else {
            document.headline.clone()
        };
        let modified_ms = entry
            .metadata()
            .and_then(|metadata| metadata.modified())
            .ok()
            .and_then(|modified| modified.duration_since(std::time::UNIX_EPOCH).ok())
            .map_or(0, |duration| duration.as_millis() as i64);
        notes.push(NoteMeta {
            path,
            title,
            headline: document.headline,
            date_line: document.date_line,
            body: document.body,
            modified_ms,
        });
    }

    notes.sort_by(|a, b| {
        b.modified_ms
            .cmp(&a.modified_ms)
            .then_with(|| a.path.cmp(&b.path))
    });
    Ok(notes)
}

/// Expands a leading `~` and resolves a relative path against the home folder.
///
/// Absolute paths are used as written. Relative paths are a convenience for
/// typing `Notes` or `Documents/Notes`; the stored value is absolute so the
/// folder does not depend on the process working directory.
pub fn normalize_folder(value: &str) -> String {
    let trimmed = value.trim();
    if trimmed.is_empty() {
        return String::new();
    }

    let home = rune::dirs::home();
    let path = if trimmed == "~" {
        home.clone().unwrap_or_else(|| PathBuf::from(trimmed))
    } else if let Some(rest) = trimmed.strip_prefix("~/") {
        home.clone()
            .map(|home| home.join(rest))
            .unwrap_or_else(|| PathBuf::from(trimmed))
    } else {
        let path = PathBuf::from(trimmed);
        if path.is_absolute() {
            path
        } else {
            home.map(|home| home.join(path.clone())).unwrap_or(path)
        }
    };

    std::path::absolute(&path)
        .unwrap_or(path)
        .display()
        .to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn date(key: &str) -> Date {
        key.parse().expect("a valid date")
    }

    #[test]
    fn date_patterns_render_the_configured_tokens() {
        let day = date("2026-11-07");

        assert_eq!(format_date(day, "YYYY-MM-DD"), "2026-11-07");
        assert_eq!(format_date(day, "MMMM D, YYYY"), "November 7, 2026");
        assert_eq!(format_date(day, "ddd, MMM D YY"), "Sat, Nov 7 26");
        assert_eq!(format_date(day, "dddd"), "Saturday");
        assert_eq!(format_date(day, "YYYY/MM/DD"), "2026/11/07");
        assert_eq!(format_date(day, "MM-DD"), "11-07");
        assert_eq!(format_date(day, "D.M.YY"), "7.11.26");
        assert_eq!(format_date(day, "100% %Y"), "100% %Y");
        assert_eq!(format_date(day, ""), "");
    }

    #[test]
    fn headlines_become_file_names() {
        assert_eq!(slugify("Morning pages"), "morning-pages");
        assert_eq!(slugify("  Hello, world!  "), "hello-world");
        assert_eq!(slugify("Café notes"), "café-notes");
        assert_eq!(slugify("!!!"), "untitled");
        assert_eq!(file_name("Morning pages"), "morning-pages.md");
        assert_eq!(file_name(""), "untitled.md");
    }

    #[test]
    fn notes_round_trip_with_and_without_a_headline() {
        let with = NoteDocument {
            date_line: "2026-11-07".into(),
            headline: "Morning pages".into(),
            body: "# A body heading\n\nSome *markdown*.".into(),
        };
        let parsed = parse(&render(&with));
        assert_eq!(parsed.date_line, with.date_line);
        assert_eq!(parsed.headline, with.headline);
        assert_eq!(parsed.body.trim_end(), with.body.trim_end());

        let without = NoteDocument {
            date_line: "2026-11-07".into(),
            headline: String::new(),
            body: "Just a line.\n".into(),
        };
        assert_eq!(render(&without), "2026-11-07\n\nJust a line.\n");
        assert_eq!(parse(&render(&without)), without);
    }

    #[test]
    fn parsing_tolerates_missing_files_and_headline_lines() {
        assert_eq!(
            parse("2026-11-07\nBody").body,
            "Body",
            "a note without a headline keeps the line after the date"
        );
        assert_eq!(parse("").date_line, "");
        assert_eq!(parse("2026-11-07\n# Title\nBody").headline, "Title");
    }

    #[test]
    fn scan_reads_markdown_files_newest_first() {
        let dir = tempfile::tempdir().unwrap();
        let first = dir.path().join("first.md");
        let second = dir.path().join("second.md");
        fs::write(&first, "2026-11-06\n# First\n\nOne\n").unwrap();
        fs::write(&second, "2026-11-07\n\nTwo\n").unwrap();
        fs::write(dir.path().join("ignore.txt"), "not a note").unwrap();

        let notes = scan(dir.path()).unwrap();
        assert_eq!(notes.len(), 2);
        assert!(
            notes
                .iter()
                .all(|note| note.path.extension().unwrap() == "md"),
            "only Markdown files are notes"
        );
        assert!(notes.iter().any(|note| note.title == "First"));
        assert!(notes.iter().any(|note| note.title == "second"));
    }

    #[test]
    fn creating_and_saving_renames_and_avoids_collisions() {
        let dir = tempfile::tempdir().unwrap();
        let folder = dir.path();

        let first = create_note(folder, "2026-11-07", "").unwrap();
        assert_eq!(first.file_name().unwrap(), "untitled.md");
        let second = create_note(folder, "2026-11-07", "").unwrap();
        assert_eq!(second.file_name().unwrap(), "untitled-2.md");

        let saved = save_note(&first, "2026-11-07", "Morning pages", "Hello").unwrap();
        assert_eq!(saved.file_name().unwrap(), "morning-pages.md");
        assert!(!first.exists());
        let document = read_note(&saved).unwrap();
        assert_eq!(document.headline, "Morning pages");
        assert_eq!(document.body.trim_end(), "Hello");

        let renamed = save_note(&saved, "2026-11-07", "Evening pages", "Hello").unwrap();
        assert_eq!(renamed.file_name().unwrap(), "evening-pages.md");
        assert!(!saved.exists());
    }

    #[test]
    fn deleting_a_missing_note_is_success() {
        let dir = tempfile::tempdir().unwrap();
        let missing = dir.path().join("missing.md");
        delete_note(&missing).unwrap();
    }

    #[test]
    fn missing_folders_are_reported() {
        let dir = tempfile::tempdir().unwrap();
        let missing = dir.path().join("notes");
        assert!(matches!(
            scan(&missing),
            Err(NotesError::MissingFolder(path)) if path.contains("notes")
        ));
    }

    #[test]
    fn normalize_folder_expands_home_and_relative_paths() {
        let home = rune::dirs::home().expect("a home folder in tests");
        assert_eq!(
            normalize_folder("~/journal"),
            home.join("journal").display().to_string()
        );
        assert_eq!(
            normalize_folder("journal"),
            home.join("journal").display().to_string()
        );
        assert_eq!(
            normalize_folder("Documents/Notes"),
            home.join("Documents/Notes").display().to_string()
        );
        assert_eq!(normalize_folder("  "), "");

        let absolute = std::path::absolute("elsewhere").unwrap();
        assert_eq!(
            normalize_folder(&absolute.display().to_string()),
            absolute.display().to_string()
        );
    }
}
