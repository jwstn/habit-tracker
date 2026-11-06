# Cross-platform builds and packaging

Type: research
Status: claimed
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

<!-- filled on resolution -->
