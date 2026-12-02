#!/usr/bin/env bash
#
# IO census (#3478, ADR-0006 "One IO path"): every core-scope IO site in
# production code outside the shell-own modules is a line on a baseline that
# only shrinks. The rules are the ast-grep rules in scripts/io-census/rules/
# (file system, temp files, processes, launchers, network, environment, clock,
# randomness, keyring and clipboard, fonts, git, database, Python, watchers,
# standard streams, threads, and calls of the public IO functions in
# io-helper.yml). How to read and shrink the baseline: docs/architecture/io-census.md.
#
# A hit is keyed by its enclosing function:
#   <crate> <path under the crate>::<fn> <kind> <count>
# in scripts/io-census-baseline.txt (`<top>` outside any fn). The gate fails on
#   - a key that is not on the baseline, or a count above its line;
#   - a count below its line, or a line with no hit left (lower or delete it);
#   - with `--no-growth <ref>`: a baseline line that is new or higher than in
#     <ref>'s baseline, and a hit on a line this change edited whose key is on
#     <ref>'s baseline (ADR-0006: an edit to a baselined IO line moves the site
#     to a port). Edits elsewhere in a function with baselined hits are listed
#     as notices for review, not failures;
#   - an `ast-grep-ignore` comment with no rule id or naming an `io-` rule.
# There is no override. `--generate` rewrites the baseline and refuses to add a
# key or raise a count, so it only shrinks it.
#
# Scope: crates/*/src. Left out: files named `tests.rs`, `tests_*.rs`,
# `*_tests.rs`, anything under a `tests/` or `*_tests/` folder, the files an
# outline `#[cfg(test)] mod x;` names, items under a test attribute
# (scripts/io-census/utils/in-test.yml), and the shell-own paths in
# scripts/io-census/shell-own.txt. io-launch (OS dialogs, browsers,
# launchers) also counts test code and shell-own paths; only
# crates/signex-app/src/io_ports/native.rs may do it.
#
# Blind spots: a macro's token tree is matched by text (io-macro, one hit per
# macro, a narrower name list); calls are matched by path text, so a renamed
# import (`use std::fs as f`), a glob import, a fn pointer other than an fs
# function, clock or id source, and a method on a client not named `client`
# are not seen, while another type's method named like a path probe
# (`.exists()`) counts; in the DOMAIN crates the clippy half below closes these
# for the banned calls;
# two fns with one name in one file share a key; an outline test module with
# `#[path]` is not followed; the edit rule compares lines, so it cannot tell
# a reformat from a change.
#
# Usage: scripts/check_io_census.sh                    # check
#        scripts/check_io_census.sh --no-growth <ref>  # check, and the <ref> rules above (CI)
#        scripts/check_io_census.sh --generate         # shrink the baseline to the tree
#        scripts/check_io_census.sh --hits             # print `<file>\t<line>\t<kind>\t<end line>` per counted hit
# The census has a type-resolved half: scripts/check_domain_io.sh runs clippy's
# bans over the DOMAIN crates and fails on any banned call the census does not
# count, so a renamed or glob import cannot hide one. Both enforce one rule and
# share this baseline.
# IO_CENSUS_ROOT=<dir> checks another tree with the rules from this script's
# folder (the controls; an extension repository with a crates/*/src layout).
set -euo pipefail

verdict=""
trap 'rc=$?; if [[ -z "$verdict" ]]; then echo "IO census: FAIL — the gate stopped before its verdict (exit $rc)."; exit $(( rc == 0 ? 2 : rc )); fi' EXIT
stop() { echo "IO census: FAIL — $*"; verdict=fail; exit 2; }

mode=check
growth_ref=""
while (( $# )); do
  case "$1" in
    --generate) mode=generate ;;
    --hits) mode=hits ;;
    --no-growth)
      [[ -n "${2:-}" ]] || stop "--no-growth needs a git ref."
      growth_ref="$2"
      shift
      ;;
    *) stop "unknown argument $1." ;;
  esac
  shift
done

HERE="$(cd "$(dirname "$0")" && pwd)"
CONFIG="$HERE/io-census/sgconfig.yml"
ROOT="${IO_CENSUS_ROOT:-$(cd "$HERE/.." && pwd)}"
BASELINE="scripts/io-census-baseline.txt"
SHELL_OWN="scripts/io-census/shell-own.txt"
LAUNCH_ADAPTER="crates/signex-app/src/io_ports/native.rs"
TEST_FILE='(^|/)tests(_[A-Za-z0-9_]+)?\.rs$|_tests\.rs$|(^|/|_)tests/'
export LC_ALL=C

