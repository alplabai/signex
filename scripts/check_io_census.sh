#!/usr/bin/env bash
#
# IO census (#3478, ADR-0006 "One IO path"): every core-scope IO site in
# production code outside the shell-own modules is a line on a baseline that
# only shrinks. The rules are the ast-grep rules in scripts/io-census/rules/
# (file system, temp files, processes, launchers, network, environment, clock,
# randomness, keyring and clipboard, fonts, git, database, Python, watchers,
# standard streams, threads), each also matched token by token inside a
# macro's arguments. On top, the callers of IO functions, one level: a fn
# whose body holds a direct hit is an IO function and every call of it from
# another fn is a `helper` hit. Two tiers: certain (direct hits, and helper
# calls of a uniquely named IO function) and guessed (`helper?`: calls of a
# name an IO function shares with another fn, listed in
# scripts/io-census/helpers.txt; such a call may be the other fn). A guessed
# line counts and may not grow, but the edit rule does not apply to it.
# How to read and shrink the baseline: docs/architecture/io-census.md.
#
# A hit is keyed by its enclosing function:
#   <crate> <path under the crate>::<fn> <kind> <count>
# in scripts/io-census-baseline.txt (`<top>` outside any fn). The gate fails on
#   - a key that is not on the baseline, or a count above its line;
#   - a count below its line, or a line with no hit left (lower or delete it);
#   - with `--no-growth <ref>`: a baseline line that is new or higher than in
#     <ref>'s baseline, and a hit on a line this change edited whose key is on
#     <ref>'s baseline (ADR-0006: an edit to a baselined IO line moves the site
#     to a port; certain lines only). Edits elsewhere in a function with
#     baselined hits are listed as notices for review, not failures;
#   - any `ast-grep-ignore` comment other than `ast-grep-ignore: <id>, ..`
#     naming no `io-` or `census-` rule (ast-grep honours many spellings);
#   - scripts/io-census/helpers.txt not listing exactly the IO functions with
#     a shared name, and with `--no-growth <ref>` a name in it that <ref>'s
#     list lacks (a fn that took an IO function's name).
# There is no override. `--generate` rewrites the baseline and refuses to add a
# key or raise a count, so it only shrinks it; it rewrites helpers.txt.
#
# Scope: crates/*/src. Test code is left out by module, never by file name:
# items under a test attribute (scripts/io-census/utils/in-test.yml), the file
# of an outline module under one (`#[cfg(test)] mod x;`, `#[path]` followed),
# and every module declared in such a file, to a fixed point. The shell-own
# paths in scripts/io-census/shell-own.txt are left out too. io-launch (OS
# dialogs, browsers, launchers) also counts test code and shell-own paths;
# only crates/signex-app/src/io_ports/native.rs may do it.
#
# Direct IO sites are always counted by the rules; in the DOMAIN crates the
# clippy half below also catches direct calls the text misses.
# Blind spots of the rules: calls are matched by path text, so a renamed
# import (`use std::fs as f`), a glob import, a fn pointer other than an fs
# function, clock or id source, and a method on a client not named `client`
# are not seen, while another type's method named like a path probe
# (`.exists()`) counts.
# Blind spots of the callers (documented limits): callers are followed by
# name, so a caller through a method call on a receiver other than `self` for
# a shared name, a generic call (`f::<T>()`), a fn pointer, or a renamed
# import or re-export path is not counted; a unique workspace name that std
# or a dependency also uses (`.take()`) over-counts; a shared name's bare and
# path calls over-count as guessed lines. helpers.txt freezes the shared
# names. A helper call under a statement-level `#[cfg(test)]` inside a
# production fn counts (a safe over-count: test calls are left out by test
# item ranges, and a statement is no item). Two fns with one name in one file share a key.
# The edit rule compares lines, so it cannot tell a reformat from a change.
#
# Usage: scripts/check_io_census.sh                    # check
#        scripts/check_io_census.sh --no-growth <ref>  # check, and the <ref> rules above (CI)
#        scripts/check_io_census.sh --generate         # shrink the baseline to the tree
#        scripts/check_io_census.sh --hits             # print `<file>\t<line>\t<kind>\t<end line>` per direct hit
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

