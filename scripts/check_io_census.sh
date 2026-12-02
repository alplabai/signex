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
# another fn is a `helper` hit. Two tiers: certain (direct hits; helper calls
# of a uniquely named IO function, or of a shared name through its type or
# module or `self`) and guessed (`helper?`: a bare or `super`/`crate` call of
# a name an IO function shares with another fn, listed in
# scripts/io-census/helpers.txt; it may be the other fn). Both tiers count in
# the crate's `helper` total; the tier only decides the edit rule, which
# applies to certain hits.
# How to read and shrink the baseline: docs/architecture/io-census.md.
#
# The gated baseline, scripts/io-census-baseline.txt, holds totals:
#   <crate> <kind> <count>
# so renaming or moving code inside a crate does not touch it. The gate fails on
#   - a total that is not on the baseline, or above its line;
#   - a total below its line, or a line with no hit left (lower or delete it
#     in the same change);
#   - with `--no-growth <ref>`: a baseline line that is new or higher than in
#     <ref>'s baseline, and a certain-tier hit on a line this change added or
#     modified (ADR-0006: an edited IO site moves behind a port). An added
#     line is a move, not an edit, only when it pairs 1:1 (same text, only
#     indentation and trailing whitespace ignored) with a removed line that
#     held a certain hit in <ref> (this census run on <ref>'s tree); a line
#     moved and changed is an edit. A certain hit covers its call's every
#     line except the inner lines of closure and async-block bodies (a thread
#     call: its start line only). An added line holding a guessed call fails
#     unless it is an unchanged moved line or a removed line in the same fn
#     held a guessed call of that name (1:1); unchanged lines are never
#     checked, so renames and file moves pass. A `use` declaration the change
#     adds or edits fails when it imports a shared IO name (grouped, aliased,
#     multi-line) or globs a module that defines one. When a crate's totals fall,
#     the fns this change edited there are printed as a review notice, since
#     a counted call may have left through an uncounted shape (a notice: a
#     total cannot say which call left);
#   - any `ast-grep-ignore` comment other than `ast-grep-ignore: <id>, ..`
#     naming no `io-` or `census-` rule (ast-grep honours many spellings);
#   - scripts/io-census/helpers.txt not listing exactly the IO functions with
#     a shared name, and with `--no-growth <ref>` a name in it that <ref>'s
#     list lacks (a fn that took an IO function's name).
# There is no override. `--generate` rewrites the baseline and refuses to add a
# line or raise a total, so it only shrinks it; it rewrites helpers.txt.
# `--report [file]` prints each hit's crate, file, enclosing fn and kind
# (`<crate> <path>::<fn> <kind> <count>`, `<top>` outside any fn): not gated,
# not committed, the tool for picking the next site to port.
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
# item ranges, and a statement is no item). In --report, two fns with one
# name in one file share a key. The edit rule compares lines, so it cannot tell
# a reformat inside a line from a change, and a moved line whose text changed
# beyond indentation counts as edited.
#
# Usage: scripts/check_io_census.sh                    # check
#        scripts/check_io_census.sh --no-growth <ref>  # check, and the <ref> rules above (CI)
#        scripts/check_io_census.sh --generate         # shrink the baseline to the tree
#        scripts/check_io_census.sh --report [file]    # per-function list, not gated
#        scripts/check_io_census.sh --hits             # print `<file>\t<line>\t<kind>\t<end line>` per direct hit
#        scripts/check_io_census.sh --hits-all         # print the lines the edit rule watches (the base run)
# The census has a type-resolved half: scripts/check_domain_io.sh runs clippy's
# bans over the DOMAIN crates and fails on any banned call the census does not
# count, so a renamed or glob import cannot hide one. Both enforce one rule and
# share this baseline.
# IO_CENSUS_ROOT=<dir> checks another tree with the rules from this script's
# folder (the controls; an extension repository with a crates/*/src layout).
set -euo pipefail

verdict=""
base_tree=""
trap 'rc=$?; [[ -n "$base_tree" ]] && rm -rf "$base_tree"; if [[ -z "$verdict" ]]; then echo "IO census: FAIL — the gate stopped before its verdict (exit $rc)."; exit $(( rc == 0 ? 2 : rc )); fi' EXIT
stop() { echo "IO census: FAIL — $*"; verdict=fail; exit 2; }

