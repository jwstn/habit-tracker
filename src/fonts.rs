//! Installed font families for the app chrome and the Markdown editor.
//!
//! Rune only draws fonts registered at startup, so the families the app needs
//! are read once before the window is built. The sans and mono slots name the
//! app chrome's families; the Notes editor resolves its own family by name so a
//! change to those slots can never retarget the writing surface.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::path::PathBuf;
use std::sync::{Mutex, OnceLock};

use rune::Family;

/// The bundled sans face and the family the app chrome and default Note editor use.
pub const SANS: &str = "Inter";
/// The bundled mono face.
pub const MONO: &str = "IBM Plex Mono";

/// Largest single face we register for an installed family at startup. CJK
/// collections are tens of megabytes each; Rune loads those itself as script
/// fallbacks, so they never need to be in `AppSpec::fonts`.
const MAX_REGISTERED_FACE_BYTES: u64 = 2 * 1024 * 1024;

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

/// The families configured at startup: the app chrome's sans and mono slots and
/// the Notes editor family.
#[derive(Debug, Clone)]
pub struct StartupFonts {
    pub sans: String,
    pub mono: String,
    pub editor: String,
}

impl StartupFonts {
    pub fn new(sans: &str, mono: &str, editor: &str) -> Self {
        Self {
            sans: sans.to_owned(),
            mono: mono.to_owned(),
            editor: editor.to_owned(),
        }
    }
}

fn bundled(name: &str) -> bool {
    name.eq_ignore_ascii_case(SANS) || name.eq_ignore_ascii_case(MONO)
}

fn catalog() -> &'static Catalog {
    CATALOG.get_or_init(|| {
        let mut families = BTreeMap::<String, String>::new();
        let mut files = BTreeMap::<String, BTreeSet<PathBuf>>::new();

        // Library unit tests stay bundled-only so their suite never scans the host's font
        // folders. Headless runs still load the font FILES so the editors can render the
        // persisted families; only the picker's LIST stays bundled (deterministic snapshots).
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

fn face_bytes(path: &PathBuf) -> Option<u64> {
    std::fs::metadata(path)
        .ok()
        .map(|m| m.len())
        .filter(|&len| len <= MAX_REGISTERED_FACE_BYTES)
}

/// One small face of an installed family, for live family swaps. Prefer a
/// Regular/Roman face so the chrome never lands on a Thin or Italic variant;
/// fall back to the smallest face when no Regular one is available.
fn registerable_face(paths: &[PathBuf]) -> Option<&PathBuf> {
    let is_regular = |path: &PathBuf| {
        let name = path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or_default()
            .to_lowercase();
        name.contains("regular") || name.contains("-r.") || name.contains("_r.")
    };
    let small = || paths.iter().filter(|p| face_bytes(p).is_some());
    small()
        .find(|p| is_regular(p))
        .or_else(|| small().min_by_key(|p| face_bytes(p).unwrap_or(u64::MAX)))
}

/// The registered font bytes for the app's startup families.
///
/// The bundled faces stay first so the app UI keeps its own typography. Every
/// face of each configured family is registered so weights and styles render.
/// In the running window, one small face of every installed family is also
/// registered so a live family swap can resolve any family the picker offers;
/// headless runs register only the configured faces, keeping snapshots
/// deterministic and fast.
pub fn app_fonts(startup: &StartupFonts) -> AppFontSet {
    let _ = ACTIVE.set(startup.editor.clone());

    let mut cache = APP_FONTS
        .get_or_init(|| Mutex::new(HashMap::new()))
        .lock()
        .expect("the font cache is not poisoned");
    let key = format!("{}\0{}\0{}", startup.sans, startup.mono, startup.editor);
    if let Some(fonts) = cache.get(&key) {
        return fonts;
    }

    let mut fonts = BUNDLED_FONTS.to_vec();
    let mut seen: HashSet<PathBuf> = HashSet::new();

    for family in [&startup.sans, &startup.mono, &startup.editor] {
        if bundled(family) {
            continue;
        }
        if let Some(paths) = catalog().files.get(&family.to_lowercase()) {
            for path in paths {
                if !seen.insert(path.clone()) {
                    continue;
                }
                if let Ok(data) = std::fs::read(path) {
                    fonts.push(Box::leak(data.into_boxed_slice()));
                }
            }
        }
    }

    if !rune::is_headless() {
        for paths in catalog().files.values() {
            if let Some(path) = registerable_face(paths)
                && seen.insert(path.clone())
                && let Ok(data) = std::fs::read(path)
            {
                fonts.push(Box::leak(data.into_boxed_slice()));
            }
        }
    }

    let fonts: &'static [&'static [u8]] = Box::leak(fonts.into_boxed_slice());
    cache.insert(key, fonts);
    fonts
}

/// The family registered for the running Note editor. A newly chosen setting applies next launch.
pub fn active() -> &'static str {
    ACTIVE.get().map_or(SANS, String::as_str)
}

