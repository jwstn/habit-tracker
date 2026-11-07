# Releasing Todiist Native

This document describes the v1 release and packaging pipeline for Todiist Native.
The pipeline builds native artifacts on native GitHub runners, signs every
release artifact with minisign, and publishes a GitHub Release containing the
artifacts, `SHA256SUMS`, the `update.json` auto-update manifest, and its
detached `update.json.minisig` signature.

The workflow is [`.github/workflows/release.yml`](../.github/workflows/release.yml).
It is triggered by a `v*` tag or by `workflow_dispatch`.

## Artifacts

| Platform | Runner | Artifact |
| --- | --- | --- |
| macOS 13+ arm64 | `macos-15` | `Todiist.app` (inside a `.app.zip`), `.dmg` |
| Windows 10+ x86_64 | `windows-2022` | NSIS `-setup.exe` |
| Linux x86_64 | `ubuntu-22.04` | `.AppImage`, `.deb`, `.rpm` |

Release asset names use one scheme:

```text
todiist-native-<version>-macos-aarch64.dmg
todiist-native-<version>-macos-aarch64.app.zip
todiist-native-<version>-windows-x86_64-setup.exe
todiist-native-<version>-linux-x86_64.AppImage
todiist-native-<version>-linux-amd64.deb
todiist-native-<version>-linux-x86_64.rpm
SHA256SUMS
update.json
update.json.minisig
```

The `.app.zip` is the payload the future macOS updater will install; the `.dmg`
is the manual download. The macOS and Windows artifacts are not OS-code-signed
or notarized until the certificates described below exist, but **every** release
artifact (macOS `.app.zip`/`.dmg`, Windows NSIS, Linux `.deb`/`.AppImage`/`.rpm`)
carries the updater's detached minisign signature.

## Pinned tools

| Tool | Version | Used for |
| --- | --- | --- |
| Rust | 1.99.1 | `rust-toolchain.toml` pins it; CI installs the same toolchain |
| cargo-packager | 0.11.8 | macOS `.app`/`.dmg`, Windows NSIS, Linux `.deb`/`.AppImage` |
| cargo-generate-rpm | 0.21.1 | Linux `.rpm` |
| cargo-bundle | 0.12.0 | documented fallback only |
| minisign | 0.12 | detached signatures and the update manifest |

`cargo-packager` does not emit RPM. `cargo-generate-rpm` reads its metadata from
`Cargo.toml` by default; because this workstream does not edit `Cargo.toml`, the
workflow passes [`packaging/generate-rpm.toml`](../packaging/generate-rpm.toml)
with `--metadata-overwrite`.

Install the pinned tools locally:

```sh
cargo install cargo-packager --version 0.11.8 --locked
cargo install cargo-generate-rpm --version 0.21.1 --locked
cargo install cargo-bundle --version 0.12.0 --locked   # fallback only

# minisign 0.12: use your package manager or the upstream release
# https://github.com/jedisct1/minisign/releases
```

## Local builds

Run everything from the repository root. The packaging config is a template
because `cargo-packager` requires an explicit version; render it from
`Cargo.toml` first.

```sh
scripts/render-packager-config.sh \
  --target x86_64-unknown-linux-gnu \
  --formats deb,appimage \
  --output packager.generated.toml
cargo build --release --locked --target x86_64-unknown-linux-gnu
cargo packager --config packager.generated.toml
```

### Linux

Build dependencies (Ubuntu/Debian):

```sh
sudo apt-get install -y --no-install-recommends \
  build-essential pkg-config file patchelf desktop-file-utils \
  libxkbcommon-dev libxkbcommon-x11-dev libwayland-dev \
  libx11-dev libxcursor-dev libxrandr-dev libxi-dev \
  libgl1-mesa-dev libegl1-mesa-dev libvulkan-dev \
  mesa-vulkan-drivers libdbus-1-dev rpm
```

Build, package, and verify:

```sh
scripts/render-packager-config.sh \
  --target x86_64-unknown-linux-gnu \
  --formats deb,appimage \
  --output packager.generated.toml
cargo build --release --locked --target x86_64-unknown-linux-gnu
cargo packager --config packager.generated.toml
cargo generate-rpm \
  --metadata-overwrite packaging/generate-rpm.toml \
  --auto-req builtin \
  --target x86_64-unknown-linux-gnu \
  --output dist/

dpkg-deb -I dist/*.deb
dpkg-deb -c dist/*.deb | head
rpm -qp --requires dist/*.rpm
rpm -qlp dist/*.rpm

scripts/collect-artifacts.sh \
  --dist dist --out artifacts \
  --version "$(scripts/resolve-version.sh)" \
  --os linux --arch x86_64
scripts/verify-appimage.sh \
  --appimage artifacts/todiist-native-*-linux-x86_64.AppImage
```

