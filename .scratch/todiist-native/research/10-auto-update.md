# Auto-update workflow for Todiist Native

Research for [ticket 10](../issues/10-auto-update.md). Rune is pinned at
`d03349e25189ce1edc8c26ada6bf6d4aac72c826` (`/tmp/opencode/rune`); the app is
`rune-native-app` (Rust 1.99.1, edition 2024, app id `com.todiist.native`).

**Verification.** This is a source review, not a build test. Rune paths and line numbers below are
from the pinned checkout. Crate/API claims are from the current docs.rs pages and the upstream
repositories (versions noted in the tables). Platform claims are from Apple, Microsoft, AppImage,
Flatpak, Sparkle, Tauri and `cargo-dist` primary documentation. The key Rune finding is that Rune
already ships a macOS bundle installer with an atomic swap, a readiness receipt, and rollback; it
does **not** ship an updater, an HTTP client, or Windows/Linux packaging.

## Verdict

Build a **small first-party updater module** in todiist, not a Tauri/Sparkle/cargo-dist updater:

- **Feed:** one static, versioned JSON document over HTTPS, shaped like Tauri's static updater
  manifest, extended with `sha256`, `size`, and an `install` kind. Sign the artifact with
  **minisign/Ed25519**; embed the public key in the app.
- **Check:** after the first window is ready, wait 20–30 s with jitter, then every 24 h via
  `Tx::wake_after`; also a manual "Check for Updates…" action. Never block launch.
- **Download/verify:** background thread (`ureq` is enough), stream to
  `AppDirs::cache()/updates/<version>/`, verify size + SHA-256 + signature before install.
- **Install:** macOS uses a Rust port (or bundled signed helper) of Rune's `mac-app` protocol:
  `flock`, stage, `renamex_np(RENAME_SWAP)`, relaunch, wait for the Rune ready receipt, roll
  back on failure. Windows runs a signed NSIS/MSI installer after the app exits and lets the
  installer relaunch. Linux replaces the AppImage atomically and keeps `.old`; `.deb` stays on
  apt/dpkg.
- **Do not** use Sparkle (Cocoa/Xcode-shaped, and Rune does not set `CFBundleVersion`), the
  Tauri updater crate (Tauri-runtime-coupled), `cargo-dist`'s updater as the in-app updater
  (standalone shell/PowerShell tool, experimental), or `update-informer` alone (version check
  only, no install).

This is more code than `self_update`, but it is the only route that preserves Rune's strongest
macOS property: a failed update restores and reopens the previous bundle instead of leaving the
user with a broken app.

## 1. What Rune provides, and what it does not

### Provided

- **Per-platform app folders.** `AppDirs` gives config, data, cache, state and logs directories on
  macOS, Windows and XDG Linux (`crates/rune/src/dirs.rs:10-16`). Use `cache()` for downloaded
  artifacts and `state()` for the last-check timestamp / skipped version; do not put update state
  in the SQLite database.
- **Atomic JSON prefs.** `Prefs` writes `prefs.json` through a temp file and rename, so a crash
  leaves the old or new file, never half (`crates/rune/src/prefs.rs:1-18`). Good for
  `last_check`, `skipped_version`, `channel`, and `auto_check`.
- **Cross-thread state updates.** `AppHandle::update` runs a closure on the UI thread from any
  thread, even with no window showing (`crates/rune/src/app.rs:641-656`). A worker can do HTTP and
  hand the result back without a second event loop.
- **Timers without a busy loop.** `Tx::wake_after` schedules a poll; a resting window only redraws
  if `poll` returns true (`crates/rune/README.md:683-686`). Use it for the 24 h check and download
  progress ticks.
- **A readiness receipt.** With `RUNE_READY_DIR` set, Rune writes
  `$RUNE_READY_DIR/<bundle id>.<pid>` after the first window's `on_ready` returns, containing
  `{"pid":...,"bundle_id":...,"ready_ms":...,"rune":"..."}`; it removes the file on a normal exit
  (`crates/rune/src/platform/ready_signal.rs:1-7`, `:24-46`, `:66-82`; README
  `crates/rune/README.md:672-677`). This is exactly the handshake an installer needs to know the
  replacement actually started, not merely that the process was spawned.
- **A macOS installer protocol.** `scripts/mac-app` stages and signs a bundle beside its
  destination, asks the running app to quit, atomically exchanges the bundles with
  `renamex_np(RENAME_SWAP)`, launches the replacement, waits for the ready receipt, and restores
  the previous bundle if launch/readiness fails (`scripts/mac-app.md:3-23`). The shared protocol
  is an exclusive POSIX `flock` on `.<bundle>.install.lock`, a unique sibling staging directory,
  and deletion of the old bundle only after the new one is ready (`scripts/mac-app.md:25-46`;
  `scripts/mac_app_bundle.py:34-45`, `:47-66`, `:68-82`). The doc explicitly says these options
  "serve remote updaters" (`scripts/mac-app.md:13-15`).
- **Busy marker.** `rune_mac::busy(true/false)` holds the macOS swap while the app is doing work a
  relaunch would lose (`crates/rune-mac/src/lib.rs:110-126`). Only macOS; other platforms need
  their own "don't quit now" signal.
- **A signed-bundle path.** `mac-app --bundle path/to/App.app` installs an already signed bundle
  without rebuilding it (`scripts/mac-app.md:10-11`), and `MAC_APP_SIGN` controls the signing
  identity (`crates/rune/README.md:813-815`; `scripts/mac_app_install.py:138-143`). That is the right
  path for an updater: ship a signed/notarized bundle and do not re-sign on the user's machine.

### Not provided

- **No HTTP client.** Rune says plainly: "On native, where Rune has no HTTP client, a path or
  `file:` URL loads like `ImageCache::file` and other URLs fail; fetch those bytes yourself"
  (`crates/rune/src/image/from_url.rs:17-23`). Add `ureq` or `reqwest`.
- **No updater, feed, signature verification, or rollback API.** There is no `rune::update`
  module; the only update-shaped thing is the macOS installer script.
- **No Windows or Linux packaging.** Rune's own README says "Rune doesn't bundle apps"
  (`crates/rune/README.md:610`); the only bundler/installer in the repo is `scripts/mac-app`
  (`scripts/mac-app:1-6`). Windows/Linux builds are bare executables. There is no `.msi`, `.exe`
  installer, `.deb`, `.rpm`, AppImage, Flatpak, or Snap output.
- **No notarization.** `mac_app_install.py` calls `codesign` only; there is no `notarytool` or
  `stapler` step (`scripts/mac_app_install.py:138-143`).
- **No usable macOS version metadata.** `mac_app_install.py` hard-codes
  `CFBundleShortVersionString="0.0.1"` and sets no `CFBundleVersion`
  (`scripts/mac_app_install.py:127-131`). Sparkle requires an incrementing `CFBundleVersion`
  (`https://sparkle-project.org/documentation/`), and any updater needs a real version. Fix this
  in CI (rewrite `Info.plist` after staging) or add a `--version` flag upstream.
- **No app-store/sandbox story.** Rune documents microphone entitlements but no App Sandbox
  packaging (`crates/rune/README.md:1927-1931`). A Mac App Store build is a separate effort.
- **No release/CI pipeline.** No `cargo-dist` metadata or Windows/Linux installer workflow exists
  in the pinned repo.

## 2. Update manifest/feed schema

### Recommended shape