/// The rune family for a stored font family name.
///
/// Every name resolves by NAME, never through the sans/mono slots: the app chrome
/// owns those slots, and a change to them must never retarget the Notes editor.
/// A family that is neither bundled nor installed resolves to the bundled sans
/// face, so a stale persisted choice cannot fall through to the App font.
pub fn family(name: &str) -> Family {
    if !bundled(name) && !is_installed(name) {
        return Family::Named(intern(SANS));
    }
    Family::Named(intern(name))
}

pub fn intern(name: &str) -> &'static str {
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
    use rune::text::TextSystem;
    use rune::TextStyle;

    macro_rules! fonts_of {
        ($layout:expr) => {
            $layout
                .lines()
                .flat_map(|l| l.runs())
                .map(|r| r.font().data.len())
                .collect::<Vec<usize>>()
        };
    }

    #[test]
    fn bundled_families_are_always_available() {
        assert!(families().iter().any(|family| family == SANS));
        assert!(families().iter().any(|family| family == MONO));
        assert_eq!(
            app_fonts(&StartupFonts::new(SANS, MONO, SANS)).len(),
            BUNDLED_FONTS.len()
        );
        assert!(matches!(family(SANS), Family::Named(n) if n == SANS));
        assert!(matches!(family(MONO), Family::Named(n) if n == MONO));
    }

    #[test]
    fn an_uninstalled_family_falls_back_to_bundled_sans_not_the_app_slot() {
        assert!(matches!(
            family("A Font Nobody Installed"),
            Family::Named(n) if n == SANS
        ));
    }

    #[test]
    fn several_configured_families_resolve_by_name() {
        let fonts = app_fonts(&StartupFonts::new(SANS, MONO, MONO));
        let mut ts = TextSystem::new(fonts, (SANS, MONO));
        let a = ts.layout_rich(
            "Hamburgefonstiv",
            &[],
            TextStyle::new(16.0, 400.0).family(family(SANS)),
            1.0,
            None,
        );
        let b = ts.layout_rich(
            "Hamburgefonstiv",
            &[],
            TextStyle::new(16.0, 400.0).family(family(MONO)),
            1.0,
            None,
        );
        assert_ne!(fonts_of!(a), fonts_of!(b), "sans and mono resolve to different faces");
    }

    #[test]
    fn editor_family_is_independent_of_app_slots() {
        let fonts = app_fonts(&StartupFonts::new(SANS, MONO, SANS));
        let mut ts = TextSystem::new(fonts, (SANS, MONO));
        let style = TextStyle::new(16.0, 400.0).family(family(SANS));
        let before = fonts_of!(ts.layout_rich("A quiet start.", &[], style, 1.0, None));
        // The app swaps its sans/mono slots live; the editor font must not follow.
        ts.set_families(MONO, SANS);
        let after = fonts_of!(ts.layout_rich("A quiet start.", &[], style, 1.0, None));
        assert_eq!(before, after, "the editor font never follows the app slots");
    }
}
