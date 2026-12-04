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
# another fn is a `helper` hit, when the caller's crate is the IO function's
# crate, or declares that crate under [dependencies] (or a
# [target.*.dependencies] table) of its Cargo.toml and the fn is `pub` (or a
# trait method). Two tiers: certain (direct hits; helper calls
# of a uniquely named IO function, or of a shared name through its type or
# module or `self`) and guessed (`helper?`: a bare or `super`/`crate` call of
# a name an IO function shares with another fn, listed in
# scripts/io-census/helpers.txt; it may be the other fn). Both tiers count in
# the crate's `helper` total; the edit rule watches certain hits only, since
# a text census cannot tell a shared name's IO calls from its others (#3484
# gives each IO function a unique name and so empties the guessed tier).
# How to read and shrink the baseline: docs/architecture/io-census.md.
#
# The gated baseline, scripts/io-census-baseline.txt, holds totals:
#   <crate> <kind> <count>
# so renaming or moving code inside a crate does not touch the totals (the
# edit rule below still flags the call lines of an IO function that is
# renamed or moved to another module, since their text changes). The gate
# fails on
#   - a total that is not on the baseline, or above its line;
#   - with `--no-growth <ref>`: a baseline line that is new or higher than in
#     <ref>'s baseline; a total above the lower of <ref>'s baseline line and
#     the total this census finds on <ref>'s tree (`--base-run`), so slack a
#     shrink left in the baseline is no room for new calls (the functions
#     whose count rose against <ref> are named); and a certain-tier hit on a
#     line this change added or
#     modified (ADR-0006: an edited IO site moves behind a port). An added
#     line is a move, not an edit, only when it pairs 1:1 (same text, only
#     indentation and trailing whitespace ignored) with a removed line that
#     held a certain hit in <ref> (this census run on <ref>'s tree); a line
#     moved and changed is an edit. A certain hit covers its call's every
#     line except the inner lines of closure and async-block bodies (a thread
#     call: its start line only). Guessed calls are counted, not watched:
#     a change may add one where it removes another of the crate's helper
#     calls (a documented limit). When a crate's totals fall,
#     the fns this change edited there are printed as a review notice, since
#     a counted call may have left through an uncounted shape (a notice: a
#     total cannot say which call left);
#   - any `ast-grep-ignore` comment other than `ast-grep-ignore: <id>, ..`
#     naming no `io-` or `census-` rule (ast-grep honours many spellings);
#   - scripts/io-census/helpers.txt not listing exactly the IO functions with
#     a shared name, and with `--no-growth <ref>` a name in it that <ref>'s
#     list lacks (a fn that took an IO function's name).
# A total below its line, or a line with no hit left, is a notice, not a
# failure: two queued changes that each lower one total would otherwise eject
# each other (lower it with --generate, now or in a later change). With
# `--no-growth`, changes to shell-own.txt and the rule files against <ref>
# are printed as a notice for review.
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
# paths in scripts/io-census/shell-own.txt are left out too, and so are the
# crates/signex-io-* crates (hits, fns, calls), where ADR-0006 puts core-scope
# IO; instead only the configurator files listed in
# scripts/io-census/adapter-users.txt may name one (a dependency edge, found
# by its resolved path, and a `signex_io_<x>` token; see "adapter edges"
# below). io-launch (OS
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
# beyond indentation counts as edited; so renaming an IO function or moving it
# to another module (`a::save(` to `b::save(`) fails on each call line.
# Callers in another crate count only through its Cargo.toml dependencies
# (direct ones, a crate's folder name taken as its package name); a `pub fn`
# in a private module counts as `pub`.
#
# Usage: scripts/check_io_census.sh                    # check
#        scripts/check_io_census.sh --no-growth <ref>  # check, and the <ref> rules above (CI)
#        scripts/check_io_census.sh --generate         # shrink the baseline to the tree
#        scripts/check_io_census.sh --report [file]    # per-function list, not gated
#        scripts/check_io_census.sh --hits             # print `<file>\t<line>\t<kind>\t<end line>` per direct hit
#        scripts/check_io_census.sh --hits-all         # print the lines the edit rule watches (also in --base-run)
#        scripts/check_io_census.sh --base-run         # the --no-growth base run: `T <crate> <kind> <count>` per total
#                                                      # found (the cap) and `W\t<watched row>` (as --hits-all)
# The census has a type-resolved half: scripts/check_domain_io.sh runs clippy's
# bans over the DOMAIN crates and fails on any banned call the census does not
# count, so a renamed or glob import cannot hide one. Both enforce one rule and
# share this baseline.
# IO_CENSUS_ROOT=<dir> checks another tree with the rules from this script's
# folder (the controls; an extension repository with a crates/*/src layout).
set -euo pipefail