Use one static JSON file at a stable HTTPS URL, e.g.
`https://releases.todiist.app/stable/latest.json`. It is deliberately close to Tauri's static
updater format so existing signing scripts and mental models transfer, with three additions:
`sha256`, `size`, and `install`.

```json
{
  "schema": 1,
  "channel": "stable",
  "version": "1.4.0",
  "pub_date": "2026-11-06T18:00:00Z",
  "notes": "Fix habit graph rollover; add a Settings update check.",
  "notes_url": "https://todiist.app/releases/1.4.0",
  "minimum_version": "1.2.0",
  "critical": false,
  "platforms": {
    "darwin-aarch64": {
      "url": "https://releases.todiist.app/1.4.0/todiist-1.4.0-arm64.app.zip",
      "size": 18432123,
      "sha256": "9f86d081884c7d659a2feaa0c55ad015a3bf4f1b2b0b822cd15d6c15b0f00a08",
      "signature": "untrusted comment: signature from minisign secret key\nRWQ...\n",
      "install": "macos-app-zip"
    },
    "darwin-x86_64": {
      "url": "https://releases.todiist.app/1.4.0/todiist-1.4.0-x86_64.app.zip",
      "size": 19100412,
      "sha256": "…",
      "signature": "…",
      "install": "macos-app-zip"
    },
    "windows-x86_64": {
      "url": "https://releases.todiist.app/1.4.0/todiist-1.4.0-x64-setup.exe",
      "size": 12039488,
      "sha256": "…",
      "signature": "…",
      "install": "windows-nsis"
    },
    "linux-x86_64": {
      "url": "https://releases.todiist.app/1.4.0/todiist-1.4.0-x86_64.AppImage",
      "size": 24576000,
      "sha256": "…",
      "signature": "…",
      "install": "appimage"
    }
  }
}
```

Field semantics:

- `schema` (integer, required): must be exactly `1`. Reject anything else rather than silently
  mis-parsing a future feed. `self_update`'s manifest backend takes the same approach: an absent,
  wrong-type, or non-`1` schema is `Error::InvalidResponse`
  (`https://github.com/jaemk/self_update/blob/master/specs/ref-manifest-backend.md`).
- `channel` (string, optional): `stable` or `beta`. A client only accepts its own channel.
- `version` (string, required): SemVer `MAJOR.MINOR.PATCH`. Do not put a `v` in the feed; accept
  and strip a leading `v` when parsing. Windows MSI only compares the first three fields of
  `ProductVersion`; a fourth field is ignored (`https://learn.microsoft.com/en-us/windows/win32/msi/major-upgrades`).
  MSIX uses a four-part version. Keep the app version three-part and derive platform build
  numbers separately.
- `pub_date` (string, optional): RFC 3339. Use it for "what's new" and for phased rollout, not
  for ordering.
- `notes` (string, optional): short plain text or Markdown shown in the banner/dialog. Keep the
  full changelog behind `notes_url`; do not render untrusted HTML.
- `minimum_version` (string, optional): if the running version is below this, the update is
  mandatory (security fix). The UI may block the app until the update is installed; this is the
  one case where "Later" is not offered.
- `critical` (bool, optional): a softer flag for "show immediately, don't let the user skip this
  one", analogous to Sparkle's `sparkle:criticalUpdate`
  (`https://sparkle-project.org/documentation/publishing/`).
- `platforms` (object, required): keys are `{os}-{arch}` with `os` in `darwin|windows|linux` and
  `arch` in `aarch64|x86_64`; optionally add the installer suffix Tauri uses
  (`darwin-aarch64-app`, `windows-x86_64-nsis`, `linux-x86_64-appimage`). Tauri looks up
  `{os}-{arch}-{bundle_type}` then falls back to `{os}-{arch}`
  (`https://github.com/tauri-apps/plugins-workspace/blob/v2/plugins/updater/src/updater.rs`,
  `get_urls`). The suffix lets one release serve an AppImage and a `.deb` if both exist.
- `url` (string, required): absolute HTTPS URL. Relative paths are convenient for a CDN
  directory; `self_update`'s manifest backend resolves them against the manifest URL's directory
  (`ref-manifest-backend.md`).
- `size` (integer, required): exact byte length. Check it while downloading; reject early on a
  truncated response.
- `sha256` (string, required): lowercase hex SHA-256 of the artifact. This is integrity, not
  authenticity: a compromised feed can change both the URL and the digest. The signature is what
  proves origin.
- `signature` (string, required): the **content** of a detached minisign `.sig` file over the
  exact artifact bytes. Tauri's manifest uses exactly this shape: the `.sig` content, not a URL
  or path (`https://v2.tauri.app/plugin/updater/`). Minisign's trusted comment can carry the
  signed version; verify it against `version` to stop a tampered feed pairing a new version
  number with an older signed artifact (Tauri does this in `verify_signature` /
  `verify_signed_version` in the source above).
- `install` (string, required): `macos-app-zip`, `windows-nsis`, `windows-msi`, `appimage`, or
  `deb`. The client uses it to choose the install path; do not infer from the file extension.
- Optional `rollout`: `{ "percentage": 25, "seed": "2026-11-06" }`. The client hashes a stable
  install id (not a hardware fingerprint) and only offers the update if the bucket is below the
  percentage. Sparkle has a richer phased-rollout model with seven groups
  (`https://sparkle-project.org/documentation/publishing/`); a simple percentage is enough for
  this app.

### Alternative schemas, and why not to use them directly

- **Tauri static JSON.** `version`, `notes`, `pub_date`, `platforms.{target}.{signature,url}`;
  required keys are `version`, `platforms.[target].url`, and `platforms.[target].signature`.
  Tauri validates the whole file before comparing versions
  (`https://v2.tauri.app/plugin/updater/`). This is the closest existing schema; our extension
  adds integrity and install-kind fields without changing the core.
- **`self_update` manifest.** `{"schema":1,"releases":[{"version","date","notes_url","assets":[{"name","url","digest"}]}]}`
  (`ref-manifest-backend.md`). It has no signature field; `digest` is `sha256:`/`sha512:`. Use it
  only if you decide to let `self_update` own the whole pipeline.
- **Sparkle appcast.** RSS/XML with `<item>`, `<sparkle:version>`, `<enclosure url=...
  sparkle:edSignature=... length=...>`, optional `sparkle:minimumSystemVersion`,
  `sparkle:criticalUpdate`, channels and phased rollout
  (`https://sparkle-project.org/documentation/publishing/`). It is macOS/Cocoa-specific and
  expects `CFBundleVersion`; not a fit for a cross-platform Rune app.
- **MSIX `.appinstaller`.** XML with `UpdateSettings` (`OnLaunch`,
  `HoursBetweenUpdateChecks`, `ShowPrompt`, `UpdateBlocksActivation`,
  `AutomaticBackgroundTask`, `ForceUpdateFromAnyVersion`)
  (`https://learn.microsoft.com/en-us/windows/msix/app-installer/update-settings`). This is a
  Windows packaging channel, not a cross-platform app feed.

## 3. Check → download → verify → install → restart

Model the updater as an explicit state machine in `State`:

```text
Idle
  -> Checking            (manifest GET, 10–15 s timeout)
  -> UpToDate            (no newer version / 204 / rollout excluded)
  -> Available(release)  (banner shown)
  -> Downloading         (stream to .part, progress, cancellable)
  -> Verifying           (size, SHA-256, minisign, signed version)
  -> ReadyToInstall      ("Restart to update" / "Later")
  -> Installing          (platform installer/helper)
  -> Restarting
  -> Idle
  -> Failed(message)     (keep old version; log; retry next interval)
```