cd "$ROOT"
for tool in ast-grep jq git; do
  command -v "$tool" >/dev/null 2>&1 || stop "$tool is not installed."
done
compgen -G "crates/*/src" >/dev/null || stop "no crates/*/src under $ROOT."
[[ -f "$SHELL_OWN" ]] || stop "no $SHELL_OWN under $ROOT."

# ---- shell-own paths: `<path>` lines, each group under a what/evidence/principle block.
shell_own="$(tr -d '\r' < "$SHELL_OWN" | awk -v file="$SHELL_OWN" '
  /^[[:space:]]*#/ { if (paths) block = ""; paths = 0; block = block " " $0; next }
  /^[[:space:]]*$/ { block = ""; paths = 0; next }
  {
    paths = 1
    if (NF != 1) print "BAD\t" file ":" NR ": one path per line: " $0
    else if (!(block ~ /what:/ && block ~ /evidence:/ && block ~ /principle:/)) print "BAD\t" file ":" NR ": needs a comment block above it with what:, evidence: and principle: " $0
    else print "PATH\t" $1
  }')"
status=0
fail() { printf 'IO census: FAIL — %s\n' "$*"; status=1; }
while IFS=$'\t' read -r tag rest; do
  case "$tag" in
    BAD) fail "$rest" ;;
    PATH) [[ -e "$rest" ]] || fail "$SHELL_OWN lists $rest, which does not exist; delete the line." ;;
  esac
done <<<"$shell_own"
own_paths="$(awk -F'\t' '$1 == "PATH" { print $2 }' <<<"$shell_own")"

# ---- suppressions would be an override.
suppressed="$(grep -rnE --include='*.rs' 'ast-grep-ignore[[:space:]]*($|:.*(^|[^A-Za-z0-9_-])io-)' crates/*/src || true)"
if [[ -n "$suppressed" ]]; then
  fail "an ast-grep-ignore comment would hide census hits; move the IO behind a port instead:"
  awk '{ print "    " $0 }' <<<"$suppressed"
fi

# ---- scan.
scan="$(ast-grep scan -c "$CONFIG" --json=stream crates/*/src)" || stop "ast-grep could not scan crates/*/src."
# `<file>\t<line>\t<kind>` per production hit, line 1-based.
hits="$(jq -nr --arg tf "$TEST_FILE" --arg own "$own_paths" --arg adapter "$LAUNCH_ADAPTER" '
  def norm: gsub("\\\\"; "/");
  def folders: split("/") | range(1; length) as $i | .[0:$i] | join("/");
  [inputs] as $all
  | ($own | split("\n") | map(select(. != "") | {key: sub("/$"; ""), value: true}) | from_entries) as $own
  # Modules an outline `#[cfg(test)] mod x;` names: x.rs and x/.
  | ([ $all[] | select(.ruleId == "census-test-mod")
      | (.file | norm) as $f
      | (.text | capture("mod\\s+(?<m>[A-Za-z_][A-Za-z0-9_]*)\\s*;").m) as $m
      | (if ($f | test("(^|/)(mod|lib|main)\\.rs$")) then ($f | sub("/[^/]*$"; "")) else ($f | sub("\\.rs$"; "")) end) as $dir
      | {key: ($dir + "/" + $m), value: true} ] | from_entries) as $testmods
  | $all[] | select(.ruleId | startswith("io-"))
  | (.file | norm) as $f
  | select(
      if .ruleId == "io-launch" then $f != $adapter
      else
        ($f | test($tf) | not)
        and (any($f | sub("\\.rs$"; ""), folders; $testmods[.]) | not)
        and (any($f, ($f | folders); $own[.]) | not)
      end)
  | [$f, (.range.start.line + 1), (.ruleId | sub("^io-"; "")), (.range.end.line + 1)] | @tsv
' <<<"$scan")" || stop "jq could not read the scan."

# The census hits themselves, for the clippy half (scripts/check_domain_io.sh).
if [[ "$mode" == hits ]]; then
  printf '%s\n' "$hits"
  verdict=ok
  exit 0
fi

# ---- enclosing fns of the hit files: `<file>\t<start>\t<end>\t<name>`.
fns=""
if [[ -n "$hits" ]]; then
  files=()
  while IFS= read -r f; do files+=("$f"); done < <(cut -f1 <<<"$hits" | sort -u)
  fn_scan="$(ast-grep scan --json=stream --inline-rules '