For a local build with the updater enabled, export the two compile-time
variables before `cargo build`:

```sh
export TODIIST_UPDATE_MANIFEST_URL="https://github.com/OWNER/todiist-native/releases/latest/download/update.json"
export TODIIST_UPDATE_PUBLIC_KEY="$(tail -n 1 minisign.pub)"
cargo build --release --locked --target x86_64-unknown-linux-gnu
```

Without them the binary reports `UpdateState::NotConfigured`, which is the
correct default for development builds.

The AppImage must bundle `libwayland-client.so.0`, `libxkbcommon.so.0`, and
`libxkbcommon-x11.so.0`, and must not bundle glibc or `ld-linux`. The config in
[`packaging/Packager.toml`](../packaging/Packager.toml) lists the three
libraries explicitly because Rune loads Wayland/XKB with `dlopen`, and excludes
the glibc family. `scripts/verify-appimage.sh` extracts the AppImage and checks
both properties, then runs `--appimage-extract-and-run --snap/--tree`. See
[`packaging/APPIMAGE.md`](../packaging/APPIMAGE.md) for details.

### macOS

```sh
scripts/render-packager-config.sh \
  --target aarch64-apple-darwin \
  --formats app,dmg \
  --output packager.generated.toml
cargo build --release --locked --target aarch64-apple-darwin
cargo packager --config packager.generated.toml
```

`cargo-packager` creates `dist/Todiist.app` and
`dist/Todiist_<version>_aarch64.dmg`. The bundle's `Info.plist` gets
`CFBundleIdentifier=com.todiist.native`, `CFBundleShortVersionString` from
`Cargo.toml`, a timestamp-based `CFBundleVersion`, and
`LSMinimumSystemVersion=13.0`.

Without an Apple Developer ID, the `.app` is not OS-code-signed and macOS will
show Gatekeeper warnings. The release workflow still minisign-signs the
`.app.zip` and `.dmg` for the updater. macOS self-install stays disabled until
the platform installer exists.

### Windows

On a Windows machine with NSIS 3.10 and the MSVC toolchain:

```bat
scripts\render-packager-config.sh --target x86_64-pc-windows-msvc --formats nsis --output packager.generated.toml
cargo build --release --locked --target x86_64-pc-windows-msvc
cargo packager --config packager.generated.toml
```

The NSIS installer is per-user (`currentUser`) so it installs under
`%LOCALAPPDATA%` without UAC. That is the simplest layout for the future
in-app updater. Without an Authenticode certificate the installer is not
OS-code-signed and SmartScreen will warn. The release workflow still
minisign-signs the NSIS installer for the updater.

### Fallback: cargo-bundle

`cargo-bundle` is not the primary path because it needs
`[package.metadata.bundle]` in `Cargo.toml`, which this workstream does not edit.
[`scripts/fallback-cargo-bundle.sh`](../scripts/fallback-cargo-bundle.sh)
builds a temporary manifest with that metadata and uses the already-built
binary:

```sh
cargo install cargo-bundle --version 0.12.0 --locked
scripts/fallback-cargo-bundle.sh --format osx --target aarch64-apple-darwin --out-dir dist
scripts/fallback-cargo-bundle.sh --format deb --target x86_64-unknown-linux-gnu --out-dir dist
scripts/fallback-cargo-bundle.sh --format rpm --target x86_64-unknown-linux-gnu --out-dir dist
```

## CI matrix

The `build` job runs three native runners in parallel:

| Matrix name | Runner | Target | Packages |
| --- | --- | --- | --- |
| `linux-x86_64` | `ubuntu-22.04` | `x86_64-unknown-linux-gnu` | `.deb`, `.AppImage`, `.rpm` |
| `windows-x86_64` | `windows-2022` | `x86_64-pc-windows-msvc` | NSIS `.exe` |
| `macos-aarch64` | `macos-15` | `aarch64-apple-darwin` | `.app`, `.dmg` |

Every runner runs `cargo test --locked` and the headless `--snap`/`--tree`
smoke test before packaging, then signs its collected release artifacts with
minisign. The Linux runner additionally:

