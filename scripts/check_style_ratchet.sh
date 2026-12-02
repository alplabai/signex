#!/usr/bin/env bash
#
# Style ratchet (#3480): hand-written styling outside the component kit and
# the theme module may only shrink. Three counts, each measured by grep over
# crates/signex-app/src/**/*.rs and compared with the checked-in
# scripts/style-ratchet-baseline.txt:
#
#   inline_style_closures   a line with an inline style closure handed to a
#                           widget (`.style(|` or `.style(move |`) or a
#                           hand-built widget style struct (`<mod>::Style {`,
#                           e.g. `container::Style {`, `button::Style {`).
#                           A line counts once, even if it has both.
#   raw_colors              a line with `Color::from_rgb`, `from_rgba`,
#                           `from_rgb8` or `from_rgba8` (any path prefix).
#   numeric_padding_spacing a line where a `.padding(` or `.spacing(` call
#                           has a numeric literal in its argument list on
#                           that line: `.padding(4)`, `.spacing(6.0)`,
#                           `.padding([0.0, SP.m])`, `.padding(Padding { top: 4.0`.
#                           A literal after `.`, a letter, a digit or `_`
#                           (a field `x.0`, an identifier `s2`) is not one.
#
# Not counted: src/kit/ (the component kit), src/styles/ (the theme module:
# the tokens, radii and the styles built from them), test files (`tests/`,
# `tests.rs`, `*_tests.rs`) and comment lines. Inline `#[cfg(test)]` modules
# in production files are counted. Known blind spots: a call split over
# several lines is read per line, so a literal on a later line than its
# `.padding(` is missed; a literal reached through a `const` is not seen.
#
# A count above its baseline fails (new debt) and prints the new hits; a
# count below its baseline also fails, so the baseline is lowered in the
# same PR that pays the debt and the slack cannot be spent later. Move the
# code to the kit (crates/signex-app/src/kit/) instead of adding to it.
#
# Usage:
#   scripts/check_style_ratchet.sh              # check (CI); exit 1 on drift
#   scripts/check_style_ratchet.sh --generate   # rewrite the baseline from the tree
#
# STYLE_RATCHET_ROOT=<dir> measures another tree (used by the controls script).
#
set -euo pipefail

ROOT="${STYLE_RATCHET_ROOT:-$(cd "$(dirname "$0")/.." && pwd)}"
BASELINE="$ROOT/scripts/style-ratchet-baseline.txt"
KEYS=(inline_style_closures raw_colors numeric_padding_spacing)
SRC=crates/signex-app/src

cd "$ROOT"

# The counted files: production sources of signex-app outside the kit, the
# theme module and the test files.
counted_files() {
  [[ -d "$SRC" ]] || return 0
  find "$SRC" -type f -name '*.rs' -not -path '*/target/*' \
    -not -path '*/tests/*' -not -name 'tests.rs' -not -name '*_tests.rs' |
    { grep -vE "^$SRC/(kit|styles)/" || true; } | sort
}

# Hits for one key as `path:line:text`, one per line, comment lines dropped.
# The /dev/null operand keeps grep printing file names; tr strips CRs so Git
# Bash agrees with CI.
hits() {
  local pattern
  case "$1" in
    inline_style_closures)
      pattern='\.style\((move[[:space:]]+)?\||[a-z_]+::Style[[:space:]]*\{'
      ;;
    raw_colors)
      pattern='Color::from_rgba?8?\('
      ;;
    numeric_padding_spacing)
      pattern='\.(padding|spacing)\(([^)]*[^A-Za-z0-9_.])?[0-9]'
      ;;
  esac
  {
    counted_files | tr '\n' '\0' | xargs -0 grep -nE "$pattern" /dev/null || true
  } | tr -d '\r' | { grep -vE '^[^:]+:[0-9]+:[[:space:]]*//' || true; }
}

count() { hits "$1" | grep -c . || true; }

if [[ "${1:-}" == "--generate" ]]; then
  {
    echo "# Style ratchet baseline (scripts/check_style_ratchet.sh). Counts may only go down."
    echo "# Regenerate with: bash scripts/check_style_ratchet.sh --generate"
    for k in "${KEYS[@]}"; do echo "$k=$(count "$k")"; done
  } > "$BASELINE.tmp"
  mv "$BASELINE.tmp" "$BASELINE"
  echo "Wrote ${BASELINE#"$ROOT"/}"
  exit 0
fi

if [[ ! -f "$BASELINE" ]]; then
  echo "Style ratchet: ${BASELINE#"$ROOT"/} is missing; run with --generate."
  exit 1
fi

fail=0
for k in "${KEYS[@]}"; do
  base="$({ grep -E "^$k=" "$BASELINE" || true; } | tail -n 1 | cut -d= -f2 | tr -d '\r ')"
  if ! [[ "$base" =~ ^[0-9]+$ ]]; then
    echo "Style ratchet: no numeric baseline for '$k' in ${BASELINE#"$ROOT"/}."
    fail=1
    continue
  fi
  now="$(count "$k")"
  if (( now > base )); then
    echo "Style ratchet: '$k' grew from $base to $now. Hits:"
    hits "$k" | sed 's/^/    /'
    echo "  Build it from the component kit (crates/signex-app/src/kit/) instead of adding to the debt."
    fail=1
  elif (( now < base )); then
    echo "Style ratchet: '$k' fell from $base to $now. Lock in the gain:"
    echo "  bash scripts/check_style_ratchet.sh --generate, then commit the baseline."
    fail=1
  fi
done

if (( fail )); then
  exit 1
fi
echo "Style ratchet: OK — counts match scripts/style-ratchet-baseline.txt."