id: census-fn
language: rust
rule:
  kind: function_item
  has: {field: name, pattern: $NAME}' "${files[@]}")" || stop "ast-grep could not list the functions."
  fns="$(jq -r '[(.file | gsub("\\\\"; "/")), (.range.start.line + 1), (.range.end.line + 1), .metaVariables.single.NAME.text] | @tsv' <<<"$fn_scan")"
fi

# `<file>\t<line>\t<kind>\t<fn>\t<fn start>\t<fn end>`: the innermost fn holds the hit.
located="$(awk -F'\t' -v OFS='\t' '
  FNR == NR { n[$1]++; fs[$1, n[$1]] = $2; fe[$1, n[$1]] = $3; fname[$1, n[$1]] = $4; next }
  NF {
    best = ""; bs = 0; be = 0
    for (i = 1; i <= n[$1]; i++)
      if (fs[$1, i] <= $2 && $2 <= fe[$1, i] && fs[$1, i] >= bs) { best = fname[$1, i]; bs = fs[$1, i]; be = fe[$1, i] }
    print $1, $2, $3, (best == "" ? "<top>" : best), bs, be
  }' <(printf '%s\n' "$fns") <(printf '%s\n' "$hits"))"

# `<crate> <path>::<fn> <kind>` per hit; `found` counts them.
key_of() { awk -F'\t' '{ split($1, p, "/"); path = substr($1, length(p[1]) + length(p[2]) + 3); print p[2] " " path "::" $4 " " $3 }'; }
found="$(printf '%s\n' "$located" | grep -v '^$' | key_of | sort | uniq -c | awk '{ print $2, $3, $4, $1 }' || true)"