1. verifies the `.deb` and `.rpm` metadata,
2. extracts the AppImage and asserts the bundled/forbidden libraries,
3. runs the AppImage headless smoke test.

The `release` job downloads all artifacts, generates `update.json` and
`SHA256SUMS`, and creates or updates the GitHub Release. The release is created
with the tag `v<version>`; `update.json` is attached as a release asset.

### Required secrets

| Secret | Required | Purpose |
| --- | --- | --- |
| `MINISIGN_SECRET_KEY` | yes | base64 of the unencrypted minisign secret key used by every build runner |
| `MINISIGN_PUBLIC_KEY` | yes | base64 of `minisign.pub`; used to verify signatures on every runner and in the release job. The app embeds the bare base64 key (the second line of `minisign.pub`), not the comment line. |
| `APPLE_CERTIFICATE` | optional | base64 of the Developer ID `.p12` |
| `APPLE_CERTIFICATE_PASSWORD` | optional | password for the `.p12` |
| `APPLE_SIGNING_IDENTITY` | optional | e.g. `Developer ID Application: Todiist (TEAMID)` |
| `APPLE_KEYCHAIN_PASSWORD` | optional | temporary keychain password; generated if omitted |
| `APPLE_ID` | optional | Apple ID for `notarytool` |
| `APPLE_PASSWORD` | optional | app-specific password for `notarytool` |
| `APPLE_TEAM_ID` | optional | Apple Developer team ID |
| `WINDOWS_CERTIFICATE` | optional | base64 of the Authenticode `.pfx` |
| `WINDOWS_CERTIFICATE_PASSWORD` | optional | password for the `.pfx` |

Optional repository variables:

- `WINDOWS_TIMESTAMP_URL` (default `http://timestamp.digicert.com`).
- `TODIIST_UPDATE_MANIFEST_URL` (default
  `https://github.com/<owner>/<repo>/releases/latest/download/update.json`).
  This is baked into the Linux release build as
  `TODIIST_UPDATE_MANIFEST_URL`. Prerelease builds point at the tag-specific
  `update.json` instead of `/latest/`. The Linux build also gets
  `TODIIST_UPDATE_PUBLIC_KEY` from the bare key line in `MINISIGN_PUBLIC_KEY`.
  macOS and Windows builds deliberately do not get a feed URL because their OS
  installers are not code-signed/notarized and the app's self-install path is
  Linux-only; their artifacts still carry minisign signatures in the feed.

If the Apple or Windows secrets are absent, the workflow warns and skips OS
code signing/notarization; the updater's minisign signature is still applied.
Every build job **fails** if the minisign secrets are absent, because an unsigned
artifact would make the update feed unverifiable.

Create and inspect the minisign key pair with:

```sh
scripts/generate-update-key.sh --ci --out-dir .minisign
```

`--ci` creates an **unencrypted** secret key (`minisign -G -W`) so the runner
can sign non-interactively. Store only the base64 in GitHub secrets; never
commit `.minisign/`. For a production key, prefer an offline/HSM-backed key and
rotate the CI key as described below.

## Signing and notarization

### All platforms (implemented)

Every release artifact gets a detached `<artifact>.minisig` file: macOS
`.app.zip` and `.dmg`, Windows NSIS `.exe`, and Linux `.AppImage`, `.deb`, and
`.rpm`. The manifest includes a signature for every platform entry, and the
detached `.minisig` files are also published as release assets. The signing
command is:

```sh
minisign -S -W -s minisign.key -m artifact -x artifact.minisig \
  -t "version:<version>"
minisign -V -p minisign.pub -m artifact -x artifact.minisig
```

The trusted comment carries the version, which lets the app's updater reject a
compromised feed that pairs a new version with an older signed artifact. The
release job also signs `update.json` itself and publishes
`update.json.minisig`; the app fetches and verifies that signature before
parsing the feed. This minisign signature is independent of Apple code
signing/notarization and Windows Authenticode signing; those remain optional and
separate.

### macOS OS signing/notarization (optional, not yet configured)

Once an Apple Developer ID exists:

1. Export the **Developer ID Application** certificate as a password-protected
   `.p12`; base64-encode it into `APPLE_CERTIFICATE`.
2. Set `APPLE_SIGNING_IDENTITY`, `APPLE_CERTIFICATE_PASSWORD`, and the notary
   credentials (`APPLE_ID`, `APPLE_PASSWORD`, `APPLE_TEAM_ID`).