# ---- suppressions would be an override. ast-grep honours many spellings
# (`//ast-grep-ignore`, `ast-grep-ignore:io-file`, `ast-grep-ignore : a,io-x`,
# block and doc comments, a trailing comment), so only one form passes:
# `ast-grep-ignore: <id>[, <id>]` (a `(reason)` may follow), no id `io-*` or
# `census-*`. Anything else that names ast-grep-ignore fails.
suppressed="$({ grep -rnF --include='*.rs' 'ast-grep-ignore' crates/*/src || true; } | awk '
  {
    rest = $0; bad = 0
    while (match(tolower(rest), /ast-grep-ignore/)) {
      rest = substr(rest, RSTART + RLENGTH)
      if (substr(rest, 1, 1) != ":") { bad = 1; break }
      ids = substr(rest, 2); sub(/\(.*/, "", ids); sub(/\*\/.*/, "", ids)
      n = split(ids, part, ",")
      if (n == 0) bad = 1
      for (i = 1; i <= n; i++) {
        id = part[i]; gsub(/^[[:space:]]+|[[:space:]]+$/, "", id)
        if (id !~ /^[A-Za-z0-9_-]+$/ || id ~ /^(io|census)-/) bad = 1
      }
    }
    if (bad) print
  }')"
if [[ -n "$suppressed" ]]; then
  fail "an ast-grep-ignore comment would hide census hits (only \`ast-grep-ignore: <id>, ..\` naming no io- rule is allowed); move the IO behind a port instead:"
  awk '{ print "    " $0 }' <<<"$suppressed"
fi

# ---- scan.
scan="$(ast-grep scan -c "$CONFIG" --json=stream crates/*/src)" || stop "ast-grep could not scan crates/*/src."
# Test code is what the in-test rule marks, plus the module an outline
# `#[cfg(test)] mod x;` names (x.rs, x/mod.rs and everything under x/). A
# file's name alone (`tests_util.rs`) marks nothing.
testmods="$(jq -n '
  def folders: split("/") | range(1; length) as $i | .[0:$i] | join("/");
  [inputs | select(.ruleId | startswith("census-")) | .file |= gsub("\\\\"; "/")] as $all
  # `#[path = "x.rs"]` lines per file: the next outline module after it takes it.
  | ([$all[] | select(.ruleId == "census-mod-path")
      | {file, line: .range.end.line, path: (.text | capture("\"(?<p>[^\"]+)\"").p)}]) as $paths
  # Each outline module: the file stem or folder it names, and whether it is
  # under a test attribute itself.
  | [$all[] | select(.ruleId == "census-test-mod" or .ruleId == "census-mod")
      | .file as $f | .range.start.line as $l
      | ([$paths[] | select(.file == $f and .line < $l and .line >= $l - 8)] | last) as $p
      | (.text | capture("mod\\s+(?<m>[A-Za-z_][A-Za-z0-9_]*)\\s*;").m) as $m
      | {file: $f, test: (.ruleId == "census-test-mod"),
         target: (if $p then ($f | sub("/[^/]*$"; "")) + "/" + ($p.path | sub("\\.rs$"; ""))
                  elif ($f | test("(^|/)(mod|lib|main)\\.rs$")) then ($f | sub("/[^/]*$"; "")) + "/" + $m
                  else ($f | sub("\\.rs$"; "")) + "/" + $m end)}] as $mods
  # A module is test code when it is under a test attribute or declared in a
  # file that is test code (a module of a test module), to a fixed point.
  | def covered($set): . as $f | any(($f | sub("\\.rs$"; "")), ($f | folders); $set[.]);
    def grow($set):
      ([$mods[] | select(.test or (.file | covered($set))) | {key: .target, value: true}] | from_entries) as $next
      | if ($next | length) == ($set | length) then $set else grow($next) end;
    grow({}) as $test
  # A file that a production `mod` also reaches is production
  # (`mod prod;` beside `#[cfg(test)] #[path = "prod.rs"] mod t;`).
  | ([$mods[] | select((.test | not) and ((.file | covered($test)) | not)) | {key: .target, value: true}] | from_entries) as $prod
  | $test | with_entries(select($prod[.key] | not))' <<<"$scan")" || stop "jq could not read the scan."
own="$(jq -Rn '[inputs | select(. != "") | {key: sub("/$"; ""), value: true}] | from_entries' <<<"$own_paths")"
# jq definitions shared by every scan below (`--argjson testmods`, `--argjson own`).
SCOPE='def norm: gsub("\\\\"; "/");
  def folders: split("/") | range(1; length) as $i | .[0:$i] | join("/");
  def in_test: any(sub("\\.rs$"; ""), folders; $testmods[.]);
  def in_own: any(., folders; $own[.]);
'
# `<file>\t<line>\t<kind>\t<end line>\t<column>` per production hit, 1-based.
hits="$(jq -nr --argjson testmods "$testmods" --argjson own "$own" --arg adapter "$LAUNCH_ADAPTER" "$SCOPE"'
  inputs | select(.ruleId | startswith("io-"))
  | (.file | norm) as $f
  | select(if .ruleId == "io-launch" then $f != $adapter else ($f | in_test | not) and ($f | in_own | not) end)
  | [$f, (.range.start.line + 1), (.ruleId | sub("^io-"; "")), (.range.end.line + 1), (.range.start.column + 1)] | @tsv
' <<<"$scan")" || stop "jq could not read the scan."

# The direct hits, for the clippy half (scripts/check_domain_io.sh).
if [[ "$mode" == hits ]]; then
  verdict=fail
  (( status )) && exit 1
  cut -f1-4 <<<"$hits"
  verdict=ok
  exit 0
fi

# ---- production fns and calls, read in ast-grep's compact `github` format
# (`::notice file=F,line=L,endLine=E,title=ID::MESSAGE`, the message being the
# fn or callee name).
gh_scan() {
  ast-grep scan -c "$CONFIG" --format github --inline-rules "$1" crates/*/src | awk -v OFS='\t' '
    index($0, "::notice file=") == 1 {
      s = substr($0, 15)
      i = index(s, ",line="); f = substr(s, 1, i - 1); s = substr(s, i + 6)
      i = index(s, ",endLine="); l = substr(s, 1, i - 1); s = substr(s, i + 9)
      i = index(s, ",title="); e = substr(s, 1, i - 1); s = substr(s, i + 7)
      i = index(s, "::"); t = substr(s, 1, i - 1); m = substr(s, i + 2)
      gsub(/\\/, "/", f); gsub(/%2C/, ",", f); gsub(/%3A/, ":", f); gsub(/%25/, "%", f)
      print f, l, e, m, t
    }'
}
# in_scope <test|code>: keep rows whose file (column 1) is not a test module's
# file, and with `code` also not under a shell-own path.
scope_keys="$(jq -r '"T\t" + keys[]' <<<"$testmods"; jq -r '"O\t" + keys[]' <<<"$own")"
in_scope() {
  awk -F'\t' -v OFS='\t' -v want="$1" '
    function covered(f, tag,   p, n, part, i, acc) {
      p = f; if (tag == "T") sub(/\.rs$/, "", p)
      if ((tag SUBSEP p) in key) return 1
      n = split(f, part, "/"); acc = ""
      for (i = 1; i < n; i++) { acc = (i == 1 ? part[1] : acc "/" part[i]); if ((tag SUBSEP acc) in key) return 1 }
      return 0
    }
    FNR == NR { if (NF == 2) key[$1, $2] = 1; next }
    NF {
      if (!($1 in keep)) keep[$1] = !covered($1, "T") && (want != "code" || !covered($1, "O"))
      if (keep[$1]) print
    }
  ' <(printf '%s\n' "$scope_keys") -
}
# Every fn: `<file>\t<start>\t<end>\t<name> [<impl type>]\t<rule>`; the rule
# says a free fn (census-fn), a method or associated fn (census-method, with
# its impl type) or a fn in test code (census-test-fn).
all_fns="$(gh_scan '
id: census-fn
language: rust
severity: info
message: $NAME
rule:
  kind: function_item
  has: {field: name, pattern: $NAME}
  not:
    any:
      - matches: in-test
      - inside: {kind: declaration_list, inside: {any: [{kind: impl_item}, {kind: trait_item}]}}
---
id: census-method
language: rust
severity: info
message: $NAME $T
rule:
  kind: function_item
  has: {field: name, pattern: $NAME}
  inside:
    kind: declaration_list
    inside:
      any:
        - {kind: impl_item, has: {field: type, pattern: $T}}
        - {kind: trait_item, has: {field: name, pattern: $T}}
  not: {matches: in-test}
---
id: census-test-fn
language: rust
severity: info
message: $NAME
rule:
  kind: function_item
  has: {field: name, pattern: $NAME}
  matches: in-test
---
id: census-test-item
language: rust
severity: info
message: test
rule:
  any:
    - {kind: mod_item}
    - {kind: function_item}
    - {kind: impl_item}
    - {kind: const_item}
    - {kind: static_item}
  matches: in-test
  not: {inside: {stopBy: end, matches: in-test}}')" || stop "ast-grep could not list the functions."
# `<file>\t<start>\t<end>` of each outermost item under a test attribute.
test_items="$(awk -F'\t' -v OFS='\t' '$5 == "census-test-item" { print $1, $2, $3 }' <<<"$all_fns")"
# `<file>\t<start>\t<end>\t<name>\t<owner>` per production fn: <owner> is the
# impl type of a method, `-` for a free fn.
fns="$(awk -F'\t' -v OFS='\t' '
  $5 == "census-fn" { print $1, $2, $3, $4, "-" }
  $5 == "census-method" {
    n = $4; t = $4; sub(/ .*/, "", n); sub(/^[^ ]* /, "", t)
    sub(/<.*/, "", t); sub(/.*::/, "", t); gsub(/[^A-Za-z0-9_]/, "", t)
    print $1, $2, $3, n, t
  }' <<<"$all_fns" | in_scope test)"
