#!/usr/bin/env bash
# Collect cargo-packager / cargo-generate-rpm outputs into release artifact
# names. Run after packaging.
#
# Usage:
#   scripts/collect-artifacts.sh \
#     --dist dist --out artifacts \
#     --version 0.1.0 --os linux --arch x86_64
#
# Naming scheme:
#   todoist-native-<version>-<os>-<arch>.<ext>
# Linux .deb uses the Debian architecture name (amd64/arm64); the AppImage and
# RPM use the Rust/target architecture name (x86_64/aarch64).
set -euo pipefail

dist="dist"
out="artifacts"
version=""
os_name=""
arch=""

usage() {
  awk 'NR > 1 && /^#/ { sub(/^# ?/, ""); print; next } NR > 1 { exit }' "$0"
}

while [[ $# -gt 0 ]]; do
  case "$1" in
    --dist) dist="${2:?--dist needs a value}"; shift 2 ;;
    --out) out="${2:?--out needs a value}"; shift 2 ;;
    --version) version="${2:?--version needs a value}"; shift 2 ;;
    --os) os_name="${2:?--os needs a value}"; shift 2 ;;
    --arch) arch="${2:?--arch needs a value}"; shift 2 ;;
    -h|--help) usage; exit 0 ;;
    *) echo "error: unknown argument: $1" >&2; usage >&2; exit 2 ;;
  esac
done

if [[ -z "$version" || -z "$os_name" || -z "$arch" ]]; then
  echo "error: --version, --os and --arch are required" >&2
  usage >&2
  exit 2
fi
if [[ ! -d "$dist" ]]; then
  echo "error: dist directory not found: $dist" >&2
  exit 1
fi

mkdir -p "$out"

shopt -s nullglob

copy_single() {
  local pattern="$1"
  local dest="$2"
  local -a matches=( $dist/$pattern )
  if [[ ${#matches[@]} -ne 1 ]]; then
    echo "error: expected exactly one match for '$dist/$pattern', found ${#matches[@]}" >&2
    printf '  %s\n' "${matches[@]}" >&2
    return 1
  fi
  cp -f "${matches[0]}" "$out/$dest"
  printf '  %s -> %s\n' "${matches[0]}" "$out/$dest"
}

copy_optional() {
  local pattern="$1"
  local dest="$2"
  local -a matches=( $dist/$pattern )
  if [[ ${#matches[@]} -eq 0 ]]; then
    return 0
  fi
  if [[ ${#matches[@]} -ne 1 ]]; then
    echo "error: expected at most one match for '$dist/$pattern', found ${#matches[@]}" >&2
    return 1
  fi
  cp -f "${matches[0]}" "$out/$dest"
  printf '  %s -> %s\n' "${matches[0]}" "$out/$dest"
}

case "$os_name" in
  macos)
    app="$dist/todoist.app"
    if [[ ! -d "$app" ]]; then
      echo "error: macOS app bundle not found: $app" >&2
      exit 1
    fi
    app_zip="$out/todoist-native-${version}-macos-${arch}.app.zip"
    if command -v ditto >/dev/null 2>&1; then
      ditto -c -k --sequesterRsrc --keepParent "$app" "$app_zip"
    else
      out_abs="$(cd "$out" && pwd)"
      (cd "$dist" && zip -qry "$out_abs/todoist-native-${version}-macos-${arch}.app.zip" "todoist.app")
    fi
    printf '  %s -> %s\n' "$app" "$app_zip"
    copy_single "todoist_${version}_*.dmg" "todoist-native-${version}-macos-${arch}.dmg"
    ;;
  windows)
    copy_single "*-setup.exe" "todoist-native-${version}-windows-${arch}-setup.exe"
    ;;
  linux)
    case "$arch" in
      x86_64) deb_arch="amd64" ;;
      aarch64) deb_arch="arm64" ;;
      *) deb_arch="$arch" ;;
    esac
    copy_single "*.deb" "todoist-native-${version}-linux-${deb_arch}.deb"
    copy_single "*.AppImage" "todoist-native-${version}-linux-${arch}.AppImage"
    copy_single "*.rpm" "todoist-native-${version}-linux-${arch}.rpm"
    ;;
  *)
    echo "error: unsupported --os '$os_name' (expected macos, windows or linux)" >&2
    exit 2
    ;;
esac

echo "collected artifacts in $out:"
for file in "$out"/*; do
  [[ -f "$file" ]] && printf '  %s\n' "$(basename "$file")"
done | sort