verdict=""
base_tree=""
jq_files=""
trap 'rc=$?; [[ -n "$base_tree" ]] && rm -rf "$base_tree"; [[ -n "$jq_files" ]] && rm -rf "$jq_files"; if [[ -z "$verdict" ]]; then echo "IO census: FAIL — the gate stopped before its verdict (exit $rc)."; exit $(( rc == 0 ? 2 : rc )); fi' EXIT
stop() { echo "IO census: FAIL — $*"; verdict=fail; exit 2; }

mode=check
growth_ref=""
report_file=""
while (( $# )); do
  case "$1" in
    --generate) mode=generate ;;
    --hits) mode=hits ;;
    --hits-all) mode=hits-all ;;
    --base-run) mode=base-run ;;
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
# The native Windows builds end their lines with CRLF; a trailing \r on a
# name or count breaks every match below (pipefail keeps the tool's status).
ast-grep() { command ast-grep "$@" | tr -d '\r'; }
jq() { command jq "$@" | tr -d '\r'; }
# The version CI pins (.github/workflows/ci.yml, `ast-grep@`): another grammar
# version can change the counts. The base runs inherit the parent's warning.
AST_GREP_VERSION=0.51.1
if [[ -z "${IO_CENSUS_BASE_RUN:-}" ]]; then
  have_version="$(ast-grep --version 2>/dev/null | awk '{ print $2 }')"
  [[ "$have_version" == "$AST_GREP_VERSION" ]] \
    || echo "IO census: warning — ast-grep ${have_version:-unknown} here, CI pins $AST_GREP_VERSION; counts may differ." >&2
fi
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
# jq definitions shared by every scan below (`--slurpfile testmods`,
# `--slurpfile own`: files, since Linux caps one argv string at 128 KiB).
SCOPE='def norm: gsub("\\\\"; "/");
  def folders: split("/") | range(1; length) as $i | .[0:$i] | join("/");
  def in_test: any(sub("\\.rs$"; ""), folders; $testmods[0][.]);
  def in_own: any(., folders; $own[0][.]);
'
# `<file>\t<line>\t<kind>\t<end line>\t<column>` per production hit, 1-based.
# Real files, not `<(..)`: the native jq on Windows cannot open Git Bash's /dev/fd paths.
jq_files="$(mktemp -d)"
printf '%s' "$testmods" > "$jq_files/testmods.json"
printf '%s' "$own" > "$jq_files/own.json"
hits="$(jq -nr --slurpfile testmods "$jq_files/testmods.json" --slurpfile own "$jq_files/own.json" --arg adapter "$LAUNCH_ADAPTER" "$SCOPE"'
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
# The signex-io-* crates are where ADR-0006 puts core-scope IO: out of the
# census (their hits, fns and calls); the adapter-edge check below keeps
# other crates from depending on them (io-launch there still counts).
hits="$(awk -F'\t' '$3 == "launch" || index($1, "crates/signex-io-") != 1' <<<"$hits")"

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
# in_scope <test|code>: keep rows whose file (column 1) is neither a test
# module's file nor in a signex-io-* crate, and with `code` also not under a
# shell-own path.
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
      if (!($1 in keep)) keep[$1] = !covered($1, "T") && index($1, "crates/signex-io-") != 1 && (want != "code" || !covered($1, "O"))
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
id: census-pub
language: rust
severity: info
message: pub
rule:
  kind: function_item
  any:
    - has: {kind: visibility_modifier, regex: "^pub$"}
    - inside: {kind: declaration_list, inside: {any: [{kind: trait_item}, {kind: impl_item, has: {field: trait, regex: "."}}]}}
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
# `<file>\t<start>\t<end>\t<name>\t<owner>\t<pub|->` per production fn: <owner>
# is the impl type of a method, `-` for a free fn of the file's module,
# `@<mod>` for a free fn of an inline `mod <mod> { .. }`; `pub` for a plain
# `pub` fn or a trait method (reachable from another crate).
fns="$(awk -F'\t' -v OFS='\t' '
  $5 == "census-pub" { pub[$1, $2] = 1; next }
  $5 == "census-fn" { row[++r] = $1 OFS $2 OFS $3 OFS $4 OFS "-"; at[r] = $1 SUBSEP $2 }
  $5 == "census-modfn" { n = $4; m = $4; sub(/ .*/, "", n); sub(/^[^ ]* /, "", m); row[++r] = $1 OFS $2 OFS $3 OFS n OFS "@" m; at[r] = $1 SUBSEP $2 }
  $5 == "census-method" {
    n = $4; t = $4; sub(/ .*/, "", n); sub(/^[^ ]* /, "", t)
    sub(/<.*/, "", t); sub(/.*::/, "", t); gsub(/[^A-Za-z0-9_]/, "", t)
    row[++r] = $1 OFS $2 OFS $3 OFS n OFS t; at[r] = $1 SUBSEP $2
  }
  END { for (i = 1; i <= r; i++) print row[i], (at[i] in pub ? "pub" : "-") }' <<<"$all_fns" | in_scope test)"
