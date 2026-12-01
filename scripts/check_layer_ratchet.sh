#!/usr/bin/env bash
#
# Layer ratchet (#664, ADR-0001 D4/D5). Three counts that may only go down,
# each measured by grep over crates/**/*.rs and compared with the checked-in
# scripts/layer-ratchet-baseline.txt:
#
#   symbol_transform_outside_types  `struct SymbolTransform` outside signex-types
#                                   (the shared kernel owns the type).
#   union_find_outside_net          a union-find implementation outside
#                                   signex-net (signex-net/src/uf.rs owns it).
#   app_library_editor_internals    `library::editor::<x>::{state,canvas,
#                                   updates,views}` named from outside
#                                   crates/signex-app/src/library (as before),
#                                   and a statement that names
#                                   `library::editor::footprint::<N>`, where
#                                   <N> is an item footprint/mod.rs re-exports
#                                   from `state` or `updates`, directly or as
#                                   a top-level member of a `footprint::{...}`
#                                   group. Re-exports from `canvas`, `renumber`,
#                                   `sketch_import` and `canvas_text` are the
#                                   facade's intended surface and are not
#                                   counted. A line counts once, and a wrapped
#                                   group counts once, at its first line. The
#                                   names <N> are read from footprint/mod.rs
#                                   each run, so the facade cannot drift from
#                                   the rule (#2736).
#
# A count above its baseline fails (new debt). A count below its baseline also
# fails, so the baseline is lowered in the same PR that pays the debt and the
# slack can not be spent later. Rationale and blind spots: docs/architecture/layer-ratchet.md.
#
# Usage:
#   scripts/check_layer_ratchet.sh              # check (CI); exit 1 on drift
#   scripts/check_layer_ratchet.sh --generate   # rewrite the baseline from the tree
#
# LAYER_RATCHET_ROOT=<dir> measures another tree (used by the controls script).
#
set -euo pipefail

ROOT="${LAYER_RATCHET_ROOT:-$(cd "$(dirname "$0")/.." && pwd)}"
BASELINE="$ROOT/scripts/layer-ratchet-baseline.txt"
KEYS=(symbol_transform_outside_types union_find_outside_net app_library_editor_internals)
FACADE_MOD=crates/signex-app/src/library/editor/footprint/mod.rs

cd "$ROOT"

# Every .rs file under crates/ that is not in the excluded prefix $1.
files_outside() {
  find crates -type f -name '*.rs' -not -path '*/target/*' | { grep -v "^$1" || true; } | sort
}

# Hits for one key as `path:line:text`, one per line. The /dev/null operand
# keeps grep printing file names; tr strips CRs so Git Bash agrees with CI.
hits() {
  local prefix pattern
  case "$1" in
    symbol_transform_outside_types)
      prefix='crates/signex-types/'
      pattern='^[[:space:]]*(pub(\([^)]*\))?[[:space:]]+)?struct[[:space:]]+SymbolTransform\b'
      ;;
    union_find_outside_net)
      # Named helpers, a `find`/`union` taking a parent table, and the
      # path-halving statement every hand-rolled copy contains.
      prefix='crates/signex-net/'
      pattern='fn[[:space:]]+(uf_find|uf_union|find_root)\b|fn[[:space:]]+(find|union)\b[^;{]*parent[[:space:]]*:|parent\[x\][[:space:]]*=[[:space:]]*parent\[parent\[x\]\]'
      ;;
    app_library_editor_internals)
      editor_hits
      return
      ;;
  esac
  { files_outside "$prefix" | xargs grep -nE "$pattern" /dev/null || true; } | tr -d '\r'
}

