# todoist Native

Label: wayfinder:map

## Destination

A working native desktop app in `~/Code/rune-native-app`, built with Rune, that reproduces the todiist Foldkit app's product behavior — Habits, Todos and Done with SQLite persistence — plus a System/Light/Dark setting, an extensible theme seam, and a Markdown notes diary with a focus mode. Also ship it for every platform Rune supports, with an auto-update flow that downloads the newest build and offers a restart. Web-platform concerns are out of scope unless the platform-scope decision brings them in.

## Notes

- Target repo: `~/Code/rune-native-app` (existing Rune starter; replace its demo UI).
- Stack: Rune, pinned to `d03349e25189ce1edc8c26ada6bf6d4aac72c826`; Rust 1.99.1.
- Source of truth for behavior: `~/Code/todiist` (Foldkit app, commit `cd2fa27`).
- Persistence: SQLite for all persisted app data (habits, todos, settings), via `rusqlite` with the `bundled` feature. A scratch test confirmed `rusqlite` builds and runs in this environment.
- Theme: v1 ships System / Light / Dark in a settings dialog; design a registry so a later Tokyo Night theme is data, not a rewrite.
- No web-data import.
- Desktop-native layout is allowed; plan a left sidebar with Habits / Todos / Done and a settings entry.
- `today` is the local date, refreshed at midnight and on focus; the 16-week graph is Sunday–Saturday, future days inert.
- Keep parity with the Foldkit app: immediate delete (no confirmation/undo), immediate todo completion, no editing/renaming, no todo deletion/uncomplete.
- Local-markdown tracker: this directory. Tickets live in `issues/`; research findings live in `research/`.
- Execution is in scope: after the frontier clears, implementation follows in this repo. Implementation is not itself a wayfinder ticket.
- Distribution and auto-update are in scope (user request, 2026-11-06).
- Prototype approved 2026-11-06: fixed sidebar, 960×680, 16-week graph, segmented appearance picker.
- Domain glossary: `CONTEXT.md` at the repo root.
- Implementation complete 2026-11-07: data layer, final Rune UI, updater and release pipeline.
- Tokyo Night theme added 2026-11-07 (ticket 12); `color_theme` is separate from `appearance` and has light/dark variants.

## Decisions so far

- [Rune UI building blocks](issues/01-rune-ui.md): core `rune` + `rune-kit` at the same rev; `Kit::neutral(dark)`; kit TextInput/Button/Sidebar/Dialog, core layout/scroll/graph via `equal_columns(16)`.
- [Local date and midnight rollover](issues/03-date-time.md): `jiff` 0.2; `civil::Date` keys, `Zoned` local day, `Timestamp` millis; poll + `Tx::wake_after` for DST-safe midnight, focus refresh, injectable clock.
- [Headless testing in Rune](issues/04-headless-testing.md): scene tests through `Runtime` + element/accessibility tree; story tests as pure `update` + effects; SQLite via `Store` with in-memory/temp DBs; injectable clock; theme/settings fully headless.
- [SQLite persistence in Rune](issues/02-sqlite.md): `rusqlite` 0.41 with `bundled`; one long-lived `Connection` in `State`; DB at `AppDirs::data()/todoist.sqlite3`; WAL, `user_version` migrations; one DB for habits, todos and settings; synchronous handlers for v1.
- [SQLite schema and data model](issues/05-sqlite-schema.md): schema v1 with `habits`, `habit_completions`, `todos`, single-row `settings`; UUID v4 IDs, millis timestamps, local date keys; granular writes in transactions; `user_version` migrations; app id `com.todoist.native`.
- [Desktop shell prototype](issues/06-desktop-shell-prototype.md): approved fixed sidebar, 960×680, 16-week graph, segmented System/Light/Dark picker; Done rows use strikethrough.
- [Theme architecture and settings](issues/07-theme-architecture.md): `Appearance` (System/Light/Dark) → `Kit::neutral(dark)`; settings Dialog applies immediately and persists; named themes are a later registry entry.
- [Interaction details and parity edge cases](issues/08-interaction-details.md): fixed sidebar; immediate delete/complete, no undo; future graph days inert; Done rows struck through; midnight + focus refresh; database errors show a banner.
- [Auto-update workflow](issues/10-auto-update.md): first-party updater over a signed static JSON manifest; background check/download, size + SHA-256 + minisign verification; macOS app-bundle swap, Windows installer after exit, Linux AppImage replacement; non-modal banner with Later/restart.
- [Cross-platform builds and packaging](issues/09-platform-builds.md): desktop targets are macOS/Windows/Linux (web is an experimental port, iOS has no shell, Android unsupported); native CI runners; macOS `.app`/`.dmg`, Windows NSIS, Linux `.deb` + `.AppImage`; cargo-packager; signing/notarization per platform.
- [Release platforms and update channels](issues/11-release-scope.md): desktop only; Linux AppImage + `.deb` + `.rpm`, Flatpak later; no signing certificates yet, so macOS/Windows auto-update stays gated; GitHub Releases feed; non-modal update banner and manual check.
- [Tokyo Night theme](issues/12-tokyo-night.md): separate Color theme picker (Default/Tokyo Night); Tokyo Night `Kit`/`Theme` with light and dark variants; schema v2 adds `color_theme` and migrates v1 databases.
- [Notes and focus mode](issues/13-notes.md): Markdown note files in a chosen folder (absolute or home-relative), date-token pattern, headline filenames, autosave, borderless editor, 66% centred focus mode with an auto-fading back arrow, installed-font picker, Settings sidebar (General/Editor/Help, schema v4), palette add/search/view/delete, and a required UI alignment check.

## Not yet specified

- Flatpak/Flathub packaging and repository signing (later release).
- Update UX refinements: persist last-check/skip/deferred state across restarts, cancel downloads, skip-version, mandatory-update modal, staged rollout, and update logging.
- Window state persistence (size/position) and whether to remember it.
- SQLite backup/export/repair UX and schema-upgrade UX beyond v1.
- Performance envelope for large habit/todo counts; whether virtualization is needed.
- Animation/motion choices for graph toggles, list insertion/removal, and the settings dialog.

## Out of scope

- Web-only concerns: SSR, URL routing, hydration/build ids, `localStorage`, Foldkit/Effect architecture, Tailwind.
- Importing existing web-app data.
- Todo editing/deletion/uncomplete, habit editing/renaming, undo/redo.
- Auth, sync, cloud, multi-user.
- Web, iOS and Android targets.
- Changing the todoist Foldkit repo.