# ---- the baseline: `<crate> <path>::<fn> <kind> <count>`.
parse_baseline() {
  tr -d '\r' | awk -v file="$1" '
    /^[[:space:]]*(#|$)/ { next }
    NF == 4 && $4 ~ /^[0-9]+$/ && $2 ~ /::/ { print $1, $2, $3, $4; next }
    { print "BAD " file ":" NR ": not `<crate> <path>::<fn> <kind> <count>`: " $0 }'
}
listed=""
[[ -f "$BASELINE" ]] && listed="$(parse_baseline "$BASELINE" < "$BASELINE")"
while IFS= read -r bad; do [[ -n "$bad" ]] && fail "${bad#BAD }"; done < <(grep '^BAD ' <<<"$listed" || true)
listed="$(grep -v '^BAD ' <<<"$listed" || true)"

# `new|grown|shrunk|stale <key> <listed> <found>`
diff_counts() {
  awk '
    FNR == NR { if (NF == 4) want[$1 " " $2 " " $3] = $4; next }
    NF == 4 { have[$1 " " $2 " " $3] = $4 }
    END {
      for (k in have) {
        if (!(k in want)) print "new", k, 0, have[k]
        else if (have[k] > want[k]) print "grown", k, want[k], have[k]
        else if (have[k] < want[k]) print "shrunk", k, want[k], have[k]
      }
      for (k in want) if (!(k in have)) print "stale", k, want[k], 0
    }' <(printf '%s\n' "$1") <(printf '%s\n' "$2") | sort
}
report="$(diff_counts "$listed" "$found")"
section() {
  local kind="$1" title="$2" rows
  rows="$(awk -v k="$kind" '$1 == k { print "    " $2, $3, $4, "(listed " $5 ", found " $6 ")" }' <<<"$report")"
  [[ -z "$rows" ]] && return 0
  fail "$title"
  printf '%s\n' "$rows"
}

if [[ "$mode" == generate ]]; then
  if (( status )); then
    verdict=fail
    exit 1
  fi
  if [[ -f "$BASELINE" ]] && grep -qE '^(new|grown) ' <<<"$report"; then
    section new "--generate only shrinks the baseline; these IO sites are new. Move them behind a port:"
    section grown "--generate only shrinks the baseline; these counts grew. Move the new IO behind a port:"
    verdict=fail
    exit 1
  fi
  {
    echo "# IO census baseline (scripts/check_io_census.sh, #3478, ADR-0006 \"One IO path\")."
    echo "# \`<crate> <path>::<fn> <kind> <count>\`: production IO not yet behind a port."
    echo "# This list only shrinks. Lower it with: bash scripts/check_io_census.sh --generate"
    echo "# Reading it and moving a site: docs/architecture/io-census.md."
    printf '%s\n' "$found" | grep -v '^$' || true
  } > "$BASELINE"
  echo "IO census: wrote $BASELINE ($(printf '%s\n' "$found" | grep -c . || true) lines)."
  verdict=ok
  exit 0
fi

section new "IO in production code that is not on $BASELINE; do it through a port (crate, fn, kind):"
section grown "more IO than $BASELINE lists; do the new IO through a port (crate, fn, kind):"
section shrunk "less IO than listed; lock in the gain with \`bash scripts/check_io_census.sh --generate\` (crate, fn, kind):"
section stale "no IO left at these baseline lines; delete them with \`bash scripts/check_io_census.sh --generate\` (crate, fn, kind):"

# ---- against <ref>: the baseline only shrinks, and a baselined IO line is not edited.
if [[ -n "$growth_ref" ]]; then
  if ! git rev-parse -q --verify "$growth_ref^{commit}" >/dev/null; then
    fail "--no-growth: $growth_ref is no commit here."
  elif ! old="$(git show "$growth_ref:$BASELINE" 2>/dev/null)"; then
    if git cat-file -e "$growth_ref:scripts/check_io_census.sh" 2>/dev/null; then
      fail "--no-growth: $growth_ref has the census but no $BASELINE."
    else
      echo "IO census: $growth_ref has no census yet; nothing to compare."
    fi
  else
    was="$(parse_baseline "$growth_ref:$BASELINE" <<<"$old" | grep -v '^BAD ' || true)"
    grew="$(diff_counts "$was" "$listed" | awk '$1 == "new" || $1 == "grown" { print "    " $2, $3, $4, "(" $5 " in the base, " $6 " now)" }')"
    if [[ -n "$grew" ]]; then
      fail "$BASELINE grew against $growth_ref; it only shrinks (ADR-0006). Move the IO behind a port:"
      printf '%s\n' "$grew"
    fi
    # Lines this change added or edited: `<file>\t<line>`.
    changed="$(git diff -U0 --no-renames --no-color "$growth_ref" -- crates | awk -v OFS='\t' '
      /^\+\+\+ / { f = substr($0, 7); next }
      /^@@ / {
        split($3, a, ","); start = substr(a[1], 2) + 0; len = (a[2] == "" ? 1 : a[2] + 0)
        for (i = 0; i < len; i++) print f, start + i
      }')" || stop "git diff against $growth_ref failed."
    if [[ -n "$changed" ]]; then
      # A baselined key in <ref> whose hit line, or whose fn, this change touched.
      touched="$(awk -F'\t' -v OFS='\t' '
        FNR == 1 { part++ }
        part == 1 { if (split($0, w, " ") == 4) base[w[1] " " w[2] " " w[3]] = 1; next }
        part == 2 { edited[$1 "\t" $2] = 1; byfile[$1] = byfile[$1] " " $2; next }
        NF {
          split($1, p, "/"); key = p[2] " " substr($1, length(p[1]) + length(p[2]) + 3) "::" $4 " " $3
          if (!(key in base)) next
          if (($1 "\t" $2) in edited) { print "line", $1 ":" $2, key; next }
          m = split(byfile[$1], ls, " ")
          for (i = 1; i <= m; i++) if (ls[i] >= $5 && ls[i] <= $6) { print "fn", $1 ":" $2, key; break }
        }' <(printf '%s\n' "$was") <(printf '%s\n' "$changed") <(printf '%s\n' "$located"))"
      lines="$(awk -F'\t' '$1 == "line" { print "    " $2 "  " $3 }' <<<"$touched")"
      if [[ -n "$lines" ]]; then
        fail "this change edits baselined IO lines; an edited site moves behind a port (ADR-0006, no override):"
        printf '%s\n' "$lines"
      fi
      notes="$(awk -F'\t' '$1 == "fn" { print "    " $2 "  " $3 }' <<<"$touched" | sort -u)"
      if [[ -n "$notes" ]]; then
        echo "IO census: notice — this change edits functions with baselined IO; review that the IO itself is unchanged:"
        printf '%s\n' "$notes"
      fi
    fi
  fi
fi

verdict=ok
if (( status )); then
  exit 1
fi
total="$(awk '{ s += $4 } END { print s + 0 }' <<<"$found")"
echo "IO census: OK — $(grep -c . <<<"$listed" || true) baseline lines, $total IO sites, none new."
