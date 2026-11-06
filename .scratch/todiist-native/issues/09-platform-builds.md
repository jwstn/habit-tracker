# Cross-platform builds and packaging

Type: research
Status: resolved
Blocked by:

## Question

How do we build and package Todiist Native for every platform Rune supports? Cover:

- Rune's supported targets (macOS, Windows, Linux, web, iOS) and which are desktop-relevant
- target-specific Cargo features and dependencies, and what must change per target
- build strategies: native runners versus cross-compilation; GitHub Actions matrix
- app bundles and installers: macOS `.app`/`.dmg`, Windows `.exe`/`.msi`, Linux AppImage/deb/rpm/Flatpak
- app id, icon, metadata, window chrome, code signing and notarization
- CI matrix, artifact naming, and headless verification on each platform
- what can be built from this Linux machine versus what needs macOS/Windows runners
- constraints from Rune (Metal on macOS, wgpu backends, winit, embedded fonts)

Cite Rune docs/source, winit/wgpu platform requirements, and packaging-tool docs.

## Answer

Ship three native desktop targets in v1: macOS 13+ (arm64 first), Windows 10+ x86_64, and Linux x86_64.
Web and iOS are out: web needs a store port (`rusqlite` without `bundled`, `uuid`'s `js` feature, a wasm VFS, a cdylib entrypoint); Rune has no iOS shell.

Use native runners, never cross-compilation: `macos-15` (arm64), `windows-2022` (NSIS 3.10 + WiX 3.14), `ubuntu-22.04` (oldest practical glibc).
macOS: `.app` + `.dmg`, Developer ID + hardened runtime, `notarytool --wait`, `stapler`.
Windows: NSIS `.exe` first, MSI optional via WiX, Authenticode-sign with `signtool`.
Linux: `.deb` + `.AppImage` first; add `.rpm`/Flatpak later.

App id is already `com.todiist.native`: call `rune::set_app_id` before `run`, add the Windows `windows_subsystem` attribute, and use `LSMinimumSystemVersion=13.0`.
Name artifacts `<product>-<version>-<os>-<arch>.<ext>`, publish `SHA256SUMS` and a `latest.json` feed for ticket 10.

Verify every runner with `cargo test` plus Rune's headless `--snap`/`--tree`; keep pixel goldens Linux-only (macOS font smoothing is On by default).
This Linux box builds/tests Linux and runs headless snapshots; macOS and Windows artifacts need their own runners.

Full findings and a GitHub Actions matrix: [research/09-platform-builds.md](research/09-platform-builds.md).
