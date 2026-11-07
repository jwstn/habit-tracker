#!/usr/bin/env bash
# Render packaging/Packager.toml into a cargo-packager config with the version
# from Cargo.toml, the target triple and the formats for the current OS.
#
# Usage:
#   scripts/render-packager-config.sh \
#     --target x86_64-unknown-linux-gnu \
#     --formats deb,appimage \
#     --output packager.generated.toml
#
# The output file is intentionally written to the repository root by default.
# cargo-packager resolves relative paths from the config file's directory, and
# the template uses repo-root-relative paths (target/, packaging/, dist/).
set -euo pipefail

target=""
formats=""
output="packager.generated.toml"
bin_name="todoist-native"
version=""

usage() {
  sed -n '2,12p' "$0" | sed 's/^# \{0,1\}//'
}

while [[ $# -gt 0 ]]; do
  case "$1" in
    --target) target="${2:?--target needs a value}"; shift 2 ;;
    --formats) formats="${2:?--formats needs a value}"; shift 2 ;;
    --output) output="${2:?--output needs a value}"; shift 2 ;;
    --bin-name) bin_name="${2:?--bin-name needs a value}"; shift 2 ;;
    --version) version="${2:?--version needs a value}"; shift 2 ;;
    -h|--help) usage; exit 0 ;;
    *) echo "error: unknown argument: $1" >&2; usage >&2; exit 2 ;;
  esac
done

if [[ -z "$formats" ]]; then
  case "$(uname -s)" in
    Darwin) formats="app,dmg" ;;
    Linux) formats="deb,appimage" ;;
    MINGW*|MSYS*|CYGWIN*) formats="nsis" ;;
    *) echo "error: cannot infer formats for $(uname -s); pass --formats" >&2; exit 2 ;;
  esac
fi

if [[ -z "$version" ]]; then
  version="$(scripts/resolve-version.sh)"
fi

if [[ -n "$target" ]]; then
  binaries_dir="target/${target}/release"
else
  if command -v rustc >/dev/null 2>&1; then
    target="$(rustc -vV | awk '/^host:/ { print $2 }')"
  else
    case "$(uname -s)-$(uname -m)" in
      Darwin-arm64) target="aarch64-apple-darwin" ;;
      Darwin-x86_64) target="x86_64-apple-darwin" ;;
      Linux-x86_64) target="x86_64-unknown-linux-gnu" ;;
      Linux-aarch64) target="aarch64-unknown-linux-gnu" ;;
      MINGW*|MSYS*|CYGWIN*) target="x86_64-pc-windows-msvc" ;;
      *) echo "error: cannot infer a target triple; pass --target" >&2; exit 2 ;;
    esac
  fi
  binaries_dir="target/release"
fi

# Turn "deb,appimage" into `"deb", "appimage"`.
toml_formats=""
IFS=',' read -r -a format_array <<< "$formats"
for format in "${format_array[@]}"; do
  format="$(printf '%s' "$format" | tr -d '[:space:]')"
  [[ -n "$format" ]] || continue
  if [[ -n "$toml_formats" ]]; then
    toml_formats+=", "
  fi
  toml_formats+="\"${format}\""
done

if [[ -z "$toml_formats" ]]; then
  echo "error: --formats produced an empty list" >&2
  exit 2
fi

template="packaging/Packager.toml"
if [[ ! -f "$template" ]]; then
  echo "error: $template not found; run this script from the repository root" >&2
  exit 1
fi

VERSION="$version" \
TARGET="$target" \
BINARIES_DIR="$binaries_dir" \
BIN_NAME="$bin_name" \
FORMATS="$toml_formats" \
TEMPLATE="$template" \
OUTPUT="$output" \
python3 - <<'PY'
import os
import re
from pathlib import Path

template = Path(os.environ["TEMPLATE"]).read_text(encoding="utf-8")
# `formats` is a list, so replace the whole line rather than one token.
template = template.replace(
    'formats = ["@FORMATS@"]', f'formats = [{os.environ["FORMATS"]}]'
)
# Only the real setting line, not the comment that mentions it.
template = re.sub(r"(?m)^enabled = false$", "enabled = true", template)
replacements = {
    "@VERSION@": os.environ["VERSION"],
    "@TARGET@": os.environ["TARGET"],
    "@BINARIES_DIR@": os.environ["BINARIES_DIR"],
    "@BIN_NAME@": os.environ["BIN_NAME"],
}
for needle, value in replacements.items():
    template = template.replace(needle, value)

output = Path(os.environ["OUTPUT"])
output.parent.mkdir(parents=True, exist_ok=True)
output.write_text(template, encoding="utf-8")
print(f"wrote {output} (version {os.environ['VERSION']}, formats [{os.environ['FORMATS']}])")
PY