mode=check
growth_ref=""
report_file=""
while (( $# )); do
  case "$1" in
    --generate) mode=generate ;;
    --hits) mode=hits ;;
    --hits-all) mode=hits-all ;;
    --report)
      mode=report
      if [[ -n "${2:-}" && "$2" != --* ]]; then report_file="$2"; shift; fi
      ;;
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
  # Column 7, the last line the edit rule watches: the start line only for a
  # thread or runtime call (its argument is the work that runs there), else
  # the whole call; closure and async-block bodies inside it are left out
  # later (`watched`).
  | [$f, (.range.start.line + 1), (.ruleId | sub("^io-"; "")), (.range.end.line + 1), (.range.start.column + 1), "-",
     (if .ruleId == "io-thread" then (.range.start.line + 1) else (.range.end.line + 1) end)] | @tsv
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
      - inside: {kind: declaration_list, inside: {any: [{kind: impl_item}, {kind: trait_item}, {kind: mod_item}]}}
---
id: census-modfn
language: rust
severity: info
message: $NAME $M
rule:
  kind: function_item
  has: {field: name, pattern: $NAME}
  inside: {kind: declaration_list, inside: {kind: mod_item, has: {field: name, pattern: $M}}}
  not: {matches: in-test}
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
# impl type of a method, `-` for a free fn of the file's module, `@<mod>` for
# a free fn of an inline `mod <mod> { .. }`.
fns="$(awk -F'\t' -v OFS='\t' '
  $5 == "census-fn" { print $1, $2, $3, $4, "-" }
  $5 == "census-modfn" { n = $4; m = $4; sub(/ .*/, "", n); sub(/^[^ ]* /, "", m); print $1, $2, $3, n, "@" m }
  $5 == "census-method" {
    n = $4; t = $4; sub(/ .*/, "", n); sub(/^[^ ]* /, "", t)
    sub(/<.*/, "", t); sub(/.*::/, "", t); gsub(/[^A-Za-z0-9_]/, "", t)
    print $1, $2, $3, n, t
  }' <<<"$all_fns" | in_scope test)"
# `<file>\t<start>\t<end>\t<name> [<path>]\t<form>` per call by name, the
# start and end lines of the whole call: `f(..)` (census-call), `p::f(..)`
# (census-call-path, with the segment before f), `x.f(..)`
# (census-call-method, census-call-self on `self`).
callees="$(gh_scan '
id: census-call
language: rust
severity: info
message: $N
rule:
  kind: call_expression
  has: {field: function, kind: identifier, pattern: $N}
---
id: census-call-path
language: rust
severity: info
message: $N $P
rule:
  kind: call_expression
  has:
    field: function
    kind: scoped_identifier
    all:
      - has: {field: name, pattern: $N}
      - has: {field: path, pattern: $P}
---
id: census-call-method
language: rust
severity: info
message: $N
rule:
  kind: call_expression
  has:
    field: function
    kind: field_expression
    all:
      - has: {field: field, pattern: $N}
      - not: {has: {field: value, kind: self}}
