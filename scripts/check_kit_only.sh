#!/usr/bin/env bash
#
# Kit-only guard (#3480): the files kit3a1 moved onto the component kit
# (scripts/kit-only-files.txt) may not grow hand-built styling again. For each
# listed file, the production code (everything before an inline
# `#[cfg(test)] mod x {`) is scanned for the three shapes the style ratchet
# counts, with the patterns of scripts/check_style_ratchet.sh, widened for raw
# colours (#3501):
#
#   inline_style_closures   `.style(|`, `.style(move |` or `<mod>::Style {`
#   raw_colors              `Color::from_rgb`, `from_rgba`, `from_rgb8`, `from_rgba8`,
#                           `parse_hex("…")` on a written hex code, or a
#                           `Color { .. }` literal that sets `r`, `g` or `b` (in
#                           any order, on any line of the literal) or spreads
#                           a type or constant (`..Color::BLACK`, `..BLACK`).
#                           Only alpha over a lowercase name (`..ink`,
#                           `..ti(tokens.text)`) is free. A `-> Color {`, `for Color {` or
#                           `impl Color {` (a body, not a colour) is not counted
#   numeric_padding_spacing `.padding(` / `.spacing(` with a numeric literal
#
# A line counts once per kind; comment lines are not counted.
#
# scripts/kit-only-baseline.txt holds `<path> <kind> <count>` lines for the
# debt that already existed. A count may only fall, and a path or kind with
# no baseline line has a baseline of zero, so it may not appear. A count that
# falls fails too until the baseline is regenerated, so it always equals the
# tree (the style ratchet does the same). A listed
# file that no longer exists must be removed from the list.
#
# Usage:
#   scripts/check_kit_only.sh              # check (CI); exit 1 on drift
#   scripts/check_kit_only.sh --generate   # rewrite the baseline; refuses to raise a count
#
# KIT_ONLY_ROOT=<dir> measures another tree (used by the controls script).
#
set -euo pipefail
export LC_ALL=C

ROOT="${KIT_ONLY_ROOT:-$(cd "$(dirname "$0")/.." && pwd)}"
LIST="$ROOT/scripts/kit-only-files.txt"
BASELINE="$ROOT/scripts/kit-only-baseline.txt"

cd "$ROOT"

if [[ ! -f "$LIST" ]]; then
  echo "kit-only: FAIL — ${LIST#"$ROOT"/} is missing."
  exit 1
fi

listed_files() { { grep -vE '^[[:space:]]*(#|$)' "$LIST" || true; } | tr -d '\r'; }

