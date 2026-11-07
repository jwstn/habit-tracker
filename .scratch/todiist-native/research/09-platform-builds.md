# Cross-platform builds and packaging

Research for ticket `09-platform-builds`, Todiist Native. Rune is pinned at
`d03349e25189ce1edc8c26ada6bf6d4aac72c826` (source at `/tmp/opencode/rune`). Probed on
Linux x86_64 (Rust 1.99.1) on 2026-11-06; the Linux release build and headless
`--snap`/`--tree` were run successfully against this repo.

## Recommendation

**Ship three native desktop targets in v1: macOS (arm64 first), Windows x86_64, and Linux
x86_64. Do not ship web or iOS in v1.**

| Platform | v1 artifacts | Build runner | Signing |
| --- | --- | --- | --- |
| macOS 13+ | `.app` + `.dmg` (arm64; universal later) | `macos-15` (arm64) | Developer ID + hardened runtime + notarytool + stapler |
| Windows 10+ | NSIS `.exe` first, `.msi` optional | `windows-2022` (NSIS + WiX 3.14) | Authenticode (`signtool`) |
| Linux x86_64 | `.deb` + `.AppImage` first; `.rpm` + Flatpak later | `ubuntu-22.04` (oldest practical glibc) | GPG (deb/rpm/Flatpak), optional Sigstore |
| Web (wasm) | out of scope until the store is ported | `ubuntu-24.04` + clang | n/a |
| iOS | out of scope; Rune has no iOS shell yet | macOS | n/a |

Use **native runners, not cross-compilation**. Use **cargo-packager** (or cargo-bundle) for
the bundles, and hand-roll the macOS notarization step. Verify every artifact headlessly with
Rune's `--snap`/`--tree` before upload, and keep pixel goldens Linux-only because macOS
rasterizes text with font smoothing on by default.

## 1. What Rune actually supports

Rune's own README claims macOS, Windows, Linux and the web:

> "A native GPU-rendered Rust UI framework for macOS, Windows, Linux and the web…"
> — `README.md:3`

The planned order is desktop first, then web, then mobile:

> "macOS + Windows + Linux together (one wgpu backend) → web (docs site, demos) → iOS → Android"
> — `PLAN.md:34`

| Target | Status in this rev | Evidence |
| --- | --- | --- |
| macOS | Supported; native Metal backend by default, wgpu fallback | `crates/rune/Cargo.toml:40-52`, `crates/rune/src/render/metallib.rs:43` |
| Windows | Supported; wgpu DX12, winit, AccessKit/UIA | `crates/rune/Cargo.toml:155-158`, `crates/rune/Cargo.toml:168-170` |
| Linux | Supported; X11 + Wayland, D-Bus desktop services, AccessKit/AT-SPI | `crates/rune/Cargo.toml:146-154`, `crates/rune/README.md:2292-2313` |
| Web | Experimental wasm32/WebGPU target; one canvas, no WebGL fallback | `WEB.md:3`, `WEB.md:230-259` |
| iOS | Partial code paths (Metal, fonts, prefs, scroll bars, video) but **no iOS shell crate**; "iOS isn't wired yet (winit owns the scene delegate)" | `crates/rune/README.md:626`, `site/src/pages.tsx:197-200` |
| Android | Only `cfg` allowances in a few files; no shell, no docs | `crates/rune/src/window/native.rs:45-46` |

The site says the quiet part plainly: "An iOS shell with native text input and a view for
embedding Rune in SwiftUI. **Nothing runs on a phone yet.**" — `site/src/pages.tsx:197-200`.

**Desktop-relevant targets are macOS, Windows and Linux.** Web is supported but is a separate
product decision (and a porting job for this app, see §2). iOS is a future target, not a
packaging target today.

## 2. Target-specific features, dependencies and code changes

### Rune's defaults

`rune`'s default feature set is:

```toml
default = ["accessibility", "dbus", "embedded-fonts", "metal-backend", "ogg-audio", "svg"]
```

— `crates/rune/Cargo.toml:8`

What each means for packaging:

- `metal-backend` — Rune's own Metal renderer on macOS/iOS, plugged into wgpu's `custom`
  backend. On by default on macOS. A macOS app built with `default-features = false` draws
  with wgpu instead (`crates/rune/Cargo.toml:40-52`). Rune's Metal backend picks MSL 3.0, so
  **macOS 13 is the floor** (`crates/rune/src/render/metallib.rs:43`). The precompiled
  `uber.metallib` / `uber_native.metallib` are committed in `crates/rune/src/`, so a macOS
  build does **not** need Xcode's Metal compiler unless you regenerate them.
- `dbus` — Linux only (zbus + tokio): system dark mode, tray, Wayland global shortcuts,
  portal file dialogs. No effect on macOS/Windows (`crates/rune/Cargo.toml:33-39`).
- `accessibility` — pulls `accesskit_windows`, `accesskit_macos`, `accesskit_unix`; per-target
  dependencies only (`crates/rune/Cargo.toml:53-56`).