# `<file>\t<line>\t<line>\t<name> [<path>]\t<form>` per call by name: `f(..)`
# (census-call), `p::f(..)` (census-call-path, with the segment before f),
# `x.f(..)` (census-call-method).
callees="$(gh_scan '
id: census-call
language: rust
severity: info
message: $N
rule:
  kind: identifier
  pattern: $N
  inside: {field: function, kind: call_expression}
---
id: census-call-path
language: rust
severity: info
message: $N $P
rule:
  kind: identifier
  pattern: $N
  inside:
    field: name
    kind: scoped_identifier
    has: {field: path, pattern: $P}
    inside: {field: function, kind: call_expression}
---
id: census-call-method
language: rust
severity: info
message: $N
rule:
  kind: field_identifier
  pattern: $N
  inside:
    field: field
    kind: field_expression
    not: {has: {field: value, kind: self}}
    inside: {field: function, kind: call_expression}
---
id: census-call-self
language: rust
severity: info
message: $N
rule:
  kind: field_identifier
  pattern: $N
  inside:
    field: field
    kind: field_expression
    has: {field: value, kind: self}
    inside: {field: function, kind: call_expression}' | in_scope code | awk -F'\t' -v OFS='\t' '
  # Test code: drop calls inside an outermost test item (cheaper than the
  # in-test rule on every call).
  FNR == 1 { part++ }
  part == 1 { if (NF) { nt[$1]++; ts[$1, nt[$1]] = $2 + 0; te[$1, nt[$1]] = $3 + 0 } next }
  {
    for (i = 1; i <= nt[$1]; i++) if (ts[$1, i] <= $2 + 0 && $2 + 0 <= te[$1, i]) next
    n = $4; form = $5; p = ""
    if (form == "census-call-self") { form = "census-call-method"; p = "self" }
    if (form == "census-call-path") { p = n; sub(/ .*/, "", n); sub(/^[^ ]* /, "", p); sub(/<.*/, "", p); sub(/.*::/, "", p) }
    print $1, $2, $3, n, form, p
  }' <(printf '\n%s\n' "$test_items") -)" || stop "ast-grep could not list the calls."