# toml_deps <Cargo.toml> <crate|@>: `<crate>\t<key>\t<package>\t<path>\t<ws>\t<dep|build>`
# per dependency under [dependencies], [build-dependencies] and their
# [target.*.] forms (dev-dependencies left out), or with `@` under the root's
# [workspace.dependencies]; `-` for an absent `package =` / `path =`, `ws`
# for `workspace = true`. Inline entries and `[..dependencies.<key>]` tables.
toml_deps() {
  tr -d '\r' < "$1" | awk -v c="$2" -v OFS='\t' '
    function val(line, key,   v) {
      if (!match(line, "(^|[^A-Za-z0-9_-])" key "[[:space:]]*=[[:space:]]*\"[^\"]*\"")) return ""
      v = substr(line, RSTART, RLENGTH); sub(/^[^"]*"/, "", v); sub(/"$/, "", v); return v
    }
    function flush() { if (name != "") print c, name, (pkg == "" ? "-" : pkg), (pth == "" ? "-" : pth), (ws ? "ws" : "-"), k; name = "" }
    /^[[:space:]]*\[/ {
      flush()
      s = $0; gsub(/[[:space:]]/, "", s); sub(/#.*/, "", s); sec = ""
      k = (s ~ /build-dependencies/) ? "build" : "dep"
      if (c == "@") { if (s == "[workspace.dependencies]") sec = "deps"; else if (s ~ /^\[workspace\.dependencies\.[^].]+\]$/) sec = "table" }
      else if (s ~ /^\[(target\..*\.)?(build-)?dependencies\]$/) sec = "deps"
      else if (s ~ /^\[(target\..*\.)?(build-)?dependencies\.[^].]+\]$/) sec = "table"
      if (sec == "table") { name = s; sub(/^.*dependencies\./, "", name); sub(/\]$/, "", name); pkg = ""; pth = ""; ws = 0 }
      next
    }
    sec == "deps" && /^[[:space:]]*[A-Za-z0-9_-]+[[:space:]]*[.=]/ {
      name = $0; sub(/^[[:space:]]*/, "", name); sub(/[[:space:]]*[.=].*/, "", name)
      pkg = val($0, "package"); pth = val($0, "path"); ws = ($0 ~ /workspace[[:space:]]*=[[:space:]]*true/)
      flush(); next
    }
    sec == "table" {
      if ((v = val($0, "package")) != "") pkg = v
      if ((v = val($0, "path")) != "") pth = v
      if ($0 ~ /^[[:space:]]*workspace[[:space:]]*=[[:space:]]*true/) ws = 1
    }
    END { flush() }'
}
# `<folder>\t<package name>` per crate under crates/.
pkg_names="$(for toml in crates/*/Cargo.toml; do
  [[ -f "$toml" ]] || continue
  c="${toml#crates/}"
  c="${c%/Cargo.toml}"
  n="$(tr -d '\r' < "$toml" | awk '/^[[:space:]]*\[/ { p = ($0 ~ /^[[:space:]]*\[package\][[:space:]]*$/); next } p && /^[[:space:]]*name[[:space:]]*=/ { v = $0; sub(/^[^"]*"/, "", v); sub(/".*/, "", v); print v; exit }')"
  printf '%s\t%s\n' "$c" "${n:-$c}"
done)"
root_deps=""
[[ -f Cargo.toml ]] && root_deps="$(toml_deps Cargo.toml @)"
member_deps="$(for toml in crates/*/Cargo.toml; do
  [[ -f "$toml" ]] || continue
  c="${toml#crates/}"
  toml_deps "$toml" "${c%/Cargo.toml}"
done)"
# `<crate>\t<target folder>\t<dep|build>\t<key>\t<package name>` per
# dependency: the folder under crates/ it resolves to by its path (a member's
# path is relative to the crate, a `workspace = true` entry takes the root
# entry's path and package), else by package name, else the name itself.
crate_deps="$(awk -F'\t' -v OFS='\t' '
  function norm(p,   n, a, i, m, o, out) {
    gsub(/\\/, "/", p); n = split(p, a, "/"); m = 0
    for (i = 1; i <= n; i++) { if (a[i] == "" || a[i] == ".") continue; if (a[i] == "..") { if (m > 0) m--; continue } o[++m] = a[i] }
    out = ""; for (i = 1; i <= m; i++) out = out (i > 1 ? "/" : "") o[i]; return out
  }
  FNR == 1 { part++ }
  part == 1 { if (NF == 2) folder[$2] = $1; next }
  part == 2 { if (NF == 6) { rpkg[$2] = $3; rpath[$2] = $4 } next }
  NF == 6 {
    c = $1; key = $2; pkg = $3; full = ""
    if ($5 == "ws") { if (pkg == "-" && (key in rpkg)) pkg = rpkg[key]; if ((key in rpath) && rpath[key] != "-") full = norm(rpath[key]) }
    else if ($4 != "-") full = norm("crates/" c "/" $4)
    name = (pkg != "-") ? pkg : key
    if (full ~ /^crates\/[^\/]+$/) t = substr(full, 8)
    else if (name in folder) t = folder[name]
    else t = name
    print c, t, $6, key, name
  }' <(printf '%s\n' "$pkg_names") <(printf '%s\n' "$root_deps") <(printf '%s\n' "$member_deps"))"