- `embedded-fonts` — Inter/IBM Plex Mono fallbacks; native always bundles Inter, web can
  disable it when `AppSpec::fonts` supplies the app's fonts (`crates/rune/Cargo.toml:9-12`).
- `ogg-audio` — macOS-only extra decoders (symphonia/opuscule). Safe to leave on.
- `svg` — resvg for SVG images and scalable Linux icons (`crates/rune/Cargo.toml:30-32`).
  Leave on unless you audit every image.

Rune's own wgpu/winit wiring is already target-gated; the app does not need to set backend
features:

| Target | wgpu features | winit features | Other |
| --- | --- | --- | --- |
| macOS/iOS | `metal`, `custom` (Apple) | `rwh_06` | objc2*, accesskit_macos |
| Windows | `vulkan`, `dx12` | `rwh_06` | windows-sys, accesskit_windows |
| Linux | `vulkan`, `dx12` (dx12 inert), `noop` for tests | `x11`, `wayland`, `wayland-dlopen` | wayland-client, x11rb, xkbcommon, zbus |
| wasm32 | `webgpu` (and opt-in `webgl`) | winit web | wasm-bindgen, web-sys, js-sys |

— `crates/rune/Cargo.toml:65-67, 98-106, 146-170`

### Code changes this app needs

1. **Linux app id.** Call `rune::set_app_id("com.todiist.native")` before `rune::run`. Rune
   forwards it as the Wayland `app_id` and X11 `WM_CLASS`, so compositors match the
   `.desktop` entry, icon and window rules (`crates/rune/src/tooling.rs:114-118`). This is
   the single most important Linux packaging hook.
2. **Windows console window.** Add
   `#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]` at the top of
   `src/main.rs`. Without it a release build opens a console behind the window. `main` is a
   plain `fn main()` today (`src/main.rs:210-218`).
3. **macOS bundle metadata.** A bare binary is not enough: no icon, no URL schemes, no
   microphone prompt, and Launch Services treats it as an anonymous executable
   (`crates/rune/README.md:791-817`). The bundle's `Info.plist` needs at least
   `CFBundleIdentifier=com.todiist.native`, `CFBundleExecutable`, `CFBundleIconFile`,
   `CFBundlePackageType=APPL`, `CFBundleShortVersionString`, `CFBundleVersion`,
   `LSMinimumSystemVersion=13.0`, `NSHighResolutionCapable=true`. Rune's own installer writes
   most of these (`scripts/mac_app_install.py:127-137`); add `CFBundleVersion` yourself.
4. **Windows icon.** Embed the `.ico` in the executable (via `winres`/`embed-resource` or the
   bundler). Rune's `set_app_icon` is macOS-only (`crates/rune/src/platform/app_icon.rs:15-20`).
5. **Web (only if pursued).** The app is not buildable for wasm as-is. Probe results:
   - `uuid` fails with `compile_error!` unless the `js` (or `rng-getrandom`) feature is on
     for wasm. Add `[target.'cfg(target_arch = "wasm32")'.dependencies] uuid = { version = "1",
     features = ["v4", "js"] }`.
   - `rusqlite` with `bundled` compiles SQLite through `cc`, which needs `clang` targeting
     wasm. Drop `bundled` on wasm and let rusqlite's default `ffi-sqlite-wasm-rs` use
     `sqlite-wasm-rs` (still needs clang at build time). This machine has no `clang`, so the
     probe stopped there.
   - `Store::open_default()` cannot work: `AppDirs::new` returns `None` on the web
     (`crates/rune/src/dirs.rs:53-56`), so it returns `NoDataDirectory`
     (`src/store.rs:89-93`). Web persistence needs an OPFS VFS or an in-memory store behind
     the existing `Store` seam.
   - The app needs a `cdylib` target and a `#[wasm_bindgen(start)] pub fn start()` instead of
     `fn main()` (`WEB.md:68-90`).
   - `jiff` does select its wasm timezone database (`jiff-tzdb`) on this target, so local
     dates work once the store is ported.

   None of this is packaging; it is a port. Keep web out of v1 unless the release-scope
   ticket brings it in.

6. **Do not enable `macos-background-cursor`.** It uses a private WindowServer property and
   "App Store review may reject an app built with it" (`crates/rune/Cargo.toml:20-25`).
   Leave `native-file-dialog` and `hot` off in release unless used.

### Minimum OS versions