# ---- callers of IO functions, one level (ADR-0006: the census "also counts
# the callers of public IO functions, as the engine-ids allowlist counts
# callers"). An IO function is a fn whose body holds a direct hit (any kind
# but `helper`), whatever its visibility; every call of it from another fn is
# a `helper` hit. A helper hit does not make its caller an IO function. Calls
# are matched by name. When the name is shared with another fn, the calls that
# can be the IO fn still count (see below; an over-count, since a call of the
# other fn of that name counts too), and scripts/io-census/helpers.txt lists
# the name as `ambiguous`. With --no-growth that list may not gain a line
# against the base, so a new fn cannot hide callers by taking an IO
# function's name.
derived="$(awk -F'\t' -v OFS='\t' '
  function inner(f, l,   i, b, bs) {
    b = ""; bs = 0
    for (i = 1; i <= nf[f]; i++) if (fs[f, i] <= l && l <= fe[f, i] && fs[f, i] >= bs) { b = i; bs = fs[f, i] }
    return b
  }
  # The module a free fn lives in: its file stem, or the folder of a mod.rs.
  function module(f,   m) {
    m = f; sub(/\.rs$/, "", m)
    if (m ~ /\/(mod|lib|main)$/) sub(/\/[^\/]*$/, "", m)
    sub(/.*\//, "", m); return m
  }
  FNR == 1 { part++ }
  part == 1 {
    if (NF) { nf[$1]++; fs[$1, nf[$1]] = $2 + 0; fe[$1, nf[$1]] = $3 + 0; fname[$1, nf[$1]] = $4; fown[$1, nf[$1]] = $5; defs[$4]++ }
    next
  }
  part == 2 {
    if (NF && $3 != "helper") {
      i = inner($1, $2 + 0)
      if (i != "") {
        n = fname[$1, i]; io[n] = 1; home[n, $1 SUBSEP i] = 1
        if (fown[$1, i] == "-") { free[n] = 1; owner[n, module($1)] = 1 } else { meth[n] = 1; owner[n, fown[$1, i]] = 1 }
      }
    }
    next
  }
  NF { rows[$4] = rows[$4] " " FNR; cf[FNR] = $1; cl[FNR] = $2 + 0; form[FNR] = $5; via[FNR] = $6 }
  END {
    for (n in io) {
      if (!(n in rows)) continue
      shared = (defs[n] != 1)
      if (shared) print "ambiguous", n, defs[n] " definitions"
      k = split(rows[n], r, " ")
      for (j = 1; j <= k; j++) {
        x = r[j]
        if ((n, cf[x] SUBSEP inner(cf[x], cl[x])) in home) continue
        # A shared name counts where the call can be told to be the IO fn
        # from the text: a bare call of a free one; a path call through its
        # impl type or module, or through `Self`/`self` inside that type, or
        # through `super`/`crate` (not resolved, counted); a method call on
        # `self` inside that type. Any other method call of a shared name
        # (`x.get()`, `.collect()`) is not counted: the receiver type is not
        # in the text, and counting all of them adds tens of thousands of
        # lines that measure nothing. helpers.txt freezes these names.
        if (shared) {
          i = inner(cf[x], cl[x]); here = (i == "" ? "" : fown[cf[x], i])
          if (form[x] == "census-call" && !(n in free)) continue
          if (form[x] == "census-call-method" && !(via[x] == "self" && (n, here) in owner)) continue
          if (form[x] == "census-call-path") {
            if (via[x] ~ /^(Self|self)$/) { if (!((n, here) in owner)) continue }
            else if (via[x] !~ /^(super|crate)$/ && !((n, via[x]) in owner)) continue
          }
        }
        # A call of a shared name is guessed (`helper?`), its own tier.
        print "hit", cf[x], cl[x], (shared ? "helper?" : "helper"), cl[x], 0, n
      }
    }
  }' <(printf '%s\n' "$fns") <(printf '%s\n' "$hits") <(printf '%s\n' "$callees"))"
hits="$(printf '%s\n%s\n' "$hits" "$(awk -F'\t' -v OFS='\t' '$1 == "hit" { print $2, $3, $4, $5, $6 }' <<<"$derived")" | grep -v '^$' || true)"
catalogue="$(awk -F'\t' -v OFS='\t' '$1 == "ambiguous"' <<<"$derived" | sort -u)"

# helpers.txt must list exactly the IO functions the census cannot follow.
HELPERS="scripts/io-census/helpers.txt"
listed_helpers=""
[[ -f "$HELPERS" ]] && listed_helpers="$(tr -d '\r' < "$HELPERS" | grep -vE '^[[:space:]]*(#|$)' | awk -v OFS='\t' '
  { rest = $0; sub(/^[[:space:]]*[^[:space:]]+[[:space:]]+[^[:space:]]+[[:space:]]*/, "", rest); print $1, $2, rest }' | sort -u || true)"
if [[ "$mode" != generate && "$listed_helpers" != "$catalogue" ]]; then
  fail "$HELPERS does not match the IO functions with a shared name; run \`bash scripts/check_io_census.sh --generate\` and review the change (- listed, + found):"
  diff <(printf '%s\n' "$listed_helpers") <(printf '%s\n' "$catalogue") | awk '/^</ { print "    -" substr($0, 3) } /^>/ { print "    +" substr($0, 3) }' | tr '\t' ' ' || true
fi

# `<file>\t<line>\t<kind>\t<fn>\t<fn start>\t<fn end>`: the innermost fn holds the hit.
located="$(awk -F'\t' -v OFS='\t' '
  FNR == 1 { part++ }
  part == 1 { if (NF) { n[$1]++; fs[$1, n[$1]] = $2 + 0; fe[$1, n[$1]] = $3 + 0; fname[$1, n[$1]] = $4 } next }
  NF {
    best = "<top>"; bs = 0; be = 0
    for (i = 1; i <= n[$1]; i++)
      if (fs[$1, i] <= $2 && $2 <= fe[$1, i] && fs[$1, i] >= bs) { best = fname[$1, i]; bs = fs[$1, i]; be = fe[$1, i] }
    print $1, $2, $3, best, bs, be
  }' <(printf '\n'; awk -F'\t' -v OFS='\t' 'NF && $5 != "census-test-item" { n = $4; sub(/ .*/, "", n); print $1, $2, $3, n }' <<<"$all_fns") <(printf '%s\n' "$hits"))"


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
# section <new|grown|shrunk|stale> <title> [certain|guessed]: report rows of
# one verdict, optionally of one tier (guessed = kind `helper?`).
section() {
  local kind="$1" title="$2" tier="${3:-}" rows
  rows="$(awk -v k="$kind" -v t="$tier" '$1 == k && (t == "" || (t == "guessed") == ($4 == "helper?")) { print "    " $2, $3, $4, "(listed " $5 ", found " $6 ")" }' <<<"$report")"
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
    section new "--generate only shrinks the baseline; these IO sites are new. Move them behind a port:" certain
    section grown "--generate only shrinks the baseline; these counts grew. Move the new IO behind a port:" certain
    section new "--generate only shrinks the baseline; these are new calls of a name an IO function shares (helper?). Call the fn by another name or through its type:" guessed
    section grown "--generate only shrinks the baseline; more calls of a name an IO function shares (helper?). Call the fn by another name or through its type:" guessed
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
  {
    echo "# IO functions with a shared name (scripts/check_io_census.sh, #3478):"
    echo "# \`ambiguous <fn> <n> definitions\`: a production fn that does IO and is called,"
    echo "# but whose name another fn shares. Its bare and path calls count (over-counted);"
    echo "# its method calls on a receiver other than self do not. Generated; may not gain"
    echo "# a name against the base. Shrink it by renaming the fn, moving its IO behind a"
    echo "# port, or adding \`Type::fn\` to rules/io-helper.yml."
    printf '%s\n' "$catalogue" | grep -v '^$' | tr '\t' ' ' || true
  } > "$HELPERS"
  echo "IO census: wrote $BASELINE ($(printf '%s\n' "$found" | grep -c . || true) lines) and $HELPERS ($(printf '%s\n' "$catalogue" | grep -c . || true) lines)."
  verdict=ok
  exit 0
fi

section new "IO in production code that is not on $BASELINE; do it through a port (crate, fn, kind):" certain
section grown "more IO than $BASELINE lists; do the new IO through a port (crate, fn, kind):" certain
# A guessed site may be a call of the other fn that shares the name: no port.
section new "new calls of a name an IO function shares (helper?, maybe not IO); if the callee is not the IO function, give it another name or call it through its type, else do the IO through a port (crate, fn, kind):" guessed
section grown "more calls of a name an IO function shares (helper?, maybe not IO); if the callee is not the IO function, give it another name or call it through its type, else do the IO through a port (crate, fn, kind):" guessed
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
    grown_rows="$(diff_counts "$was" "$listed" | awk '$1 == "new" || $1 == "grown" { print ($4 == "helper?" ? "G" : "C") "    " $2, $3, $4, "(" $5 " in the base, " $6 " now)" }')"
    grew="$(awk '/^C/ { print substr($0, 2) }' <<<"$grown_rows")"
    if [[ -n "$grew" ]]; then
      fail "$BASELINE grew against $growth_ref; it only shrinks (ADR-0006). Move the IO behind a port:"
      printf '%s\n' "$grew"
    fi
    guessed="$(awk '/^G/ { print substr($0, 2) }' <<<"$grown_rows")"
    if [[ -n "$guessed" ]]; then
      fail "$BASELINE gained guessed lines (helper?: calls of a name an IO function shares) against $growth_ref; give the callee another name or call it through its type:"
      printf '%s\n' "$guessed"
    fi
    # A name new to helpers.txt is a fn that took an IO function's name, which
    # hides that function's callers a text census cannot tell apart.
    old_names="$({ git show "$growth_ref:$HELPERS" 2>/dev/null || true; } | tr -d '\r' | awk '$1 == "ambiguous" { print $2 }' | sort -u)"
    new_names="$(awk -F'\t' 'FNR == NR { if (NF) had[$1] = 1; next } $1 == "ambiguous" && !($2 in had) { print "    " $2 }' \
      <(printf '%s\n' "$old_names") <(printf '%s\n' "$catalogue") | sort -u)"
    if [[ -n "$new_names" ]]; then
      fail "$HELPERS gained names against $growth_ref; a fn now shares its name with an IO function, so the census cannot tell their callers apart. Rename one of them:"
      printf '%s\n' "$new_names"
    fi
    # Lines this change added or edited: `<file>\t<line>`.
    changed="$(git diff -U0 --no-renames --no-color "$growth_ref" -- crates | awk -v OFS='\t' '
      /^\+\+\+ / { f = substr($0, 7); next }
      /^@@ / {
        split($3, a, ","); start = substr(a[1], 2) + 0; len = (a[2] == "" ? 1 : a[2] + 0)
        for (i = 0; i < len; i++) print f, start + i
      }')" || stop "git diff against $growth_ref failed."
    if [[ -n "$changed" ]]; then
      # A baselined key in <ref> whose hit line, or whose fn, this change
      # touched. Guessed lines (helper?) are exempt: the call may not be IO.
      touched="$(awk -F'\t' -v OFS='\t' '
        FNR == 1 { part++ }
        part == 1 { if (split($0, w, " ") == 4 && w[3] != "helper?") base[w[1] " " w[2] " " w[3]] = 1; next }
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
