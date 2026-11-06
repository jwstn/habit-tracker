#!/usr/bin/env bash
# Resolve the release version from a tag or Cargo.toml.
#
# Usage:
#   scripts/resolve-version.sh [TAG]
#
# Prints the version without a leading `v`. If TAG is empty or is not a
# semantic version, the version is read from the [package] table in Cargo.toml.
set -euo pipefail

tag="${1:-}"
version="${tag#v}"

if [[ ! "$version" =~ ^[0-9]+\.[0-9]+\.[0-9]+ ]]; then
  version="$(
    awk '
      /^\[package\][[:space:]]*$/ { in_package = 1; next }
      /^\[/ { in_package = 0 }
      in_package && /^[[:space:]]*version[[:space:]]*=/ {
        line = $0
        sub(/^[^"]*"/, "", line)
        sub(/".*$/, "", line)
        print line
        exit
      }
    ' Cargo.toml
  )"
fi

if [[ ! "$version" =~ ^[0-9]+\.[0-9]+\.[0-9]+ ]]; then
  echo "error: could not resolve a version from '${tag}' or Cargo.toml" >&2
  exit 1
fi

if [[ -n "$tag" ]]; then
  cargo_version="$(
    awk '
      /^\[package\][[:space:]]*$/ { in_package = 1; next }
      /^\[/ { in_package = 0 }
      in_package && /^[[:space:]]*version[[:space:]]*=/ {
        line = $0
        sub(/^[^"]*"/, "", line)
        sub(/".*$/, "", line)
        print line
        exit
      }
    ' Cargo.toml
  )"
  if [[ "$version" != "$cargo_version" ]]; then
    echo "error: tag version '$version' does not match Cargo.toml version '$cargo_version'" >&2
    exit 1
  fi
fi

printf '%s\n' "$version"
