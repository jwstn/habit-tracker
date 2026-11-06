# Release platforms and update channels

Type: grilling
Status: resolved
Blocked by: 09, 10

## Question

Decide which platforms and update channels ship in v1, and the auto-update UX. Cover:

- desktop-only versus web/iOS; which Linux package formats
- signing and notarization requirements, and who owns the keys
- update feed host and release cadence
- auto-update prompt behavior: check timing, defer, restart now/later, rollback
- what belongs in v1 versus a later release

## Answer

- Platforms: desktop only — macOS, Windows, Linux. Web, iOS and Android are out of scope.
- Linux: `.AppImage` is the auto-update path; also ship `.deb` and `.rpm` in v1. Flatpak/Flathub is a later effort because it needs a manifest, runtime and repository signing.
- Signing: no Apple Developer ID or Windows code-signing certificate yet. Ship unsigned development builds; keep macOS/Windows auto-update disabled until those certificates exist. Linux uses minisign now.
- Feed and hosting: GitHub Releases with a static signed JSON manifest.
- UX: non-modal “Update available — Later / Restart” banner, progress while downloading, manual “Check for updates” in Settings. A modal prompt is reserved for mandatory updates.
- Versioning: `CARGO_PKG_VERSION` is the app version; the manifest carries `minimum_version` for compatibility.
