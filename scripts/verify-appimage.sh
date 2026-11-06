#!/usr/bin/env bash
# Verify a built AppImage:
#   1. extract it (no FUSE required),
#   2. require libwayland-client.so.0, libxkbcommon.so.0 and
#      libxkbcommon-x11.so.0 to be bundled,
#   3. require glibc / the dynamic loader NOT to be bundled,
#   4. run the headless --snap and --tree smoke test with
#      --appimage-extract-and-run.
#
# Usage:
#   scripts/verify-appimage.sh --appimage artifacts/Todiist.AppImage \
#     --out-dir artifacts/appimage-smoke
set -euo pipefail

appimage=""
out_dir="target/appimage-smoke"
binary_name="todiist-native"

usage() {
  awk 'NR > 1 && /^#/ { sub(/^# ?/, ""); print; next } NR > 1 { exit }' "$0"
}

while [[ $# -gt 0 ]]; do
  case "$1" in
    --appimage) appimage="${2:?--appimage needs a value}"; shift 2 ;;
    --out-dir) out_dir="${2:?--out-dir needs a value}"; shift 2 ;;
    --binary-name) binary_name="${2:?--binary-name needs a value}"; shift 2 ;;
    -h|--help) usage; exit 0 ;;
    *) echo "error: unknown argument: $1" >&2; usage >&2; exit 2 ;;
  esac
done

if [[ -z "$appimage" || ! -f "$appimage" ]]; then
  echo "error: AppImage not found: ${appimage:-<empty>}" >&2
  exit 1
fi

chmod +x "$appimage"
appimage_abs="$(cd "$(dirname "$appimage")" && pwd)/$(basename "$appimage")"
tmp="$(mktemp -d)"
trap 'rm -rf "$tmp"' EXIT
mkdir -p "$out_dir"

echo "extracting $appimage"
(
  cd "$tmp"
  "$appimage_abs" --appimage-extract >/dev/null 2>&1
)
root="$tmp/squashfs-root"
if [[ ! -d "$root" ]]; then
  echo "error: AppImage did not produce squashfs-root" >&2
  exit 1
fi

missing=0
for lib in libwayland-client.so.0 libxkbcommon.so.0 libxkbcommon-x11.so.0; do
  lib_path="$(find "$root" \( -type f -o -type l \) -name "$lib" -print -quit)"
  if [[ -z "$lib_path" || ! -e "$lib_path" ]]; then
    echo "error: AppImage does not bundle a usable $lib" >&2
    missing=1
  else
    echo "ok: bundled $lib (${lib_path#"$root"})"
  fi
done
if [[ "$missing" -ne 0 ]]; then
  exit 1
fi

for forbidden in 'libc.so.6' 'libpthread.so.0' 'libdl.so.2' 'libm.so.6' 'librt.so.1' 'libresolv.so.2' 'ld-linux*.so*'; do
  found="$(find "$root" \( -type f -o -type l \) -name "$forbidden" -print -quit)"
  if [[ -n "$found" ]]; then
    echo "error: AppImage bundles glibc component '$forbidden' at ${found#"$root"}" >&2
    exit 1
  fi
done
echo "ok: glibc and the dynamic loader are not bundled"

echo "running headless smoke test through the AppImage"
"$appimage" --appimage-extract-and-run --snap "$out_dir/smoke.png" --size 960x680 --scale 2
"$appimage" --appimage-extract-and-run --tree "$out_dir/tree.json"
test -s "$out_dir/smoke.png"
test -s "$out_dir/tree.json"
echo "ok: AppImage headless smoke test passed"
