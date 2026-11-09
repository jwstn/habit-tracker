//! Installed font families for the Markdown editor.
//!
//! Rune only draws fonts registered at startup, so the selected family's files are
//! read once before the window is built. Choosing a different family takes effect on
//! the next launch; the Settings list still shows every installed family.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::PathBuf;
use std::sync::{Mutex, OnceLock};

use rune::Family;

/// The bundled sans face and the family the UI and default Note editor use.
pub const SANS: &str = "Inter";
/// The bundled mono face.
pub const MONO: &str = "IBM Plex Mono";

static BUNDLED_FONTS: &[&[u8]] = &[
    include_bytes!("../assets/fonts/Inter-Regular.ttf"),
    include_bytes!("../assets/fonts/Inter-Medium.ttf"),
    include_bytes!("../assets/fonts/Inter-SemiBold.ttf"),
    include_bytes!("../assets/fonts/IBMPlexMono-Regular.ttf"),
];

struct Catalog {
    families: Vec<String>,
    files: HashMap<String, Vec<PathBuf>>,
}

type AppFontSet = &'static [&'static [u8]];

static CATALOG: OnceLock<Catalog> = OnceLock::new();
static INTERNED: OnceLock<Mutex<HashMap<String, &'static str>>> = OnceLock::new();
static APP_FONTS: OnceLock<Mutex<HashMap<String, AppFontSet>>> = OnceLock::new();
static ACTIVE: OnceLock<String> = OnceLock::new();

fn bundled(name: &str) -> bool {
    name.eq_ignore_ascii_case(SANS) || name.eq_ignore_ascii_case(MONO)
}

fn catalog() -> &'static Catalog {
    CATALOG.get_or_init(|| {
        let mut families = BTreeMap::<String, String>::new();
        let mut files = BTreeMap::<String, BTreeSet<PathBuf>>::new();

        // Library unit tests stay bundled-only so their suite never scans the host's font
        // folders. Headless runs still load the font FILES so the Notes editor can render the
        // persisted family; only the picker's LIST stays bundled (deterministic snapshots).
        if !cfg!(test) {
            let mut db = fontdb::Database::new();
            db.load_system_fonts();
            let list_families = !rune::is_headless();
            for face in db.faces() {
                let path = match &face.source {
                    fontdb::Source::File(path) | fontdb::Source::SharedFile(path, _) => {
                        Some(path.clone())
                    }
                    fontdb::Source::Binary(_) => None,
                };
                for (family, _) in &face.families {
                    let family = family.trim();
                    if family.is_empty() {
                        continue;
                    }
                    if list_families {
                        families
                            .entry(family.to_lowercase())
                            .or_insert_with(|| family.to_owned());
                    }
                    if let Some(path) = &path {
                        files
                            .entry(family.to_lowercase())
                            .or_default()
                            .insert(path.clone());
                    }
                }
            }
        }

        families
            .entry(SANS.to_lowercase())
            .or_insert_with(|| SANS.to_owned());
        families
            .entry(MONO.to_lowercase())
            .or_insert_with(|| MONO.to_owned());

        let families = families.into_values().collect();
        let files = files
            .into_iter()
            .map(|(family, paths)| (family, paths.into_iter().collect()))
            .collect();
        Catalog { families, files }
    })
}

/// Every selectable family, bundled names included, sorted case-insensitively.
pub fn families() -> &'static [String] {
    &catalog().families
}

/// Whether a family is bundled or installed on this machine.
pub fn is_installed(name: &str) -> bool {
    bundled(name) || catalog().files.contains_key(&name.to_lowercase())
}

/// The registered font bytes for the startup-selected Note editor family.
///
/// The bundled faces stay first so the app UI keeps its own typography; the
/// selected installed family is appended in every face the host provides.
pub fn app_fonts(family: &str) -> AppFontSet {
    let _ = ACTIVE.set(family.to_owned());
    let mut cache = APP_FONTS
        .get_or_init(|| Mutex::new(HashMap::new()))
        .lock()
        .expect("the font cache is not poisoned");
    if let Some(fonts) = cache.get(family) {
        return fonts;
    }

    let mut fonts = BUNDLED_FONTS.to_vec();
    if !bundled(family)
        && let Some(paths) = catalog().files.get(&family.to_lowercase())
    {
        for path in paths {
            if let Ok(data) = std::fs::read(path) {
                fonts.push(Box::leak(data.into_boxed_slice()));
            }
        }
    }
    let fonts: &'static [&'static [u8]] = Box::leak(fonts.into_boxed_slice());
    cache.insert(family.to_owned(), fonts);
    fonts
}

/// The family registered for the running window. A newly chosen setting applies next launch.
pub fn active() -> &'static str {
    ACTIVE.get().map_or(SANS, String::as_str)
}

/// The rune family for a stored Note editor family name.
pub fn family(name: &str) -> Family {
    if name.eq_ignore_ascii_case(SANS) {
        Family::Sans
    } else if name.eq_ignore_ascii_case(MONO) {
        Family::Mono
    } else {
        Family::Named(intern(name))
    }
}

fn intern(name: &str) -> &'static str {
    let mut names = INTERNED
        .get_or_init(|| Mutex::new(HashMap::new()))
        .lock()
        .expect("the font-name cache is not poisoned");
    if let Some(name) = names.get(name) {
        return name;
    }
    let leaked: &'static str = Box::leak(name.to_owned().into_boxed_str());
    names.insert(name.to_owned(), leaked);
    leaked
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bundled_families_are_always_available() {
        assert!(families().iter().any(|family| family == SANS));
        assert!(families().iter().any(|family| family == MONO));
        assert_eq!(app_fonts(SANS).len(), BUNDLED_FONTS.len());
        assert!(matches!(family(SANS), Family::Sans));
        assert!(matches!(family(MONO), Family::Mono));
    }

    #[test]
    fn unknown_families_fall_back_to_a_named_family() {
        assert!(matches!(
            family("A Font Nobody Installed"),
            Family::Named(_)
        ));
    }
}
