#!/usr/bin/env bash
#
# Panic-site ratchet (#4001): production code may not gain a panic path.
# Clippy runs over the workspace's lib and bin targets with the features
# scripts/panic-sites-features.txt lists as production; a workspace feature on
# neither of its lists fails, so test features stay out of scope. Every lint
# is passed with --force-warn, so a local #[allow] or #[expect] hides nothing.
# Clippy does not look inside a local `macro_rules!`, so the bodies of the
# macros the production build compiles are scanned for the same shapes.
#
#   deny set     todo, unimplemented, unwrap_used, panic: at zero; any hit fails.
#   ratchet set  expect_used, unreachable, exit, allow_attributes_without_reason:
#                each site is a line of scripts/panic-sites-baseline.txt, and
#                the baseline equals the sites, so it shrinks with the code.
#
# A site is `<lint>\t<file>\t<enclosing item>\t<source text>`. The item is
# the path of the items around the line (`m::<T as Trait>::f`, `-` at file
# level), read with ast-grep; an attribute counts in the item it decorates.
# The text is the whole flagged span, whitespace folded. The baseline is a
# sorted multiset, so a shift of line numbers changes nothing. Rationale and
# blind spots: docs/architecture/panic-sites.md.
#
# Usage:
#   scripts/check_panic_sites.sh                  # clippy; the sites must equal the baseline
#   scripts/check_panic_sites.sh --generate       # rewrite the baseline from clippy
#   scripts/check_panic_sites.sh --base-ref <rev> # the baseline may only shrink against <rev>
#
# Clippy's JSON is kept in <target dir>/panic-sites-clippy.json. PANIC_SITES_ROOT=<dir>
# works on another tree and PANIC_SITES_CLIPPY_JSON=<file> reads clippy's JSON
# from a file (scripts/test_check_panic_sites.sh); PANIC_SITES_REQUIRE_SOURCES=1
# holds that canned JSON to a real run's rule that it names compiled files.
set -euo pipefail

ROOT="$(cd "${PANIC_SITES_ROOT:-$(dirname "$0")/..}" && pwd -P)"
REL_BASELINE=scripts/panic-sites-baseline.txt
BASELINE="$ROOT/$REL_BASELINE"
FEATURES="$ROOT/scripts/panic-sites-features.txt"
KEEP="${CARGO_TARGET_DIR:-$ROOT/target}/panic-sites-clippy.json"
DENY=(todo unimplemented unwrap_used panic)
RATCHET=(expect_used unreachable exit allow_attributes_without_reason)
DENY_RE="$(IFS='|'; echo "${DENY[*]}")"
RATCHET_RE="$(IFS='|'; echo "${RATCHET[*]}")"
# shellcheck disable=SC2016 # $NAME, $TYPE, $TRAIT are ast-grep metavariables
ITEM_RULES='id: named
language: rust
rule:
  any: [{kind: function_item}, {kind: mod_item}, {kind: trait_item}, {kind: struct_item},
        {kind: enum_item}, {kind: union_item}, {kind: const_item}, {kind: static_item}]
  has: {field: name, pattern: $NAME}
---
id: macro
language: rust
rule: {kind: macro_definition, has: {field: name, pattern: $NAME}}
---
id: impl_trait
language: rust
rule:
  kind: impl_item
  all: [{has: {field: type, pattern: $TYPE}}, {has: {field: trait, pattern: $TRAIT}}]
---
id: impl
language: rust
rule:
  kind: impl_item
  has: {field: type, pattern: $TYPE}
  not: {has: {field: trait, regex: "."}}'
# A `macro_rules!` that is not test code: not right under an attribute that
# is exactly #[cfg(test)], not in a module that is.
MACRO_RULE='id: production-macro
language: rust
utils:
  cfg-test: {kind: attribute_item, regex: "^#\\[\\s*cfg\\s*\\(\\s*test\\s*\\)\\s*\\]$"}
rule:
  kind: macro_definition
  not:
    any:
      - follows: {matches: cfg-test}
      - inside: {stopBy: end, kind: mod_item, follows: {matches: cfg-test}}'
# The comment nodes inside a macro body: the parser tells a comment from a
# `//` in a string literal.
COMMENT_RULE='id: macro-comment
language: rust
rule:
  any: [{kind: line_comment}, {kind: block_comment}]
  inside: {kind: macro_definition, stopBy: end}'