# `path kind count` for every listed file that has hits, sorted.
found_counts() {
  local files=() f
  while IFS= read -r f; do
    [[ -f "$f" ]] && files+=("$f")
  done < <(listed_files)
  ((${#files[@]})) || return 0
  printf '%s\0' "${files[@]}" | xargs -0 awk '
    # The index just past the `{` of the first `Color {` in `s` that opens a
    # literal, 0 for none. `Color {` after `->`, `for` or `impl` opens a body.
    function open_at(s,    off, rest, p, pre) {
      off = 0
      rest = s
      while (match(rest, /Color[[:space:]]*\{/)) {
        p = off + RSTART
        pre = substr(s, 1, p - 1)
        if (pre !~ /[A-Za-z0-9_]$/ && pre !~ type_pos) return p + RLENGTH
        off = p + RLENGTH - 1
        rest = substr(s, off + 1)
      }
      return 0
    }
    # Walks `s` inside an open literal (state: lit, depth, want_field,
    # counted). Sets hit when a field of the literal builds a colour; returns
    # the index just past the closing `}`, or 0 while the literal stays open.
    function scan(s,    i, c, field) {
      for (i = 1; i <= length(s); i++) {
        c = substr(s, i, 1)
        if (want_field && c ~ /[[:space:]]/) continue
        if (want_field) {
          want_field = 0
          field = substr(s, i)
          if (!counted && (field ~ channel || field ~ const_spread)) {
            hit = 1
            counted = 1
          }
        }
        if (c ~ /[{([]/) depth++
        else if (c ~ /[)\]]/) depth--
        else if (c == "}" && --depth == 0) { lit = 0; return i + 1 }
        else if (c == "," && depth == 1) want_field = 1
      }
      return 0
    }
    BEGIN {
      kinds[1] = "inline_style_closures"
      pats[1]  = "\\.style\\((move[[:space:]]+)?\\||[a-z_]+::Style[[:space:]]*\\{"
      kinds[2] = "raw_colors"
      # `parse_hex(` counts only on a written code: the parser itself and a
      # validity check on typed text build no colour.
      pats[2]  = "Color::from_rgba?8?\\(|parse_hex\\([[:space:]]*\""
      # `Color { .. }` literals are walked by scan(): one counts when it sets
      # a channel or spreads a type or constant path (`..Color::BLACK`,
      # `..BLACK`); alpha over a lowercase name, a variable or a token call
      # (`Color { a: 0.4, ..ink }`, `..ti(tokens.text)`), does not.
      type_pos = "(->[[:space:]]*|(^|[^A-Za-z0-9_])(for|impl)[[:space:]]+)([A-Za-z0-9_]+::)*$"
      channel = "^[rgb][[:space:]]*([:,}]|$)"
      const_spread = "^\\.\\.[[:space:]]*([a-z_][A-Za-z0-9_]*::)*[A-Z]"
      kinds[3] = "numeric_padding_spacing"
      pats[3]  = "\\.(padding|spacing)\\(([^)]*[^A-Za-z0-9_.])?[0-9]"
    }
    FNR == 1 { skip = 0; pending = 0; lit = 0 }
    skip { next }
    {
      line = $0
      sub(/\r$/, "", line)
      if (pending) {
        if (line ~ /^[[:space:]]*#\[/) { next }
        pending = 0
        if (line ~ /^[[:space:]]*(pub(\([^)]*\))?[[:space:]]+)?mod[[:space:]]+[A-Za-z0-9_]+[[:space:]]*\{/) {
          skip = 1
          next
        }
      }
      if (line ~ /^[[:space:]]*#\[cfg\(test\)\][[:space:]]*mod[[:space:]]+[A-Za-z0-9_]+[[:space:]]*\{/) {
        skip = 1
        next
      }
      if (line ~ /^[[:space:]]*#\[cfg\(test\)\]/) { pending = 1; next }
      if (line ~ /^[[:space:]]*\/\//) { next }
      hit = 0
      rest = line
      if (lit) {
        e = scan(rest)
        rest = e ? substr(rest, e) : ""
      }
      while (rest != "" && (o = open_at(rest))) {
        lit = 1; depth = 1; want_field = 1; counted = 0
        e = scan(substr(rest, o))
        rest = e ? substr(rest, o + e - 1) : ""
      }
      for (i = 1; i <= 3; i++)
        if (line ~ pats[i] || (i == 2 && hit)) n[FILENAME " " kinds[i]]++
    }
    END { for (k in n) print k, n[k] }
  ' | sort
}

# Baseline lines without comments, sorted.
baseline_counts() {
  [[ -f "$BASELINE" ]] || return 0
  { grep -vE '^[[:space:]]*(#|$)' "$BASELINE" || true; } | tr -d '\r' | sort
}

# Every (path, kind) whose count differs from the baseline (a missing line is
# zero) as `path kind base found`.
drift() {
  join -j1 -a1 -a2 -e0 -o '0,1.2,2.2' \
    <(baseline_counts | awk '{print $1 "|" $2, $3}' | sort -k1,1) \
    <(found_counts | awk '{print $1 "|" $2, $3}' | sort -k1,1) |
    awk '$2 != $3 { split($1, k, "|"); print k[1], k[2], $2, $3 }'
}

grown() { drift | awk '$4 > $3'; }
fell() { drift | awk '$4 < $3'; }

if [[ "${1:-}" == "--generate" ]]; then
  bad="$(grown)"
  if [[ -f "$BASELINE" && -n "$bad" ]]; then
    echo "kit-only: refusing to raise the baseline. Counts above it:"
    echo "$bad" | awk '{ printf "    %s  %s  baseline %s  found %s\n", $1, $2, $3, $4 }'
    exit 1
  fi
  {
    echo "# Kit-only baseline (scripts/check_kit_only.sh): <path> <kind> <count>."
    echo "# Counts may only go down. Regenerate with: bash scripts/check_kit_only.sh --generate"
    found_counts
  } > "$BASELINE.tmp"
  mv "$BASELINE.tmp" "$BASELINE"
  echo "Wrote ${BASELINE#"$ROOT"/}"
  exit 0
fi

if [[ ! -f "$BASELINE" ]]; then
  echo "kit-only: FAIL — ${BASELINE#"$ROOT"/} is missing; run with --generate."
  exit 1
fi

fail=0

while IFS= read -r f; do
  if [[ ! -f "$f" ]]; then
    echo "kit-only: FAIL — listed file does not exist (remove it from ${LIST#"$ROOT"/}): $f"
    fail=1
  fi
done < <(listed_files)

bad="$(grown)"
if [[ -n "$bad" ]]; then
  echo "kit-only: FAIL — hand-built styling above the baseline (build it from the kit, crates/signex-app/src/kit/):"
  echo "$bad" | awk '{ printf "    %s  %s  baseline %s  found %s\n", $1, $2, $3, $4 }'
  fail=1
fi

gain="$(fell)"
if [[ -n "$gain" ]]; then
  echo "kit-only: FAIL — counts fell below the baseline. Lock in the gain:"
  echo "$gain" | awk '{ printf "    %s  %s  baseline %s  found %s\n", $1, $2, $3, $4 }'
  echo "  bash scripts/check_kit_only.sh --generate, then commit the baseline."
  fail=1
fi

if (( fail )); then
  exit 1
fi
echo "kit-only: OK"
