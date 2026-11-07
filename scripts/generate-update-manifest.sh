#!/usr/bin/env bash
# Generate the todiist Native update feed (`update.json`) from built artifacts.
#
# Usage:
#   scripts/generate-update-manifest.sh \
#     --version 0.1.0 \
#     --url-base https://github.com/OWNER/todiist-native/releases/download/v0.1.0 \
#     --public-key minisign.pub \
#     --artifact macos-aarch64=artifacts/todiist-native-0.1.0-macos-aarch64.app.zip \
#     --artifact windows-x86_64=artifacts/todiist-native-0.1.0-windows-x86_64-setup.exe \
#     --artifact linux-x86_64=artifacts/todiist-native-0.1.0-linux-x86_64.AppImage \
#     --output artifacts/update.json
#
# A detached minisign signature is required for every artifact. It is read from
# <artifact>.minisig, or from an explicit --signature TARGET=PATH. Generation
# fails if a signature is missing, because the client requires a signature on
# the selected artifact for every platform.
#
# The JSON implementation lives in scripts/generate_update_manifest.py.
set -euo pipefail

script_dir="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)"
exec python3 "$script_dir/generate_update_manifest.py" "$@"
