#!/usr/bin/env bash
#
# Panic-site ratchet (#4001): production code may not gain a panic path.
# Clippy runs over the workspace's lib and bin targets with the features
# scripts/panic-sites-features.txt lists as production; a workspace feature on
# neither of its lists fails, so test features stay out of scope. Every lint
# is passed with --force-warn, so a local #[allow] or #[expect] hides nothing.
#
#   deny set     todo, unimplemented, unwrap_used, panic: at zero; any hit fails.
#   ratchet set  expect_used, unreachable, exit, allow_attributes_without_reason:
#                each site is a line of scripts/panic-sites-baseline.txt, and
#                the baseline equals the sites, so it shrinks with the code.
#
# A site is `<lint>\t<file>\t<enclosing item>\t<trimmed source line>`; the
# item is the path of fns, impls, traits and inline mods around the line
# (`m::Type::f`, `-` at file level), read with ast-grep. The baseline is a
# sorted multiset (two identical lines are two entries), so a shift of line
# numbers changes nothing. Rationale: docs/architecture/panic-sites.md.
#
# Usage:
#   scripts/check_panic_sites.sh                  # clippy; the sites must equal the baseline
#   scripts/check_panic_sites.sh --generate       # rewrite the baseline from clippy
#   scripts/check_panic_sites.sh --base-ref <rev> # the baseline may only shrink against <rev>
#
# PANIC_SITES_ROOT=<dir> works on another tree and PANIC_SITES_CLIPPY_JSON=<file>
# reads clippy's JSON from a file (scripts/test_check_panic_sites.sh).
set -euo pipefail

ROOT="${PANIC_SITES_ROOT:-$(cd "$(dirname "$0")/.." && pwd)}"
REL_BASELINE=scripts/panic-sites-baseline.txt
BASELINE="$ROOT/$REL_BASELINE"
FEATURES="$ROOT/scripts/panic-sites-features.txt"
DENY=(todo unimplemented unwrap_used panic)
RATCHET=(expect_used unreachable exit allow_attributes_without_reason)
DENY_RE="$(IFS='|'; echo "${DENY[*]}")"
RATCHET_RE="$(IFS='|'; echo "${RATCHET[*]}")"
# shellcheck disable=SC2016 # $NAME is an ast-grep metavariable
ITEM_RULES='id: fn
language: rust
rule: {kind: function_item, has: {field: name, pattern: $NAME}}
---
id: mod
language: rust
rule: {kind: mod_item, has: {field: name, pattern: $NAME}}
---
id: trait
language: rust
rule: {kind: trait_item, has: {field: name, pattern: $NAME}}
---
id: impl
language: rust
rule: {kind: impl_item, has: {field: type, pattern: $NAME}}'

cd "$ROOT"

fail() { echo "Panic-site ratchet: FAIL — $2"; exit "$1"; }
indent() { awk 'NF { print "  " $0 }'; }

# The `production` features, comma-separated, after checking that the lists
# name every workspace feature once and nothing else.
production_features() {
  local listed names actual unknown stale
  listed="$(awk '!/^[[:space:]]*(#|$)/ { print $1 "\t" $2 }' "$FEATURES" | LC_ALL=C sort)"
  if [[ -n "$(awk -F'\t' 'NF && $1 != "production" && $1 != "excluded"' <<<"$listed")" ]]; then
    fail 2 "a line of ${FEATURES#"$ROOT"/} is neither production nor excluded."
  fi
  names="$(cut -f2 <<<"$listed" | LC_ALL=C sort)"
  [[ -z "$(uniq -d <<<"$names")" ]] || fail 1 "${FEATURES#"$ROOT"/} lists a feature twice."
  actual="$(cargo metadata --locked --no-deps --format-version 1 | jq -r '
    .workspace_members as $members
    | .packages[] | select(.id as $id | $members | index($id)) | .name as $crate
    | .features | keys[] | "\($crate)/\(.)"' | LC_ALL=C sort)" || fail 2 "cargo metadata failed."
  unknown="$(LC_ALL=C comm -23 <(printf '%s\n' "$actual") <(printf '%s\n' "$names") | grep . || true)"
  stale="$(LC_ALL=C comm -13 <(printf '%s\n' "$actual") <(printf '%s\n' "$names") | grep . || true)"
  if [[ -n "$unknown" ]]; then
    echo "Panic-site ratchet: FAIL — workspace feature(s) on neither list of ${FEATURES#"$ROOT"/}:"
    indent <<<"$unknown"
    exit 1
  fi
  [[ -z "$stale" ]] || fail 1 "${FEATURES#"$ROOT"/} lists feature(s) no crate has: $(tr '\n' ' ' <<<"$stale")"
  awk -F'\t' '$1 == "production" { print $2 }' <<<"$listed" | paste -sd, -
}