---
id: census-call-self
language: rust
severity: info
message: $N
rule:
  kind: call_expression
  has:
    field: function
    kind: field_expression
    all:
      - has: {field: field, pattern: $N}
      - has: {field: value, kind: self}' | in_scope code | awk -F'\t' -v OFS='\t' '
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
        o = fown[$1, i]
        split($1, cr, "/")
        if (o == "-") { free[n] = 1; owner[n, module($1)] = 1; home_crate[n, module($1)] = cr[2] }
        else if (substr(o, 1, 1) == "@") { free[n] = 1; owner[n, substr(o, 2)] = 1; home_crate[n, substr(o, 2)] = cr[2] }
        else { meth[n] = 1; owner[n, o] = 1; home_crate[n, o] = cr[2] }
      }
    }
    next
  }
  NF { rows[$4] = rows[$4] " " FNR; cf[FNR] = $1; cl[FNR] = $2 + 0; ce[FNR] = $3 + 0; form[FNR] = $5; via[FNR] = $6 }
  END {
    # `own <name> <module or type> <crate>`: where each shared IO name is
    # defined, for the import check.
    for (k in home_crate) {
      split(k, q, SUBSEP)
      if ((q[1] in rows) && defs[q[1]] != 1) print "own", q[1], q[2], home_crate[k]
    }
    for (n in io) {
      if (!(n in rows)) continue
      shared = (defs[n] != 1)
      if (shared) print "ambiguous", n
      k = split(rows[n], r, " ")
      for (j = 1; j <= k; j++) {
        x = r[j]
        if ((n, cf[x] SUBSEP inner(cf[x], cl[x])) in home) continue
        # A shared name: a call the text ties to the IO fn is certain
        # (`helper`): a path call through its impl type or module (the last
        # path segment, so `super::compile::today` names module `compile`),
        # through `Self`/`self` inside that type or module, or a method call
        # on `self` inside that type. A call that can be it but is not tied
        # is guessed (`helper?`): a bare call of a free one, a path call
        # through bare `super`/`crate`. Any other method call of a shared name
        # (`x.get()`, `.collect()`) is not counted: the receiver type is not
        # in the text, and counting them all adds tens of thousands of lines
        # that measure nothing. helpers.txt freezes these names.
        kind = "helper"
        if (shared) {
          i = inner(cf[x], cl[x]); o = (i == "" ? "" : fown[cf[x], i])
          here = (o == "-" || o == "" ? module(cf[x]) : (substr(o, 1, 1) == "@" ? substr(o, 2) : o))
          if (form[x] == "census-call") { if (!(n in free)) continue; kind = "helper?" }
          else if (form[x] == "census-call-method") { if (!(via[x] == "self" && (n, here) in owner)) continue }
          else if (via[x] ~ /^(Self|self)$/) { if (!((n, here) in owner)) continue }
          else if (via[x] ~ /^(super|crate)$/) kind = "helper?"
          else if (!((n, via[x]) in owner)) continue
        }
        print "hit", cf[x], cl[x], kind, ce[x], 0, n
      }
    }
  }' <(printf '%s\n' "$fns") <(printf '%s\n' "$hits") <(printf '%s\n' "$callees"))"
# Hit rows: `<file>\t<line>\t<kind>\t<end>\t<col>\t<callee name or ->\t<edit end>`.
hits="$(printf '%s\n%s\n' "$hits" "$(awk -F'\t' -v OFS='\t' '$1 == "hit" { print $2, $3, $4, $5, $6, $7, $5 }' <<<"$derived")" | grep -v '^$' || true)"
catalogue="$(awk -F'\t' -v OFS='\t' '$1 == "ambiguous" { print $1, $2 }' <<<"$derived" | sort -u)"
# `own\t<name>\t<module or type>\t<crate>` per definition site of a shared IO name.
owners="$(awk -F'\t' '$1 == "own"' <<<"$derived" | sort -u)"

# watched_rows: `<file>\t<line>\t<kind>\t<callee name or ->` per line the edit
# rule watches: each certain hit's lines from its start to its edit end,
# without the inner lines of closure and async-block bodies inside it (their
# first and last lines stay, where the call goes on); a guessed hit's start
# line.
watched_rows() {
  local bodies
  bodies="$(gh_scan '
id: census-closure-body
language: rust
severity: info
message: body
rule:
  kind: block
  any:
    - inside: {kind: closure_expression, field: body}
    - inside: {kind: async_block}')" || stop "ast-grep could not list closure bodies."
  awk -F'\t' -v OFS='\t' '
    FNR == 1 { part++ }
    part == 1 { if (NF) { nb[$1]++; bs[$1, nb[$1]] = $2 + 0; be[$1, nb[$1]] = $3 + 0 } next }
    part == 2 {
      if (NF && $5 != "census-test-item") { nm = $4; sub(/ .*/, "", nm); nf[$1]++; fs[$1, nf[$1]] = $2 + 0; fe[$1, nf[$1]] = $3 + 0; fname[$1, nf[$1]] = nm }
      next
    }
    NF {
      # A guessed hit: its start line and its enclosing fn.
      if ($3 == "helper?") {
        b = "<top>"; st = 0
        for (i = 1; i <= nf[$1]; i++) if (fs[$1, i] <= $2 && $2 <= fe[$1, i] && fs[$1, i] >= st) { b = fname[$1, i]; st = fs[$1, i] }
        print $1, $2, $3, $6, b
        next
      }
      s = $2 + 0; e = $7 + 0
      for (l = s; l <= e; l++) {
        skip = 0
        for (i = 1; i <= nb[$1] && !skip; i++)
          if (bs[$1, i] >= s && be[$1, i] <= e && bs[$1, i] < l && l < be[$1, i]) skip = 1
        if (!skip) print $1, l, $3, $6
      }
    }' <(printf '\n%s\n' "$bodies") <(printf '\n%s\n' "$all_fns") <(printf '%s\n' "$hits")
}