### Check

1. On `App::on_ready`, schedule a first check after 20–30 s with a per-install jitter (for
   example `hash(install_id) % 20` seconds). Do not do network work in `setup` or the first frame;
   Rune's own guidance is to defer network and indexing to `on_ready`
   (`crates/rune/README.md:666-670`).
2. On the UI thread, read `Prefs` for `last_check`, `skipped_version`, `channel`, `auto_check`.
   If `auto_check` is off, do nothing until the user asks.
3. Spawn a worker thread; `ureq::get(manifest_url).timeout(...).call()`. Send `User-Agent:
   todiist/<version> (<os>-<arch>)`, `Accept: application/json`, and optionally
   `If-None-Match` with a stored ETag. A 304 or 204 means "no update".
4. Parse with `serde_json`; reject `schema != 1`, invalid SemVer, missing target, or a `url` that
   is not HTTPS. Compare `version` with `env!("CARGO_PKG_VERSION")` using `semver`; ignore
   prereleases unless the channel is beta.
5. Apply `minimum_version`, `critical`, `rollout`, and `skipped_version`. If the running version
   is below `minimum_version`, mark the update mandatory.
6. Land the result with `AppHandle::update(|s, _| s.update = ...)`; write
   `last_check` to `Prefs` only after a successful parse. On failure, log and schedule the next
   check with backoff (1 h, then 6 h, then 24 h) rather than retrying in a loop.
7. Re-arm with `tx.wake_after(Duration::from_secs(24 * 60 * 60))` from `poll` when idle. A manual
   "Check for Updates…" bypasses the timer and shows errors.

### Download

1. Re-check the signature URL and size from the manifest; never accept a URL supplied by the
   server at download time outside the manifest.
2. Create `AppDirs::cache()/updates/<version>/`; download to `artifact.part` with a hard cap
   (`size` plus a small slack) so a malicious server cannot fill the disk.
3. Stream in chunks; update progress via `AppHandle::update` at most ~10 times per second, not
   per chunk. Keep the UI responsive; allow Cancel, which deletes `.part` and returns to
   `Available`.
4. On completion, `fsync` (or at least flush) and rename `.part` to the final name in the same
   directory. Keep the final artifact until install succeeds; then delete it.
5. Timeouts: 15 s for the manifest, 30 s connect / no total timeout for the artifact; a stalled
   download should fail and retry, not hang forever.

### Verify

Order matters: cheap checks first, then cryptographic ones, then install.

1. **Size** equals `size`.
2. **SHA-256** equals `sha256`. Use `sha2`; read the file in chunks, do not load a 100 MB AppImage
   into memory.
3. **Minisign signature** verifies over the exact bytes with the embedded public key. Use
   `minisign-verify` (the crate Tauri uses) or `ed25519-dalek` with the same key format. Reject
   an unknown key id; do not fall back to "no signature".
4. **Signed version** in the minisign trusted comment matches `version` (if present). Tauri's
   source explains why: the manifest is not signed, so without this an attacker can pair a new
   version number with an older, validly signed package
   (`https://github.com/tauri-apps/plugins-workspace/blob/v2/plugins/updater/src/updater.rs`,
   `verify_signed_version`). If your signing tool does not put a version in the trusted comment,
   either add it or accept that a compromised feed can force a downgrade to any signed release;
   for a small app, put the version in the comment.
5. **Platform sanity**: macOS zip contains exactly one `.app` with the expected bundle id; Windows
   installer is a PE/NSIS/MSI; Linux file is an ELF/AppImage. Reject mismatches before spawning
   anything. On macOS also run `codesign --verify --deep --strict` and `spctl --assess` on the
   staged `.app`; a valid minisign signature does not prove the bundle's Apple signature or
   notarization survived the archive.
6. Optionally run the new binary with `--version` in a sandbox/temp dir and compare output
   (the `verify_binary` hook pattern in `self_update`). This catches a truncated or wrong-arch
   artifact that still has a valid signature (for example, a build-system mistake).

### Install and restart

- **macOS:** close the app cleanly, then run the installer/helper. It must take the `flock`, stage
  the new `.app` beside the live bundle, swap, launch with a fresh `RUNE_READY_DIR`, wait up to
  15 s for the receipt, and on failure swap the old bundle back and reopen it. The app should
  write a "post-update health" marker on first successful launch (for example
  `state/last_good_version`), so a crash loop can be detected on the next launch and the updater
  can offer a rollback. Rune's script already does the swap/readiness/rollback part
  (`scripts/mac-app.md:17-23`); port the ~200 lines to Rust rather than shipping a Python
  dependency.
- **Windows:** the app cannot replace its own running `.exe` in `Program Files`. Download the
  signed NSIS or MSI, verify it, then spawn it and exit. NSIS: `setup.exe /S` (silent) with a
  "restart app" flag; MSI: `msiexec /i package.msi /qn /norestart` plus a launch after success.
  Tauri's Windows path does exactly this and calls `std::process::exit(0)` after launching the
  installer (`tauri_updater.rs`, Windows `install_inner`); its docs also say the app is
  automatically exited because of the Windows installer limitation
  (`https://v2.tauri.app/plugin/updater/`). Microsoft's Restart Manager exists precisely because
  installers cannot replace files held open by a running app
  (`https://learn.microsoft.com/en-us/windows/win32/rstmgr/restart-manager-portal`).
- **Linux AppImage:** the AppImage is one file. Write the new file in the same directory (same
  filesystem), `chmod +x`, rename the old to `todiist.AppImage.old`, rename the new into place,
  then `exec` the new AppImage. Linux permits renaming/unlinking a running executable, so this
  can be done while the app is running; still quit cleanly first to avoid two instances. Keep
  `.old` until the new version has started successfully. AppImageUpdate does the same with zsync
  deltas and keeps a `.zs-old` backup (`https://docs.appimage.org/packaging-guide/optional/updates.html`).
- **Linux `.deb`:** do not self-update. The package manager owns the files; an in-app updater
  would have to invoke `dpkg -i`/`apt` with root/polkit. Tauri's updater shells out to `dpkg -i`
  through `pkexec`, `sudo` or a graphical password prompt (`tauri_updater.rs`,
  `try_install_with_privileges`). For todiist, publish a `.deb` for apt users and tell them to
  update through the package manager; the AppImage is the self-updating channel.

## 4. Self-replacing executable vs external updater, per platform