- macOS: 13.0. Rune's own bundler writes `LSMinimumSystemVersion=13.0`
  (`scripts/mac_app_install.py:130`) and the native Metal backend needs MSL 3.0 / macOS 13
  (`crates/rune/src/render/metallib.rs:43`). winit itself only requires macOS 10.11
  ([winit macOS docs](https://docs.rs/winit/latest/winit/platform/macos/index.html)), but
  Rune's default backend raises the floor.
- Windows: Windows 10 or later. wgpu documents DX12 as "Supported on Windows 10 and later"
  ([wgpu `Backends`](https://docs.rs/wgpu/latest/wgpu/struct.Backends.html)).
- Linux: a Vulkan driver and X11 or Wayland. Rune's README lists the build packages
  (`crates/rune/README.md:2294-2300`) and the runtime XKB/Vulkan packages
  (`crates/rune/README.md:2304-2311`).

## 3. Native runners versus cross-compilation

Cross-compiling a Rune desktop app is not worth it:

- **macOS** needs the Apple SDK, the system linker, `codesign` and `notarytool`. Rune's
  macOS dependencies (`objc2-*`, `accessibility`, Metal) are Apple-only, and the final bundle
  must be signed on macOS. Build on a macOS runner.
- **Windows** needs the MSVC toolchain and Windows SDK for `rusqlite`'s bundled SQLite and
  for `windows-sys`/wgpu DX12. A Linux→`x86_64-pc-windows-gnu` build is not a supported Rune
  configuration and would not exercise DX12. Build on a Windows runner.
- **Linux** builds natively here; use the oldest glibc you intend to support (Ubuntu 22.04,
  glibc 2.35) for release artifacts, or a pinned container, because glibc is not bundled by
  AppImage/deb/rpm.

### Practical GitHub Actions matrix

```yaml
name: release
on:
  push:
    tags: ["v*"]
permissions:
  contents: write

jobs:
  build:
    strategy:
      fail-fast: false
      matrix:
        include:
          - os: ubuntu-22.04
            bin: target/release/todiist-native
            target: x86_64-unknown-linux-gnu
          - os: windows-2022          # has NSIS 3.10 + WiX 3.14
            bin: target/release/todiist-native.exe
            target: x86_64-pc-windows-msvc
          - os: macos-15              # arm64, Xcode 16.4 + notarytool
            bin: target/release/todiist-native
            target: aarch64-apple-darwin
    runs-on: ${{ matrix.os }}
    steps:
      - uses: actions/checkout@v5
      - name: Rust toolchain
        run: rustup toolchain install && rustup show active-toolchain
      - uses: Swatinem/rust-cache@v2
      - name: Linux build dependencies
        if: runner.os == 'Linux'
        run: |
          sudo apt-get update
          sudo apt-get install -y --no-install-recommends \
            build-essential libxkbcommon-dev libwayland-dev \
            libxkbcommon-x11-0 mesa-vulkan-drivers
      - name: Test
        run: cargo test --locked
      - name: Build
        run: cargo build --release --locked
      - name: Headless verification
        shell: bash
        run: |
          mkdir -p artifacts
          "${{ matrix.bin }}" --snap artifacts/smoke.png --size 960x680 --scale 2
          "${{ matrix.bin }}" --tree artifacts/tree.json
      - name: Package
        run: cargo packager --release
      - uses: actions/upload-artifact@v4
        with:
          name: ${{ runner.os }}-${{ matrix.target }}
          path: |
            artifacts/**
            dist/**
```

Notes on the runners (all from the GitHub runner-image catalogue):

- `ubuntu-24.04` is the current `ubuntu-latest`; it has gcc, clang 16/17/18, dpkg and rpm.
  `ubuntu-22.04` is the oldest standard image and gives the broadest glibc baseline.
- `windows-2022` has **NSIS 3.10** and **WiX Toolset 3.14.1.8722**. `windows-2025` has WiX
  but no NSIS listed (it ships Inno Setup 6.7.1 instead), so either use `windows-2022` or
  install NSIS on 2025. See [actions/runner-images](https://github.com/actions/runner-images#available-images).
- `macos-15` is arm64 with Xcode 16.4 and notarytool. `macos-15-intel` / `macos-26-intel`
  exist for x86_64; a universal `.app` can also be made with `lipo` or
  `cargo-bundle -t aarch64-apple-darwin -t x86_64-apple-darwin`.
- Rune's own repo has no desktop CI matrix to copy; its workflows only deploy `site/` and
  `www/` (`.github/workflows/site.yml`, `.github/workflows/www.yml`).

## 4. Packaging per platform

### macOS: `.app` and `.dmg`

The `.app` is mandatory, not cosmetic: `App::on_open_url`, microphone prompts, the Dock icon
and Launch Services all require a bundle (`crates/rune/README.md:610-629, 791-817`).

Two paths:

1. **Rune's dev bundler** — `scripts/mac-app --name "Todiist Native" --id com.todiist.native
   --exe todiist-native --bin target/release/todiist-native --icon assets/icon.icns`. It
   writes `Contents/Info.plist`, copies the binary and icon, and signs with
   `MAC_APP_SIGN` or ad hoc (`crates/rune/README.md:800-817`,
   `scripts/mac_app_install.py:127-143`). This is a developer relaunch tool, not a release
   pipeline: it installs to `~/Applications` and does not create a DMG or notarize.
2. **Release packaging** — build the `.app` with cargo-packager (`app`, `dmg`), cargo-bundle
   (`--format osx`), or a small script. Then:
   - `codesign --force --options runtime --timestamp --sign "Developer ID Application: …"
     "Todiist Native.app"`
   - `hdiutil create -volname "Todiist Native" -srcfolder "Todiist Native.app" -ov
     -format UDZO todiist-Native.dmg` (or `create-dmg` for a styled layout)
   - `xcrun notarytool submit todiist-Native.dmg --keychain-profile … --wait`
   - `xcrun stapler staple todiist-Native.dmg`
   - `spctl -a -vvv -t install "Todiist Native.app"` and `stapler validate todiist-Native.dmg`

Apple's own workflow is sign → upload to the notary service → staple the ticket
([Notarizing macOS software before distribution](https://developer.apple.com/documentation/security/notarizing-macos-software-before-distribution)).
`notarytool` and `stapler` ship with Xcode; GitHub's macOS runners have them.

Do not ship an ad-hoc-signed `.app` to users: Gatekeeper reports it as unidentified or
damaged, and every rebuild is a new identity.

### Windows: `.exe` (NSIS) and `.msi` (WiX)

- The binary itself is enough for a portable zip. Add the `.ico` to the executable with
  `winres`/`embed-resource` in `build.rs`, or let the bundler do it.
- **NSIS `.exe`** is the simplest per-user installer: no admin, no WiX, good for an
  auto-updater. `cargo-packager` supports NSIS; `windows-2022` has NSIS 3.10 preinstalled.
  On `windows-2025`, install NSIS (`choco install nsis`) or use Inno Setup.
- **MSI** via WiX: `cargo-wix` (`cargo wix init`, `cargo wix`) or `cargo-packager`'s `wix`
  format. WiX 3.14 is on both Windows runner images, but WiX v3 is out of community support
  since February 2025 ([WiX v3 overview](https://wixtoolset.org/docs/wix3/)). If MSI is a v1
  requirement, plan to move to WiX 4/5/6 later or keep the MSI on the back burner.
- MSI needs a **stable `UpgradeCode` GUID** (generated once, never changed), a numeric
  `ProductVersion` (`0.1.0` is fine), and an `ARPPRODUCTICON`/Start-menu shortcut. NSIS needs
  no GUID but must handle uninstall and per-user install directories.
- MSIX/AppX is not covered by cargo-packager/cargo-bundle/cargo-wix; skip it for v1.

### Linux: `.deb`, `.AppImage`, `.rpm`, Flatpak

Build-time dependencies (dev headers) and runtime libraries are different:

```sh
# Debian/Ubuntu build
apt-get install build-essential libxkbcommon-dev libwayland-dev
# Fedora build
dnf install gcc gcc-c++ libxkbcommon-devel wayland-devel
# Arch build
pacman -S gcc libxkbcommon wayland
```

— `crates/rune/README.md:2294-2300`

Windowed runs also need `libxkbcommon-x11-0` and a Vulkan driver; headless `--snap` does not
need a display (`crates/rune/README.md:2304-2313`).

- **`.deb`** — `cargo-deb`, `cargo-bundle --format deb`, or `cargo-packager` (`deb`). Declare
  runtime deps: `libxkbcommon0`, `libxkbcommon-x11-0`, `libwayland-client0`, `libvulkan1`
  (or `mesa-vulkan-drivers`). The app's SQLite is `rusqlite` with `bundled`, so there is no
  `libsqlite3-0` dependency — a real packaging win (`Cargo.toml:12`).
- **`.rpm`** — `cargo-generate-rpm` or `cargo-bundle --format rpm`; same runtime deps.
  `cargo-packager` does not emit rpm (its formats are deb/AppImage/pacman;
  [cargo-packager](https://docs.rs/cargo-packager/latest/cargo_packager/)).
- **AppImage** — `linuxdeploy` + `appimagetool`, or `cargo-bundle --format appimage`. The
  AppImage must carry `libwayland-client.so.0`, `libxkbcommon.so.0` and
  `libxkbcommon-x11.so.0`; it must **not** carry glibc. `cargo-bundle` explicitly warns that
  it does not auto-collect shared libraries
  ([cargo-bundle](https://docs.rs/cargo-bundle/latest/cargo_bundle/)), so use `linuxdeploy`
  or stage the libs yourself. Test with `--appimage-extract-and-run` on CI (no FUSE).
- **Flatpak** — a manifest + `flatpak-builder`. Use `org.freedesktop.Platform` (25.08/26.08
  are installed on this machine), and finish args like `--socket=wayland
  --socket=fallback-x11 --share=ipc --device=dri`. The sandbox maps `XDG_DATA_HOME` to
  `~/.var/app/com.todiist.native/data`, which is exactly where `AppDirs::data()` puts the
  SQLite file, so persistence works unchanged. Sign the repo with GPG
  (`flatpak-builder --gpg-sign=…`), as the Flatpak docs require for a repository
  ([Flatpak Builder](https://docs.flatpak.org/en/latest/flatpak-builder.html)).
- **AppImage naming**: do not put "Linux" in the filename
  ([AppImage distribution guide](https://docs.appimage.org/packaging-guide/distribution.html)).

For v1, `.deb` + `.AppImage` covers Debian/Ubuntu and every distro that can run an AppImage.
Add `.rpm` if Fedora/openSUSE are in scope, and Flatpak if Flathub distribution is wanted.
The release-scope ticket decides.

### Packaging-tool comparison

| Tool | Produces | Good for | Gaps |
| --- | --- | --- | --- |
| [cargo-packager](https://docs.rs/cargo-packager/latest/cargo_packager/) | macOS `.app`/`.dmg`, Windows NSIS `.exe`/WiX `.msi`, Linux `.deb`/`.AppImage`/pacman | one config, one command per OS; built-in updater | no rpm, no Flatpak |
| [cargo-bundle](https://docs.rs/cargo-bundle/latest/cargo_bundle/) | macOS `.app` (and iOS), `.deb`, `.rpm`, `.AppImage`, `.msi` | one tool with rpm; Apple signing in-process | macOS DMG is not a format; iOS/Windows experimental; no notarization |
| [cargo-wix](https://github.com/volks73/cargo-wix) | WiX `.msi` | MSI on Windows | Windows-only, WiX v3 |
| [cargo-deb](https://github.com/kornelski/cargo-deb) | `.deb` | Debian packaging with dependencies | no other formats |
| [cargo-generate-rpm](https://github.com/cat-in-136/cargo-generate-rpm) | `.rpm` | Fedora/openSUSE | no other formats |
| [cargo-dist](https://axodotdev.github.io/cargo-dist/book/) | archives + shell/PowerShell/npm/Homebrew/MSI installers, release CI | release orchestration, checksums, GitHub Releases | does not build `.app`/`.dmg`/`.deb`/`.AppImage` |

**Recommendation:** cargo-packager for v1 (it covers the four artifacts that matter:
`.app`, `.dmg`, NSIS `.exe`, `.msi`, `.deb`, `.AppImage`), plus `cargo-generate-rpm` if rpm
is needed. Use cargo-dist only if you want it to generate the release workflow and checksums;
it is not a desktop bundler.

## 5. App id, icons, metadata, signing and notarization

### App id

The app id is already fixed: `com.todiist.native` (`src/store.rs:19`). Use it everywhere:

- macOS `CFBundleIdentifier`
- Windows WiX `UpgradeCode` derived once from the id; `Manufacturer`/`ARPPRODUCTICON`
- Linux `.desktop` filename `com.todiist.native.desktop`, `StartupWMClass=com.todiist.native`
- Flatpak application id `com.todiist.native`
- `AppDirs` / `Prefs` directory name (already used by `Store::open_default`, `src/store.rs:89-93`)

Call `rune::set_app_id("com.todiist.native")` before `run` so Wayland/X11 report the same id
(`crates/rune/src/tooling.rs:114-118`).

### Icons

Keep one 1024×1024 PNG master (`assets/icon.png`) and generate:

- `assets/icon.icns` for macOS (`iconutil -c icns icon.iconset`); the bundle's
  `CFBundleIconFile` is `icon` and the file is `Contents/Resources/icon.icns`
  (`scripts/mac_app_install.py:125-129`).
- `assets/icon.ico` for Windows, embedded in the `.exe` and referenced by the MSI/NSIS
  shortcut.
- PNGs at 16/32/48/64/128/256/512 for Linux, installed under
  `/usr/share/icons/hicolor/<size>/apps/com.todiist.native.png`.

Rune can also set the macOS Dock icon at runtime from ICNS/PNG/TIFF bytes with
`rune::set_app_icon` (`crates/rune/src/platform/app_icon.rs:15-20`), but that does not replace
the bundle icon: Finder, Dock before launch and Gatekeeper read `Info.plist`.

### Metadata

Put the canonical values in `Cargo.toml` and let the bundler copy them:

```toml
[package]
name = "todiist-native"
version = "0.1.0"
edition = "2024"
description = "A local-first habit and todo tracker with a native desktop UI."
license = "MIT"
repository = "https://github.com/<owner>/todiist-native"
homepage = "https://github.com/<owner>/todiist-native"
publish = false
```

macOS: `CFBundleName`/`CFBundleDisplayName` = "Todiist Native",
`CFBundleShortVersionString` = `0.1.0`, `CFBundleVersion` = a monotonically increasing build
number (not the same as the marketing version), `LSApplicationCategoryType` =
`public.app-category.productivity`.
Windows: `ProductName`, `Manufacturer`, `ProductVersion` (numeric), `UpgradeCode` (stable),
`ARPCOMMENTS`/`ARPCONTACT`.
Linux: `.desktop` `Name`, `Comment`, `Categories=Utility;`, `StartupWMClass`, plus an
AppStream metainfo file for AppImage/Flatpak.

### Window chrome

The prototype uses the native frame, so nothing special is needed. If a custom chrome lands
later, Rune exposes `App::chrome`/`WindowSpec::chrome` (`full_size_content`, `traffic_lights`,
`drag_regions`) and `App::titlebar(Titlebar::new(height))`
(`crates/rune/README.md:929-956`):

- macOS: full-size content + traffic lights is a bundle-level look, not an installer setting;
  keep `NSHighResolutionCapable=true` and `LSMinimumSystemVersion=13.0`.
- Windows: a custom titlebar removes the native title bar but keeps resize edges, Aero Snap,
  the window menu and the caption buttons; the installer does not change.
- Linux: both options do nothing and the system titlebar stays; the `.desktop`
  `StartupWMClass` must still match `set_app_id`.

### macOS signing and notarization

1. Enroll in the Apple Developer Program and create a **Developer ID Application**
   certificate. Export it as a `.p12` for CI (or use a keychain profile with
   `notarytool`).
2. Sign every executable inside the bundle, then the bundle:
   `codesign --force --options runtime --timestamp --sign "Developer ID Application: …"
   "Todiist Native.app"`. Hardened runtime is required for notarization.
3. Build the DMG, sign it too if you will distribute the DMG.
4. `xcrun notarytool submit … --wait` (app-specific password or API key), then
   `xcrun stapler staple …` so Gatekeeper works offline.
5. Verify with `spctl -a -vvv -t install` and `stapler validate`.

Rune's `scripts/mac-app` only does ad hoc or Developer ID signing
(`scripts/mac_app_install.py:138-143`); it never notarizes. Budget for an Apple Developer
account and a macOS runner; neither can be replaced on Linux.

### Windows signing

Use Authenticode with `signtool` (Windows SDK):

```bat
signtool sign /fd SHA256 /tr http://timestamp.digicert.com /td SHA256 ^
  /f publisher.pfx /p %CERT_PASSWORD% todiist-Native-setup.exe
signtool verify /pa /v todiist-Native-setup.exe
```

— [SignTool](https://learn.microsoft.com/en-us/windows/win32/seccrypto/signtool)

An OV or EV code-signing certificate is needed; EV certificates get SmartScreen reputation
faster. Azure Trusted Signing is an alternative that avoids shipping a `.pfx`. Sign both the
`.exe` and the `.msi`; an unsigned installer triggers SmartScreen and "unknown publisher".

### Linux signing

- `.deb`: `dpkg-sig --sign builder` or `debsigs`.
- `.rpm`: `rpmsign --addsign`.
- AppImage: `gpg --detach-sign` or `appimagetool --sign`.
- Flatpak: `flatpak-builder --gpg-sign=<key> --repo=<repo>`.
- Optional: cargo-bundle can emit keyless Sigstore bundles for `.deb`/`.rpm`/`.AppImage`
  (`[package.metadata.bundle.linux_signing]`), which pairs well with GitHub OIDC.

## 6. Artifact naming and headless verification

### Naming

Use one scheme everywhere: `<product>-<version>-<os>-<arch>.<ext>` (lowercase, hyphens).

```text
todiist-native-0.1.0-macos-aarch64.dmg
todiist-native-0.1.0-macos-aarch64.app.tar.gz      # updater payload
todiist-native-0.1.0-windows-x86_64-setup.exe      # NSIS
todiist-native-0.1.0-windows-x86_64.msi
todiist-native-0.1.0-linux-x86_64.AppImage
todiist-native-0.1.0-linux-amd64.deb
todiist-native-0.1.0-linux-x86_64.rpm
todiist-native-0.1.0-linux-x86_64.flatpak
SHA256SUMS
latest.json                                        # auto-update manifest (ticket 10)
```

Publish `SHA256SUMS` plus the signature sidecars (`.sig`, `.sigstore.json`) with the
artifacts. The updater feed should key on `version`, `target`, `url`, `sha256` and a
signature; that is ticket 10's design, but the filenames above are what it will consume.

### Headless verification

Rune's headless mode is the same renderer and layout engine, with no window
(`crates/rune/README.md:2314-2340`). Use it on every OS:

```sh
# Render the default scene at the prototype size and 2x.
target/release/todiist-native --snap artifacts/smoke.png --size 960x680 --scale 2

# Dump the accessibility/element tree; assert keys, roles and bounds.
target/release/todiist-native --tree artifacts/tree.json

# Interaction scripts (same format as Rune's examples).
target/release/todiist-native --script scripts/smoke.json --frames 30 --out artifacts/frames/
```

The `--tree` output has `accessibility` and `elements` sections plus `title`, `scale`,
`dark_system`, `reduced_motion`, `anim_t`, `time_scale`; assert on stable keys
(`theme-switch`, `habit-row-…`, `dialog`, etc.), not pixel positions. Verified on this
machine: `--snap` and `--tree` both succeed from the release binary.

Per-platform notes:

- **Linux CI**: no display is needed, but wgpu needs an adapter. Use Mesa's lavapipe:
  `VK_ICD_FILENAMES=/usr/share/vulkan/icd.d/lvp_icd.json` (the runner has
  `mesa-vulkan-drivers`). This machine has `lvp_icd.x86_64.json` and headless rendering
  works without setting the variable, but set it explicitly in CI for determinism.
- **macOS CI**: `--snap` uses Rune's Metal backend. Apple-silicon macOS runners expose
  Metal; verify this on the first run. If a runner has no Metal adapter, keep `cargo test`
  (which is pure headless logic) and move pixel checks to a macOS machine you control.
- **Windows CI**: `--snap` uses DX12. If the runner has no hardware adapter, wgpu can fall
  back to WARP; if not, `cargo test` and `--tree` still cover behavior.

**Do not compare pixel goldens across OSes.** macOS defaults to
`FontSmoothing::On` (CoreText's dilation), while Linux, Windows and web default to `Off`
(`crates/rune/README.md:99-109`). A PNG rendered on macOS will not match Linux byte-for-byte
even with identical layout. Keep per-OS goldens, or (better) make the cross-platform gate
structural (`--tree` + `cargo test`) and keep one pixel-golden lane on Linux.

### Verify the packaged artifact, not just the binary

- **macOS**: `codesign --verify --deep --strict --verbose=2 "Todiist Native.app"`,
  `spctl -a -vvv -t install "Todiist Native.app"`, `stapler validate todiist-Native.dmg`,
  then mount the DMG and run the bundled binary with `--snap`.
- **Windows**: `signtool verify /pa /v` on the `.exe` and `.msi`; extract the MSI
  (`msiexec /a … TARGETDIR=…`) or run the NSIS installer silently, then run
  `todiist-native.exe --snap`.
- **Linux**: `dpkg-deb -c` / `dpkg-deb -I`, `rpm -qlp` / `rpm -qp --requires`,
  `./todiist-Native.AppImage --appimage-extract-and-run --snap …`, and
  `flatpak-builder --run build-dir manifest.yml todiist-native --snap …` for Flatpak.

## 7. What this Linux machine can and cannot do

Verified on 2026-11-06 (Fedora-like host, x86_64, Rust 1.99.1):

| Task | Here | Why |
| --- | --- | --- |
| `cargo test`, `cargo build --release` (Linux) | **Yes** | built `target/release/rune-native-app` (39 MB) |
| Headless `--snap` / `--tree` | **Yes** | both produced output; lavapipe ICD present |
| `.deb` | Needs `dpkg-deb` | not installed (`dpkg` absent on this host) |
| `.rpm` | Needs `rpmbuild` | `rpm` exists, `rpmbuild` does not |
| AppImage | Needs `linuxdeploy` + `appimagetool` | not installed |
| Flatpak | Needs `flatpak-builder` | Flatpak 1.18.4 + Freedesktop runtimes are installed, builder is not |
| Web wasm build | Needs `clang` + `wasm32-unknown-unknown` | target now installed, but no `clang`; also needs the app port (§2) |
| macOS `.app`/`.dmg`, codesign, notarytool | **No** | Apple-only tools and SDK |
| Windows `.exe`/`.msi`, signtool | **No** | Windows-only tools and MSVC/SDK |

So this machine is a good Linux dev/CI box and a good place to write packaging scripts, but
the macOS and Windows artifacts must come from their own runners.

## 8. Concrete recommendations for this repo

1. **Rename the package and binary to `todiist-native`** (or add `[[bin]] name =
   "todiist-native"`). `rune-native-app` is a starter name; the product is Todiist Native.
   Add `description`, `license`, `repository`, `homepage` to `Cargo.toml`.
2. **Call `rune::set_app_id("com.todiist.native")` first in `main`** and add the Windows
   `windows_subsystem` attribute. These are the only app-code changes Linux/Windows
   packaging needs.
3. **Add a release profile** for shippable binaries:
   ```toml
   [profile.release]
   lto = "thin"
   codegen-units = 1
   strip = "symbols"
   panic = "abort"   # only if no dependency relies on unwinding
   ```
   Rune's workspace uses `codegen-units = 16`, `incremental = true` for its own dev loop
   (`/tmp/opencode/rune/Cargo.toml:59-61`); do not inherit that for release artifacts.
4. **Configure cargo-packager** in `Packager.toml` (or `[package.metadata.packager]`):
   product name "Todiist Native", identifier `com.todiist.native`, icons, category
   `Utility`, description, `out_dir = "dist"`, and per-OS `formats`:
   `["app", "dmg"]`, `["nsis"]` (or `["nsis", "wix"]`), `["deb", "appimage"]`.
   Keep `before_packaging_command = "cargo build --release --locked"`.
5. **Add `.github/workflows/release.yml`** with the three-runner matrix in §3. Run
   `cargo test` and `--snap`/`--tree` on every runner; package on the same runner.
6. **macOS job**: build the `.app`, codesign with hardened runtime, create the DMG, submit
   with `notarytool --wait`, staple, and verify with `spctl`/`stapler`. Store the Developer
   ID `.p12` and notary credentials as secrets. Use `macos-15` (arm64) for v1; add
   `macos-15-intel` or a `lipo` universal build only if Intel Macs are in scope.
7. **Windows job**: use `windows-2022` so NSIS 3.10 is preinstalled, or install NSIS on
   `windows-2025`. Ship NSIS first; add WiX MSI only if per-machine install/Group Policy
   matters. Sign both artifacts with `signtool` and verify.
8. **Linux job**: use `ubuntu-22.04`, install `build-essential libxkbcommon-dev
   libwayland-dev libxkbcommon-x11-0 mesa-vulkan-drivers`, build `.deb` + `.AppImage`.
   Bundle `libwayland-client`/`libxkbcommon` in the AppImage; declare them as deb deps.
   Add `.rpm` (cargo-generate-rpm) and Flatpak only if the release-scope ticket asks.
9. **Add the icon and metadata assets**: `assets/icon.png` (1024²), generated `.icns`/`.ico`,
   a `.desktop` file and an AppStream metainfo file. Use `com.todiist.native` as the icon
   name and `StartupWMClass`.
10. **Keep web and iOS out of v1.** Web needs the store port, `uuid`'s `js` feature,
    `rusqlite` without `bundled`, a wasm VFS and a cdylib entrypoint; iOS has no Rune shell.
    Revisit in the release-scope ticket once the desktop release is stable.
11. **Wire the updater to the artifact names in §6.** The macOS updater needs the `.app`
    archive or DMG plus a signature; Windows needs the NSIS `.exe` and its signature; Linux
    needs the AppImage (self-replace) or the deb (package manager). This is ticket 10's
    decision, but the packaging choice above constrains it.

## Sources

Rune (pinned rev `d03349e25189ce1edc8c26ada6bf6d4aac72c826`, `/tmp/opencode/rune`):

- `README.md:3` — supported platforms.
- `PLAN.md:34` — platform order (desktop → web → iOS → Android).
- `crates/rune/Cargo.toml:8-56` — default features, `metal-backend`, `dbus`,
  `accessibility`, `embedded-fonts`, `svg`, `ogg-audio`.
- `crates/rune/Cargo.toml:65-67` — wgpu/winit versions and features.
- `crates/rune/Cargo.toml:98-106` — wasm dependencies.
- `crates/rune/Cargo.toml:146-170` — Linux and Windows target dependencies.
- `crates/rune/README.md:99-109` — font smoothing defaults per OS.
- `crates/rune/README.md:610-629` — macOS `Info.plist` URL schemes; "iOS isn't wired yet".
- `crates/rune/README.md:791-817` — `scripts/mac-app`, bundle layout, signing.
- `crates/rune/README.md:2292-2313` — Linux build/runtime packages.
- `crates/rune/README.md:2314-2340` — headless `--snap`, `--tree`, `--script`.
- `crates/rune/src/tooling.rs:114-118` — `set_app_id`.
- `crates/rune/src/dirs.rs:1-22, 53-56` — `AppDirs` paths; `None` on the web.
- `crates/rune/src/platform/app_icon.rs:15-20` — macOS-only `set_app_icon`.
- `crates/rune/src/render/metallib.rs:43` — Metal backend needs macOS 13.
- `scripts/mac_app_install.py:125-143` — `Info.plist` keys and codesign.
- `WEB.md:3, 9-17, 68-90, 230-259` — wasm build, cdylib entrypoint, WebGPU scope.
- `site/src/pages.tsx:197-200` — "Nothing runs on a phone yet."
- `.github/workflows/site.yml`, `.github/workflows/www.yml` — no desktop CI to copy.

This repo:

- `Cargo.toml:2, 12, 14` — package name, `rusqlite` bundled, `uuid` features.
- `src/main.rs:210-218` — plain `fn main()` and the 960×680 `AppSpec`.
- `src/store.rs:19, 89-93` — app id and `AppDirs`-based database path.
- `src/date.rs:26-27` — `TimeZone::system()` for local dates.

External:

- winit macOS requirements: <https://docs.rs/winit/latest/winit/platform/macos/index.html>
- winit web requirements: <https://docs.rs/winit/latest/winit/platform/web/index.html>
- wgpu backends: <https://docs.rs/wgpu/latest/wgpu/struct.Backends.html>
- wgpu feature/backends overview: <https://wgpu.rs/doc/wgpu/documentation/features/index.html>
- cargo-packager: <https://docs.rs/cargo-packager/latest/cargo_packager/>
- cargo-packager config: <https://docs.rs/cargo-packager/latest/cargo_packager/config/struct.Config.html>
- cargo-bundle: <https://docs.rs/cargo-bundle/latest/cargo_bundle/>
- cargo-dist: <https://axodotdev.github.io/cargo-dist/book/>
- cargo-wix: <https://github.com/volks73/cargo-wix>
- cargo-deb: <https://github.com/kornelski/cargo-deb>
- cargo-generate-rpm: <https://github.com/cat-in-136/cargo-generate-rpm>
- AppImage packaging guide: <https://docs.appimage.org/packaging-guide/index.html>
- Flatpak Builder: <https://docs.flatpak.org/en/latest/flatpak-builder.html>
- Apple notarization: <https://developer.apple.com/documentation/security/notarizing-macos-software-before-distribution>
- Apple custom notarization workflow: <https://developer.apple.com/documentation/security/customizing-the-notarization-workflow>
- Microsoft SignTool: <https://learn.microsoft.com/en-us/windows/win32/seccrypto/signtool>
- WiX v3 status: <https://wixtoolset.org/docs/wix3/>
- GitHub-hosted runner images: <https://github.com/actions/runner-images#available-images>
- GitHub-hosted runners overview: <https://docs.github.com/en/actions/using-github-hosted-runners/about-github-hosted-runners>
