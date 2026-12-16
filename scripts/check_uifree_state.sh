#!/usr/bin/env bash
#
# Core-bound state stays UI-free (ADR-0006, "Enforcement", #2494): a ratchet on
# the type-resolved facts of the `type_uses` lint (tools/dylint/signex_arch).
# Rules, allowlist, closure, syntax guard and blind spots:
# docs/architecture/io-census.md, "The UI-free state ratchet".
# The rule file and the baseline are owned by the maintainers (CODEOWNERS):
# adding a module needs Caner's or Hakan's OK.
#
# Usage:
#   UIFREE_FACTS=<facts> scripts/check_uifree_state.sh              # check (CI)
#   UIFREE_FACTS=<facts> scripts/check_uifree_state.sh --generate   # rewrite the baseline
#
# The facts come from scripts/io-census/collect_facts.sh (UIFREE_FACTS, else
# IO_CENSUS_FACTS). UIFREE_ROOT=<dir> checks another tree and UIFREE_AWK=<awk>
# picks the awk (both used by the controls script).
#
set -euo pipefail

SCRIPTS="$(cd "$(dirname "$0")" && pwd)"
ROOT="${UIFREE_ROOT:-$(cd "$SCRIPTS/.." && pwd)}"
RULES="scripts/uifree-state.txt"
BASELINE="scripts/uifree-state-baseline.txt"
APP_SRC="crates/signex-app/src"
LEXER="$SCRIPTS/check_core_guard.awk"
TEST_RULE="$SCRIPTS/uifree-test-item.yml"
INTERNAL_TESTS_CFG='#[cfg(any(test, feature = "__internal_tests"))]'
AWK="${UIFREE_AWK:-awk}"

stop() { echo "UI-free state: FAIL — $*" >&2; exit 2; }

FACTS="${UIFREE_FACTS:-${IO_CENSUS_FACTS:-}}"
[[ -z "$FACTS" || "$FACTS" == /* ]] || FACTS="$PWD/$FACTS"

cd "$ROOT"
for tool in ast-grep jq git; do
  command -v "$tool" >/dev/null || stop "$tool is not installed."
done
for f in "$RULES" crates/signex-app/Cargo.toml; do
  [[ -f "$f" ]] || stop "no $f under $ROOT."
done

TMP="$(mktemp -d)"
trap 'rm -rf "$TMP"' EXIT

# ---- the facts: fail closed. Only a Linux workspace run of this very tree
# with signex_app's type facts in it is read; no facts never pass.
[[ -n "$FACTS" ]] || stop "no type facts. Collect them with \`bash scripts/io-census/collect_facts.sh -o <file>\` and pass UIFREE_FACTS=<file>."
[[ -f "$FACTS" ]] || stop "the facts file $FACTS is not a file."
key="$(IO_CENSUS_ROOT="$ROOT" bash "$SCRIPTS/check_io_census.sh" --tree-key 2>"$TMP/key.err")" \
  || stop "check_io_census.sh --tree-key failed: $(cat "$TMP/key.err")"
jq -c 'select(.fact == "meta" or ((.fact == "adt" or .fact == "field" or .fact == "module") and .crate == "signex_app"))' \
  "$FACTS" > "$TMP/facts" 2>"$TMP/jq.err" || stop "jq could not read $FACTS: $(cat "$TMP/jq.err")"
jq -en --arg key "$key" 'any(inputs; .fact == "meta" and .os == "linux" and .tree == $key and ((.runs // []) | index("workspace")))' \
  "$TMP/facts" >/dev/null || stop "$FACTS holds no linux/workspace run of this tree (tree key $key); collect the facts again."
jq -en 'any(inputs; .fact == "adt")' "$TMP/facts" >/dev/null \
  || stop "$FACTS holds no signex_app type facts (lint type_uses); collect them with this tree's dylint.toml."

# Rule-file entries of one kind, `#` comments and blanks dropped.
entries() {
  { grep -E "^$1[[:space:]]" "$RULES" || true; } | sed 's/#.*$//; s/[[:space:]]*$//' | tr -d '\r'
}

# The module path of a signex-app source file, as the lint names it.
modpath() {
  local rel="${1#"$APP_SRC"/}"
  rel="${rel%.rs}"
  rel="${rel%/mod}"
  [[ "$rel" == lib || "$rel" == main ]] && { echo signex_app; return; }
  echo "signex_app::${rel//\//::}"
}

DOMAIN_CRATES="$(bash "$SCRIPTS/crate_roles.sh" domain | tr '-' '_' | grep -v '^$')" \
  || stop "scripts/crate_roles.sh could not read the crate roles, or no crate has role \"domain\"."
ALLOWED_CRATES="$(printf '%s\n' std core alloc signex_commands signex_i18n_ids "$DOMAIN_CRATES" \
  "$(entries crate | awk '{ print $2 }')" | grep -v '^$')"

status=0
LISTED=""
LISTED_FILES=""
GUARD_FILES=""
while read -r _ path; do
  [[ -z "$path" ]] && continue
  if [[ ! -f "$path" || "$path" != "$APP_SRC"/* ]]; then
    echo "UI-free state: FAIL — listed module $path is not a signex-app source file."
    status=1
    continue
  fi
  # A module under a listed module is held to its closure and syntax guard,
  # but is no allowed origin unless it is listed itself.
  LISTED="$LISTED$(modpath "$path")"$'\t'"$path"$'\n'
  LISTED_FILES="$LISTED_FILES$path"$'\n'
  dir="${path%.rs}"
  [[ "$path" == */mod.rs ]] && dir="${path%/mod.rs}"
  GUARD_FILES="$GUARD_FILES$path"$'\n'
  if [[ -d "$dir" ]]; then GUARD_FILES="$GUARD_FILES$(find "$dir" -type f -name '*.rs')"$'\n'; fi