| Platform / format | Artifact | Who performs the replacement | Can the running app replace itself? | Rollback |
| --- | --- | --- | --- | --- |
| macOS `.app` bundle | Directory bundle (`.app` in a zip/tar) | External helper or installer | Not safely. Replacing only `Contents/MacOS/<exe>` leaves stale resources and breaks the code signature. `self_update` can swap the whole tree and rename the running exe aside, but it does not wait for readiness. | Rune's installer keeps the old bundle in the staging directory and swaps it back if launch/readiness fails (`scripts/mac-app.md:17-23`, `mac_app_bundle.py:68-82`). |
| Windows MSI | `.msi` | Windows Installer (external) | No. MSI cannot replace a running `.exe`; it uses Restart Manager / FilesInUse, and a major upgrade normally uninstalls the old product then installs the new one. | MSI major upgrades are normally authored to refuse a lower version; keep the previous signed MSI and publish a fixed higher version (`major-upgrades`). |
| Windows NSIS | `setup.exe` | NSIS installer (external) | No for a Program Files install. NSIS can close the app, replace files, and relaunch. | Keep the previous installer; NSIS can reinstall it. A portable single `.exe` can use `self-replace`. |
| Windows portable `.exe` | Single executable | `self-replace` | Yes, with Windows-specific rename/spawn tricks. | Keep the old exe until the new one starts; `self-replace` leaves temp files on a crash (`https://docs.rs/self-replace/latest/self_replace/`). |
| Linux AppImage | Single ELF file | In-app or helper | Yes. Rename over the running file is allowed on Linux; the old inode stays alive until exit. | Keep `.old` / `.zs-old`; AppImageUpdate only overwrites after validation. |
| Linux `.deb` / `.rpm` | Package | `dpkg`/`apt`/`rpm` with root/polkit | No (not without elevation). | Package manager downgrade/rollback; keep the previous `.deb` in the repo. |
| Linux tarball in `~/.local/bin` | Single binary | `self-replace` | Yes. | Keep `.old`; same as portable Windows. |

Key platform facts:

- **macOS app bundles are directories, not just executables.** Replacing only the executable
  invalidates the bundle's code signature and leaves stale resources; `self_update` documents
  this and offers `bundle_path_in_archive` / `bundle_install_path` to replace the whole tree
  (`https://docs.rs/self_update/latest/self_update/`, "Bundle installs (macOS `.app`)"). Rune's
  installer also replaces the whole bundle, not the exe (`scripts/mac-app.md:3-5`).
- **macOS update artifacts must be signed and notarized before zipping.** The installer should
  not re-sign; `mac-app --bundle` exists for an already signed bundle
  (`scripts/mac-app.md:10-11`). Apple's notary service requires a Developer ID signature, hardened
  runtime, secure timestamp, and a stapled ticket
  (`https://developer.apple.com/documentation/security/notarizing-macos-software-before-distribution`).
- **Windows installers must run after the app exits.** Microsoft's Restart Manager documentation
  says the primary reason updates need a restart is that files being updated are in use by a
  running application, and installers use Restart Manager to shut down and restart those
  applications (`https://learn.microsoft.com/en-us/windows/win32/rstmgr/restart-manager-portal`).
  Tauri exits the app before launching the installer (`https://v2.tauri.app/plugin/updater/`).
- **Windows MSI version semantics.** Only the first three `ProductVersion` fields are compared; a
  fourth is ignored (`major-upgrades`). Keep `1.4.0`, not `1.4.0.1`, in the MSI.
- **Linux AppImage is the only single-file, user-writable, self-updatable Linux format here.**
  AppImage's own docs recommend external `AppImageUpdate`, a built-in updater, or
  `libappimageupdate`; they also recommend not downloading without consent, not bothering the
  user on first launch, and keeping the app usable during the update
  (`https://docs.appimage.org/packaging-guide/optional/updates.html`). A `.deb` is owned by
  dpkg/apt; Tauri's updater demonstrates the elevation problem by invoking `dpkg -i` through
  `pkexec`/`sudo` (`tauri_updater.rs`).

## 5. Rust crates and tools: what fits, what does not

| Tool / crate | What it actually does | Fit for a Rune app | Verdict |
| --- | --- | --- | --- |
| `self_update` 1.3.3 (27 Oct 2026) | GitHub/GitLab/Gitea/Gitee/S3/manifest backends; single-exe and macOS `.app` bundle installs; checksums; zipsign signatures; `verify_archive`/`verify_binary` hooks; `restart`; `UpdateCheckGuard` stamp file | Good library for download/verify/extract and for a manifest backend. No readiness handshake, no launch rollback, no notarization; Windows bundle swap fails if a DLL in the bundle is open; `.deb`/`.msi` are explicitly out of scope | **Use as a component** (manifest/download/extract), not as the whole macOS installer. Set `.no_confirm(true).show_output(false)` or it blocks on stdin in a GUI (`https://docs.rs/self_update/latest/self_update/`). |
| `update-informer` 1.3.0 (18 Oct 2026) | Checks Crates.io, GitHub, npm, PyPI for a newer version; 24 h cache by default; first check only after the interval expires; no download/install | Good for a notification-only "new version, open download page" MVP; not a full updater | **Not enough** for todiist's "download and offer restart" goal. If used, set `interval(Duration::ZERO)` for a launch check, but you lose caching. |
| `cargo-dist` | Builds shell/PowerShell/npm/Homebrew installers and Windows MSI; generates CI; `install-updater = true` adds a standalone `yourpackage-update` binary (experimental) | Good for release CI and a Windows MSI. It does **not** build macOS `.app`/`.dmg`, `.deb`, or AppImage installers; its updater is a separate CLI for shell/PowerShell installs, not an in-app banner/dialog | **Use for CI/MSI**, not as the in-app updater (`https://axodotdev.github.io/cargo-dist/book/installers/index.html`, `.../installers/updater.html`). |
| Tauri updater (v2 plugin) | Static/dynamic JSON manifest, minisign signatures, HTTPS enforcement, download/install/relaunch, Windows installer modes, macOS bundle swap, Linux AppImage/deb/rpm | The **schema and flow** are the best reference. The crate is Tauri-coupled (`tauri::AppHandle`, `tauri::utils::config::BundleType`, `current_exe`, `package_info`), so it cannot be dropped into a Rune app | **Reuse the design, not the crate** (`https://v2.tauri.app/plugin/updater/`; source `tauri_updater.rs`). |
| `self-replace` 1.5.1 (26 Oct 2026) | Replaces the running executable on Unix/Windows; self-delete; Windows uses rename + a copy + delete-on-close hack | Good for a single portable exe or an AppImage; wrong for a macOS bundle or a Program Files install | **Use only for single-file artifacts** (`https://docs.rs/self-replace/latest/self_replace/`). |
| `axoupdater` | The library behind cargo-dist's standalone updater; GitHub Releases; installs into the cargo bin dir | Not an app-bundle updater; no GUI; assumes cargo-dist install layout | **No** for todiist. |
| `minisign-verify` | Verifies minisign/Ed25519 signatures and trusted comments | Exactly what the feed needs; Tauri uses it | **Yes** (or `ed25519-dalek` if you define your own key/signature format). |
| `ureq` | Small blocking HTTP client with rustls | Simplest fit: run it on a worker thread and land results with `AppHandle::update`; no async runtime | **Yes** for the updater. |
| `reqwest` | Async/blocking HTTP client; larger dependency tree; tokio for async | Works, but Rune has no async runtime; blocking reqwest is heavier than needed | **Only if** you already need it for something else. |
| `semver`, `serde`, `serde_json`, `sha2`, `tempfile`, `fs2`/`flock`, `zip`/`tar`/`flate2` | Version compare, manifest parse, checksum, staging, locking, archive handling | All standard, small, fit the design | **Yes**. |
| Sparkle / WinSparkle | Native macOS/Windows update frameworks; appcast, EdDSA, delta updates, standard UI | Sparkle is Cocoa/Xcode-shaped, needs `CFBundleVersion`, and is normally embedded as a framework; Rune's bundler does not set `CFBundleVersion` and has no Xcode project. WinSparkle is a separate native framework | **No** for this app (`https://sparkle-project.org/documentation/`). |
| Tauri CLI / bundler | Builds Tauri `.app`, `.dmg`, MSI, NSIS, AppImage, deb | Bundling is useful conceptually, but it expects a Tauri project and `tauri.conf.json`; not a drop-in for Rune | **No**; borrow its installer recipes instead. |

