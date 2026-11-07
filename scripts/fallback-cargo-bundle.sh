#!/usr/bin/env bash
# Optional cargo-bundle fallback for environments where cargo-packager cannot
# produce a bundle. This is not the primary path; the release workflow uses
# cargo-packager (0.11.8) and cargo-generate-rpm (0.21.1).
#
# cargo-bundle reads [package.metadata.bundle] from Cargo.toml, which this
# workstream intentionally does not edit. This script builds a temporary copy of
# the manifest with that metadata appended, symlinks the existing target/
# directory, and runs cargo-bundle with --binary-path so nothing is rebuilt.
#
# Usage:
#   scripts/fallback-cargo-bundle.sh --format osx|deb|rpm \
#     --target x86_64-unknown-linux-gnu --out-dir dist
#
# Requires: cargo-bundle 0.12.0 in PATH.
set -euo pipefail

format=""
target=""
out_dir="dist"
version=""

usage() {
  awk 'NR > 1 && /^#/ { sub(/^# ?/, ""); print; next } NR > 1 { exit }' "$0"
}

while [[ $# -gt 0 ]]; do
  case "$1" in
    --format) format="${2:?--format needs a value}"; shift 2 ;;
    --target) target="${2:?--target needs a value}"; shift 2 ;;
    --out-dir) out_dir="${2:?--out-dir needs a value}"; shift 2 ;;
    --version) version="${2:?--version needs a value}"; shift 2 ;;
    -h|--help) usage; exit 0 ;;
    *) echo "error: unknown argument: $1" >&2; usage >&2; exit 2 ;;
  esac
done

case "$format" in
  osx|deb|rpm) ;;
  *) echo "error: --format must be osx, deb or rpm" >&2; exit 2 ;;
esac
if [[ -z "$target" ]]; then
  echo "error: --target is required (e.g. aarch64-apple-darwin)" >&2
  exit 2
fi
if ! command -v cargo-bundle >/dev/null 2>&1; then
  echo "error: cargo-bundle is not installed (cargo install cargo-bundle --version 0.12.0 --locked)" >&2
  exit 1
fi

if [[ -z "$version" ]]; then
  version="$(scripts/resolve-version.sh)"
fi

bin="target/$target/release/todoist-native"
if [[ ! -f "$bin" ]]; then
  echo "error: prebuilt binary not found: $bin" >&2
  exit 1
fi

tmp="$(mktemp -d)"
trap 'rm -rf "$tmp"' EXIT

cp Cargo.toml "$tmp/Cargo.toml"
cp Cargo.lock "$tmp/Cargo.lock" 2>/dev/null || true
cp -R src "$tmp/src"
cp -R packaging "$tmp/packaging"
ln -s "$(pwd)/target" "$tmp/target"

cat >> "$tmp/Cargo.toml" <<'EOF'

[package.metadata.bundle]
name = "todoist"
identifier = "com.todoist.native"
version = "__VERSION__"
icon = ["packaging/assets/icon.png"]
short_description = "A local-first habit and todo tracker"
long_description = "todoist Native is a local-first habit and todo tracker with a native desktop UI."
copyright = "Copyright (c) 2026 todoist contributors"
category = "Utility"
deb_depends = ["libxkbcommon0", "libxkbcommon-x11-0", "libwayland-client0", "libvulkan1"]

[package.metadata.bundle.osx]
minimum_system_version = "13.0"

[package.metadata.bundle.linux]
startup_wm_class = "com.todoist.native"
EOF

python3 - "$tmp/Cargo.toml" "$version" <<'PY'
import sys
from pathlib import Path
path = Path(sys.argv[1])
path.write_text(path.read_text().replace("__VERSION__", sys.argv[2]))
PY

mkdir -p "$out_dir"
(
  cd "$tmp"
  CARGO_BUNDLE_SKIP_BUILD=1 cargo bundle \
    --release \
    --target "$target" \
    --format "$format" \
    --binary-path "$(pwd)/$bin"
)

# cargo-bundle writes under target/<triple>/release/bundle/<format>/.
bundle_root="target/$target/release/bundle"
case "$format" in
  osx)
    src="$bundle_root/osx/todoist.app"
    dest="$out_dir/todoist.app"
    ;;
  deb)
    src="$(find "$bundle_root/deb" -maxdepth 1 -name '*.deb' -print -quit)"
    dest="$out_dir/todoist-native-${version}-fallback.deb"
    ;;
  rpm)
    src="$(find "$bundle_root/rpm" -maxdepth 1 -name '*.rpm' -print -quit)"
    dest="$out_dir/todoist-native-${version}-fallback.rpm"
    ;;
esac

if [[ -z "${src:-}" || ! -e "$src" ]]; then
  echo "error: cargo-bundle did not produce the expected $format output under $bundle_root" >&2
  find "$bundle_root" -maxdepth 3 -print >&2 2>/dev/null || true
  exit 1
fi

rm -rf "$dest"
cp -R "$src" "$dest"
echo "cargo-bundle fallback wrote $dest"