# The watched lines, for the edit rule's run on the base tree. Like --hits,
# it fails when the shell-own or suppression check failed. It skips the
# helpers.txt comparison: helpers.txt follows the rules, so a change to the
# rules would otherwise fail the base run.
if [[ "$mode" == hits-all ]]; then
  verdict=fail
  (( status )) && exit 1
  watched_rows
  verdict=ok
  exit 0
fi

# helpers.txt must list exactly the shared names of IO functions (names only,
# so a new non-IO fn with a listed name changes nothing).
HELPERS="scripts/io-census/helpers.txt"
listed_helpers=""
[[ -f "$HELPERS" ]] && listed_helpers="$(tr -d '\r' < "$HELPERS" | grep -vE '^[[:space:]]*(#|$)' | awk -v OFS='\t' '{ print $1, $2 }' | sort -u || true)"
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


# ---- --report: `<crate> <path>::<fn> <kind> <count>` per enclosing fn, the
# list to pick the next site to port from. Not gated, not committed.
if [[ "$mode" == report ]]; then
  per_fn="$(awk -F'\t' 'NF { split($1, p, "/"); path = substr($1, length(p[1]) + length(p[2]) + 3); print p[2] " " path "::" $4 " " $3 }' <<<"$located" \
    | sort | uniq -c | awk '{ print $2, $3, $4, $1 }')"
  if [[ -n "$report_file" ]]; then printf '%s\n' "$per_fn" > "$report_file"; else printf '%s\n' "$per_fn"; fi
  verdict=ok
  (( status )) && exit 1
  exit 0
fi

# `<crate> <kind> <count>`: the gated totals. Guessed calls (helper?) count
# with the certain ones as `helper`: the tier only decides the edit rule, so a
# guessed call that becomes certain (a shared name renamed) is no growth.
found="$(awk -F'\t' 'NF { split($1, p, "/"); print p[2] " " ($3 == "helper?" ? "helper" : $3) }' <<<"$hits" | sort | uniq -c | awk '{ print $2, $3, $1 }')"