### `self_update` gotchas worth knowing

- It is interactive by default: `show_output = true` and `no_confirm = false`, so `update()`
  prints a status block and blocks on a `yes/no` prompt. In a GUI with no terminal this stalls.
  Set `.no_confirm(true).show_output(false)`.
- The `signatures` feature uses **zipsign** and only verifies `.zip` and `.tar.gz` artifacts.
  It is not a general detached signature over an AppImage/`.exe`. The `checksums` feature adds
  SHA-256/SHA-512 integrity checks, but the docs explicitly say a forge-published digest is an
  integrity check, not a substitute for signatures.
- It never escalates privileges and never signs/notarizes/staples. An install into an unwritable
  location fails with `InstallPathNotWritable`; elevation is the caller's job.
- Its `restart()` on Unix `exec`s the new binary (PID preserved); on Windows it spawns the new
  binary and exits. That is useful after a successful replace, but it does not verify that the
  new app reached a usable state.
- `UpdateCheckGuard` is a stamp-file guard, not a scheduler. It only answers "has the interval
  elapsed?"; you still need `wake_after` or a timer.

## 6. Signing, notarization, signature verification, HTTPS, rollback

### macOS

- **Sign** with a `Developer ID Application` certificate, not a Mac Distribution/ad-hoc/dev
  certificate. Enable the Hardened Runtime and include a secure timestamp; Apple's notarization
  requirements list these explicitly
  (`https://developer.apple.com/documentation/security/notarizing-macos-software-before-distribution`).
- **Notarize** the signed `.app` (or a zip/dmg containing it) with
  `xcrun notarytool submit ... --wait`, then **staple** the ticket with
  `xcrun stapler staple MyApp.app`. A zip cannot be stapled directly; staple the `.app` first,
  then zip it (`https://developer.apple.com/documentation/security/customizing-the-notarization-workflow`).
- **Ship** the already signed/notarized bundle in the update artifact. Do not re-sign on the
  user's machine; Rune's `--bundle` path installs an already signed bundle
  (`scripts/mac-app.md:10-11`).
- **Rune's gap:** `mac_app_install.py` runs `codesign` but never `notarytool`/`stapler`
  (`scripts/mac_app_install.py:138-143`). CI must add notarization; the installer should not.
- **Version metadata:** set both `CFBundleShortVersionString` (human) and `CFBundleVersion`
  (monotonic build number). Rune's bundler currently hard-codes only the former to `0.0.1`
  (`scripts/mac_app_install.py:127-131`). Sparkle expects a proper `CFBundleVersion`
  (`https://sparkle-project.org/documentation/`), and an updater should use it for ordering on
  macOS.

### Windows

- **Sign** the `.exe`/`.msi` with Authenticode and a timestamp. Modern code-signing certificates
  are HSM-backed; cargo-dist documents cloud signing via SSL.com eSigner or Azure Artifact
  Signing because you cannot plug a YubiKey into CI
  (`https://axodotdev.github.io/cargo-dist/book/supplychain-security/signing/windows.html`).
- Sign both the installer and the installed executable. SmartScreen reputation is tied to the
  certificate; an unsigned installer will warn even if the payload is signed.
- Verify the downloaded installer's minisign signature **and** its Authenticode signature before
  spawning it. Authenticode proves the publisher to Windows; minisign proves the feed/artifact
  binding to your updater. They are complementary.
- **Rollback:** MSI major upgrades refuse to install an older product by default; keep the
  previous signed installer and publish a new version rather than trying to downgrade in place.
  MSIX has `ForceUpdateFromAnyVersion` for emergency downgrades
  (`https://learn.microsoft.com/en-us/windows/msix/app-installer/update-settings`).

### Linux

- **Sign** the AppImage or `.deb` with a detached minisign signature and embed the public key in
  the app. AppImage also supports an embedded GPG signature (`appimagetool --sign`), but reading
  it requires an external `validate` tool; a detached minisign file is simpler and works for
  `.deb` too (`https://docs.appimage.org/packaging-guide/optional/signatures.html`).
- **HTTPS** is still required; the signature is the backstop against a compromised CDN or a
  mis-issued certificate. Do not accept `http://` in release builds.

### Cross-cutting

- **HTTPS:** use TLS 1.2+ with a normal CA certificate; HSTS on the release host. Tauri enforces
  HTTPS for endpoints in release builds (and warns, rather than blocks, for the artifact URL in
  its current implementation) (`https://v2.tauri.app/plugin/updater/`; `tauri_updater.rs`,
  `download`). For todiist, reject non-HTTPS URLs in the manifest parser.
- **Signature over the artifact, not the manifest.** A signed manifest alone does not stop a
  compromised server from pointing at a different artifact; the artifact signature is what
  matters. Tauri's `verify_signature` verifies the downloaded bytes with the configured public
  key and then checks the signed version (`tauri_updater.rs`).
- **Signed version / anti-rollback.** If the manifest is unsigned, a compromised server can serve
  an older signed artifact with a newer version number. Put the version in the minisign trusted
  comment and compare; this is the same fix Tauri added (`verify_signed_version`). A monotonic
  build number in `Prefs`/state can also reject a downgrade unless the user explicitly asks for
  one.
- **Rollback:** keep the previous artifact and the previous bundle/exe. Rune's macOS installer
  does the strongest version: it holds the old bundle in staging and swaps it back if the new app
  fails to launch or fails to write its ready receipt within 15 s
  (`scripts/mac-app.md:17-23`; `mac_app_bundle.py:68-82`). On Windows, keep the previous
  installer and publish a fixed higher version; MSI downgrade is not the normal path. On Linux,
  keep `.old` until the new AppImage starts. Add a manifest `minimum_version` and a server-side
  kill switch (stop serving a bad version, publish the previous version with a higher
  `pub_date` only if you intentionally allow downgrade).
- **Staged rollout:** a percentage bucket in the manifest limits the blast radius. Sparkle's
  seven-group phased rollout is a good model if you later want calendar-based rollout
  (`https://sparkle-project.org/documentation/publishing/`). Do not roll out to 100% on day one.

## 7. UX: launch/interval checks, banner/dialog, defer/restart, progress, offline/failure

### When to check

- **After launch, not during launch.** Check 20–30 s after `on_ready`, with jitter. Rune's first
  second is deliberately still, and network work belongs in `on_ready`
  (`crates/rune/README.md:666-686`). A check must never delay the first frame.
- **Every 24 h while running.** Re-arm with `Tx::wake_after`; if the app is closed, the next
  launch's check covers it. Persist `last_check` in `Prefs` so a restart loop does not hammer the
  server.
- **Manual check** in Settings ("Check for Updates…") and, on macOS, an app-menu item. Manual
  checks bypass the interval and are the only place where "you're up to date" and network errors
  are shown.
- **First launch:** either skip the automatic check (Sparkle waits until the second launch,
  `https://sparkle-project.org/documentation/`) or check silently after 30 s and only show a
  banner if there is an update. Do not show a modal on first launch. AppImage's guidance is
  similar: don't bother the user with updates as the first thing
  (`https://docs.appimage.org/packaging-guide/optional/updates.html`).