3. The workflow imports the certificate into a temporary keychain, signs the
   `.app` with hardened runtime and a secure timestamp, recreates the `.dmg`,
   submits it with `notarytool --wait`, staples the app and the DMG, and
   validates the staple.

The relevant commands, if doing this by hand:

```sh
codesign --force --deep --options runtime --timestamp \
  --sign "Developer ID Application: Todiist (TEAMID)" "Todiist.app"
codesign --verify --deep --strict --verbose=2 "Todiist.app"
hdiutil create -volname "Todiist" -srcfolder "Todiist.app" -ov -format UDZO Todiist.dmg
xcrun notarytool submit Todiist.dmg \
  --apple-id "$APPLE_ID" --password "$APPLE_PASSWORD" --team-id "$APPLE_TEAM_ID" --wait
xcrun stapler staple "Todiist.app"
xcrun stapler staple Todiist.dmg
xcrun stapler validate Todiist.dmg
spctl -a -vvv -t install "Todiist.app"
```

Do not ship an ad-hoc-signed `.app`: Gatekeeper treats it as unidentified or
damaged, and every rebuild has a different identity.

### Windows Authenticode signing (optional, not yet configured)

Once an Authenticode certificate exists, base64-encode the `.pfx` into
`WINDOWS_CERTIFICATE` and set `WINDOWS_CERTIFICATE_PASSWORD`. The workflow
signs the release binary before packaging, then uses
`signtool sign /fd SHA256 /tr <timestamp> /td SHA256` and
`signtool verify /pa /v` on the NSIS installer. An OV or EV certificate is
required; EV certificates build SmartScreen reputation faster. Azure Trusted
Signing is a future alternative if you do not want to ship a `.pfx`.

## Publishing the update feed

The manifest is generated from the built artifacts:

```sh
scripts/generate-update-manifest.sh \
  --version 0.1.0 \
  --url-base https://github.com/OWNER/todiist-native/releases/download/v0.1.0 \
  --public-key minisign.pub \
  --notes-file release-notes.md \
  --minimum-version 0.1.0 \
  --artifact macos-aarch64=artifacts/todiist-native-0.1.0-macos-aarch64.app.zip \
  --artifact darwin-aarch64=artifacts/todiist-native-0.1.0-macos-aarch64.app.zip \
  --artifact macos-aarch64-dmg=artifacts/todiist-native-0.1.0-macos-aarch64.dmg \
  --artifact windows-x86_64=artifacts/todiist-native-0.1.0-windows-x86_64-setup.exe \
  --artifact linux-x86_64=artifacts/todiist-native-0.1.0-linux-x86_64.AppImage \
  --artifact linux-x86_64-deb=artifacts/todiist-native-0.1.0-linux-amd64.deb \
  --artifact linux-x86_64-rpm=artifacts/todiist-native-0.1.0-linux-x86_64.rpm \
  --output artifacts/update.json
```

The generator:

- reads the size and SHA-256 of each artifact,
- requires `<artifact>.minisig` (or an explicit `--signature TARGET=PATH`) for
  every artifact and fails if one is missing,
- verifies every signature against `--public-key` when given,
- infers the `install` kind from the extension,
- writes `schema`, `channel`, `version`, `pub_date`, `notes`, `notes_url`,
  `minimum_version`, `critical`, and `platforms`.

The stable feed URL for the latest non-prerelease release is:

```text
https://github.com/OWNER/todiist-native/releases/latest/download/update.json
```

For a specific release, use:

```text
https://github.com/OWNER/todiist-native/releases/download/v<version>/update.json
```

Prereleases are published with `"channel": "beta"` and are not served by the
`/latest/` URL; beta clients should use the tag-specific URL. Stable clients
ignore prereleases, and beta clients only accept them on the beta channel.

The app-side updater should fetch the stable URL over HTTPS, verify the
artifact signature with the embedded public key, verify `size` and `sha256`, and
use `minimum_version` to decide whether an update is mandatory. Every platform
entry is minisign-signed, so the updater can verify all of them. macOS and
Windows self-install is still disabled (the app's self-install path is Linux
AppImage only); those entries are manual downloads. Linux AppImage auto-update
is the only enabled self-install channel in v1. The app's canonical target key
is `macos-aarch64`; `darwin-aarch64` is kept as a Tauri-compatible alias.

If you move the feed to a custom domain (for example
`https://releases.Todiist.app/stable/update.json`), mirror the same
`update.json` there and keep the GitHub Release asset as the origin. Artifacts
are immutable; cache them forever. Cache the manifest for a few minutes.