# ---- the baseline: `<crate> <kind> <count>`.
parse_baseline() {
  tr -d '\r' | awk -v file="$1" '
    /^[[:space:]]*(#|$)/ { next }
    NF == 3 && $3 ~ /^[0-9]+$/ { print $1, $2, $3; next }
    { print "BAD " file ":" NR ": not `<crate> <kind> <count>`: " $0 }'
}
listed=""
[[ -f "$BASELINE" ]] && listed="$(parse_baseline "$BASELINE" < "$BASELINE")"
while IFS= read -r bad; do [[ -n "$bad" ]] && fail "${bad#BAD }"; done < <(grep '^BAD ' <<<"$listed" || true)
listed="$(grep -v '^BAD ' <<<"$listed" || true)"

# `new|grown|shrunk|stale <key> <listed> <found>`
diff_counts() {
  awk '
    FNR == NR { if (NF == 3) want[$1 " " $2] = $3; next }
    NF == 3 { have[$1 " " $2] = $3 }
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
# section <new|grown|shrunk|stale> <title> [direct|helper]: report rows of one
# verdict, optionally only the helper total or only the direct kinds.
section() {
  local kind="$1" title="$2" which="${3:-}" rows
  rows="$(awk -v k="$kind" -v w="$which" '$1 == k && (w == "" || (w == "helper") == ($3 == "helper")) { print "    " $2, $3, "(listed " $4 ", found " $5 ")" }' <<<"$report")"
  [[ -z "$rows" ]] && return 0
  fail "$title"
  printf '%s\n' "$rows"
}
# The helper total holds guessed calls (a shared name, maybe not IO), so its
# messages send nobody to a port; `--report` shows which calls they are.
HELPER_ADVICE="each is a call of an IO function, or of a fn that shares an IO function's name (helper?, maybe not IO); \`--report\` lists them. A call of a shared name that is not IO goes away by renaming the callee or calling it through its type"

if [[ "$mode" == generate ]]; then
  if (( status )); then
    verdict=fail
    exit 1
  fi
  if [[ -f "$BASELINE" ]] && grep -qE '^(new|grown) ' <<<"$report"; then
    section new "--generate only shrinks the baseline; these totals are new. Move the IO behind a port (crate, kind):" direct
    section grown "--generate only shrinks the baseline; these totals grew. Move the new IO behind a port (crate, kind):" direct
    section new "--generate only shrinks the baseline; new helper calls: $HELPER_ADVICE (crate, kind):" helper
    section grown "--generate only shrinks the baseline; more helper calls: $HELPER_ADVICE (crate, kind):" helper
    verdict=fail
    exit 1
  fi
  {
    echo "# IO census baseline (scripts/check_io_census.sh, #3478, ADR-0006 \"One IO path\")."
    echo "# \`<crate> <kind> <count>\`: totals of production IO not yet behind a port."
    echo "# Totals only shrink. Lower them with: bash scripts/check_io_census.sh --generate"
    echo "# Per-function detail: bash scripts/check_io_census.sh --report (not committed)."
    echo "# Reading it and moving a site: docs/architecture/io-census.md."
    printf '%s\n' "$found" | grep -v '^$' || true
  } > "$BASELINE"
  {
    echo "# IO functions with a shared name (scripts/check_io_census.sh, #3478):"
    echo "# \`ambiguous <fn>\`: a production fn that does IO and is called,"
    echo "# but whose name another fn shares. Its calls through its type or module count as"
    echo "# helper, its bare calls as guessed helper? (both in the helper total); its method"
    echo "# calls on a receiver other than self do not count. Generated; may not gain a name"
    echo "# against the base. Shrink it by renaming the other fn (its calls then count as"
    echo "# certain helper calls, the helper total does not change) or by moving the IO"
    echo "# behind a port."
    printf '%s\n' "$catalogue" | grep -v '^$' | tr '\t' ' ' || true
  } > "$HELPERS"
  echo "IO census: wrote $BASELINE ($(printf '%s\n' "$found" | grep -c . || true) lines) and $HELPERS ($(printf '%s\n' "$catalogue" | grep -c . || true) lines)."
  verdict=ok
  exit 0
fi

section new "IO in production code that $BASELINE has no total for; do it through a port (crate, kind; \`--report\` lists the sites):" direct
section grown "more IO than $BASELINE lists; do the new IO through a port (crate, kind; \`--report\` lists the sites):" direct
section new "helper calls that $BASELINE has no total for: $HELPER_ADVICE (crate, kind):" helper
section grown "more helper calls than $BASELINE lists: $HELPER_ADVICE (crate, kind):" helper
section shrunk "less IO than listed; lower the total in this change with \`bash scripts/check_io_census.sh --generate\` (crate, kind):"
section stale "no IO left for these totals; delete them in this change with \`bash scripts/check_io_census.sh --generate\` (crate, kind):"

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
    base_diff="$(diff_counts "$was" "$listed")"
    grown_rows="$(awk '$1 == "new" || $1 == "grown" { print ($3 == "helper" ? "H" : "D") "    " $2, $3, "(" $4 " in the base, " $5 " now)" }' <<<"$base_diff")"
    grew="$(awk '/^D/ { print substr($0, 2) }' <<<"$grown_rows")"
    if [[ -n "$grew" ]]; then
      fail "$BASELINE grew against $growth_ref; it only shrinks (ADR-0006). Move the IO behind a port:"
      printf '%s\n' "$grew"
    fi
    helper_grew="$(awk '/^H/ { print substr($0, 2) }' <<<"$grown_rows")"
    if [[ -n "$helper_grew" ]]; then
      fail "$BASELINE gained helper calls against $growth_ref, and it only shrinks: $HELPER_ADVICE:"
      printf '%s\n' "$helper_grew"
    fi
    # Crates whose totals fell: a counted call may have gone through a shape
    # the census does not see (f::<T>(), a fn pointer, a renamed import), so
    # the fns this change edited there are named for review below.
    fell="$(awk '$1 == "shrunk" || $1 == "stale" { print $2 }' <<<"$base_diff" | sort -u)"
    # A name new to helpers.txt is a fn that took an IO function's name, which
    # hides that function's callers a text census cannot tell apart.
    old_names="$({ git show "$growth_ref:$HELPERS" 2>/dev/null || true; } | tr -d '\r' | awk '$1 == "ambiguous" { print $2 }' | sort -u)"
    new_names="$(awk -F'\t' 'FNR == NR { if (NF) had[$1] = 1; next } $1 == "ambiguous" && !($2 in had) { print "    " $2 }' \
      <(printf '%s\n' "$old_names") <(printf '%s\n' "$catalogue") | sort -u)"
    if [[ -n "$new_names" ]]; then
      fail "$HELPERS gained names against $growth_ref; a fn now shares its name with an IO function, so the census cannot tell their callers apart. Rename one of them:"
      printf '%s\n' "$new_names"
    fi
    # The edit rule, from the diff. Rows: `A\t<file>\t<line>\t<hunk>\t<text>`
    # per added line, `R\t<old file>\t<old line>\t<file>\t<line>\t<hunk>\t<text>`
    # per removed line (<file>:<line> is its place in the new file). The
    # prefixes, colour, external diff and textconv are pinned, so a user's git
    # config (diff.noprefix, diff.external, color.ui) cannot change what is
    # parsed.
    changed="$(git -c core.quotepath=false diff -U0 --no-renames --no-color --no-ext-diff --no-textconv \
        --src-prefix=a/ --dst-prefix=b/ "$growth_ref" -- crates \
      | awk -v OFS='\t' '
        substr($0, 1, 4) == "--- " { o = substr($0, 7); next }
        substr($0, 1, 4) == "+++ " { f = substr($0, 7); next }
        substr($0, 1, 2) == "@@" { hunk++; split($0, h, " "); split(h[2], d, ","); old = substr(d[1], 2) + 0; split(h[3], a, ","); cur = substr(a[1], 2) + 0; next }
        substr($0, 1, 1) == "+" { print "A", f, cur, hunk, substr($0, 2); cur++; next }
        substr($0, 1, 1) == "-" { print "R", o, old, f, cur, hunk, substr($0, 2); old++; next }
      ')" || stop "git diff against $growth_ref failed."
    if [[ -n "$changed" ]]; then
      # Certain hits: an added line the rule watches (`watched_rows`: a
      # certain hit's whole call, closure and async-block bodies left out, the
      # start line only for a thread call) fails, unless the line is a move:
      # it pairs 1:1, on text with only leading and trailing whitespace
      # ignored (an indentation change), with a removed line the rule watched
      # in the base.
      # Guessed hits: only added lines are checked. An added line holding a
      # `helper?` call passes when it pairs 1:1 as an unchanged moved line
      # (same text, indentation only) with a removed line that held a guessed
      # call, or when a removed line in the same fn held a guessed call of the
      # same name (1:1, `resolve(1)` to `resolve(2)`). So renaming a fn or
      # moving one to another file passes, and a guessed call added to another
      # fn fails.
      # Imports: a `use` declaration this change adds or edits fails when it
      # imports a shared IO name (each item of a grouped list, aliases
      # included, over all its lines) or globs a module that defines one.
      # The base's watched lines come from this census run on the base tree
      # (`--hits-all`).
      watched="$(watched_rows)"
      # `<file>\t<start>\t<end>\t<text on one line>` per production `use`
      # declaration in a file with added lines.
      use_files=()
      while IFS= read -r f; do [[ -f "$f" ]] && use_files+=("$f"); done < <(awk -F'\t' '$1 == "A" { print $2 }' <<<"$changed" | sort -u)
      uses=""
      if (( ${#use_files[@]} )); then
        uses="$(ast-grep scan -c "$CONFIG" --json=stream --inline-rules '
id: census-use
language: rust
rule:
  kind: use_declaration
  not: {matches: in-test}' "${use_files[@]}" \
          | jq -r '[(.file | gsub("\\\\"; "/")), (.range.start.line + 1), (.range.end.line + 1), (.text | gsub("[\\r\\n\\t]+"; " "))] | @tsv')" \
          || stop "ast-grep could not list the use declarations."
      fi
      base_tree="$(mktemp -d)"
      git archive "$growth_ref" -- crates scripts | tar -x -C "$base_tree" \
        || stop "--no-growth: could not unpack $growth_ref's tree."
      base_hits="$(IO_CENSUS_ROOT="$base_tree" bash "$HERE/check_io_census.sh" --hits-all)" \
        || stop "--no-growth: the census could not run on $growth_ref's tree."
      rm -rf "$base_tree"
      base_tree=""
      edited="$(awk -F'\t' -v OFS='\t' '
        function trim(s) { gsub(/^[ \t]+|[ \t]+$/, "", s); return s }
        # text <first field>: the line text, tabs inside it kept.
        function text(first,   i, t) { t = $first; for (i = first + 1; i <= NF; i++) t = t "\t" $i; return t }
        function inner(f, l,   i, b, bs) {
          b = "<top>"; bs = 0
          for (i = 1; i <= nf[f]; i++) if (fs[f, i] <= l && l <= fe[f, i] && fs[f, i] >= bs) { b = fname[f, i]; bs = fs[f, i] }
          return b
        }
        FNR == 1 { part++ }
        # Watched lines now and in the base: `<file> <line> <kind> <name>`.
        part == 1 {
          if (!NF) next
          # A guessed row: `<file> <line> helper? <name> <fn>`.
          if ($3 == "helper?") nowg[$1 "\t" $2] = nowg[$1 "\t" $2] " " $4 SUBSEP $5
          else if (!(($1 "\t" $2) in nowc)) nowc[$1 "\t" $2] = $3
          next
        }
        part == 2 {
          if (!NF) next
          if ($3 == "helper?") wasg[$1 "\t" $2] = wasg[$1 "\t" $2] " " $4 SUBSEP $5
          else was[$1 "\t" $2] = 1
          next
        }
        part == 3 { next }
        # The shared IO names (helpers.txt as found).
        part == 4 { if (NF == 2) shared[$2] = 1; next }
        # Definition sites: `own <name> <module or type> <crate>`.
        part == 5 { if (NF == 4) { defmod[$3] = defmod[$3] " " $2; defcrate[$4] = 1 } next }
        # Use declarations: `<file> <start> <end> <text>`.
        part == 6 { if (NF >= 4) { nu++; uf[nu] = $1; us[nu] = $2 + 0; ue[nu] = $3 + 0; ut[nu] = text(4) } next }
        $1 == "R" {
          t = trim(text(7))
          if (($2 "\t" $3) in was) free[t]++
          if (($2 "\t" $3) in wasg) {
            gfree[t]++
            k = split(wasg[$2 "\t" $3], ns, " ")
            for (j = 1; j <= k; j++) { split(ns[j], q, SUBSEP); gname[q[2] SUBSEP q[1]]++ }
          }
          next
        }
        $1 == "A" {
          t = trim(text(5))
          added[$2 "\t" $3] = 1
          if (($2 "\t" $3) in nowc) { na++; af[na] = $2; al[na] = $3; ak[na] = nowc[$2 "\t" $3]; at[na] = t }
          if (($2 "\t" $3) in nowg) { ng++; gf[ng] = $2; gl[ng] = $3; gt[ng] = t; gv[ng] = nowg[$2 "\t" $3] }
        }
        END {
          for (i = 1; i <= na; i++) {
            if (free[at[i]] > 0) { free[at[i]]--; continue }
            print "C", "    " af[i] ":" al[i] "  " ak[i]
          }
          # Guessed: (a) an unchanged moved line, else (b) each call on the line
          # pairs with a removed guessed call of its name in its fn.
          for (i = 1; i <= ng; i++) {
            if (gfree[gt[i]] > 0) { gfree[gt[i]]--; continue }
            k = split(gv[i], ns, " ")
            for (j = 1; j <= k; j++) {
              split(ns[j], q, SUBSEP)
              if (gname[q[2] SUBSEP q[1]] > 0) { gname[q[2] SUBSEP q[1]]--; continue }
              print "G", "    " gf[i] ":" gl[i] "  helper? " q[1] " in " q[2]
            }
          }
          # Imports, for each use declaration that holds an added line.
          for (i = 1; i <= nu; i++) {
            hit = 0
            for (l = us[i]; l <= ue[i] && !hit; l++) if ((uf[i] "\t" l) in added) hit = 1
            if (!hit) continue
            split(uf[i], cr, "/")
            t = ut[i]; sub(/;[ \t]*$/, "", t); t = t ";"
            rest = t; prev = ""
            while (match(rest, /[A-Za-z_][A-Za-z0-9_]*|::\*/)) {
              w = substr(rest, RSTART, RLENGTH); rest = substr(rest, RSTART + RLENGTH)
              if (w == "::*") {
                if (prev ~ /^(self|super|crate)$/ || prev == "") {
                  if (cr[2] in defcrate) print "U", "    " uf[i] ":" us[i] "  glob of " (prev == "" ? "a module" : prev) " in a crate that defines shared IO names; import the items explicitly"
                } else if (prev in defmod) print "U", "    " uf[i] ":" us[i] "  glob of " prev ", which defines" defmod[prev]
              } else if ((w in shared) && prev != "as" && rest ~ /^[ \t]*([;,}]|as[ \t])/) print "U", "    " uf[i] ":" us[i] "  " w
              prev = w
            }
          }
        }' <(printf '\n%s\n' "$watched") <(printf '\n%s\n' "$base_hits") <(printf '\n%s\n' "$fns") <(printf '\n%s\n' "$catalogue") <(printf '\n%s\n' "$owners") <(printf '\n%s\n' "$uses") <(printf '%s\n' "$changed") | sort -u)"
      certain_edits="$(awk -F'\t' '$1 == "C" { print $2 }' <<<"$edited")"
      if [[ -n "$certain_edits" ]]; then
        fail "this change adds or edits IO lines; an edited site moves behind a port (ADR-0006, no override):"
        printf '%s\n' "$certain_edits"
      fi
      guessed_edits="$(awk -F'\t' '$1 == "G" { print $2 }' <<<"$edited")"
      if [[ -n "$guessed_edits" ]]; then
        fail "this change adds calls of a name an IO function shares (helper?) that are no unchanged move and have no removed call of that name in the same fn to stand for; give the callee a unique name or call it through its type:"
        printf '%s\n' "$guessed_edits"
      fi
      import_edits="$(awk -F'\t' '$1 == "U" { print $2 }' <<<"$edited")"
      if [[ -n "$import_edits" ]]; then
        fail "importing a shared IO name (by name or by a glob): call it through its type or module, and import other items explicitly:"
        printf '%s\n' "$import_edits"
      fi
      # Review notice: in a crate whose totals fell, the fns this change
      # edited, where a counted call may have left through an uncounted shape.
      if [[ -n "$fell" ]]; then
        review="$(awk -F'\t' '
          FNR == 1 { part++ }
          part == 1 { if (NF) want[$1] = 1; next }
          part == 2 { if (NF && $5 != "census-test-item") { n[$1]++; fs[$1, n[$1]] = $2 + 0; fe[$1, n[$1]] = $3 + 0; nm = $4; sub(/ .*/, "", nm); fname[$1, n[$1]] = nm } next }
          NF {
            # The place in the new file: column 2-3 of an added line, 4-5 of a removed one.
            if ($1 == "A") { f = $2; l = $3 + 0 } else { f = $4; l = $5 + 0 }
            split(f, p, "/"); if (!(p[2] in want)) next
            b = "<top>"; bs = 0
            for (i = 1; i <= n[f]; i++) if (fs[f, i] <= l && l <= fe[f, i] && fs[f, i] >= bs) { b = fname[f, i]; bs = fs[f, i] }
            print "    " f "::" b
          }' <(printf '\n%s\n' "$fell") <(printf '\n%s\n' "$all_fns") <(printf '%s\n' "$changed") | sort -u)"
        if [[ -n "$review" ]]; then
          echo "IO census: notice — totals fell in a crate where this change edits these fns; check the IO left and did not move to a call the census cannot see (f::<T>(), a fn pointer, a renamed import):"
          printf '%s\n' "$review"
        fi
      fi
    fi
  fi
fi

verdict=ok
if (( status )); then
  exit 1
fi
total="$(awk '{ s += $3 } END { print s + 0 }' <<<"$found")"
echo "IO census: OK — $(grep -c . <<<"$listed" || true) baseline lines, $total IO sites, none new."