# Whitespace folded to one space, then none before `.`, `)`, `]`, `,`, `?` or
# after `(`, `[`, so a rustfmt rewrap of the same tokens gives the same text.
FOLDED='def folded: gsub("\\s+"; " ") | gsub("^ | $"; "") | gsub(" (?=[.)\\],?])"; "") | gsub("(?<=[(\\[]) "; "");'
# Panic shapes in a macro body, matched on its raw text: whitespace (newlines
# too) may sit around `.`, `!`, `::` and `(`, and a turbofish may sit before
# `::unwrap` / `::expect`. One lint per line, `<lint>\t<regex>`.
TURBOFISH='(?:\s*::\s*<(?:[^<>]|<[^<>]*>)*>)?'
MACRO_SHAPES="panic	\\bpanic\\s*!
todo	\\btodo\\s*!
unimplemented	\\bunimplemented\\s*!
unwrap_used	\\.\\s*unwrap\\s*\\(|\\b(?:Option|Result)$TURBOFISH\\s*::\\s*unwrap\\b
expect_used	\\.\\s*expect\\s*\\(|\\b(?:Option|Result)$TURBOFISH\\s*::\\s*expect\\b
unreachable	\\bunreachable\\s*!
exit	\\bprocess\\s*::\\s*exit\\b"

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

# `lint\tfile\tline\ttext`, one row per clippy site. The text is every line of
# the span, joined and folded (FOLDED), so a multi-line call keeps its
# message. A site inside a macro expansion is placed at its outermost call
# site and named by the macro. A file built into two targets reports a site
# twice; file:line:column folds those.
clippy_sites() {
  jq -r --arg re "^clippy::($DENY_RE|$RATCHET_RE)$" "$FOLDED"'
    select(.reason == "compiler-message") | .message
    | select(.code.code // "" | test($re))
    | (.spans[] | select(.is_primary)) as $p
    | ([$p | recurse(.expansion.span // empty)] | last) as $s
    | [(.code.code | ltrimstr("clippy::")), $s.file_name, $s.line_start, $s.column_start,
       (if $p.expansion
        then "expansion of " + ([$p | recurse(.expansion.span // empty) | .expansion.macro_decl_name // empty] | last)
        else ([$s.text[]?.text] | join(" ") | folded) end)]
    | @tsv' | tr -d '\r' | sort -u -t$'\t' -k1,4 | cut -f1,2,3,5
}

# The workspace source files the production build compiled, from the dep-info
# file next to each workspace artifact.
production_sources() {
  local artifacts dep
  artifacts="$(jq -r --arg root "$ROOT/" '
    select(.reason == "compiler-artifact")
    | select(.manifest_path | startswith($root) and (ltrimstr($root) | startswith("vendor/") | not))
    | select(any(.target.kind[]; . == "lib" or . == "rlib" or . == "bin" or . == "proc-macro"))
    | .filenames[0]' | tr -d '\r')" || return 1
  [[ -n "$artifacts" ]] || return 0
  while IFS= read -r artifact; do
    dep="$(dirname "$artifact")/$(basename "$artifact" | sed -E 's/^lib//; s/\.[^.]+$/.d/')"
    [[ -f "$dep" ]] || { echo "no dep-info file $dep" >&2; return 1; }
    sed -nE 's/^(.*\.rs):$/\1/p' "$dep"
  done <<<"$artifacts" | sed "s|^$ROOT/||" | { grep -v -e '^/' -e '^vendor/' || true; } | LC_ALL=C sort -u
}

# `lint\tfile\tline\ttext` for each MACRO_SHAPES match in the body of a
# production `macro_rules!` in the given files. The comment nodes the parser
# finds in it are blanked first (ast-grep columns are bytes, hence charcol);
# a `//` inside a string literal is no comment and stays. The text is the
# rest of the line from the match, folded.
macro_sites() {
  [[ $# -gt 0 ]] || return 0
  local shapes comments
  shapes="$(jq -Rn '[inputs | split("\t") | {lint: .[0], re: .[1]}]' <<<"$MACRO_SHAPES")"
  comments="$(ast-grep scan --inline-rules "$COMMENT_RULE" --json=stream "$@" |
    jq -sc 'map({file, sl: .range.start.line, sc: .range.start.column,
                 el: .range.end.line, ec: .range.end.column})')" || return 1
  ast-grep scan --inline-rules "$MACRO_RULE" --json=stream "$@" |
    jq -r --argjson shapes "$shapes" --argjson comments "$comments" "$FOLDED"'
    def charcol($line; $byte):
      first(range(0; ($line | length) + 1) | select(($line[0:.] | utf8bytelength) >= $byte));
    def blank($b0; $b1):
      charcol(.; $b0) as $c0 | charcol(.; $b1) as $c1
      | .[0:$c0] + ([range($c1 - $c0) | " "] | join("")) + .[$c1:];
    .file as $file | .range.start.line as $start | .range.end.line as $end
    | .range.start.column as $col
    | (reduce ($comments[] | select(.file == $file and .sl >= $start and .el <= $end)) as $c
        (.text | split("\n");
         reduce range($c.sl - $start; $c.el - $start + 1) as $i (.;
           (if $i == 0 then $col else 0 end) as $shift
           | .[$i] |= blank(
               (if $i == $c.sl - $start then $c.sc - $shift else 0 end);
               (if $i == $c.el - $start then $c.ec - $shift else utf8bytelength end))))
      | join("\n")) as $body
    | $shapes[] as $shape
    | $body | match($shape.re; "g")
    | [$shape.lint, $file, $start + 1 + ($body[0:.offset] | [scan("\n")] | length),
       ($body[.offset:] | capture("^(?<line>[^\n]*)").line | folded)]
    | @tsv'
}

# `file\tstart line\tend line\tstart byte\tend byte\tname` for every named
# item, macro and impl of the files given (lines 1-based). An impl is
# `<Type as Trait>` or `<Type>`, generics kept, whitespace folded.
items_of() {
  ast-grep scan --inline-rules "$ITEM_RULES" --json=stream "$@" | jq -r '
    def norm: gsub("\\s+"; " ");
    .metaVariables.single as $m
    | [.file, .range.start.line + 1, .range.end.line + 1, .range.byteOffset.start, .range.byteOffset.end,
       (if .ruleId == "macro" then $m.NAME.text + "!"
        elif .ruleId == "impl_trait" then "<" + ($m.TYPE.text | norm) + " as " + ($m.TRAIT.text | norm) + ">"
        elif .ruleId == "impl" then "<" + ($m.TYPE.text | norm) + ">"
        else $m.NAME.text end)]
    | @tsv'
}

# Raw sites on stdin -> `lint\tfile\titem\ttext`, sorted. A site on an
# attribute line counts at the first line after its attributes and comments
# (the item it decorates). The items whose lines hold that line, outermost
# first (it starts earlier, or as early and ends later), make the path.
with_items() {
  local raw items files=()
  raw="$(cat)"
  [[ -n "$raw" ]] || return 0
  # A span in a file outside the tree (a dependency's macro) has no item.
  while IFS= read -r f; do [[ ! -f "$f" ]] || files+=("$f"); done < <(cut -f2 <<<"$raw" | sort -u)
  items=""
  if [[ ${#files[@]} -gt 0 ]]; then items="$(items_of "${files[@]}")" || return 1; fi
  awk -F'\t' '
    function load(f,   l, k) {
      if (f in loaded) return
      loaded[f] = 1; k = 0
      while ((getline l < f) > 0) src[f, ++k] = l
      close(f); len[f] = k
    }
    # The first line after the attribute(s) at line `at`. An attribute ends at
    # the bracket that closes its `#[`; what follows on that line (a trailing
    # `// see [1` comment) is not counted, nor is a bracket in a string
    # literal (`#[doc = "x [ y"]`).
    function target(f, at,   i, t, depth, closed, c, ch, quoted) {
      load(f)
      i = at
      while (i <= len[f]) {
        t = src[f, i]; sub(/^[ \t]+/, "", t)
        if (t ~ /^#\[/) {
          depth = 0; closed = 0; quoted = 0
          do {
            t = src[f, i]
            for (c = 1; c <= length(t) && !closed; c++) {
              ch = substr(t, c, 1)
              if (quoted) { if (ch == "\\") c++; else if (ch == "\"") quoted = 0 }
              else if (ch == "\"") quoted = 1
              else if (ch == "[") depth++
              else if (ch == "]" && --depth == 0) closed = 1
            }
            i++
          } while (!closed && i <= len[f])
          continue
        }
        if (i > at && (t ~ /^\/\// || t == "")) { i++; continue }
        break
      }
      return (i > at && i <= len[f]) ? i : at
    }
    FNR == NR {
      if (NF) { k = ++n[$1]; s[$1, k] = $2; e[$1, k] = $3; sb[$1, k] = $4; eb[$1, k] = $5; nm[$1, k] = $6 }
      next
    }
    NF {
      line = target($2, $3 + 0)
      depth = 0
      for (i = 1; i <= n[$2]; i++) if (s[$2, i] <= line && line <= e[$2, i]) pick[++depth] = i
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
if [[ -z "${PANIC_SITES_CLIPPY_JSON:-}" ]]; then
  mkdir -p "$(dirname "$KEEP")"
  printf '%s\n' "$json" > "$KEEP"
fi
if ! grep -q '"reason":"build-finished","success":true' <<<"$json"; then
  jq -r 'select(.reason == "compiler-message" and .message.level == "error") | .message.rendered' <<<"$json" 2>/dev/null | head -n 40 || true
  fail 2 "clippy did not build the production targets."
fi
from_clippy="$(clippy_sites <<<"$json")" || fail 2 "cannot read clippy's JSON."
sources="$(production_sources <<<"$json")" || fail 2 "cannot list the files the production build compiled."
macro_files=()
while IFS= read -r f; do [[ -z "$f" ]] || macro_files+=("$f"); done <<<"$sources"
# A real build always compiles workspace files; none means the dep-info
# lookup broke, and the macro scan would pass on nothing.
if [[ ${#macro_files[@]} -eq 0 && ( -z "${PANIC_SITES_CLIPPY_JSON:-}" || -n "${PANIC_SITES_REQUIRE_SOURCES:-}" ) ]]; then
  fail 2 "the production build's dep-info files name no workspace source file."
fi
from_macros="$(macro_sites ${macro_files[@]+"${macro_files[@]}"})" || fail 2 "ast-grep could not read the macro bodies."
raw="$(printf '%s\n%s\n' "$from_clippy" "$from_macros" | grep . || true)"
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
    echo "# <lint>TAB<file>TAB<enclosing item>TAB<source text>, one line per site."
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