## Key rotation

The public key is embedded in the app, so rotation is a two-release process:

1. Generate a new pair with `scripts/generate-update-key.sh --ci`.
2. Add the new public key to the app's embedded key list while keeping the old
   key for verification. Ship that release signed with the **old** key.
3. Once clients that know both keys are widespread, switch release signing to
   the new key. Keep the old public key in the app until the previous release
   line is end-of-life.
4. After the old line is retired, remove the old public key from the app in a
   later release.

Never delete old release artifacts or old `update.json` files while clients on
that line may still check them. The private key must never be committed; if it
leaks, treat every release signed with it as compromised and rotate
immediately.

## App-code changes owned by the app team

This workstream does not edit `src/` or `Cargo.toml`. The app owner must make
these one-line changes for packaging and Linux window identity:

1. In `src/main.rs`, at the very top of the file:

   ```rust
   #![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
   ```

   Without this, a Windows release build opens a console window behind the app.

2. In `fn main()`, immediately before `rune::run(...)`:

   ```rust
   rune::set_app_id("com.todiist.native");
   ```

   Rune forwards this as the Wayland `app_id` and X11 `WM_CLASS`, so the
   compositor matches the `.desktop` entry, icon and window rules. The current
   `main` starts with `rune::run(AppSpec { ... })`; insert the call on the line
   above it.

3. Optional but recommended release profile in `Cargo.toml`:

   ```toml
   [profile.release]
   lto = "thin"
   codegen-units = 1
   strip = "symbols"
   ```

4. The Cargo package is still `rune-native-app`, but the shipped binary is
   `todiist-native` (`[[bin]]` in `Cargo.toml`). The Linux desktop file installs
   as `todiist-native.desktop`, its `Exec` and `Icon` are `todiist-native`, and
   `StartupWMClass=com.todiist.native` links it to Rune's `set_app_id`. Keep the
   RPM assets, metainfo `<binary>`, and desktop file in sync if the package name
   changes later.

## Current limitations

- macOS and Windows artifacts are not OS-code-signed or notarized. They do carry
  the updater's minisign signature. macOS and Windows self-install stays
  disabled until their platform installers exist; the updater can verify the
  artifacts and offer a manual download.
- macOS is arm64 only (`macos-15`). Intel Macs and a universal `.app` are a
  later addition.
- No MSI. NSIS is the v1 Windows installer; WiX/MSI can be added later if
  per-machine install or Group Policy matters.
- No Flatpak/Flathub. That needs a manifest, a runtime, and repository signing;
  it is a separate packaging project.
- `.deb` and `.rpm` do not self-update. apt/dnf own those files; the AppImage is
  the self-updating Linux channel.
- The AppImage bundles the Wayland/XKB libraries but not the GPU driver. Users
  still need a working Vulkan driver; AppImage cannot ship one portably.
- The macOS `.app`/`.dmg` are not notarized until the Apple secrets are set.
- This workstream owns the release side only. The app-side updater is owned by
  the app workstream; `update.json` and the minisign signatures are the contract
  between the two.
- Pixel goldens are Linux-only. macOS uses CoreText font smoothing by default,
  so PNGs do not match across OSes. The cross-platform gate is `cargo test`
  plus `--tree`.
- The placeholder icon in `packaging/assets/` is generated; replace it with the
  real 1024x1024 master and regenerate the sizes/`.ico` before a public release.

## Verification

Local checks that do not need CI runners:

```sh
python3 -c 'import yaml; yaml.safe_load(open(".github/workflows/release.yml"))'
for script in scripts/*.sh; do bash -n "$script"; done

# Requires minisign 0.12.
printf 'dummy AppImage\n' > /tmp/dummy.AppImage
minisign -G -W -p /tmp/minisign.pub -s /tmp/minisign.key
minisign -S -W -s /tmp/minisign.key -m /tmp/dummy.AppImage \
  -x /tmp/dummy.AppImage.minisig -t "version:0.1.0"
scripts/generate-update-manifest.sh \
  --version 0.1.0 \
  --url-base https://example.invalid/v0.1.0 \
  --public-key /tmp/minisign.pub \
  --artifact linux-x86_64=/tmp/dummy.AppImage \
  --output /tmp/update.json
```

The manifest generator is exercised against dummy files by the tests above. The
macOS and Windows packaging steps, OS code signing/notarization, the AppImage
library checks, and the GitHub Release upload require the real runners and
secrets.