# ---- adapter edges (ADR-0006, "Where the adapters live": only configurators
# name an adapter crate; GUI and CLI adapter code never do). The signex-io-*
# crates are out of the census, so these checks keep their IO from being
# called around a port:
#   - adapter-users.txt lists the configurator files (paths); a crate may
#     depend on a signex-io-* crate (normal or build dependency, found by the
#     dependency's resolved path) only when a listed file is in it, or when it
#     is a signex-io-* crate itself (an adapter on a shared building block;
#     so an adapter-to-adapter edge also passes, a documented limit);
#   - an adapter dependency keeps its package name as its key (no rename), so
#     the name check below sees its uses;
#   - a `signex_io_<x>` crate name in production code of crates/*/src
#     outside the signex-io-* crates appears only in a listed file, read as
#     syntax (comments, strings and test code left out), and no file
#     re-exports one (`pub use`);
#   - a crates/signex-io-* folder's package name is the folder name.
ADAPTER_USERS="scripts/io-census/adapter-users.txt"
adapter_users=""
[[ -f "$ADAPTER_USERS" ]] && adapter_users="$(tr -d '\r' < "$ADAPTER_USERS" | grep -vE '^[[:space:]]*(#|$)' | awk '{ print $1 }' || true)"
while IFS= read -r p; do
  [[ -z "$p" || -f "$p" ]] || fail "$ADAPTER_USERS lists $p, which is not a file; delete the line."
done <<<"$adapter_users"
adapter_problems="$(awk -F'\t' '
  FNR == 1 { part++ }
  part == 1 { if (NF) { split($1, p, "/"); if (p[1] == "crates" && p[2] != "") ok[p[2]] = 1 } next }
  part == 2 { if (NF == 2 && index($1, "signex-io-") == 1 && $2 != $1) print "    crates/" $1 ": [package] name is " $2 ", not the folder name"; next }
  NF == 5 && index($2, "signex-io-") == 1 && index($1, "signex-io-") != 1 {
    if (!($1 in ok)) print "    " $1 " -> " $2 (($3 == "build") ? " (build)" : "") ": no file of " $1 " is listed"
    else if ($4 != $5) print "    " $1 " -> " $2 ": renamed to `" $4 "`; keep the package name as the key"
  }' <(printf '%s\n' "$adapter_users") <(printf '%s\n' "$pkg_names") <(printf '%s\n' "$crate_deps") | sort -u)"
if [[ -n "$adapter_problems" ]]; then
  fail "a signex-io-* adapter crate is reached outside the configurators listed in $ADAPTER_USERS (ADR-0006); reach the IO through its port:"
  printf '%s\n' "$adapter_problems"
fi
# Names of an adapter crate in production code, read as syntax (so comments
# and strings never count): a `signex_io_<x>` identifier that is not the last
# segment of a path after another segment (a crate path, `::`-rooted or not,
# `use`, `extern crate`, `use .. as`), and a
# `pub use` of one. Test modules, test items and the signex-io-* crates are
# left out, as for the census.
adapter_names="$(gh_scan '
id: census-adapter-name
language: rust
severity: info
message: name
rule:
  kind: identifier
  regex: "^(r#)?signex_io_"
  not: {inside: {kind: scoped_identifier, field: name, has: {field: path, regex: "."}}}
---
id: census-adapter-reexport
language: rust
severity: info
message: reexport
rule:
  kind: use_declaration
  all:
    - has: {kind: visibility_modifier}
    - has: {kind: identifier, regex: "^(r#)?signex_io_", stopBy: end}' | in_scope test | awk -F'\t' -v OFS='\t' '
  FNR == 1 { part++ }
  part == 1 { if (NF) { nt[$1]++; ts[$1, nt[$1]] = $2 + 0; te[$1, nt[$1]] = $3 + 0 } next }
  part == 2 { if (NF) ok[$1] = 1; next }
  NF {
    for (i = 1; i <= nt[$1]; i++) if (ts[$1, i] <= $2 + 0 && $2 + 0 <= te[$1, i]) next
    # A configurator names its adapters; re-exporting one would hand the
    # adapter to code that is not listed, so a `pub use` fails everywhere.
    if ($4 == "reexport") print "    " $1 ":" $2 "  pub use"
    else if (!($1 in ok)) print "    " $1 ":" $2
  }' <(printf '\n%s\n' "$test_items") <(printf '\n%s\n' "$adapter_users") - | sort -u)" || stop "ast-grep could not list the adapter names."