### Banner vs dialog

- **Banner** for the normal case: a non-modal strip at the top of the content or above the
  sidebar: "todiist 1.4.0 is available · What's new" with `Later` and `Download`. It must not
  steal focus or block habit/todo interaction.
- **Dialog** only for a mandatory `minimum_version` update or a destructive choice ("Restart now?
  Unsaved changes are saved automatically."). todiist's writes are synchronous SQLite
  transactions, so "unsaved changes" should be zero; still offer "Restart later".
- **Settings** shows current version, channel, last checked, auto-check toggle, and a manual
  button. Keep the version string copyable for support.

### Defer / restart

- `Later` hides the banner and stores `remind_after = now + 24h` (or `skipped_version` if the user
  chooses "Skip this version"). A skipped version is not offered again until a newer one appears;
  a `critical`/`minimum_version` update ignores the skip.
- After download, the banner becomes "Restart to update" with `Restart now` / `Later`. Do not
  force a restart while the user is editing or a modal is open. On macOS, call
  `rune_mac::busy(true)` while a write/import is in flight so Rune's installer does not swap under
  it (`crates/rune-mac/src/lib.rs:110-126`); call `busy(false)` when idle.
- Restart by relaunching the installed bundle/app, not by `std::process::exit` alone. On macOS,
  `open -n` the bundle (or let the installer do it); on Linux, `exec` the new AppImage; on
  Windows, let the installer's "restart app" flag do it. Preserve arguments where it matters
  (Rune's installer already preserves running instances' exact arguments,
  `scripts/mac-app.md:11-13`).
- The app should record `last_good_version` after the first successful frame/DB open. If the app
  starts and crashes before that marker, the next launch can show "The last update didn't start
  correctly — reinstall the previous version?" and point at the retained old bundle/installer.

### Progress

- Show bytes downloaded / total and a cancel button. Use the manifest `size` for the denominator;
  if `Content-Length` disagrees, trust the manifest and fail at the end.
- Separate phases in the label: "Downloading…", "Verifying…", "Installing…", "Restarting…".
  Signature verification is usually fast; do not show a fake indeterminate spinner for it.
- Keep progress updates coarse (10/s) and let the UI rest between them. Rune redraws only when
  state changes (`crates/rune/README.md:683-686`).

### Offline / failure

- Automatic checks fail silently: log to `AppDirs::logs()`, schedule a backoff (1 h, 6 h, 24 h),
  and never show a modal. A user who is offline should see no difference.
- Manual checks show a short, actionable message: "Couldn't reach the update server. Check your
  connection and try again." Do not include raw HTTP bodies or URLs with tokens.
- Download failures keep the old version and delete `.part`; offer "Retry" in the banner. Verify
  failures are security events: delete the artifact, log the reason, and do not retry the same
  URL automatically; a new manifest check is required.
- Install failures: macOS rolls back automatically (Rune protocol); Windows installers are
  expected to roll back or leave the previous install, so verify that behavior for the chosen
  NSIS/MSI script; Linux keeps `.old`. Report the retained backup path in the log, not in a scary
  modal.

## 8. App-store constraints

### Mac App Store

Apple's guidelines are explicit for Mac App Store apps:

- **2.4.5(i):** must be appropriately sandboxed and follow macOS file-system rules.
- **2.4.5(ii):** must be packaged/submitted with Xcode technologies; no third-party installers;
  must be a self-contained, single app installation bundle and cannot install code or resources
  in shared locations.
- **2.4.5(iv):** may not download or install standalone apps, kexts, additional code, or
  resources to add functionality or significantly change the app from what was reviewed.
- **2.4.5(vii):** "They must use the Mac App Store to distribute updates; other update
  mechanisms are not allowed."
- **2.5.2:** apps should be self-contained in their bundles and may not download, install, or
  execute code that introduces or changes features.

Source: `https://developer.apple.com/app-store/review/guidelines/` (section 2.4.5 and 2.5.2).

Consequences:

- A Mac App Store build **must not** include the todiist updater. Build two artifacts from the
  same source: `MAS` (sandboxed, no updater, Store updates) and `direct` (Developer ID,
  notarized, self-updating). Gate the updater behind a Cargo feature or a runtime check of the
  receipt/bundle path.
- Rune's `mac-app` installer writes to `~/Applications`, spawns a helper, and replaces the bundle
  — incompatible with the MAS sandbox and the "no third-party installers" rule. Do not ship it in
  the MAS build.
- If todiist is direct-download only, none of this applies; the direct build is the one with the
  updater.

### Microsoft Store / MSIX

- A Store-installed MSIX is updated by the Microsoft Store; the Store checks periodically and
  installs according to Store/device settings
  (`https://support.microsoft.com/en-us/accounts-billing/get-updates-for-apps-and-games-in-microsoft-store`).
  An app cannot replace a Store-installed package itself.
- A sideloaded MSIX can auto-update through an `.appinstaller` file: `UpdateSettings` supports
  `OnLaunch`, `HoursBetweenUpdateChecks` (default 24), `ShowPrompt`, `UpdateBlocksActivation`,
  `AutomaticBackgroundTask` (every 8 h), and `ForceUpdateFromAnyVersion`
  (`https://learn.microsoft.com/en-us/windows/msix/app-installer/update-settings`). This is a
  packaging-channel update, not a custom in-app downloader.
- MSI/NSIS installs are not Store-managed; a self-updater is allowed and normal. Sign the
  installer and the exe.

### Linux

- **Flatpak:** `flatpak update` is the update mechanism; the system/portal owns installation.
  An app should not replace its own Flatpak files.
- **Snap:** snapd refreshes snaps; the app should not replace itself.
- **AppImage:** self-update is expected and supported; AppImageUpdate is the reference.
- **`.deb`/`.rpm`:** apt/dnf/dpkg/rpm own the files; use the distro repo. In-app elevation is
  possible but poor UX and fragile across distros.

### Rune's store gap

Rune has no sandbox/entitlement packaging, no MAS `.pkg` pipeline, no MSIX manifest, and no
Flatpak/Snap manifest. The current realistic distribution is: direct-download macOS `.app`,
Windows NSIS/MSI, Linux AppImage, plus a `.deb` for apt users. Store channels are a separate
packaging project, not an updater feature.

## 9. Concrete recommendation for Todiist Native

### Architecture

Add a `src/update.rs` module (or a small `todiist-update` crate) with these seams:

```text
manifest.rs   serde types, schema validation, target selection, semver/rollout
client.rs     ureq GET, timeout, ETag, user-agent; worker thread
verify.rs     size, sha256, minisign, signed version, platform sanity
install/      macos.rs, windows.rs, linux.rs; one trait Installer
state.rs      UpdateState in app State; Prefs keys; last_good_version
ui.rs         banner, progress, restart prompt, settings section
```

Do not put network or file I/O in `view`. The worker thread does the blocking work and calls
`AppHandle::update` with a small enum; `view` renders the state.

### Feed and hosting

- Publish `stable/latest.json` and immutable per-version artifacts on GitHub Releases, Cloudflare
  R2, or S3+CDN. Use a custom domain (`releases.todiist.app`) so the feed URL is stable if the
  host changes.
- Cache `latest.json` for 5 minutes at the CDN; artifacts are immutable and cacheable forever.
- Keep the previous release's manifest and artifacts online for rollback.
- Sign artifacts with minisign in CI; keep the private key in a CI secret/HSM, never in the repo.
  Embed only the public key in the app.

### Versioning

- `Cargo.toml` `version` is the source of truth (`env!("CARGO_PKG_VERSION")`).
- macOS: set `CFBundleShortVersionString` to that version and `CFBundleVersion` to a monotonic
  integer (for example `major * 10000 + minor * 100 + patch`, or a CI build counter). Patch
  Rune's hard-coded `0.0.1` in the staging step (`scripts/mac_app_install.py:127-131`) or add a
  `--version` flag upstream.
- Windows: MSI `ProductVersion` uses the three-part version; NSIS `VIProductVersion` uses four
  parts (`1.4.0.0`).
- Linux: the AppImage filename and `.desktop` `X-AppImage-Version` use the same version.

### Platform installers

- **macOS (primary):** CI builds the release binary, stages a `.app` with `scripts/mac-app`
  semantics (or a small Rust bundler), signs with Developer ID, notarizes, staples, and zips with
  `ditto -c -k --sequesterRsrc --keepParent`. The app downloads the zip, verifies, and hands it
  to a **Rust installer helper** that implements Rune's protocol: `flock`, stage, swap, launch
  with `RUNE_READY_DIR`, wait 15 s, rollback. This preserves Rune's best-in-class macOS update
  behavior. If you need an MVP before the helper exists, use `self_update` bundle mode +
  `restart`, but add the `last_good_version` health check and keep the old bundle; accept that a
  launch failure will not auto-rollback.
- **Windows:** CI builds an NSIS installer (recommended over MSI for a per-user install and a
  simple "close, replace, relaunch" flow) or an MSI via `cargo-dist`/`cargo-wix`. Sign both the
  installer and the exe. The app downloads, verifies, runs `setup.exe /S` or
  `msiexec /i ... /qn`, exits, and lets the installer relaunch. If you ship a portable zip
  instead, `self-replace` is acceptable, but you lose Start Menu/uninstaller integration.
- **Linux:** CI builds an AppImage with `linuxdeploy`/`appimagetool` (Rune has no bundler, so this
  is a custom step). Sign the AppImage with minisign. The app downloads, verifies, renames the
  old file to `.old`, writes the new one, `chmod +x`, and `exec`s it. Also publish a `.deb` for
  apt users; that build does not self-update.

### UX defaults

- Check 30 s after `on_ready`, then every 24 h; manual check in Settings.
- Banner only; modal only for `minimum_version`/`critical`.
- `Later` = 24 h; `Skip this version` = until the next version; critical updates ignore skip.
- Show progress and a cancel button; verify silently; restart prompt after download.
- Offline = silent + backoff; manual check shows a concise error.
- Settings: current version, channel, auto-check, last checked, "Check for Updates…".

### Phasing

1. **Phase 1 (MVP):** static feed + minisign + macOS direct build + Windows NSIS + Linux
   AppImage; banner, manual check, 24 h timer; no delta updates, no channels.
2. **Phase 2:** staged rollout (`rollout.percentage`), `minimum_version`/critical updates,
   `last_good_version` rollback, settings channel picker.
3. **Phase 3:** delta updates (zsync for AppImage, Sparkle-style delta for macOS if needed),
   MSIX/Store packaging, `.deb` repo.

### What not to do

- Do not use Sparkle: Rune has no Xcode project, no `CFBundleVersion`, and Sparkle's framework
  embedding is a Cocoa build concern.
- Do not use the Tauri updater crate: it needs `tauri::AppHandle` and Tauri's bundle metadata.
- Do not use `cargo-dist`'s updater as the in-app updater: it is a standalone shell/PowerShell
  tool, experimental, and installs into a cargo bin layout.
- Do not use `update-informer` alone: it only tells you a version exists.
- Do not replace a macOS bundle's executable in place or a Windows Program Files exe while it is
  running; replace the whole bundle via the installer, or use the platform installer.
- Do not ship the Python `scripts/mac-app` as the production updater. Port the protocol to Rust
  or bundle a signed helper; `python3` is not guaranteed on a user's Mac.

## 10. Risks and open questions

- **Rune's `mac-app` protocol is a dev script, not a stable API.** Its doc says it serves remote
  updaters (`scripts/mac-app.md:13-15`), but it is Python and lives outside the `rune` crate. A
  Rust port is a maintenance cost; pin the protocol (lock name, staging name, ready receipt,
  15 s timeout) and add regression tests with fake bundles, as Rune does
  (`scripts/mac_app_install_tests.py`).
- **Rune's macOS version metadata is wrong for updates.** `CFBundleShortVersionString` is
  hard-coded `0.0.1` and `CFBundleVersion` is absent (`scripts/mac_app_install.py:127-131`).
  Fixing this in CI is mandatory before any version comparison works.
- **Notarization is not in Rune's installer.** CI must add `notarytool`/`stapler`; a signed but
  un-notarized app will be blocked by Gatekeeper on first launch for many users.
- **Windows per-user vs per-machine.** An NSIS per-user install in `%LOCALAPPDATA%` avoids UAC
  and is the easiest self-update path. A per-machine MSI in `Program Files` needs elevation and
  Restart Manager/installer cooperation. Choose one and document it.
- **Linux AppImage portability.** Rune's GPU stack (wgpu/Vulkan) and font stack must work on the
  target distros; AppImage bundling of graphics drivers is not possible, so test on a clean VM.
- **Store builds.** If a Mac App Store build is ever required, the updater must be compiled out
  and the app sandboxed; Rune has no sandbox packaging today. Treat that as a separate project.
- **Rune's macOS swap has no fallback.** `mac-app.md:34-36` says there is no remove-then-rename
  fallback; the swap assumes `renamex_np(RENAME_SWAP)` works. APFS does; a non-APFS volume may
  not. If todiist can be installed outside APFS, add the two-rename fallback Tauri uses
  (`replace_bundle`) rather than failing the update.
- **App Translocation / read-only installs.** An app launched from a quarantined DMG or a
  read-only mount cannot replace itself in place; `self_update` detects this as
  `Error::AppTranslocated` (`https://docs.rs/self_update/latest/self_update/`). Detect it and
  tell the user to move todiist to `~/Applications` (or `/Applications`) before updating.
- **Feed compromise.** A compromised feed can serve any signed artifact for a version the
  attacker chooses. Keep the minisign private key offline/HSM, use short-lived CI credentials,
  and publish signed version metadata so a feed cannot pair a new version with an old artifact.

## Sources

### Rune (pinned `d03349e25189ce1edc8c26ada6bf6d4aac72c826`)

- `README.md:3` — Rune targets macOS, Windows, Linux and the web.
- `crates/rune/README.md:610` — "Rune doesn't bundle apps"; the app declares its own
  `Info.plist` for URL schemes.
- `crates/rune/README.md:666-670` — defer network/indexing to `on_ready`; `AppHandle::update`.
- `crates/rune/README.md:672-677` — `RUNE_READY_DIR` readiness receipt format.
- `crates/rune/README.md:683-686` — `wake_after` and idle redraw behavior.
- `crates/rune/README.md:791-815` — `scripts/mac-app` usage, `--bundle`, `MAC_APP_SIGN`.
- `crates/rune/README.md:1927-1931` — microphone entitlements; sandboxed-app note.
- `crates/rune/src/app.rs:641-656` — `AppHandle::update` / `update_if` from any thread.
- `crates/rune/src/dirs.rs:10-16` — config/data/cache/state/logs per platform.
- `crates/rune/src/prefs.rs:1-18` — atomic JSON prefs.
- `crates/rune/src/image/from_url.rs:17-23` — Rune has no native HTTP client.
- `crates/rune/src/platform/ready_signal.rs:1-7`, `:24-46`, `:66-82` — receipt write, bundle id,
  JSON shape, atomic temp rename.
- `crates/rune-mac/src/lib.rs:110-126` — `busy(true/false)` marker for the macOS installer.
- `scripts/mac-app:1-6` — the installer is a Python 3 script.
- `scripts/mac-app.md:3-23` — stage/sign/quit/swap/launch/ready/rollback; `--bundle`;
  "These options also serve remote updaters".
- `scripts/mac-app.md:25-46` — shared install protocol: `flock`, sibling staging,
  `renamex_np(RENAME_SWAP)`, cleanup, retained backup.
- `scripts/mac_app_install.py:127-143` — hard-coded `CFBundleShortVersionString="0.0.1"`, no
  `CFBundleVersion`, `codesign` only.
- `scripts/mac_app_install.py:171-175` — installs to `~/Applications/NAME.app`; readiness dir
  under `~/.local/state/rune/ready`.
- `scripts/mac_app_bundle.py:34-45`, `:47-66`, `:68-82` — lock, swap, restore, replace protocol.
- `scripts/mac_app_install_tests.py` — fake-bundle regression tests for the protocol.

### Crates and tools

- `self_update` 1.3.3 docs (27 Oct 2026): <https://docs.rs/self_update/latest/self_update/> —
  backends, macOS bundle installs, checksums, zipsign signatures, verify hooks, restart,
  `UpdateCheckGuard`, interactive-default warning, no privilege escalation, no signing.
- `self_update` manifest backend spec:
  <https://github.com/jaemk/self_update/blob/master/specs/ref-manifest-backend.md> — `schema:1`,
  `releases[]`, `assets[]`, `digest`, relative URL resolution.
- `update-informer` 1.3.0 docs (18 Oct 2026): <https://docs.rs/update-informer/latest/update_informer/>
  — registries, 24 h interval, first-check delay, caching, custom registry/client, no installer.
- `self-replace` 1.5.1 docs (26 Oct 2026): <https://docs.rs/self-replace/latest/self_replace/> —
  Unix rename, Windows rename/copy/delete-on-close hack, temp-file limitations.
- `cargo-dist` book: <https://axodotdev.github.io/cargo-dist/book/> — installers, CI, MSI.
  - Supported installers: <https://axodotdev.github.io/cargo-dist/book/installers/index.html> —
    shell, PowerShell, npm, Homebrew, MSI; there is no macOS app/dmg, deb, or AppImage installer
    (macOS app/dmg and Flatpak are listed as future requests).
  - MSI: <https://axodotdev.github.io/cargo-dist/book/installers/msi.html> — WiX v3, major
    upgrade behavior, GUIDs.
  - Self-updater: <https://axodotdev.github.io/cargo-dist/book/installers/updater.html> —
    `install-updater = true`, experimental, standalone `yourpackage-update` for shell/PowerShell.
  - Windows signing: <https://axodotdev.github.io/cargo-dist/book/supplychain-security/signing/windows.html>
    — SSL.com eSigner / Azure Artifact Signing, HSM-backed certs, SmartScreen.
- Tauri v2 updater docs: <https://v2.tauri.app/plugin/updater/> — supported platforms, signing,
  static/dynamic JSON, required keys, `installMode`, HTTPS enforcement, restart behavior.
- Tauri updater source:
  <https://github.com/tauri-apps/plugins-workspace/blob/v2/plugins/updater/src/updater.rs> —
  `minisign_verify`, `verify_signature`, `verify_signed_version`, macOS bundle swap,
  Windows installer spawn/exit, Linux AppImage rename and `.deb` `dpkg -i` via
  pkexec/sudo, HTTPS warning on artifact download.
- `minisign-verify` (crate used by Tauri): <https://docs.rs/minisign-verify>.
- Sparkle docs: <https://sparkle-project.org/documentation/> — EdDSA keys, HTTPS, Developer ID,
  `CFBundleVersion`, 24 h checks, second-launch default, signed feeds, key rotation.
- Sparkle publishing: <https://sparkle-project.org/documentation/publishing/> — appcast XML,
  `sparkle:edSignature`, `sparkle:criticalUpdate`, `sparkle:minimumSystemVersion`,
  `sparkle:minimumAutoupdateVersion`, channels, phased rollout.

### Apple

- Notarizing macOS software before distribution:
  <https://developer.apple.com/documentation/security/notarizing-macos-software-before-distribution>
  — Developer ID, hardened runtime, secure timestamp, ticket, Gatekeeper.
- Customizing the notarization workflow:
  <https://developer.apple.com/documentation/security/customizing-the-notarization-workflow> —
  `notarytool submit --wait`, `stapler staple`, zip/dmg handling, ticket stapling.
- App Review Guidelines: <https://developer.apple.com/app-store/review/guidelines/> — 2.4.5(i),
  (ii), (iv), (vii); 2.5.2.

### Microsoft

- MSIX App Installer update settings:
  <https://learn.microsoft.com/en-us/windows/msix/app-installer/update-settings> — `OnLaunch`,
  `HoursBetweenUpdateChecks` (default 24), `ShowPrompt`, `UpdateBlocksActivation`,
  `AutomaticBackgroundTask` (8 h), `ForceUpdateFromAnyVersion`.
- MSIX App Installer overview:
  <https://learn.microsoft.com/en-us/windows/msix/app-installer/app-installer-file-overview> —
  update the `.appinstaller` file to push a new version.
- MSIX auto-update and repair:
  <https://learn.microsoft.com/en-us/windows/msix/app-installer/auto-update-and-repair--overview> —
  non-Store distribution update settings.
- Windows Installer major upgrades:
  <https://learn.microsoft.com/en-us/windows/win32/msi/major-upgrades> — ProductCode/UpgradeCode,
  first three ProductVersion fields, per-user/per-machine context.
- Restart Manager:
  <https://learn.microsoft.com/en-us/windows/win32/rstmgr/restart-manager-portal> — files in use,
  installer shuts down/restarts applications.
- Using Windows Installer with Restart Manager:
  <https://learn.microsoft.com/en-us/windows/win32/msi/using-windows-installer-with-restart-manager> —
  `MsiRMFilesInUse` / FilesInUse dialogs.
- Microsoft Store automatic app updates:
  <https://support.microsoft.com/en-us/accounts-billing/get-updates-for-apps-and-games-in-microsoft-store>
  — Store updates apps automatically, subject to Store settings.

### Linux

- AppImage, "Making AppImages updateable":
  <https://docs.appimage.org/packaging-guide/optional/updates.html> — update information,
  AppImageUpdate/zsync, `.zs-old` backup, golden rules (consent, first launch, usable during
  update, channels).
- AppImage, "Signing AppImages":
  <https://docs.appimage.org/packaging-guide/optional/signatures.html> — embedded GPG signature,
  external `validate` tool.
- Flatpak command reference: <https://docs.flatpak.org/en/latest/flatpak-command-reference.html> —
  `flatpak update`; Flatpak owns installation/update.
- Snap refresh awareness: <https://snapcraft.io/docs/refresh-awareness> — snapd refresh behavior
  (redirects to Canonical's Snap docs).
