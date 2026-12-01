#!/usr/bin/env bash
#
# Footprint state imports guard (#2732).
#
# The view half of the footprint draft (FootprintEditorView) is not scanned by
# scripts/check_uifree_state.sh, so this keeps the module that holds it,
# crates/signex-app/src/library/editor/footprint/state/, GUI-state-only in
# kind. Under that directory no code may name:
#
#   - iced (`iced`, `iced_<x>`);
#   - I18n rendering (`signex_i18n::{I18n, Arg, Translator}`, or a bare `I18n`);
#   - signex_widgets, except the one field named below.
#
# `MessageId` and `ids` are keys, not rendered text, and stay allowed. The
# single exception is matched by name, not by pattern: the line
#   pub properties_hover: signex_widgets::property_illustration::IllustrationHover,
# in state/mod.rs. The same type in another file, or any other widget type,
# fails. There is no baseline: zero is the only allowed count.
#
# Scope: every *.rs under the directory except *_tests.rs and tests.rs, and
# within a file only the lines above a trailing inline test module (the last
# `#[cfg(test)]` that is directly followed by `mod <name> {`, the rule
# check_file_size.sh uses; an external `#[cfg(test)] mod x;` does not cut).
#
# Blind spots: this is grep-level. A path built by a macro is not seen, and a
# string literal containing `//` is cut as if it were a comment.
#
# Usage: scripts/check_footprint_state_imports.sh
# Controls: scripts/test_check_footprint_state_imports.sh
#
set -euo pipefail

ROOT="${FOOTPRINT_STATE_ROOT:-$(cd "$(dirname "$0")/.." && pwd)}"
DIR="crates/signex-app/src/library/editor/footprint/state"
ALLOW_SUFFIX="state/mod.rs"
ALLOW_TEXT='pub properties_hover: signex_widgets::property_illustration::IllustrationHover,'

cd "$ROOT"
[[ -d "$DIR" ]] || { echo "Footprint state imports: $DIR is missing."; exit 1; }

hits="$(find "$DIR" -type f -name '*.rs' -not -name '*_tests.rs' -not -name 'tests.rs' | sort | tr '\n' '\0' |
  xargs -0 awk -v asuf="$ALLOW_SUFFIX" -v atxt="$ALLOW_TEXT" '
  function flush(   i, cut, code) {
    cut = n
    for (i = 1; i < n; i++)
      if (L[i] ~ /^#\[cfg\(test\)\][[:space:]]*$/ && L[i+1] ~ /^[[:space:]]*(pub(\([^)]*\))?[[:space:]]+)?mod[[:space:]]+[A-Za-z_][A-Za-z0-9_]*[[:space:]]*\{[[:space:]]*$/) cut = i - 1
    grp = ""
    for (i = 1; i <= cut; i++) {
      code = L[i]; gsub(/\r/, "", code)
      if (code ~ /^[[:space:]]*\/\//) continue
      sub(/[[:space:]]\/\/.*$/, "", code)
      if (grp != "") { grp = grp " " code; if (code ~ /;/) { chk(grp, gl); grp = "" } ; continue }
      if (code ~ /use[[:space:]]+signex_i18n::\{/ && code !~ /;/) { grp = code; gl = i; continue }
      chk(code, i)
    }
  }
  function chk(code, ln,   t) {
    if (code ~ /(^|[^A-Za-z0-9_])iced(_[a-z0-9_]+)?([^A-Za-z0-9_]|$)/) bad(ln, code)
    else if (code ~ /signex_i18n::(I18n|Arg|Translator)([^A-Za-z0-9_]|$)/) bad(ln, code)
    else if (code ~ /use[[:space:]]+signex_i18n::\{[^}]*(^|[^A-Za-z0-9_])(I18n|Arg|Translator)([^A-Za-z0-9_]|[}])/) bad(ln, code)
    else if (code ~ /(^|[^A-Za-z0-9_])I18n([^A-Za-z0-9_]|$)/) bad(ln, code)
    else if (code ~ /signex_widgets/) {
      t = code; gsub(/^[[:space:]]+|[[:space:]]+$/, "", t)
      if (!(t == atxt && substr(file, length(file) - length(asuf) + 1) == asuf)) bad(ln, code)
    }
  }
  function bad(ln, code) { print file ":" ln ":" code }
  FNR == 1 { if (file != "") flush(); file = FILENAME; n = 0 }
  { L[++n] = $0 }
  END { if (file != "") flush() }
' /dev/null)"

if [[ -n "$hits" ]]; then
  echo "Footprint state imports: forbidden in state/:"
  echo "$hits" | sed 's/^/    /'
  echo "  Move rendering and widget types to the canvas or app side; see scripts/uifree-state.txt (#2732)."
  exit 1
fi
echo "Footprint state imports: OK"