if [[ -n "$adapter_names" ]]; then
  fail "code outside the configurators listed in $ADAPTER_USERS names a signex-io-* crate, or a file re-exports one (ADR-0006: GUI and CLI adapter code never do); reach the IO through its port:"
  printf '%s\n' "$adapter_names"
fi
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
# the callers of IO functions, as the engine-ids allowlist counts callers").
# An IO function is a fn whose body holds a direct hit (any kind but
# `helper`); every call of it from another fn of its crate, whatever its
# visibility, or, when it is `pub` or a trait method, from a crate that
# declares its crate as a dependency (`reach`), is a `helper` hit. A helper hit does not make its caller an IO function. Calls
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
  function crate(f,   p) { split(f, p, "/"); return p[2] }
  # reach(n, c): an IO fn named n is in crate c, or is pub in a crate c
  # depends on, so a call of n from crate c can be it.
  function reach(n, c,   k, a, j) {
    if ((n, c) in iocr) return 1
    k = split(iocrates[n], a, " ")
    for (j = 1; j <= k; j++) if (((n, a[j]) in iopub) && ((c, a[j]) in dep)) return 1
    return 0
  }
  # mark(f, i): fn i of file f is an IO function.
  function mark(f, i,   n, c, o) {
    n = fname[f, i]; io[n] = 1; home[n, f SUBSEP i] = 1
    c = crate(f)
    if (!((n, c) in iocr)) { iocr[n, c] = 1; iocrates[n] = iocrates[n] " " c }
    if (fpub[f, i]) iopub[n, c] = 1
    o = fown[f, i]
    if (o == "-") { free[n] = 1; owner[n, module(f)] = 1 }
    else if (substr(o, 1, 1) == "@") { free[n] = 1; owner[n, substr(o, 2)] = 1 }
    else { meth[n] = 1; owner[n, o] = 1 }
  }
  FNR == 1 { part++ }
  part == 1 {
    if (NF) { nf[$1]++; fs[$1, nf[$1]] = $2 + 0; fe[$1, nf[$1]] = $3 + 0; fname[$1, nf[$1]] = $4; fown[$1, nf[$1]] = $5; fpub[$1, nf[$1]] = ($6 == "pub"); defs[$4]++ }
    next
  }
  part == 3 { if (NF >= 2 && $3 != "build") dep[$1, $2] = 1; next }
  part == 2 {
    if (NF && $3 != "helper") {
      i = inner($1, $2 + 0)
      if (i != "") mark($1, i)
    }
    next
  }
  NF { rows[$4] = rows[$4] " " FNR; cf[FNR] = $1; cl[FNR] = $2 + 0; ce[FNR] = $3 + 0; form[FNR] = $5; via[FNR] = $6 }
  END {
    for (n in io) {
      if (!(n in rows)) continue
      shared = (defs[n] != 1)
      if (shared) print "ambiguous", n
      k = split(rows[n], r, " ")
      for (j = 1; j <= k; j++) {
        x = r[j]
        if ((n, cf[x] SUBSEP inner(cf[x], cl[x])) in home) continue
        # Another crate reaches the IO fn only through a declared dependency.
        if (!reach(n, crate(cf[x]))) continue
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
  }' <(printf '%s\n' "$fns") <(printf '%s\n' "$hits") <(printf '%s\n' "$crate_deps") <(printf '%s\n' "$callees"))"
# Hit rows: `<file>\t<line>\t<kind>\t<end>\t<col>\t<callee name or ->\t<edit end>`.
hits="$(printf '%s\n%s\n' "$hits" "$(awk -F'\t' -v OFS='\t' '$1 == "hit" { print $2, $3, $4, $5, $6, $7, $5 }' <<<"$derived")" | grep -v '^$' || true)"
catalogue="$(awk -F'\t' -v OFS='\t' '$1 == "ambiguous" { print $1, $2 }' <<<"$derived" | sort -u)"

# watched_rows: `<file>\t<line>\t<kind>\t<callee name or ->` per line the edit
# rule watches: each certain hit's lines from its start to its edit end,
# without the inner lines of closure and async-block bodies inside it (their
# first and last lines stay, where the call goes on). Guessed hits are not
# watched: the edit rule is certain-tier only (io-census.md, "Guessed tier").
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
    NF && $3 != "helper?" {
      s = $2 + 0; e = $7 + 0
      for (l = s; l <= e; l++) {
        skip = 0
        for (i = 1; i <= nb[$1] && !skip; i++)
          if (bs[$1, i] >= s && be[$1, i] <= e && bs[$1, i] < l && l < be[$1, i]) skip = 1
        if (!skip) print $1, l, $3, $6
      }
    }' <(printf '\n%s\n' "$bodies") <(printf '%s\n' "$hits")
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
if [[ "$mode" != generate && "$mode" != base-run && "$listed_helpers" != "$catalogue" ]]; then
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
  }' <(printf '\n'; awk -F'\t' -v OFS='\t' 'NF && $5 != "census-test-item" && $5 != "census-pub" { n = $4; sub(/ .*/, "", n); print $1, $2, $3, n }' <<<"$all_fns") <(printf '%s\n' "$hits"))"


# ---- --report: `<crate> <path>::<fn> <kind> <count>` per enclosing fn, the
# list to pick the next site to port from. Not gated, not committed.
per_fn_rows() {
  awk -F'\t' 'NF { split($1, p, "/"); path = substr($1, length(p[1]) + length(p[2]) + 3); print p[2] " " path "::" $4 " " $3 }' <<<"$located" \
    | sort | uniq -c | awk '{ print $2, $3, $4, $1 }'
}
if [[ "$mode" == report ]]; then
  per_fn="$(per_fn_rows)"
  if [[ -n "$report_file" ]]; then printf '%s\n' "$per_fn" > "$report_file"; else printf '%s\n' "$per_fn"; fi
  verdict=ok
  (( status )) && exit 1
  exit 0
fi

# `<crate> <kind> <count>`: the gated totals. Guessed calls (helper?) count
# with the certain ones as `helper`: the tier only decides the edit rule, so a
# guessed call that becomes certain (a shared name renamed) is no growth.
found="$(awk -F'\t' 'NF { split($1, p, "/"); print p[2] " " ($3 == "helper?" ? "helper" : $3) }' <<<"$hits" | sort | uniq -c | awk '{ print $2, $3, $1 }')"

# The --no-growth base run, one scan of <ref>'s tree: the totals found (the
# cap) as `T <crate> <kind> <count>` and the watched lines (the edit rule) as
# `W\t<row>`. Like --hits-all, it fails on the shell-own and suppression
# checks and skips helpers.txt.
if [[ "$mode" == base-run ]]; then
  verdict=fail
  (( status )) && exit 1
  awk 'NF { print "T " $0 }' <<<"$found"
  watched_rows | awk 'index($0, "IO census: FAIL") == 1 { print; next } NF { print "W\t" $0 }'
  verdict=ok
  exit 0
fi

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
  # A total above the tree is a notice: in the merge queue two changes that
  # each lower one total both write the same line, and the second would fail.
  if [[ "$kind" == shrunk || "$kind" == stale ]]; then
    printf 'IO census: notice — %s\n' "$title"
  else
    fail "$title"
  fi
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
section shrunk "less IO than listed; lower the total with \`bash scripts/check_io_census.sh --generate\`, in this change or a later one (crate, kind):"
section stale "no IO left for these totals; delete them with \`bash scripts/check_io_census.sh --generate\`, in this change or a later one (crate, kind):"

# unpack_base: <ref>'s crates and scripts in $base_tree, once (the trap removes it).
unpack_base() {
  [[ -n "$base_tree" ]] && return 0
  base_tree="$(mktemp -d)"
  git archive "$growth_ref" -- crates scripts | tar -x -C "$base_tree" \
    || stop "--no-growth: could not unpack $growth_ref's tree."
}
# base_run <args..>: this census, with this script's rules, on <ref>'s tree.
# Its stdout goes to $base_out; on failure it and stderr are printed.
base_run() {
  unpack_base
  if ! base_out="$(IO_CENSUS_ROOT="$base_tree" IO_CENSUS_BASE_RUN=1 bash "$HERE/check_io_census.sh" "$@" 2>"$base_tree/.census-stderr")"; then
    awk 'NF { print "    " $0 }' - "$base_tree/.census-stderr" <<<"$base_out"
    return 1
  fi
}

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
    # Slack: a shrink is only a notice, so a baseline line can sit above the
    # tree. The cap per crate and kind is the lower of <ref>'s baseline line
    # and the total this census finds on <ref>'s tree (with these rules), so
    # a later change cannot spend the slack on new IO or helper calls.
    # One base run serves the cap and the edit rule below.
    base_run --base-run || stop "--no-growth: the census could not run on $growth_ref's tree (its output is above)."
    base_totals="$(awk '$1 == "T" { print $2, $3, $4 }' <<<"$base_out")"
    base_hits="$(awk 'substr($0, 1, 2) == "W\t" { print substr($0, 3) }' <<<"$base_out")"
    cap="$(awk '
      FNR == NR { if (NF == 3) b[$1 " " $2] = $3; next }
      NF == 3 { k = $1 " " $2; print k, ((k in b) ? (b[k] < $3 ? b[k] : $3) : 0); seen[k] = 1 }
      END { for (k in b) if (!(k in seen)) print k, 0 }' <(printf '%s\n' "$base_totals") <(printf '%s\n' "$was"))"
    spent="$(diff_counts "$cap" "$found" | awk '$1 == "new" || $1 == "grown" { print ($3 == "helper" ? "H" : "D") "    " $2, $3, "(" $4 " on " ref ", " $5 " now)" }' ref="$growth_ref")"
    if grep -q '^D' <<<"$spent"; then
      fail "more IO than $growth_ref held (the lower of its baseline line and its tree's count; a total a shrink left above the tree is no room for new IO). Move the new IO behind a port:"
      awk '/^D/ { print substr($0, 2) }' <<<"$spent"
    fi
    if grep -q '^H' <<<"$spent"; then
      fail "more helper calls than $growth_ref held (the lower of its baseline line and its tree's count; a total a shrink left above the tree is no room for new calls): $HELPER_ADVICE:"
      awk '/^H/ { print substr($0, 2) }' <<<"$spent"
    fi
    # A total that grew (against the base's baseline, above this baseline,
    # or above the cap): name the fns whose count rose, from --report on
    # both trees.
    grown_keys="$(awk '$1 == "new" || $1 == "grown" { print $2, $3 }' <<<"$base_diff
$report
$(diff_counts "$cap" "$found")" | sort -u)"
    if [[ -n "$grown_keys" ]]; then
      unpack_base
      # The base's --report fails on a helpers.txt the rules no longer
      # match, after writing the list; only a missing list is an error.
      IO_CENSUS_ROOT="$base_tree" IO_CENSUS_BASE_RUN=1 bash "$HERE/check_io_census.sh" --report "$base_tree/.census-report" \
        >"$base_tree/.census-stderr" 2>&1 || true
      if [[ ! -f "$base_tree/.census-report" ]]; then
        echo "IO census: the census could not list $growth_ref's functions, so the growth above is not named per function:"
        awk 'NF { print "    " $0 }' "$base_tree/.census-stderr"
      else
        rose="$(awk '
          function kind(k) { return k == "helper?" ? "helper" : k }
          FNR == 1 { part++ }
          part == 1 { if (NF == 2) want[$1 " " $2] = 1; next }
          part == 2 { if (NF == 4) was[$1 " " $2 " " kind($3)] += $4; next }
          NF == 4 { now[$1 " " $2 " " kind($3)] += $4 }
          END {
            for (r in now) {
              split(r, p, " ")
              if (!((p[1] " " p[3]) in want)) continue
              b = (r in was) ? was[r] : 0
              if (now[r] > b) print "    " p[1], p[2], p[3], "(" b " in the base, " now[r] " now)"
            }
          }' <(printf '%s\n' "$grown_keys") "$base_tree/.census-report" <(per_fn_rows) | sort)"
        if [[ -n "$rose" ]]; then
          echo "IO census: the fns whose count rose against $growth_ref, in the totals that grew (a renamed or moved fn shows here too):"
          printf '%s\n' "$rose"
        fi
      fi
    fi
    # Crates whose totals fell (against the base's baseline, or below this
    # baseline): a counted call may have gone through a shape the census does
    # not see (f::<T>(), a fn pointer, a renamed import), so the fns this
    # change edited there are named for review below.
    fell="$(awk '$1 == "shrunk" || $1 == "stale" { print $2 }' <<<"$base_diff
$report" | sort -u)"
    # The scope and the rules decide what counts, so a change to them against
    # the base is shown for review (CODEOWNERS covers these files, but an
    # admin merge bypasses it).
    scope_changes="$(git -c core.quotepath=false diff --no-color --no-ext-diff --no-textconv --name-status "$growth_ref" -- \
        "$SHELL_OWN" "$ADAPTER_USERS" scripts/io-census/rules scripts/io-census/utils scripts/io-census/sgconfig.yml scripts/check_io_census.sh \
      | awk '{ print "    " $0 }')" || stop "git diff against $growth_ref failed."
    if [[ -n "$scope_changes" ]]; then
      echo "IO census: notice — this change edits the census scope or rules against $growth_ref; check it does not hide IO:"
      printf '%s\n' "$scope_changes"
      git -c core.quotepath=false diff -U0 --no-color --no-ext-diff --no-textconv --src-prefix=a/ --dst-prefix=b/ "$growth_ref" -- "$SHELL_OWN" \
        | awk '/^[-+][^-+#]/ { print "    shell-own path " (substr($0, 1, 1) == "+" ? "added: " : "removed: ") substr($0, 2) }'
    fi
    # A new adapter crate leaves the census by its folder name alone, so its
    # arrival is shown for review.
    new_adapters="$(awk 'FNR == NR { had[$0] = 1; next } NF && !($0 in had) { print "    " $0 }' \
      <(git ls-tree -d --name-only "$growth_ref" crates/ 2>/dev/null || true) \
      <(for d in crates/signex-io-*/; do [[ -d "$d" ]] && printf '%s\n' "${d%/}"; done))"
    if [[ -n "$new_adapters" ]]; then
      echo "IO census: notice — new signex-io-* crates against $growth_ref, out of the census; check each is an adapter or a shared IO building block (ADR-0006):"
      printf '%s\n' "$new_adapters"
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
    # The edit rule, from the diff. Rows: `A\t<file>\t<line>\t<hunk>\t<text>`
    # per added line, `R\t<old file>\t<old line>\t<file>\t<line>\t<hunk>\t<text>`
    # per removed line (<file>:<line> is its place in the new file). The
    # prefixes, colour, external diff and textconv are pinned, so a user's git
    # config (diff.noprefix, diff.external, color.ui) cannot change what is
    # parsed. Only Rust files are read, and `---`/`+++` are file headers only
    # between `diff --git` and the first hunk (a removed `-- x` line reads
    # `--- x`, an added `++ x` line `+++ x`).
    changed="$(git -c core.quotepath=false diff -U0 --no-renames --no-color --no-ext-diff --no-textconv \
        --src-prefix=a/ --dst-prefix=b/ "$growth_ref" -- ':(glob)crates/**/*.rs' \
      | awk -v OFS='\t' '
        substr($0, 1, 11) == "diff --git " { head = 1; next }
        head && substr($0, 1, 4) == "--- " { o = substr($0, 7); next }
        head && substr($0, 1, 4) == "+++ " { f = substr($0, 7); next }
        head && substr($0, 1, 2) != "@@" { next }
        substr($0, 1, 2) == "@@" { head = 0; hunk++; split($0, h, " "); split(h[2], d, ","); old = substr(d[1], 2) + 0; split(h[3], a, ","); cur = substr(a[1], 2) + 0; next }
        substr($0, 1, 1) == "+" { print "A", f, cur, hunk, substr($0, 2); cur++; next }
        substr($0, 1, 1) == "-" { print "R", o, old, f, cur, hunk, substr($0, 2); old++; next }
      ')" || stop "git diff against $growth_ref failed."
    if [[ -n "$changed" ]]; then
      # Certain hits: an added line the rule watches (`watched_rows`: a
      # certain hit's whole call, closure and async-block bodies left out, the
      # start line only for a thread call) fails, unless the line is a move:
      # it pairs 1:1, on text with only leading and trailing whitespace
      # ignored (an indentation change), with a removed line the rule watched
      # in the base. Guessed hits (helper?) are only counted, not watched: a
      # text census cannot tell a shared name's IO calls from its other ones
      # (io-census.md, "Guessed tier"; #3484 renames the other fns).
      # The base's watched lines come from the base run above (`--base-run`).
      watched="$(watched_rows)"
      edited="$(awk -F'\t' -v OFS='\t' '
        function trim(s) { gsub(/^[ \t]+|[ \t]+$/, "", s); return s }
        # text <first field>: the line text, tabs inside it kept.
        function text(first,   i, t) { t = $first; for (i = first + 1; i <= NF; i++) t = t "\t" $i; return t }
        FNR == 1 { part++ }
        # Watched lines now and in the base: `<file> <line> <kind> <name>`.
        part == 1 { if (NF && !(($1 "\t" $2) in nowc)) nowc[$1 "\t" $2] = $3; next }
        part == 2 { if (NF) was[$1 "\t" $2] = 1; next }
        $1 == "R" { if (($2 "\t" $3) in was) free[trim(text(7))]++; next }
        $1 == "A" && (($2 "\t" $3) in nowc) { na++; af[na] = $2; al[na] = $3; ak[na] = nowc[$2 "\t" $3]; at[na] = trim(text(5)) }
        END {
          for (i = 1; i <= na; i++) {
            if (free[at[i]] > 0) { free[at[i]]--; continue }
            print "    " af[i] ":" al[i] "  " ak[i]
          }
        }' <(printf '\n%s\n' "$watched") <(printf '\n%s\n' "$base_hits") <(printf '%s\n' "$changed") | sort -u)"
      if [[ -n "$edited" ]]; then
        fail "this change adds or edits IO lines; an edited site moves behind a port (ADR-0006, no override):"
        printf '%s\n' "$edited"
      fi
      # Review notice: in a crate whose totals fell, the fns this change
      # edited, where a counted call may have left through an uncounted shape.
      if [[ -n "$fell" ]]; then
        review="$(awk -F'\t' '
          FNR == 1 { part++ }
          part == 1 { if (NF) want[$1] = 1; next }
          part == 2 { if (NF && $5 != "census-test-item" && $5 != "census-pub") { n[$1]++; fs[$1, n[$1]] = $2 + 0; fe[$1, n[$1]] = $3 + 0; nm = $4; sub(/ .*/, "", nm); fname[$1, n[$1]] = nm } next }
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
