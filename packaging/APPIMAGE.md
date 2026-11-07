# AppImage staging notes

`cargo-packager` 0.11.8 builds the AppImage with `linuxdeploy` and the
`linuxdeploy-plugin-appimage`. It generates a Debian-style `AppDir`, then runs
`linuxdeploy --appdir ... --output appimage`. The configuration lives in
[`Packager.toml`](Packager.toml) under `[appimage]`.

## Required libraries

The AppImage must contain:

- `libwayland-client.so.0`
- `libxkbcommon.so.0`
- `libxkbcommon-x11.so.0`

Rune loads Wayland and XKB through `dlopen` on Linux, so `ldd` does not always
report them as direct dependencies. They are listed explicitly in
`[appimage] libs` in `Packager.toml`; `cargo-packager` copies each one from
`/usr/lib*` into the AppDir before `linuxdeploy` runs.

The AppImage must **not** contain glibc or the dynamic loader:

- `libc.so.6`
- `libpthread.so.0`
- `libdl.so.2`
- `libm.so.6`
- `librt.so.1`
- `libresolv.so.2`
- `ld-linux-x86-64.so.2` / `ld-linux-aarch64.so.1`

`[appimage] excludedLibs` passes these to `linuxdeploy --exclude-library`.
`linuxdeploy` already excludes the glibc family by default; the explicit list
makes the intent reviewable. Do not add `libgcc_s.so*` to the exclusion list:
Rust binaries may need it on older distributions.

## Building

On Ubuntu 22.04 (the release baseline):

```sh
sudo apt-get install -y --no-install-recommends \
  build-essential libxkbcommon-dev libxkbcommon-x11-dev libwayland-dev \
  libxkbcommon-x11-0 mesa-vulkan-drivers file patchelf desktop-file-utils

scripts/render-packager-config.sh \
  --target x86_64-unknown-linux-gnu \
  --formats deb,appimage \
  --output packager.generated.toml
cargo build --release --locked --target x86_64-unknown-linux-gnu
cargo packager --config packager.generated.toml
```

The output is `dist/todoist-native_<version>_x86_64.AppImage`. The release
workflow renames it to
`todoist-native-<version>-linux-x86_64.AppImage` and signs it with minisign
(a detached `.minisig` for the updater). That signature is separate from any
GPG signature embedded in the AppImage.

## Verifying without FUSE

GitHub runners and many containers do not have FUSE. Use
`--appimage-extract-and-run`:

```sh
chmod +x dist/*.AppImage
./dist/*.AppImage --appimage-extract-and-run --snap smoke.png --size 960x680 --scale 2
./dist/*.AppImage --appimage-extract-and-run --tree tree.json
```

[`scripts/verify-appimage.sh`](../scripts/verify-appimage.sh) automates the
library checks and both smoke commands:

```sh
scripts/verify-appimage.sh \
  --appimage dist/todoist-native_0.1.0_x86_64.AppImage \
  --out-dir /tmp/appimage-smoke
```

It extracts the AppImage into a temporary directory, asserts that the three
required libraries are present, asserts that no glibc component or dynamic
loader is present, and then runs the headless smoke test through the AppImage.

## Runtime dependencies

The AppImage carries the Wayland/XKB libraries but **not** a GPU driver. Users
still need a working Vulkan driver (Mesa or the vendor driver) and either an X11
or Wayland session. `linuxdeploy` cannot portably bundle GPU drivers.

The `.deb` and `.rpm` declare the equivalent runtime packages:

- Debian/Ubuntu: `libxkbcommon0`, `libxkbcommon-x11-0`, `libwayland-client0`,
  `libvulkan1`
- Fedora: `libxkbcommon`, `libxkbcommon-x11`, `libwayland-client`,
  `vulkan-loader`

SQLite is built into the binary by `rusqlite` with the `bundled` feature, so
there is deliberately no `libsqlite3` dependency.

## Why not cargo-bundle for AppImage

`cargo-bundle` can emit an AppImage, but its documentation warns that it does
not collect shared libraries automatically. This app needs the three
`dlopen`-loaded libraries and the glibc exclusion, so `linuxdeploy` through
`cargo-packager` is the primary path. `scripts/fallback-cargo-bundle.sh`
supports `.deb`/`.rpm`/macOS `.app` fallbacks, not AppImage.