done < <(entries module)
# The module path of every signex-app source file: a def in a module under a
# listed module is not the listed module's, even when that module has no facts.
FILE_MODULES="$(find "$APP_SRC" -type f -name '*.rs' | while IFS= read -r f; do modpath "$f"; done)"

{ entries struct | awk '{ print "struct\t" $2 "\t" $3 "\t" $4 }'
  entries enum | awk '{ print "enum\t" $2 "\t" $3 "\t" $4 }'; } > "$TMP/scanned"
while IFS=$'\t' read -r _ file _ _; do
  [[ -f "$file" ]] && continue
  echo "UI-free state: FAIL — $RULES names $file, which does not exist."
  status=1
done < "$TMP/scanned"

# ---- the verdicts on the facts (docs/architecture/io-census.md, "The UI-free
# state ratchet"): COUNT per counted field, VIOL per closure breach, MISSING
# per rule-file type the facts lack.
# shellcheck disable=SC2016 # jq program, not shell expansions.
# The inputs go through files, not arguments: Linux caps one argument at
# 128 KiB, and the module list of every signex-app file is larger.
printf '%s\n' "$ALLOWED_CRATES" | jq -R . | jq -sc 'map(select(. != ""))' > "$TMP/crates.json"
printf '%s' "$LISTED" | jq -Rc 'select(. != "") | split("\t") | {module: .[0], file: .[1]}' | jq -sc . > "$TMP/listed.json"
printf '%s\n' "$FILE_MODULES" | jq -R . | jq -sc 'map(select(. != ""))' > "$TMP/filemods.json"
jq -Rc 'split("\t") | {kind: .[0], file: .[1], name: .[2], globs: (.[3] // "")}' "$TMP/scanned" | jq -sc . > "$TMP/scanned.json"
jq -rn \
  --slurpfile crates "$TMP/crates.json" \
  --slurpfile listed "$TMP/listed.json" \
  --slurpfile filemods "$TMP/filemods.json" \
  --slurpfile scanned "$TMP/scanned.json" '
  $crates[0] as $crates | $listed[0] as $listed
  | $filemods[0] as $filemods | $scanned[0] as $scanned
  | def under($p): . == $p or startswith($p + "::");
  def glob_ok($globs): . as $n
    | ($globs | split(",") | map(select(. != ""))) as $g
    | (if ($g | length) == 0 then ["*"] else $g end) as $g
    | def hit: ("^" + ltrimstr("!") | gsub("\\*"; ".*")) + "$" | . as $re | $n | test($re);
    (any($g[]; startswith("!") and hit) | not) and any($g[]; (startswith("!") | not) and hit);
  [inputs | select(.fact != "meta")] as $f
  | ($f | map(select(.fact == "field")) | group_by(.owner) | map({key: .[0].owner, value: .}) | from_entries) as $fields
  # Every known signex_app module: from the facts (and their parents) and from the files.
  | ([$f[] | select(.fact == "adt" or .fact == "module") | .module] + $filemods
      | map(split("::") as $s | range(1; $s | length + 1) as $i | $s[:$i] | join("::"))
      | map({key: ., value: true}) | from_entries) as $modset
  # A def that is the module $m or defined in it, not in a module under it.
  | def in_module($m): . == $m
      or (startswith($m + "::") and (ltrimstr($m + "::") | split("::") as $r
          | all(range(1; $r | length); ($modset[$m + "::" + ($r[:.] | join("::"))] // false) | not)));
  def allowed: . as $d
    | if startswith("param:") then false
      elif any($crates[]; . == ($d | split("::")[0])) then true
      elif under("signex_app::app::core") then true
      else any($listed[]; .module as $m | $d | in_module($m)) end;
  # The disallowed defs a field reaches, through the fields of allowed
  # signex_app types too (cycle-guarded by seen).
  def bad: reduce .uses[] as $u ({bad: [], seen: .seen};
        if ($u | allowed | not) then .bad += [$u]
        elif ($u | startswith("signex_app::")) and (any(.seen[]; . == $u) | not) then
          .seen += [$u]
          | ({uses: ([$fields[$u][]?.uses[]] | unique), seen: .seen} | bad) as $r
          | .bad += ($r.bad | map($u + " > " + .)) | .seen = $r.seen
        else . end);
  ( $scanned[] as $e
    | [$f[] | select(.fact == "adt" and .file == $e.file and .kind == $e.kind and (.def | split("::") | last) == $e.name)] as $adts
    | if ($adts | length) == 0 then "MISSING\t\($e.kind)\t\($e.file)\t\($e.name)"
      else $adts[] as $a
        | [$fields[$a.def][]? | select((if $e.kind == "enum" then .variant else .field end) | glob_ok($e.globs))] as $sel
        | if ($e.kind == "struct" and ($sel | length) == 0) then "MISSING\t\($e.kind)\t\($e.file)\t\($e.name)"
          else $sel[] as $fl
            | ({uses: $fl.uses, seen: [$a.def]} | bad | .bad | unique) as $b
            | select($b | length > 0)
            | (($a.def | split("::") | last) + (if $fl.variant then "::" + $fl.variant else "" end) + "." + $fl.field) as $name
            | "COUNT\t\($a.def | sub("^signex_app"; "crate"))\(if $fl.variant then "::" + $fl.variant else "" end).\($fl.field)\t\($fl.file):\($fl.line) \($name) uses \($b | join(", "))"
          end
      end ),
  # A listed module needs its own facts from its own file: a cfg-gated or
  # `#[path]`-mounted module has none here, or facts of another file.
  ( $listed[] as $l
    | select(any($f[]; (.fact == "module" or .fact == "adt") and .module == $l.module and .file == $l.file) | not)
    | "MISSING\tmodule\t\($l.file)\t\($l.module)" ),
  ( $f[] | select(.fact == "module") as $m | select(any($listed[]; .module as $l | $m.module | under($l)))
    | .uses[] as $u
    | ( select($u.def | allowed | not) | "VIOL\t\($m.file) (\($m.module)) names \($u.def)" ),
      # `via` lists only re-export modules; each must be allowed.
      ( $u.via[] as $v | select($v | allowed | not)
        | "VIOL\t\($m.file) (\($m.module)) reaches \($u.def) through \($v)" ) )
' "$TMP/facts" | tr -d '\r' | awk '!seen[$0]++' > "$TMP/verdicts" || stop "jq could not judge the facts."

while IFS=$'\t' read -r _ kind file name; do
  if [[ "$kind" == module ]]; then
    echo "UI-free state: FAIL — $RULES lists module $file; the facts hold no module or type fact of $name from that file (cfg-gated, #[path]-mounted, or its code names nothing)."
  else
    echo "UI-free state: FAIL — $RULES names $kind $name in $file; the facts hold no such $kind (or no matching field) there."
  fi
  status=1
done < <(grep '^MISSING' "$TMP/verdicts" || true)
{ grep '^COUNT' "$TMP/verdicts" || true; } | awk -F'\t' '!seen[$2]++' > "$TMP/counted"
count="$(grep -c . "$TMP/counted" || true)"
keys="$(cut -f2 "$TMP/counted" | LC_ALL=C sort)"

if [[ "${1:-}" == "--generate" ]]; then
  {
    echo "# UI-free state baseline (scripts/check_uifree_state.sh, ADR-0006). The count may only go down."
    echo "# Regenerate with: bash scripts/check_uifree_state.sh --generate"
    echo "count=$count"
    awk 'NF { print "field=" $0 }' <<<"$keys"
  } > "$BASELINE.tmp"
  mv "$BASELINE.tmp" "$BASELINE"
  echo "Wrote $BASELINE ($count counted fields)."
  exit 0
fi

viols="$({ grep '^VIOL' "$TMP/verdicts" || true; } | cut -f2-)"
if [[ -n "$viols" ]]; then
  echo "UI-free state: FAIL — a listed module is not UI-free:"
  awk '{ print "    " $0 }' <<<"$viols"
  status=1
fi

# ---- syntax guard: what the Linux facts cannot see. A non-test cfg hides
# code from the lint, `#[path]` and `include!` paste other files in, and an
# `extern crate` of a crate outside the allowlist (or any alias at the crate
# root, #2496) renames a crate. Test items (scripts/uifree-test-item.yml) are
# skipped; comments and strings are dropped by scripts/check_core_guard.awk.
# shellcheck disable=SC2016 # awk program, not shell expansions.
guard() {
  local scan internal
  scan="$(ast-grep scan --rule "$TEST_RULE" --json=compact "$1")" \
    || stop "ast-grep could not run $TEST_RULE on $1."
  # The one non-test cfg allowed: the integration-test feature, matched on the
  # syntax tree because the lexer blanks the feature name (Hakan, 2026-12-16).
  # `ast-grep run` exits 1 when nothing matches; it then prints `[]`.
  internal="$(ast-grep run --lang rust --pattern "$INTERNAL_TESTS_CFG" --json=compact "$1")" \
    || [[ "$internal" == "[]" ]] || stop "ast-grep could not look for $INTERNAL_TESTS_CFG in $1."
  { jq -r '.[] | "T\t\(.range.start.line + 1)\t\(.range.end.line + 1)"' <<<"$scan"
    jq -r '.[] | "A\t\(.range.start.line + 1)\t\(.range.end.line + 1)"' <<<"$internal"
    "$AWK" -v f=L -v depth=0 -v mode=lines -f "$LEXER" "$1"; } \
  | "$AWK" -v file="$1" -v root="$2" -v decl="${3:-}" -v crates="$(tr '\n' ' ' <<<"$ALLOWED_CRATES")" '
    BEGIN { n = split(crates, c, " "); for (i = 1; i <= n; i++) ok[c[i]] = 1 }
    # A cfg or cfg_attr whose predicate is not bare `test`.
    function cfgs(t, ln, what,   rest, after) {
      rest = t
      while (match(rest, /#!?[[:space:]]*\[[[:space:]]*cfg(_attr)?[[:space:]]*\(/)) {
        after = substr(rest, RSTART + RLENGTH)
        if (after !~ /^[[:space:]]*test[[:space:]]*[),]/) print file ":" ln what " uses a non-test cfg: " t
        rest = after
      }
    }
    # `#[path]` and `include!`: they paste in another file.
    function pastes(t, ln) {
      if (t ~ /#!?[[:space:]]*\[[[:space:]]*path[[:space:]]*=/) print file ":" ln " mounts a file with #[path]: " t
      if (t ~ /(^|[^A-Za-z0-9_])include[[:space:]]*!/) print file ":" ln " pastes source with include!: " t
    }
    /^T\t/ { split($0, t, "\t"); ts[++nt] = t[2]; te[nt] = t[3]; next }
    # One-line attributes only; a split one stays a non-test cfg (fail-safe).
    /^A\t/ { split($0, t, "\t"); if (t[2] == t[3]) internal[t[2]]++; next }
    {
      line = $0; sub(/^L:/, "", line); ln = line; sub(/:.*/, "", ln); code = substr(line, length(ln) + 2)
      for (i = 1; i <= nt; i++) if (ln + 0 >= ts[i] + 0 && ln + 0 <= te[i] + 0) next
      # Each syntax-tree match on this line turns one blanked copy of it into
      # `#[cfg(test)]`; any other cfg on the line is still judged. The lexer
      # splits a line with a `use` into several records, so the budget is
      # used up across them, not granted to each.
      while (internal[ln] > 0 && sub(/#[[:space:]]*\[[[:space:]]*cfg[[:space:]]*\([[:space:]]*any[[:space:]]*\([[:space:]]*test[[:space:]]*,[[:space:]]*feature[[:space:]]*=[[:space:]]*""[[:space:]]*\)[[:space:]]*\)[[:space:]]*\]/, "#[cfg(test)]", code))
        internal[ln]--
      # The parent of a listed module: `#[path]` and `include!` anywhere in it,
      # a non-test cfg only on the `mod <decl>` line and the attribute lines
      # right above it.
      if (decl != "") {
        pastes(code, ln)
        if (code ~ /^[[:space:]]*#!?[[:space:]]*\[.*\][[:space:]]*$/) { attrs = attrs " " code; next }
        # The lexer drops the `;` of a record after a `use` on the same line.
        if (code ~ ("(^|[^A-Za-z0-9_])mod[[:space:]]+" decl "[[:space:]]*([;{]|$)")) cfgs(attrs " " code, ln, " mod " decl)
        attrs = ""
        next
      }
      if (root) {
        if (code ~ /(^|[^A-Za-z0-9_])extern[[:space:]]+crate[[:space:]]+[A-Za-z_][A-Za-z0-9_]*[[:space:]]+as[[:space:]]/) print file ":" ln " aliases an extern crate at the crate root: " code
        next
      }
      cfgs(code, ln, "")
      pastes(code, ln)
      if (match(code, /(^|[^A-Za-z0-9_])extern[[:space:]]+crate[[:space:]]+[A-Za-z_][A-Za-z0-9_]*/)) {
        x = substr(code, RSTART, RLENGTH); sub(/.*crate[[:space:]]+/, "", x)
        if (!(x in ok)) print file ":" ln " links extern crate " x ": " code
      }
    }'
}
: > "$TMP/guard"
for root in "$APP_SRC/lib.rs" "$APP_SRC/main.rs"; do
  if [[ -f "$root" ]]; then guard "$root" 1 >> "$TMP/guard"; fi
done
while IFS= read -r file; do
  if [[ -f "$file" ]]; then guard "$file" "" >> "$TMP/guard"; fi
done < <({ cut -f2 "$TMP/scanned"; printf '%s' "$GUARD_FILES"; } | grep -v '^$' | sort -u)
# Each listed module's `mod` declaration in its parent file.
while IFS= read -r path; do
  [[ -z "$path" ]] && continue
  rel="${path#"$APP_SRC"/}"
  rel="${rel%.rs}"
  rel="${rel%/mod}"
  name="${rel##*/}"
  parents=("$APP_SRC/lib.rs" "$APP_SRC/main.rs")
  [[ "$rel" == */* ]] && parents=("$APP_SRC/${rel%/*}.rs" "$APP_SRC/${rel%/*}/mod.rs")
  for parent in "${parents[@]}"; do
    if [[ -f "$parent" ]]; then guard "$parent" "" "$name" >> "$TMP/guard"; fi
  done
done <<<"$LISTED_FILES"
if [[ -s "$TMP/guard" ]]; then
  echo "UI-free state: FAIL — code the type facts cannot judge:"
  awk '!seen[$0]++ { print "    " $0 }' "$TMP/guard"
  status=1
fi

# ---- the shrink-only baseline.
[[ -f "$BASELINE" ]] || { echo "UI-free state: FAIL — $BASELINE is missing; run with --generate."; exit 1; }
base="$({ grep -E '^count=' "$BASELINE" || true; } | tail -n 1 | cut -d= -f2 | tr -d '\r ')"
[[ "$base" =~ ^[0-9]+$ ]] || { echo "UI-free state: FAIL — no numeric count= line in $BASELINE."; exit 1; }
known="$({ grep -E '^field=' "$BASELINE" || true; } | cut -d= -f2- | tr -d '\r' | LC_ALL=C sort)"
new_keys="$(LC_ALL=C comm -23 <(grep -v '^$' <<<"$keys" || true) <(grep -v '^$' <<<"$known" || true))"

if (( count > base )) || [[ -n "$new_keys" ]]; then
  echo "UI-free state: FAIL — $count counted fields (baseline $base). New:"
  while IFS= read -r k; do
    [[ -z "$k" ]] && continue
    awk -F'\t' -v k="$k" '$2 == k { print "    " $3 }' "$TMP/counted"
  done <<<"$new_keys"
  (( count > base )) && [[ -z "$new_keys" ]] && cut -f3 "$TMP/counted" | sed 's/^/    /'
  echo "  Give the field a type from std, a DOMAIN crate or app/core/, or move its type to a"
  echo "  module listed as UI-free in $RULES first (ADR-0006, Enforcement)."
  echo "  A renamed or moved counted field needs --generate and a maintainer's approval of $BASELINE."
  status=1
elif (( count < base )); then
  echo "UI-free state: $count counted fields, below the baseline of $base. Lower it:"
  echo "  bash scripts/check_uifree_state.sh --generate, then commit $BASELINE."
fi

(( status )) && exit 1
echo "UI-free state: OK — $count counted fields (baseline $base), $(entries module | grep -c . || true) UI-free modules."