# The items footprint/mod.rs re-exports from `state` or `updates`, one per
# line: the last path segment, the alias after `as`, or each top-level member
# of a `{...}` group. An absent mod.rs gives none (the controls' fixtures);
# a glob, or a statement the awk cannot read, is refused rather than counted
# as zero.
facade_names() {
  [[ -f "$FACADE_MOD" ]] || return 0
  local names
  names="$(awk '
function emit(s,   n, i, m, parts) {
  sub(/^[[:space:]]*pub(\([a-z]+\))?[[:space:]]+use[[:space:]]+(state|updates)::/, "", s)
  gsub(/[[:space:]]+/, " ", s)
  if (s ~ /\{/) { sub(/^[^{]*\{/, "", s); sub(/\}.*$/, "", s) }
  n = split(s, parts, ",")
  for (i = 1; i <= n; i++) {
    m = parts[i]; gsub(/^ +| +$/, "", m)
    if (m == "") continue
    if (m ~ / as /) sub(/^.* as /, "", m)
    else if (m ~ /::/) sub(/^.*::/, "", m)
    print m
  }
}
{ line = $0; sub(/\/\/.*$/, "", line); buf = buf " " line }
END {
  n = split(buf, st, ";")
  for (k = 1; k <= n; k++)
    if (st[k] ~ /^[[:space:]]*pub(\([a-z]+\))?[[:space:]]+use[[:space:]]+(state|updates)::/) emit(st[k])
}
' "$FACADE_MOD" | tr -d '\r')"
  if { grep -qE '^[[:space:]]*pub(\([a-z]+\))?[[:space:]]+use[[:space:]]+(state|updates)::' "$FACADE_MOD" && [[ -z "$names" ]]; } ||
    printf '%s\n' "$names" | grep -qxF '*'; then
    echo "Layer ratchet: cannot derive the facade names from $FACADE_MOD; update facade_names()." >&2
    return 1
  fi
  printf '%s\n' "$names"
}

# Hits for app_library_editor_internals as `path:line:text`: files outside
# the library slice that name a slice's `state`/`canvas`/`updates`/`views`
# (the old rule; a counted line is not looked at again), or name a facade item
# as `library::editor::footprint::<item>`, directly or as a top-level member
# of a `footprint::{...}` group (counted once, at the group's first line).
# A qualified member (`state::X`) or one inside a nested `{}` never counts
# here: written in full, the old rule counts it.
editor_hits() {
  { files_outside 'crates/signex-app/src/library/' | xargs grep -l 'library::editor::' /dev/null || true; } |
    tr '\n' '\0' | xargs -0 awk -v names="$NAMES" '
BEGIN { n = split(names, a, " "); for (i = 1; i <= n; i++) isname[a[i]] = 1; P = "library::editor::footprint::" }
FNR == 1 { ingroup = 0 }
{
  line = $0; gsub(/\r/, "", line)
  if (ingroup) {
    if (scan(line)) hit = 1
    if (depth <= 0) { ingroup = 0; if (hit) print gfile ":" gline ":" gtext }
    next
  }
  if (line ~ /library::editor::[a-z_]+::(state|canvas|updates|views)([^A-Za-z0-9_]|$)/) { print FILENAME ":" FNR ":" line; next }
  p = index(line, P)
  if (!p) next
  rest = substr(line, p + length(P))
  if (rest ~ /^\{/) {
    ingroup = 1; depth = 0; hit = 0; gfile = FILENAME; gline = FNR; gtext = line
    if (scan(rest)) hit = 1
    if (depth <= 0) { ingroup = 0; if (hit) print gfile ":" gline ":" gtext }
    next
  }
  id = rest; sub(/[^A-Za-z0-9_].*$/, "", id)
  if (id in isname) print FILENAME ":" FNR ":" line
}
function scan(s,   i, c, tok, hitl) {
  hitl = 0; tok = ""
  for (i = 1; i <= length(s) + 1; i++) {
    c = (i <= length(s)) ? substr(s, i, 1) : " "
    if (c ~ /[A-Za-z0-9_]/) { tok = tok c; continue }
    if (tok != "") {
      if (depth == 1 && (tok in isname) && substr(s, i, 2) != "::" && !(prevc == ":")) hitl = 1
      tok = ""
    }
    if (c == "{") depth++
    else if (c == "}") depth--
    if (c != " ") prevc = c
  }
  return hitl
}
' /dev/null | tr -d '\r'
}

count() { hits "$1" | grep -c . || true; }

# The facade item names, space-separated, for editor_hits. Read once per run.
raw_names="$(facade_names)" || exit 1
NAMES="$(printf '%s\n' "$raw_names" | sort -u | tr '\n' ' ')"

if [[ "${1:-}" == "--generate" ]]; then
  {
    echo "# Layer ratchet baseline (scripts/check_layer_ratchet.sh). Counts may only go down."
    echo "# Regenerate with: bash scripts/check_layer_ratchet.sh --generate"
    for k in "${KEYS[@]}"; do echo "$k=$(count "$k")"; done
  } > "$BASELINE.tmp"
  mv "$BASELINE.tmp" "$BASELINE"
  echo "Wrote ${BASELINE#"$ROOT"/}"
  exit 0
fi

if [[ ! -f "$BASELINE" ]]; then
  echo "Layer ratchet: ${BASELINE#"$ROOT"/} is missing; run with --generate."
  exit 1
fi

fail=0
for k in "${KEYS[@]}"; do
  base="$({ grep -E "^$k=" "$BASELINE" || true; } | tail -n 1 | cut -d= -f2 | tr -d '\r ')"
  if ! [[ "$base" =~ ^[0-9]+$ ]]; then
    echo "Layer ratchet: no numeric baseline for '$k' in ${BASELINE#"$ROOT"/}."
    fail=1
    continue
  fi
  now="$(count "$k")"
  if (( now > base )); then
    echo "Layer ratchet: '$k' grew from $base to $now. Hits:"
    hits "$k" | sed 's/^/    /'
    echo "  Put the code in its owning crate / slice instead of adding to the debt."
    fail=1
  elif (( now < base )); then
    echo "Layer ratchet: '$k' fell from $base to $now. Lock in the gain:"
    echo "  bash scripts/check_layer_ratchet.sh --generate, then commit the baseline."
    fail=1
  fi
done

if (( fail )); then
  exit 1
fi
echo "Layer ratchet: OK — counts match scripts/layer-ratchet-baseline.txt."
