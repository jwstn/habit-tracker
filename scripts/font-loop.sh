#!/usr/bin/env bash
# Regression test for the Notes editor font family.
#
# The editor must render differently for two different *selected* families.
# A selected installed (non-bundled) family used to be ignored: in a headless
# render the font catalogue skipped system fonts, so app_fonts() registered only
# the bundled faces and Family::Named silently fell back to Inter. This script
# seeds the real DB, renders the note-editor scene headlessly and hashes the
# writing column, asserting the two renders differ.
#
# Usage: scripts/font-loop.sh [INSTALLED_FAMILY]
# Red on the bug: renders are IDENTICAL. Green after the fix: DIFFERENT.
set -euo pipefail

DB=/home/jw/.local/share/com.todoist.native/todoist.sqlite3
OUT=/tmp/opencode/font-loop
mkdir -p "$OUT"

set_font() {
    python3 -c "
import sqlite3,sys
c=sqlite3.connect('$DB'); c.execute('UPDATE settings SET notes_font=? WHERE id=1',(sys.argv[1],)); c.commit(); c.close()
" "$1"
}
current_font() {
    python3 -c "
import sqlite3
c=sqlite3.connect('$DB'); print(c.execute('SELECT notes_font FROM settings WHERE id=1').fetchone()[0]); c.close()
"
}
ORIGINAL=$(current_font)
restore() { set_font "$ORIGINAL"; }
trap restore EXIT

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

render() {
    local f="$1" out="$2"
    set_font "$f"
    cargo run --quiet -- --snap "$OUT/$out.png" --scene note-editor 2>/dev/null
}

render "Inter" inter
render "$family" selected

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
