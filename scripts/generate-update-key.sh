#!/usr/bin/env bash
# Create a minisign key pair for todiist Native release signing.
#
# Usage:
#   scripts/generate-update-key.sh [--out-dir DIR] [--ci] [--force]
#
#   --out-dir DIR  where to write minisign.key/minisign.pub (default: .minisign)
#   --ci           create an UNENCRYPTED secret key suitable for GitHub Actions
#                  (`minisign -G -W`); anyone with the file can sign releases
#   --force        overwrite an existing key pair
#
# The script prints base64-encoded values for the GitHub secrets:
#   MINISIGN_SECRET_KEY
#   MINISIGN_PUBLIC_KEY
#
# Keep the private key out of the repository. For a production release, prefer
# an offline/HSM-backed key and only put the CI key in GitHub's secret store.
set -euo pipefail

out_dir=".minisign"
ci=0
force=0

usage() {
  awk 'NR > 1 && /^#/ { sub(/^# ?/, ""); print; next } NR > 1 { exit }' "$0"
}

while [[ $# -gt 0 ]]; do
  case "$1" in
    --out-dir) out_dir="${2:?--out-dir needs a value}"; shift 2 ;;
    --ci) ci=1; shift ;;
    --force) force=1; shift ;;
    -h|--help) usage; exit 0 ;;
    *) echo "error: unknown argument: $1" >&2; usage >&2; exit 2 ;;
  esac
done

if ! command -v minisign >/dev/null 2>&1; then
  cat >&2 <<'EOF'
error: minisign is not installed.

Install it with one of:
  macOS:   brew install minisign
  Ubuntu:  sudo apt-get install minisign
  Fedora:  sudo dnf install minisign
  From source / prebuilt binaries:
           https://github.com/jedisct1/minisign/releases

The release workflow pins minisign 0.12.
EOF
  exit 1
fi

mkdir -p "$out_dir"
secret="$out_dir/minisign.key"
public="$out_dir/minisign.pub"

if [[ -e "$secret" || -e "$public" ]]; then
  if [[ "$force" -ne 1 ]]; then
    echo "error: $secret or $public already exists; pass --force to overwrite" >&2
    exit 1
  fi
  rm -f "$secret" "$public"
fi

if [[ "$ci" -eq 1 ]]; then
  echo "warning: creating an UNENCRYPTED minisign secret key for CI." >&2
  echo "         Store it only in GitHub Actions secrets; never commit it." >&2
  minisign -G -W -p "$public" -s "$secret"
else
  echo "Creating a password-protected minisign key pair."
  echo "You will be prompted for a password twice."
  minisign -G -p "$public" -s "$secret"
fi

chmod 600 "$secret"
chmod 644 "$public"

b64() {
  base64 < "$1" | tr -d '\n'
}

cat <<EOF

Created:
  secret key: $secret
  public key: $public

Public key:
$(cat "$public")

Bare public key for embedding in the app (the second line of minisign.pub):
$(tail -n 1 "$public")

GitHub Actions secrets (base64):
  MINISIGN_SECRET_KEY=$(b64 "$secret")
  MINISIGN_PUBLIC_KEY=$(b64 "$public")

Set them with:
  base64 < "$secret" | tr -d '\n' | gh secret set MINISIGN_SECRET_KEY
  base64 < "$public" | tr -d '\n' | gh secret set MINISIGN_PUBLIC_KEY

Back up the secret key somewhere safe. Losing it means you cannot sign updates
for already-installed clients; leaking it means an attacker can sign updates.
EOF
