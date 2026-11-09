# todoist Native

A native habit and todo tracker built with [Rune](https://github.com/anomalyco/rune),
a GPU-rendered Rust UI framework. It is a desktop port of the
[todoist](https://github.com/jwstn/todiist) Foldkit app with the same product behavior:

- **Habits** — add, delete, a 16-week Sunday-start contribution graph, toggle today/past days
- **Todos** — add, complete by clicking the box, remove on hover, and see the active list newest-first
- **Done** — completed todos newest-first with completion dates
- **Notes** — a minimal Markdown diary editor backed by `.md` files in a folder you choose (absolute or relative to home), with autosave, headline-based file names, optional centred focus mode, and any installed font family plus size
- **Settings** — a sidebar with General (Appearance and Color theme), Editor (all Notes editor settings) and Help (updates and keyboard shortcuts)
- **Command palette** — `Cmd/Ctrl+K` navigation, bulk add, note search/view/delete/add, settings and keyboard shortcuts
- **SQLite** — habits, completions, todos and settings in one local database

## Run

```sh
cargo run
```

Rune bundles Inter for native builds, so there are no font files to install.
`rust-toolchain.toml` pins Rust 1.99.1; rustup installs it on first use.

Linux also needs a working Vulkan driver and either X11 or Wayland, plus the
development packages that Rune links at build time:

```sh
# Fedora
sudo dnf install gcc gcc-c++ libxkbcommon-devel wayland-devel

# Debian / Ubuntu
sudo apt-get install build-essential libxkbcommon-dev libwayland-dev

# Arch
sudo pacman -S gcc libxkbcommon wayland
```

## Install locally

### User-local install (no root)

```sh
cargo build --release

install -Dm755 target/release/todoist-native ~/.local/bin/todoist-native
install -Dm644 packaging/com.todoist.native.desktop \
  ~/.local/share/applications/todoist-native.desktop

for size in 16 32 48 64 128 256 512; do
  install -Dm644 "packaging/assets/icons/${size}x${size}.png" \
    "$HOME/.local/share/icons/hicolor/${size}x${size}/apps/todoist-native.png"
done

install -Dm644 packaging/com.todoist.native.metainfo.xml \
  ~/.local/share/metainfo/com.todoist.native.metainfo.xml

# The graphical session's PATH may not include ~/.local/bin. Point the menu
# entry at the absolute binary so the app launcher works.
sed -i "s|^Exec=.*|Exec=$HOME/.local/bin/todoist-native|" \
  ~/.local/share/applications/todoist-native.desktop

update-desktop-database ~/.local/share/applications 2>/dev/null || true
gtk-update-icon-cache -f -t ~/.local/share/icons/hicolor 2>/dev/null || true
```

Launch `todoist-native` or **todoist** from the app menu.

### Fedora RPM

See [docs/RELEASING.md](docs/RELEASING.md) for the `cargo-generate-rpm` flow.

## Keyboard

| Keys | Action |
| --- | --- |
| `Cmd/Ctrl+K` | Open or close the command palette |
| `Cmd/Ctrl+1/2/3/4` | Habits / Todos / Done / Notes |
| `Cmd/Ctrl+N` | New habit or todo bulk add for the current view; new note in Notes |
| `Cmd/Ctrl+,` | Settings |
| `Esc` in focus mode | Leave focus mode and return to the note editor |
| `↑/↓`, `PageUp/PageDown`, `Home/End` | Move through the palette |
| `Enter` | Run the selected command or jump to the result |
| `Esc` | Close the palette or a dialog |
| `Enter` in bulk add | Add another item input |
| `Ctrl+Enter` in bulk add | Save and close |
| `Cmd/Ctrl+Shift+Enter` in bulk add | Save, close and follow the new items |

## Headless checks

Rune apps render without a window, which makes them easy to inspect from a terminal
or an agent:

```sh
# Populated Habits view
cargo run -- --snap habits.png --scene populated

# Other scenes
cargo run -- --list-scenes
cargo run -- --snap todos.png --scene todos
cargo run -- --snap done.png --scene done
cargo run -- --snap settings.png --scene settings
cargo run -- --snap settings-editor.png --scene settings-editor
cargo run -- --snap settings-font-picker.png --scene settings-font-picker
cargo run -- --snap settings-help.png --scene settings-help
cargo run -- --snap notes.png --scene notes
cargo run -- --snap note-editor.png --scene note-editor
cargo run -- --snap note-focus.png --scene note-focus
cargo run -- --snap note-focus-center.png --scene note-focus-center
cargo run -- --snap empty.png --scene empty

# Dump the element and accessibility tree
cargo run -- --tree tree.json --scene populated
```

Use `RUNE_DIRS_ROOT=/tmp/todoist-db` to keep a headless run away from the real database.

## Test

```sh
cargo test
```

The suite covers the domain, SQLite store and migrations, date/graph logic, note
file formatting/naming, the reducer, and headless UI behavior (navigation,
add/delete/complete, settings pages, notes and focus mode, the command palette,
bulk add, search, accessibility tree, UI alignment and update states).

## Layout

```text
src/main.rs    window wiring, scenes, keyboard and midnight poll
src/app.rs     AppState, Msg and the reducer
src/hotkeys.rs platform-aware shortcut labels and sections
src/palette.rs palette commands, search, fuzzy scoring and bulk-add rows
src/domain.rs  Habit, Todo, Completion, Appearance and Settings
src/store.rs   SQLite schema, migrations and CRUD
src/date.rs    local date keys, 16-week graph, DST-safe midnight
src/notes.rs   Markdown note files, date tokens, file naming and scanning
src/fonts.rs   installed font catalog and startup font registration
src/theme.rs   Appearance -> rune-kit Kit / core tokens
src/update.rs  update manifest, download, verification and AppImage install
src/ui/        shell, Habits, Todos, Done, Notes, Settings, command palette, shortcuts and update banner
assets/fonts/  bundled Inter and IBM Plex Mono faces and OFL licences
.scratch/      the todoist Native wayfinder map, tickets and research
docs/          release and packaging notes
```

## Data

The database lives at `AppDirs::data()/todoist.sqlite3` for the app id
`com.todoist.native` (`~/.local/share/com.todoist.native/todoist.sqlite3` on Linux).
If it cannot be opened, the app falls back to an in-memory database and keeps a
visible banner so it is clear that changes will not persist.

Notes are plain Markdown files in the folder chosen in **Settings → Editor**
(pick it with the system folder dialog or type an absolute path, `~/…`, or a
path relative to your home folder, then press Enter).
Each note starts with a date line built from the date pattern, then an optional
`# Headline` that names the file, then the Markdown body. Files are written
shortly after typing stops; notes without a headline are `untitled.md`
(`untitled-2.md`, … when that name is taken). The Editor font picker lists the
families installed on the machine (plus the bundled Inter and IBM Plex Mono);
Rune registers fonts at startup, so a newly picked family applies on the next
launch.

## Updates

The updater is built in. Until a release feed and public key are configured, the app
reports “Updates are not configured in this build.”

Configure them at build time:

```sh
todoist_UPDATE_MANIFEST_URL=https://github.com/<owner>/<repo>/releases/latest/download/update.json \
todoist_UPDATE_PUBLIC_KEY="$(cat minisign.pub)" \
cargo build --release
```

The feed's detached signature is fetched from `<manifest-url>.minisig` and
verified before the manifest is parsed.

Linux AppImage builds can replace themselves atomically and offer a restart. macOS
and Windows builds check and download but open the release page instead of
self-installing until Developer ID / Authenticode signing and notarization are in
place. See [docs/RELEASING.md](docs/RELEASING.md).

## Updating Rune

Change the `rev` in `Cargo.toml`, then refresh the lockfile:

```sh
cargo update -p rune
```

Check `CHANGELOG.md` in the Rune repo for breaking changes before updating.