clippy_json() {
  if [[ -n "${PANIC_SITES_CLIPPY_JSON:-}" ]]; then
    cat "$PANIC_SITES_CLIPPY_JSON"
    return
  fi
  local features lint flags=() feature_args=()
  features="$(production_features)" || { local code=$?; printf '%s\n' "$features"; return "$code"; }
  [[ -z "$features" ]] || feature_args=(--features "$features")
  for lint in "${DENY[@]}" "${RATCHET[@]}"; do flags+=(--force-warn "clippy::$lint"); done
  # A failed build is told by its build-finished line, not by the exit code.
  cargo clippy --locked --workspace --lib --bins ${feature_args[@]+"${feature_args[@]}"} \
    --message-format=json -- "${flags[@]}" || true
}

# `lint\tfile\tline\ttext`, one row per site (a file built into two targets
# reports a site twice; file:line:column folds those).
raw_sites() {
  jq -r --arg re "^clippy::($DENY_RE|$RATCHET_RE)$" '
    select(.reason == "compiler-message") | .message
    | select(.code.code // "" | test($re))
    | (.spans[] | select(.is_primary)) as $s
    | [(.code.code | ltrimstr("clippy::")), $s.file_name, $s.line_start, $s.column_start,
       ($s.text[0].text // "" | gsub("^\\s+|\\s+$"; ""))]
    | @tsv' | tr -d '\r' | sort -u -t$'\t' -k1,4 | cut -f1-3,5
}

# `file\tstart line\tend line\tstart byte\tend byte\tname` for every fn, impl,
# trait and inline mod of the files given (lines 1-based; an impl is named by
# its self type).
items_of() {
  ast-grep scan --inline-rules "$ITEM_RULES" --json=stream "$@" | jq -r '
    [.file, .range.start.line + 1, .range.end.line + 1, .range.byteOffset.start, .range.byteOffset.end,
     (.metaVariables.single.NAME.text | sub("<.*"; "") | [scan("[A-Za-z_][A-Za-z0-9_]*")] | last // "?")]
    | @tsv'
}

# Raw sites on stdin -> `lint\tfile\titem\ttext`, sorted. The items whose
# lines hold the site, outermost first (it starts earlier, or as early and
# ends later), make its path.
with_items() {
  local raw items files=()
  raw="$(cat)"
  [[ -n "$raw" ]] || return 0
  # A span in a file outside the tree (a dependency's macro) has no item.
  while IFS= read -r f; do [[ ! -f "$f" ]] || files+=("$f"); done < <(cut -f2 <<<"$raw" | sort -u)
  items=""
  if [[ ${#files[@]} -gt 0 ]]; then items="$(items_of "${files[@]}")" || return 1; fi
  awk -F'\t' '
    FNR == NR {
      k = ++n[$1]; s[$1, k] = $2; e[$1, k] = $3; sb[$1, k] = $4; eb[$1, k] = $5; nm[$1, k] = $6
      next
    }
    NF {
      depth = 0
      for (i = 1; i <= n[$2]; i++) if (s[$2, i] <= $3 && $3 <= e[$2, i]) pick[++depth] = i
      for (a = 1; a <= depth; a++) for (b = a + 1; b <= depth; b++) {
        x = pick[a]; y = pick[b]
        if (sb[$2, y] < sb[$2, x] || (sb[$2, y] == sb[$2, x] && eb[$2, y] > eb[$2, x])) { pick[a] = y; pick[b] = x }
      }
      path = "-"
      for (a = 1; a <= depth; a++) path = (a == 1 ? "" : path "::") nm[$2, pick[a]]
      print $1 "\t" $2 "\t" path "\t" $4
    }
  ' <(printf '%s\n' "$items") <(printf '%s\n' "$raw") | LC_ALL=C sort
}

# The site lines of a baseline on stdin; any other line that is not a comment
# is an error.
baseline_sites() {
  local sites bad
  sites="$(tr -d '\r' | { grep -vE '^(#|$)' || true; })"
  bad="$(grep -vE "^($RATCHET_RE)"$'\t[^\t]+\t[^\t]+\t' <<<"$sites" | grep . || true)"
  if [[ -n "$bad" ]]; then
    echo "Panic-site ratchet: FAIL — malformed baseline line(s):" >&2
    indent <<<"$bad" >&2
    return 2
  fi
  LC_ALL=C sort <<<"$sites" | grep . || true
}

summary() { [[ -z "${GITHUB_STEP_SUMMARY:-}" ]] || printf '%s\n' "$@" >> "$GITHUB_STEP_SUMMARY"; }

base_ref_mode() {
  local ref="$1" old new added removed verdict moved
  git rev-parse -q --verify "$ref^{commit}" >/dev/null || fail 2 "$ref is no commit here."
  if ! git cat-file -e "$ref:$REL_BASELINE" 2>/dev/null; then
    echo "Panic-site ratchet: OK — $ref has no $REL_BASELINE yet; nothing to shrink against."
    exit 0
  fi
  old="$(git show "$ref:$REL_BASELINE" | baseline_sites)" || exit 2
  new="$(baseline_sites < "$BASELINE")" || exit 2
  added="$(LC_ALL=C comm -13 <(printf '%s\n' "$old") <(printf '%s\n' "$new") | grep . || true)"
  removed="$(LC_ALL=C comm -23 <(printf '%s\n' "$old") <(printf '%s\n' "$new") | grep . || true)"
  # An added line is a move only when a removed line of the same lint in the
  # same item pays for it (an edited line); anything else is a new site.
  verdict="$(awk -F'\t' '
    FNR == NR { if (NF) paid[$1 "\t" $2 "\t" $3]++; next }
    NF { key = $1 "\t" $2 "\t" $3; print (paid[key]-- > 0 ? "moved" : "new") "\t" $0 }
  ' <(printf '%s\n' "$removed") <(printf '%s\n' "$added"))"
  moved="$(grep '^moved' <<<"$verdict" | cut -f2- || true)"
  if [[ -n "$moved" ]]; then
    echo "Panic-site ratchet: moved, review (same lint, same item, edited line):"
    indent <<<"$moved"
    summary "### Panic-site ratchet: moved, review" '```' "$moved" '```'
  fi
  if grep -q '^new' <<<"$verdict"; then
    echo "Panic-site ratchet: FAIL — new violation(s) in $REL_BASELINE against $ref:"
    grep '^new' <<<"$verdict" | cut -f2- | indent
    echo "  Return an error instead (docs/architecture/panic-sites.md)."
    exit 1
  fi
  echo "Panic-site ratchet: OK — $REL_BASELINE gained no site against $ref ($(grep -c . <<<"$removed" || true) removed)."
}

case "${1:-}" in
  --base-ref)
    [[ -n "${2:-}" ]] || fail 2 "--base-ref needs a revision."
    base_ref_mode "$2"
    exit 0
    ;;
  --generate | "") ;;
  *) fail 2 "unknown argument '$1'." ;;
esac

command -v ast-grep >/dev/null 2>&1 || fail 2 "ast-grep is not installed."
json="$(clippy_json)" || { code=$?; printf '%s\n' "$json"; exit "$code"; }
if ! grep -q '"reason":"build-finished","success":true' <<<"$json"; then
  jq -r 'select(.reason == "compiler-message" and .message.level == "error") | .message.rendered' <<<"$json" 2>/dev/null | head -n 40 || true
  fail 2 "clippy did not build the production targets."
fi
raw="$(raw_sites <<<"$json")" || fail 2 "cannot read clippy's JSON."
denied="$(awk -F'\t' -v re="^($DENY_RE)$" '$1 ~ re { print $1 "  " $2 ":" $3 "  " $4 }' <<<"$raw")"
if [[ -n "$denied" ]]; then
  echo "Panic-site ratchet: FAIL — denied lint(s) in production code (an #[allow] does not hide one):"
  indent <<<"$denied"
  exit 1
fi
current="$(awk -F'\t' -v re="^($RATCHET_RE)$" '$1 ~ re' <<<"$raw" | with_items)" ||
  fail 2 "ast-grep could not read the enclosing items."

if [[ "${1:-}" == "--generate" ]]; then
  {
    echo "# Panic-site baseline (scripts/check_panic_sites.sh, docs/architecture/panic-sites.md)."
    echo "# <lint>TAB<file>TAB<enclosing item>TAB<trimmed source line>, one line per site."
    echo "# It equals the production sites and only shrinks: bash scripts/check_panic_sites.sh --generate"
    printf '%s\n' "$current" | grep . || true
  } > "$BASELINE.tmp"
  mv "$BASELINE.tmp" "$BASELINE"
  echo "Wrote $REL_BASELINE ($(grep -c . <<<"$current" || true) sites)."
  exit 0
fi

[[ -f "$BASELINE" ]] || fail 2 "$REL_BASELINE is missing; run with --generate."
base="$(baseline_sites < "$BASELINE")" || exit 2
grown="$(LC_ALL=C comm -13 <(printf '%s\n' "$base") <(printf '%s\n' "$current") | grep . || true)"
gone="$(LC_ALL=C comm -23 <(printf '%s\n' "$base") <(printf '%s\n' "$current") | grep . || true)"
if [[ -n "$grown" ]]; then
  echo "Panic-site ratchet: FAIL — new violation(s) not on $REL_BASELINE:"
  indent <<<"$grown"
  echo "  Return an error instead (docs/architecture/panic-sites.md)."
fi
if [[ -n "$gone" ]]; then
  echo "Panic-site ratchet: FAIL — removed; run --generate; the baseline must shrink in this PR:"
  indent <<<"$gone"
fi
[[ -z "$grown$gone" ]] || exit 1
echo "Panic-site ratchet: OK — $(grep -c . <<<"$current" || true) production sites of ${RATCHET[*]} match the baseline; ${DENY[*]} at zero."
