# Auto-update workflow

Type: research
Status: resolved
Blocked by:

## Question

How should todoist Native auto-update? Cover:

- update feed/manifest design (version, target, URL, signature, notes)
- version check, download, verification, install, and restart
- self-replacing executable versus an external updater; per-platform differences (macOS app bundle, Windows MSI/NSIS, Linux AppImage/deb)
- Rust crates/tools (`self_update`, `update-informer`, `cargo-dist`, Tauri updater patterns) and whether they fit a Rune app
- code signing, notarization, signature verification, HTTPS, rollback
- UX: check on launch or interval, banner/dialog, defer/restart, progress, offline/failure
- app-store constraints and what Rune provides, or does not provide

Cite primary sources.

## Answer

Build a small first-party updater rather than adopting Sparkle, the Tauri updater crate, or
cargo-dist's updater:

- Feed: one static HTTPS JSON manifest shaped like Tauri's (`version`, `pub_date`, `notes`,
  `platforms.{target}.{url,signature}`), extended with `sha256`, `size`, `install`, and
  `minimum_version`. Sign each artifact with minisign/Ed25519; embed only the public key.
- Check after `on_ready` + 20–30 s jitter, then every 24 h via `Tx::wake_after`; manual check in
  Settings. Never block launch; fail silently when offline and back off.
- Download on a worker thread (`ureq`), stream to `AppDirs::cache()`, verify size + SHA-256 +
  minisign + signed version before installing.
- macOS: replace the whole `.app` via a Rust port of Rune's `mac-app` protocol (`flock`, stage,
  `renamex_np(RENAME_SWAP)`, `RUNE_READY_DIR` readiness, 15 s timeout, rollback). Rune already
  provides this installer and receipt, but not a shipped updater.
- Windows: NSIS/MSI installer runs after the app exits and relaunches; do not self-replace a
  running Program Files exe. Linux: replace the AppImage atomically and keep `.old`; `.deb` stays
  on apt/dpkg.
- Sign/notarize macOS (Developer ID, hardened runtime, `notarytool`, staple), Authenticode-sign
  Windows, and minisign Linux artifacts. Rune's installer signs but never notarizes, and its
  bundler hard-codes `CFBundleShortVersionString="0.0.1"` with no `CFBundleVersion` — fix in CI.
- UX: non-modal banner, Later/skip, progress, restart prompt; modal only for mandatory updates.
- Mac App Store forbids third-party updaters (2.4.5(vii)); ship the updater only in the direct
  build. MSIX/Store, Flatpak and Snap updates are owned by their stores.

Full findings, per-platform comparison, crate evaluation and sources:
[research/10-auto-update.md](../research/10-auto-update.md).
