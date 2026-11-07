# Packaging assets and configuration

| File | Purpose |
| --- | --- |
| `Packager.toml` | cargo-packager template; render it with `scripts/render-packager-config.sh` |
| `generate-rpm.toml` | cargo-generate-rpm metadata passed with `--metadata-overwrite` |
| `com.todoist.native.desktop` | static `.desktop` file for the RPM |
| `com.todoist.native.desktop.hbs` | Handlebars template used by cargo-packager for the `.deb`/AppImage |
| `com.todoist.native.metainfo.xml` | AppStream metainfo for `.deb`, `.rpm`, and AppImage |
| `update.json.template` | illustrative manifest shape; the generator is authoritative |
| `APPIMAGE.md` | AppImage staging and verification notes |
| `assets/icon.png` | placeholder 1024x1024 master |
| `assets/icons/*.png` | placeholder hicolor sizes |
| `assets/icon.ico` | placeholder Windows installer icon |

## Signing

Every release artifact (macOS `.app.zip`/`.dmg`, Windows NSIS `.exe`, Linux
`.AppImage`/`.deb`/`.rpm`) gets a detached minisign signature for the updater.
Apple code signing/notarization and Windows Authenticode signing are separate,
optional steps handled by the release workflow when their secrets are present.

## Before a public release

Replace the placeholders:

- `https://github.com/OWNER/todoist-native` in `Packager.toml`,
  `generate-rpm.toml`, and `com.todoist.native.metainfo.xml`.
- Replace the generated placeholder icon in `assets/` with the real 1024x1024
  master. Regenerate `assets/icons/<size>x<size>.png` and `assets/icon.ico` from
  it.
- Update the AppStream `<release version="0.1.0" date="2026-11-07"/>` entry so
  the metainfo lists the current release.

The shipped binary is `todoist-native`, and the Linux desktop file installs as
`todoist-native.desktop` with `Exec=todoist-native` and `Icon=todoist-native`.
`StartupWMClass=com.todoist.native` is the functional link to Rune's
`set_app_id`. Keep the `.desktop` files, the metainfo `<binary>`, and the RPM
assets together if the binary is renamed again.
