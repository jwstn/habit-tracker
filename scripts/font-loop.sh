#!/usr/bin/env bash
# Regression test for the Notes editor font family.
#
# The editor must render differently for two different *selected* families.
# A selected installed (non-bundled) family used to be ignored: in a headless
# render the font catalogue skipped system fonts, so app_fonts() registered only
# the bundled faces and Family::Named silently fell back to Inter. This script
# renders the note-editor scene headlessly for Inter and for an installed family
# and asserts the writing column differs.
#
# It runs against a throwaway database under RUNE_DIRS_ROOT, so it never reads
# or writes the user's real settings.
#
# Usage: scripts/font-loop.sh [INSTALLED_FAMILY]
# Red on the bug: renders are IDENTICAL. Green after the fix: DIFFERENT.
set -euo pipefail

OUT=${TMPDIR:-/tmp}/opencode/font-loop
mkdir -p "$OUT"
ROOT="$OUT/rune-dirs"
rm -rf "$ROOT"
mkdir -p "$ROOT"
export RUNE_DIRS_ROOT="$ROOT"

# Pick an installed family that is not one of the two bundled faces.
family="${1:-}"
if [[ -z "$family" ]] && command -v fc-list >/dev/null 2>&1; then
    family=$(fc-list : family 2>/dev/null \
        | tr ',' '\n' | sed 's/^ *//;s/ *$//' \
        | grep -v -x -e '' -e 'Inter' -e 'IBM Plex Mono' \
        | sort -u | head -n1 || true)
fi
if [[ -z "$family" ]]; then
    echo "SKIP: no installed non-bundled font family available to exercise the editor" >&2
    exit 0
fi
if ! python3 -c "import PIL" >/dev/null 2>&1; then
    echo "SKIP: Pillow (PIL) is not installed" >&2
    exit 0
fi

render() {
    cargo run --quiet -- --snap "$OUT/$1.png" --scene note-editor 2>/dev/null
}

# The first launch creates and migrates the throwaway DB with the default Inter
# Editor font; that render is the "Inter" half of the comparison.
render inter

DB=$(find "$ROOT" -name todoist.sqlite3 -type f | head -n1)
if [[ -z "$DB" ]]; then
    echo "FAIL: the app did not create its database under RUNE_DIRS_ROOT" >&2
    exit 1
fi
python3 -c "
import sqlite3,sys
c=sqlite3.connect(sys.argv[1]); c.execute('UPDATE settings SET notes_font=? WHERE id=1',(sys.argv[2],)); c.commit(); c.close()
" "$DB" "$family"

render selected

python3 -c "
from PIL import Image, ImageChops
import sys
a=Image.open('$OUT/inter.png').convert('RGB').crop((480,300,1500,900))
b=Image.open('$OUT/selected.png').convert('RGB').crop((480,300,1500,900))
bbox=ImageChops.difference(a,b).getbbox()
print('family under test:', sys.argv[1])
if bbox:
    print('PASS: editor renders differently in the selected family', bbox)
else:
    print('FAIL: editor renders identically for Inter and', sys.argv[1], '(font ignored)')
    sys.exit(1)
" "$family"
