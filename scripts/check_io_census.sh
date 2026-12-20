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
# another fn is a `helper` hit. The calls are resolved by type, not by name
# (#3484): the io_call_sites lint (tools/dylint/signex_arch) reports each
# call with its callee's place, scripts/io-census/collect_facts.sh collects
# its facts per OS, and IO_CENSUS_FACTS names the merged file. A trait method
# call counts when it statically lands on an IO impl; a `dyn` or generic call
# is a port call and counts only when the trait method's own default body is
# IO, never by its impls (ADR-0006). Missing facts, or facts of another tree,
# stop the census; it never falls back to names. A pure `impl Signex`
# forwarder is transparent (#4050): its calls count as calls of its IO fn.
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
#     whose count rose against <ref> are named). When this change edits
#     shell-own.txt, both move by the scope delta: <ref>'s tree counted with
#     this change's list (IO_CENSUS_SHELL_OWN below) less with its own, per
#     total; a rise raises the line and the cap, a fall lowers the cap
#     (#3999). And a hit on a line this
#     change added or modified (ADR-0006: an edited IO site moves behind a
#     port). An added line is a move, not an edit, only when it pairs 1:1
#     (same text, only indentation and trailing whitespace ignored, the
#     removed text's words `self`/`Self` also read as `app`/`Signex` outside
#     literals and comments) with a removed line that held a hit in <ref>
#     (this census run on <ref>'s tree, with <ref>'s facts in
#     IO_CENSUS_BASE_FACTS, which --no-growth needs), or when its run of up
#     to 4 lines pairs so with a run of up to 4 removed lines, whitespace
#     dropped where it parts no two word characters and no two operator
#     characters, and trailing commas ignored where they change no tokens
#     (never before `)` in a group holding `<` or `|`; a `)` closing a
#     group opened before the run keeps its comma) (rustfmt joining or
#     splitting a moved statement); a line inside a multi-line string pairs
#     only as the same bytes, one inside a block comment only up to
#     indentation, and neither joins a run; a line moved and changed
#     otherwise is an edit.
#     The one other added line that is no edit is an `impl Signex` forwarder
#     (#3969): `name(self, ..)` as the whole body of the method `name`,
#     calling the free fn `name` of its file whose watched lines all paired,
#     one at least as a move from the base's method `name` of that file
#     (and all of them, when the base had that free fn). A line or run in
#     such a forwarded free fn `name` (the outermost fn holding it) pairs
#     with that method's line or run before any other. A hit covers its
#     call's every line except the inner lines of closure and async-block
#     bodies (a thread call: its start line only).
#     When a crate's totals fall, the fns this change edited there are
#     printed as a review notice, since a counted call may have left through
#     an uncounted shape (a notice: a total cannot say which call left);
#   - any `ast-grep-ignore` comment other than `ast-grep-ignore: <id>, ..`
#     naming no `io-` or `census-` rule (ast-grep honours many spellings).
# A total below its line, or a line with no hit left, is a notice, not a
# failure: two queued changes that each lower one total would otherwise eject
# each other (lower it with --generate, now or in a later change). With
# `--no-growth`, changes to shell-own.txt, the rule files, the lint and its
# config against <ref> are printed as a notice for review; each path that
# joins shell-own.txt is printed with the IO it takes out of the count, of
# <ref> and of this change (sites and counts, and the calls into it from
# elsewhere); the facts of both sides need the names under both lists.
# There is no override. `--generate` rewrites the baseline and refuses to add a
# line or raise a total, so it only shrinks it; it needs the facts of every
# run (each OS, the cell worker).
# `--report [file]` prints each hit's crate, file, enclosing fn and kind
# (`<crate> <path>::<fn> <kind> <count>`, `<top>` outside any fn): not gated,
# not committed, the tool for picking the next site to port.
#
# Scope: crates/*/src. Test code is left out by module, never by file name:
# items under a test attribute (scripts/io-census/utils/in-test.yml), the file
# of an outline module under one (`#[cfg(test)] mod x;`, `#[path]` followed),
# and every module declared in such a file, to a fixed point. The shell-own
# paths in scripts/io-census/shell-own.txt are left out too, and so are the
# adapter and io-block crates dylint.toml declares under [signex_arch.roles]
# `adapter` and `io-block` (hits, fns, calls; exact crate names, never a name
# pattern), where ADR-0006 puts core-scope IO; instead only the configurator
# files listed in scripts/io-census/adapter-users.txt may name an adapter, and
# only an adapter crate an io-block crate (a dependency edge, found by its
# resolved path, and the crate name as a token; see "adapter edges" below).
# io-launch (OS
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
# Blind spots of the callers (documented limits): the lint sees calls, method
# calls and fn items used as values; an operator, a Drop or a call made in
# code no linted OS compiles is not counted, and a `dyn` or generic call
# whose impl does IO is not counted at the caller (a port call by rule). A helper
# call under a statement-level `#[cfg(test)]` inside a production fn counts
# (a safe over-count: test calls are left out by test item ranges, and a
# statement is no item). In --report, two fns with one name in one file
# share a key. The edit rule compares lines, so it cannot tell a reformat
# inside a literal or a comment from a change, and a moved line whose text
# changed beyond the rules above counts as edited; so renaming an IO
# function or moving it to another module (`a::save(` to `b::save(`) fails
# on each call line.
#
# Usage: IO_CENSUS_FACTS=<facts> scripts/check_io_census.sh  # check
#        scripts/check_io_census.sh --no-growth <ref>  # check, and the <ref> rules above (CI; IO_CENSUS_BASE_FACTS)
#        scripts/check_io_census.sh --generate         # shrink the baseline to the tree
#        scripts/check_io_census.sh --report [file]    # per-function list, not gated
#        scripts/check_io_census.sh --hits             # print `<file>\t<line>\t<kind>\t<end line>` per direct hit
#        scripts/check_io_census.sh --hits-all         # print the lines the edit rule watches (also in --base-run)
#        scripts/check_io_census.sh --sites            # print `S\t<file>\t<line>\t<kind>\t<fn>` per counted hit
#        scripts/check_io_census.sh --base-run         # the --no-growth base run: `T <crate> <kind> <count>` per total
#                                                      # found (the cap) and `W\t<watched row>` (as --hits-all)
#        scripts/check_io_census.sh --io-names         # the IO function names the lint reports calls of
#        scripts/check_io_census.sh --tree-key         # the key the lint facts must carry
#        scripts/check_io_census.sh --crate-keys       # a key per crates/ folder and @global (collect_facts.sh --reuse)
# IO_CENSUS_REQUIRED_RUNS: the runs --no-growth needs (default: all four).
# IO_CENSUS_SHELL_OWN=<file>: read the shell-own list from <file> (another
# tree's) instead; a path it lists that this tree lacks is no error. The
# --no-growth base run and the base's facts (--io-names) use the head's list.
# --hits, --io-names and --tree-key need no facts.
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
    --sites) mode=sites ;;
    --io-names) mode=io-names ;;
    --tree-key) mode=tree-key ;;
    --crate-keys) mode=crate-keys ;;
    --unpack-tree)
      [[ -n "${2:-}" && -n "${3:-}" ]] || stop "--unpack-tree needs a git ref and a folder."
      mode=unpack-tree; unpack_ref="$2"; unpack_dir="$3"; shift 2 ;;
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

# --io-names prints only the names on stdout; its messages go to stderr.
if [[ "$mode" == io-names ]]; then exec 3>&1 1>&2; fi

HERE="$(cd "$(dirname "$0")" && pwd)"
CONFIG="$HERE/io-census/sgconfig.yml"
ROOT="${IO_CENSUS_ROOT:-$(cd "$HERE/.." && pwd)}"
BASELINE="scripts/io-census-baseline.txt"
SHELL_OWN="scripts/io-census/shell-own.txt"
LAUNCH_ADAPTER="crates/signex-app/src/io_ports/native.rs"
export LC_ALL=C

# The facts files may be named relative to the caller's folder.
for var in IO_CENSUS_FACTS IO_CENSUS_BASE_FACTS IO_CENSUS_SHELL_OWN; do
  if [[ -n "${!var:-}" && "${!var}" != /* && ! "${!var}" =~ ^[A-Za-z]: ]]; then
    printf -v "$var" '%s' "$PWD/${!var}"
  fi
done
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
AST_GREP_VERSION=0.51.3
if [[ -z "${IO_CENSUS_BASE_RUN:-}" ]]; then
  have_version="$(ast-grep --version 2>/dev/null | awk '{ print $2 }')"
  [[ "$have_version" == "$AST_GREP_VERSION" ]] \
    || echo "IO census: warning — ast-grep ${have_version:-unknown} here, CI pins $AST_GREP_VERSION; counts may differ." >&2
fi
compgen -G "crates/*/src" >/dev/null || stop "no crates/*/src under $ROOT."

# The files the lint facts depend on besides the census's own: the
# manifests and lockfiles (features, dependencies), the lint's config and
# the lint. The --no-growth base run unpacks the same ones (unpack_base).
FACT_INPUTS=(Cargo.toml Cargo.lock dylint.toml tools/dylint)
# crate_files: every file under crates/ a crate's build can read: the files
# the repository tracks there (in a checkout; an unpacked tree holds tracked
# files only), build output left out.
crate_files() {
  if git rev-parse --is-inside-work-tree >/dev/null 2>&1 && [[ -z "$(git rev-parse --show-prefix 2>/dev/null)" ]]; then
    git -c core.quotepath=false ls-files -co --exclude-standard -- crates | while IFS= read -r f; do [[ -f "$f" ]] && printf '%s\n' "$f"; done
  else
    find crates -name target -prune -o -type f -print
  fi
}
# rerun_inputs: files outside crates/ that a crates/*/build.rs names in a
# literal `rerun-if-changed=` line (a generated cfg or resource input; the
# ones inside the crate are crate files already).
# rerun_paths_of <crates/d>: those paths for one crate, whether they exist
# here or not; rerun_inputs_of keeps the ones that do.
rerun_paths_of() {
  local b="$1/build.rs"
  [[ -f "$b" ]] || return 0
  tr -d '\r' < "$b" | awk -v d="$1" '
    function norm(p,   n, a, i, m, o, out) {
      n = split(p, a, "/"); m = 0
      for (i = 1; i <= n; i++) { if (a[i] == "" || a[i] == ".") continue; if (a[i] == "..") { if (m > 0) m--; continue } o[++m] = a[i] }
      out = ""; for (i = 1; i <= m; i++) out = out (i > 1 ? "/" : "") o[i]; return out
    }
    { while (match($0, /rerun-if-changed=[^"{}]+"/)) { print norm(d "/" substr($0, RSTART + 17, RLENGTH - 18)); $0 = substr($0, RSTART + RLENGTH) } }' \
    | awk 'index($0, "crates/") != 1' | sort -u
}
rerun_inputs_of() {
  rerun_paths_of "$1" | while IFS= read -r f; do [[ -f "$f" ]] && printf '%s\n' "$f"; done
  return 0
}
rerun_inputs() {
  local d
  for d in crates/*/; do rerun_inputs_of "${d%/}"; done | sort -u
}
# --unpack-tree <ref> <dir>: the files of <ref> the census and its keys read
# (crates, scripts, FACT_INPUTS, the build-script inputs outside crates/)
# into <dir>. The --no-growth base run, verify_facts.sh and the controls use
# it, so all of them key the same files.
unpack_tree() {
  local ref="$1" dir="$2" paths=(crates scripts) p extra=()
  # Also what only the @global crate key reads, so an unpacked tree gives the
  # same --crate-keys as its checkout, not only the same --tree-key.
  for p in "${FACT_INPUTS[@]}" vendor rust-toolchain.toml .cargo/config.toml; do
    git cat-file -e "$ref:$p" 2>/dev/null && paths+=("$p")
  done
  git archive "$ref" -- "${paths[@]}" | tar -x -C "$dir" || return 1
  while IFS= read -r p; do
    [[ -n "$p" ]] && git cat-file -e "$ref:$p" 2>/dev/null && extra+=("$p")
  done < <(cd "$dir" && for d in crates/*/; do rerun_paths_of "${d%/}"; done | sort -u)
  if (( ${#extra[@]} )); then git archive "$ref" -- "${extra[@]}" | tar -x -C "$dir" || return 1; fi
  return 0
}
if [[ "$mode" == unpack-tree ]]; then
  [[ -d "$unpack_dir" ]] || stop "--unpack-tree: $unpack_dir is no folder."
  unpack_tree "$unpack_ref" "$unpack_dir" || stop "--unpack-tree: could not unpack $unpack_ref."
  verdict=ok
  exit 0
fi
# tree_key: one hash of the path and content of every crate file, every
# build-script input outside crates/, and FACT_INPUTS (build output under
# tools/dylint left out): the tree the lint facts must come from. git
# hash-object applies the checkout's line-ending filter, so a Windows
# checkout gets the same key as Linux.
tree_key() {
  local list p inputs=()
  for p in "${FACT_INPUTS[@]}"; do [[ -e "$p" ]] && inputs+=("$p"); done
  list="$({ crate_files; rerun_inputs
    if (( ${#inputs[@]} )); then find "${inputs[@]}" -name target -prune -o -type f -print; fi; } | sort -u)"
  [[ -n "$list" ]] || { echo none; return 0; }
  # Paths as arguments: --stdin-paths reads them from the repository top,
  # not from a subfolder such as a base tree unpacked inside a checkout.
  paste <(printf '%s\n' "$list") <(printf '%s\n' "$list" | tr '\n' '\0' | xargs -0 git hash-object -- | tr -d '\r') \
    | git hash-object --stdin | tr -d '\r'
}
if [[ "$mode" == tree-key ]]; then
  tree_key
  verdict=ok
  exit 0
fi
# --crate-keys: `<folder>\t<key>` per crates/ folder (every crate file, and
# the files outside crates/ its build.rs names), and `@global\t<key>` over
# everything else the facts depend on: FACT_INPUTS, vendor/, the census's
# rules and this script, the root .cargo/config.toml and rust-toolchain.toml.
# collect_facts.sh --reuse relints the crates whose key moved (and their
# dependents) and keeps the rest only while @global is unchanged.
if [[ "$mode" == crate-keys ]]; then
  inputs=()
  for p in "${FACT_INPUTS[@]}" vendor scripts/io-census scripts/check_io_census.sh .cargo/config.toml rust-toolchain.toml; do [[ -e "$p" ]] && inputs+=("$p"); done
  list="$({ crate_files
    if (( ${#inputs[@]} )); then find "${inputs[@]}" -name target -prune -o -type f -print; fi; } | sort -u)"
  rows="$(paste <(printf '%s\n' "$list") <(printf '%s\n' "$list" | tr '\n' '\0' | xargs -0 git hash-object -- | tr -d '\r'))"
  for d in crates/*/; do
    d="${d%/}"
    # The crate's own files, and the outside files its build.rs reads.
    extra="$(rerun_inputs_of "$d")"
    printf '%s\t%s\n' "${d#crates/}" "$( { awk -F'\t' -v p="$d/" 'index($1, p) == 1' <<<"$rows"
      if [[ -n "$extra" ]]; then paste <(printf '%s\n' "$extra") <(printf '%s\n' "$extra" | tr '\n' '\0' | xargs -0 git hash-object -- | tr -d '\r'); fi; } \
      | git hash-object --stdin | tr -d '\r')"
  done
  printf '@global\t%s\n' "$(awk -F'\t' 'index($1, "crates/") != 1' <<<"$rows" | git hash-object --stdin | tr -d '\r')"
  verdict=ok
  exit 0
fi
[[ -f "$SHELL_OWN" ]] || stop "no $SHELL_OWN under $ROOT."
own_list="${IO_CENSUS_SHELL_OWN:-$PWD/$SHELL_OWN}"
[[ -f "$own_list" ]] || stop "IO_CENSUS_SHELL_OWN=$own_list is not a file."

# ---- shell-own paths: `<path>` lines, each group under a what/evidence/principle block.
shell_own="$(tr -d '\r' < "$own_list" | awk -v file="$SHELL_OWN" '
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
    # Another tree's list may name paths this tree lacks.
    PATH) [[ -e "$rest" || -n "${IO_CENSUS_SHELL_OWN:-}" ]] || fail "$SHELL_OWN lists $rest, which does not exist; delete the line." ;;
  esac
done <<<"$shell_own"
own_paths="$(awk -F'\t' '$1 == "PATH" { print $2 }' <<<"$shell_own")"

# ---- adapter and io-block crates (ADR-0006, signex-io-*): exactly the crates
# dylint.toml declares under [signex_arch.roles] `adapter` and `io-block` (an
# IO-class building block adapters share; decided 2026-12-16, Hakan), by crate
# name; never a name pattern, so a crate that is not declared is counted
# whatever it is called.
# declared_role <dylint.toml> <role>: the crate-name entries of <role>, one per
# line (a module path entry names no crate; a `*` entry is printed for the
# check).
declared_role() {
  [[ -f "$1" ]] || return 0
  tr -d '\r' < "$1" | awk -v want="$2" '
    /^[[:space:]]*\[/ { s = $0; gsub(/[[:space:]]/, "", s); sub(/#.*/, "", s); sec = (s == "[signex_arch.roles]"); inlist = 0; next }
    sec && !inlist {
      k = $0; sub(/#.*/, "", k)
      if (k !~ /=/) next
      sub(/^[[:space:]]*/, "", k); sub(/[[:space:]]*=.*/, "", k)
      if (k != want) next
      inlist = 1; sub(/^[^=]*=/, "")
    }
    inlist {
      line = $0; sub(/#.*/, "", line)
      while (match(line, /"[^"]*"/)) { v = substr(line, RSTART + 1, RLENGTH - 2); if (index(v, "::") == 0) print v; line = substr(line, RSTART + RLENGTH) }
      if ($0 ~ /\]/) inlist = 0
    }'
}
# crate_names: `<folder>\t<crate name>` per crates/ folder, the crate name
# being its package name with `-` read as `_` (as cargo does), else the
# folder name.
crate_names() {
  local d n toml
  for d in crates/*/; do
    d="${d%/}"; d="${d#crates/}"; toml="crates/$d/Cargo.toml"; n=""
    [[ -f "$toml" ]] && n="$(tr -d '\r' < "$toml" | awk '/^[[:space:]]*\[/ { p = ($0 ~ /^[[:space:]]*\[package\][[:space:]]*$/); next } p && /^[[:space:]]*name[[:space:]]*=/ { v = $0; sub(/^[^"]*"/, "", v); sub(/".*/, "", v); print v; exit }')"
    n="${n:-$d}"
    printf '%s\t%s\n' "$d" "${n//-/_}"
  done
  return 0
}
# adapter_folders <adapter crate names>: the crates/ folders of those crates.
adapter_folders() {
  crate_names | awk -F'\t' 'FNR == NR { if (NF) want[$0] = 1; next } ($2 in want) { print $1 }' <(printf '%s\n' "$1") -
}
# declared_out <dylint.toml>: the adapter and io-block entries, the crates out
# of the census.
declared_out() { declared_role "$1" adapter; declared_role "$1" io-block; }
ARCH_CONFIG="dylint.toml"
adapter_crates=""
io_block_crates=""
for role in adapter io-block; do
  names="$(declared_role "$ARCH_CONFIG" "$role")"
  if grep -qF '*' <<<"$names"; then
    fail "$ARCH_CONFIG declares an $role by a pattern; name each $role crate: $(grep -F '*' <<<"$names" | tr '\n' ' ')"
    names="$(grep -vF '*' <<<"$names" || true)"
  fi
  # A declared name that matches no crate fails: a typo or a stale entry would
  # exempt a crate created later under that name without review.
  unmatched="$(awk -F'\t' 'FNR == NR { if (NF) have[$2] = 1; next } NF && !($0 in have)' <(crate_names) <(printf '%s\n' "$names"))"
  [[ -z "$unmatched" ]] || fail "$ARCH_CONFIG declares $role crates that do not exist under crates/; delete or correct them: $(tr '\n' ' ' <<<"$unmatched")"
  if [[ "$role" == adapter ]]; then adapter_crates="$names"; else io_block_crates="$names"; fi
done
adapters="$(adapter_folders "$adapter_crates")"
io_blocks="$(adapter_folders "$io_block_crates")"
# The folders as one awk `-v` string each; `split` makes the set. The census
# leaves out both kinds (out_list); the edge checks below tell them apart.
adapter_list="$(tr '\n' ' ' <<<"$adapters")"
io_block_list="$(tr '\n' ' ' <<<"$io_blocks")"
out_list="$adapter_list $io_block_list"
# Both kinds as lines: the crate names and the folders out of the census.
out_crates="$(printf '%s\n%s\n' "$adapter_crates" "$io_block_crates" | grep -v '^$' || true)"
out_folders="$(printf '%s\n%s\n' "$adapters" "$io_blocks" | grep -v '^$' || true)"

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
# `#[cfg(test)] mod x;` names (x.rs, x/mod.rs and everything under x/); the
# program is shared with scripts/check_ambient_origin.sh. A file's name alone
# (`tests_util.rs`) marks nothing.
testmods="$(jq -n "$(<"$HERE/io-census/test-mods.jq")" <<<"$scan")" || stop "jq could not read the scan."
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
# The declared adapter and io-block crates are where ADR-0006 puts core-scope
# IO: out of the census (their hits, fns and calls); the adapter-edge check
# below keeps other crates from depending on them (io-launch there still
# counts).
hits="$(awk -F'\t' -v adapters="$out_list" '
  BEGIN { n = split(adapters, a, " "); for (i = 1; i <= n; i++) adapter[a[i]] = 1 }
  { split($1, p, "/") }
  $3 == "launch" || !(p[2] in adapter)' <<<"$hits")"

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
# module's file nor in a declared adapter or io-block crate, and with `code`
# also not under a shell-own path.
scope_keys="$(jq -r '"T\t" + keys[]' <<<"$testmods"; jq -r '"O\t" + keys[]' <<<"$own")"
in_scope() {
  awk -F'\t' -v OFS='\t' -v want="$1" -v adapters="$out_list" '
    BEGIN { n = split(adapters, a, " "); for (i = 1; i <= n; i++) adapter[a[i]] = 1 }
    function in_adapter(f,   p) { split(f, p, "/"); return p[1] == "crates" && (p[2] in adapter) }
    function covered(f, tag,   p, n, part, i, acc) {
      p = f; if (tag == "T") sub(/\.rs$/, "", p)
      if ((tag SUBSEP p) in key) return 1
      n = split(f, part, "/"); acc = ""
      for (i = 1; i < n; i++) { acc = (i == 1 ? part[1] : acc "/" part[i]); if ((tag SUBSEP acc) in key) return 1 }
      return 0
    }
    FNR == NR { if (NF == 2) key[$1, $2] = 1; next }
    NF {
      if (!($1 in keep)) keep[$1] = !covered($1, "T") && !in_adapter($1) && (want != "code" || !covered($1, "O"))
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
# toml_deps <Cargo.toml> <crate|@>: `<crate>\t<key>\t<package>\t<path>\t<ws>\t<dep|build|dev>`
# per dependency under [dependencies], [build-dependencies],
# [dev-dependencies] and their [target.*.] forms (`dev` is exempt only on a
# non-adapter's edge into an adapter), or with `@` under the root's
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
      k = (s ~ /build-dependencies/) ? "build" : (s ~ /dev-dependencies/) ? "dev" : "dep"
      if (c == "@") { if (s == "[workspace.dependencies]") sec = "deps"; else if (s ~ /^\[workspace\.dependencies\.[^].]+\]$/) sec = "table" }
      else if (s ~ /^\[(target\..*\.)?(build-|dev-)?dependencies\]$/) sec = "deps"
      else if (s ~ /^\[(target\..*\.)?(build-|dev-)?dependencies\.[^].]+\]$/) sec = "table"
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
# `<crate>\t<target folder>\t<dep|build|dev>\t<key>\t<package name>` per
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
# name an adapter crate; GUI and CLI adapter code never do). The declared
# adapter crates (dylint.toml) are out of the census, so these checks keep
# their IO from being called around a port:
#   - adapter-users.txt lists the configurator files (paths); a crate may
#     depend on an adapter crate (normal or build dependency, found by the
#     dependency's resolved path) only when a listed file is in it. An adapter
#     crate never depends on another adapter crate, by any kind of dependency
#     (dev included), listed file or not: code two adapters share lives in an
#     io-block crate (decided 2026-12-16, Hakan);
#   - only an adapter crate depends on an io-block crate, by any kind of
#     dependency (dev included; no exemption was decided); a configurator
#     does not, nor does another io-block crate, and a listed file inside an
#     io-block crate makes it no configurator;
#   - an adapter or io-block dependency keeps its package name as its key (no
#     rename), so the name check below sees its uses;
#   - an adapter crate's name in production code of crates/*/src outside
#     the adapter and io-block crates appears only in a listed file, an
#     io-block crate's name nowhere there, both read as syntax (comments,
#     strings and test code left out), and no file re-exports one (`pub use`
#     or `pub extern crate`), an adapter crate re-exporting an io-block crate
#     included; the statement must name the crate, so a re-export through a
#     local alias or module path is not caught (see io-census.md). Inside an adapter crate a restricted visibility
#     (`pub(crate)`, `pub(super)`, `pub(in ..)`) is no re-export of an
#     io-block crate: the item cannot leave the adapter. Elsewhere any
#     visibility counts, since a listed file's `pub(crate)` alias would hand
#     an adapter to the crate's unlisted files.
ADAPTER_USERS="scripts/io-census/adapter-users.txt"
adapter_users=""
[[ -f "$ADAPTER_USERS" ]] && adapter_users="$(tr -d '\r' < "$ADAPTER_USERS" | grep -vE '^[[:space:]]*(#|$)' | awk '{ print $1 }' || true)"
while IFS= read -r p; do
  [[ -z "$p" || -f "$p" ]] || fail "$ADAPTER_USERS lists $p, which is not a file; delete the line."
done <<<"$adapter_users"
adapter_problems="$(awk -F'\t' -v adapters="$adapter_list" -v blocks="$io_block_list" '
  BEGIN {
    n = split(adapters, a, " "); for (i = 1; i <= n; i++) adapter[a[i]] = 1
    n = split(blocks, b, " "); for (i = 1; i <= n; i++) block[b[i]] = 1
  }
  FNR == 1 { part++ }
  # A listed file inside an io-block crate makes it no configurator.
  part == 1 { if (NF) { split($1, p, "/"); if (p[1] == "crates" && p[2] != "" && !(p[2] in block)) ok[p[2]] = 1 } next }
  NF == 5 { edge = "    " $1 " -> " $2 (($3 != "dep") ? " (" $3 ")" : "") }
  NF == 5 && ($2 in adapter) && ($1 in adapter) { print edge ": an adapter on another adapter; move the shared code into an io-block crate" }
  NF == 5 && ($2 in adapter) && !($1 in adapter) && $3 != "dev" {
    if (!($1 in ok)) print edge ": no file of " $1 " is listed"
    else if ($4 != $5) print "    " $1 " -> " $2 ": renamed to `" $4 "`; keep the package name as the key"
  }
  NF == 5 && ($2 in block) {
    if (!($1 in adapter)) print edge ": only an adapter crate depends on an io-block crate"
    else if ($4 != $5) print "    " $1 " -> " $2 ": renamed to `" $4 "`; keep the package name as the key"
  }' <(printf '%s\n' "$adapter_users") <(printf '%s\n' "$crate_deps") | sort -u)"
if [[ -n "$adapter_problems" ]]; then
  fail "an adapter crate is reached outside the configurators listed in $ADAPTER_USERS, or an io-block crate outside the adapter crates (ADR-0006); reach the IO through its port:"
  printf '%s\n' "$adapter_problems"
fi
# Names of an adapter crate in production code, read as syntax (so comments
# and strings never count): an identifier that is a declared adapter crate
# name and not the last segment of a path after another segment (a crate
# path, `::`-rooted or not, `use`, `extern crate`, `use .. as`), and a
# `pub use` of one. Test modules, test items and the adapter and io-block
# crates are left out, as for the census. No declared crate, nothing to name.
bad_names="$(printf '%s\n%s\n' "$adapter_crates" "$io_block_crates" | grep -vE '^[A-Za-z_][A-Za-z0-9_]*$' | grep -v '^$' || true)"
[[ -z "$bad_names" ]] || fail "$ARCH_CONFIG declares an adapter or io-block that is no crate name: $(tr '\n' ' ' <<<"$bad_names")"
name_re="$(grep -E '^[A-Za-z_][A-Za-z0-9_]*$' <<<"$adapter_crates" | paste -sd '|' - || true)"
block_re="$(grep -E '^[A-Za-z_][A-Za-z0-9_]*$' <<<"$io_block_crates" | paste -sd '|' - || true)"
# reexport_rule <names regex> [visibility regex]: the ast-grep rule for a
# `pub use` or `pub extern crate` of one of those crates, with a visibility
# matching the regex (any visibility when it is absent).
reexport_rule() {
  printf '%s\n' 'id: census-adapter-reexport
language: rust
severity: info
message: reexport
rule:
  any: [{kind: use_declaration}, {kind: extern_crate_declaration}]
  all:
    - has: {kind: visibility_modifier, regex: "'"${2:-.}"'"}
    - has: {kind: identifier, regex: "^(r#)?('"$1"')$", stopBy: end}'
}
# adapter_name_hits <names regex> <files allowed to name them>: the places
# outside those files that name one, or re-export one anywhere.
adapter_name_hits() {
  local name_re="$1" allowed="$2"
  gh_scan '
id: census-adapter-name
language: rust
severity: info
message: name
rule:
  kind: identifier
  regex: "^(r#)?('"$name_re"')$"
  not: {inside: {kind: scoped_identifier, field: name, has: {field: path, regex: "."}}}
---
'"$(reexport_rule "$name_re")" | in_scope test | awk -F'\t' -v OFS='\t' '
  FNR == 1 { part++ }
  part == 1 { if (NF) { nt[$1]++; ts[$1, nt[$1]] = $2 + 0; te[$1, nt[$1]] = $3 + 0 } next }
  part == 2 { if (NF) ok[$1] = 1; next }
  NF {
    for (i = 1; i <= nt[$1]; i++) if (ts[$1, i] <= $2 + 0 && $2 + 0 <= te[$1, i]) next
    # A configurator names its adapters; re-exporting one would hand the
    # adapter to code that is not listed, so a `pub use` fails everywhere.
    if ($4 == "reexport") print "    " $1 ":" $2 "  pub use"
    else if (!($1 in ok)) print "    " $1 ":" $2
  }' <(printf '\n%s\n' "$test_items") <(printf '\n%s\n' "$allowed") - | sort -u
}
adapter_names=""
if [[ -n "$name_re" ]]; then
  adapter_names="$(adapter_name_hits "$name_re" "$adapter_users")" || stop "ast-grep could not list the adapter names."
fi
# An io-block crate is named only inside the adapter crates, which in_scope
# leaves out, so no listed file may name one either.
block_names=""
if [[ -n "$block_re" ]]; then
  block_names="$(adapter_name_hits "$block_re" "")" || stop "ast-grep could not list the io-block names."
  # Inside the adapter crates too: an adapter that re-exports an io-block
  # crate would hand it to its configurators (`adapter::io_block::..`).
  block_reexports="$(gh_scan "$(reexport_rule "$block_re" '^pub$')" | awk -F'\t' -v adapters="$adapter_list" '
    BEGIN { n = split(adapters, a, " "); for (i = 1; i <= n; i++) adapter[a[i]] = 1 }
    { split($1, p, "/") }
    p[1] == "crates" && (p[2] in adapter) { print "    " $1 ":" $2 "  pub use" }')" || stop "ast-grep could not list the io-block re-exports."
  block_names="$(printf '%s\n%s\n' "$block_names" "$block_reexports" | grep -v '^$' | sort -u || true)"
fi
if [[ -n "$block_names" ]]; then
  fail "code outside the adapter crates names an io-block crate, or a file re-exports one (ADR-0006: only adapters use an io-block crate):"
  printf '%s\n' "$block_names"
fi
if [[ -n "$adapter_names" ]]; then
  fail "code outside the configurators listed in $ADAPTER_USERS names an adapter crate, or a file re-exports one (ADR-0006: GUI and CLI adapter code never do); reach the IO through its port:"
  printf '%s\n' "$adapter_names"
fi
# ---- callers of IO functions, one level (ADR-0006: the census "also counts
# the callers of IO functions, as the engine-ids allowlist counts callers").
# An IO function is a production fn whose body holds a direct hit (any kind
# but `helper`): `<file>\t<start>\t<end>\t<name>` per IO function.
iofns="$(awk -F'\t' -v OFS='\t' '
  FNR == 1 { part++ }
  part == 1 { if (NF) { nf[$1]++; fs[$1, nf[$1]] = $2 + 0; fe[$1, nf[$1]] = $3 + 0; fname[$1, nf[$1]] = $4 } next }
  NF && $3 != "helper" {
    b = ""; bs = 0
    for (i = 1; i <= nf[$1]; i++) if (fs[$1, i] <= $2 + 0 && $2 + 0 <= fe[$1, i] && fs[$1, i] >= bs) { b = i; bs = fs[$1, i] }
    if (b != "" && !(($1, b) in done)) { done[$1, b] = 1; print $1, fs[$1, b], fe[$1, b], fname[$1, b] }
  }' <(printf '%s\n' "$fns") <(printf '%s\n' "$hits") | sort)"
# The names the lint reports calls of (scripts/io-census/collect_facts.sh
# hands them to it); which call is IO is decided below, by place. Printed
# even when a check above failed: the list feeds the lint, the verdict
# belongs to the census run that reads its facts.
if [[ "$mode" == io-names ]]; then
  awk -F'\t' 'NF { print $4 }' <<<"$iofns" | sort -u >&3
  verdict=ok
  exit 0
fi

# The calls, resolved by type: the facts of the io_call_sites lint
# (tools/dylint/signex_arch), collected per OS by
# scripts/io-census/collect_facts.sh and merged. Never matched by name: no
# facts, or facts of another tree, stop the census.
FACTS="${IO_CENSUS_FACTS:-}"
[[ -n "$FACTS" ]] || stop "no lint facts. Collect them with \`bash scripts/io-census/collect_facts.sh -o <file>\` and pass IO_CENSUS_FACTS=<file> (docs/architecture/io-census.md, \"The type-resolved callers\"); the census does not fall back to matching calls by name."
[[ -f "$FACTS" ]] || stop "IO_CENSUS_FACTS=$FACTS is not a file."
facts="$(jq -rn '
  inputs
  | if .fact == "meta" then ["M", .os, .tree, ((.runs // []) | join(","))]
    elif .fact == "name" then ["N", .name]
    elif .fact == "call" then ["C", .file, .line, .end, .col, .name,
      (.impl_file // .callee_file), (.impl_line // .callee_line), (if .unresolved then .callee else "-" end)]
    elif .fact == "impl" then ["I", .trait_fn, .impl_file, .impl_line, .name]
    else empty end
  | map(tostring) | @tsv' "$FACTS")" || stop "jq could not read the lint facts in $FACTS."
key_now="$(tree_key)"
fresh="$(awk -F'\t' -v key="$key_now" '
  FNR == 1 { part++ }
  part == 1 { if (NF) want[$1] = 1; next }
  $1 == "M" { metas++; if ($3 != key) stale = stale " " $2; split($4, r, ","); for (i in r) runs[$2 "/" r[i]] = 1 }
  $1 == "N" { have[$2] = 1 }
  END {
    if (!metas) { print "NONE"; exit }
    if (stale != "") { print "STALE" stale; exit }
    for (n in want) if (!(n in have)) missing = missing " " n
    if (missing != "") { print "NAMES" missing; exit }
    for (k in runs) cover = cover " " k
    print "OK" cover
  }' <(printf '\n'; awk -F'\t' 'NF { print $4 }' <<<"$iofns") - <<<"$facts")"
case "$fresh" in
  NONE) stop "$FACTS holds no lint run (no meta line); collect it with scripts/io-census/collect_facts.sh." ;;
  STALE*) stop "the lint facts in $FACTS come from another tree (runs:${fresh#STALE}); collect them again with scripts/io-census/collect_facts.sh." ;;
  NAMES*) stop "the lint facts in $FACTS were collected without these IO function names, so their calls are missing:${fresh#NAMES}; collect them again with scripts/io-census/collect_facts.sh${IO_CENSUS_SHELL_OWN:+ (with IO_CENSUS_SHELL_OWN=$IO_CENSUS_SHELL_OWN, the list this run counts with)}." ;;
esac
# Each OS compiles its own cfg(target_os) code, and the cell worker is a
# workspace of its own: the facts are complete only with every run.
# --generate always needs every run; --no-growth needs the runs in
# IO_CENSUS_REQUIRED_RUNS (default: every run). PR CI requires the Linux
# runs only; macOS and Windows are checked by the scheduled run
# (docs/architecture/io-census.md, "CI").
ALL_RUNS="linux/workspace macos/workspace windows/workspace linux/cell-worker"
REQUIRED_RUNS="${IO_CENSUS_REQUIRED_RUNS:-$ALL_RUNS}"
covered="${fresh#OK}"
missing_of() { local run out=""; for run in $1; do [[ " $covered " == *" $run "* ]] || out="$out $run"; done; printf '%s' "$out"; }
missing_runs="$(missing_of "$ALL_RUNS")"
missing_required="$(missing_of "$REQUIRED_RUNS")"
if [[ -n "$missing_runs" ]]; then
  # A missing run would lower totals or hide edited lines, so the modes that
  # write or compare against the base need their runs.
  [[ "$mode" == generate ]] && stop "--generate needs the lint facts of every run, missing:$missing_runs (calls in code only those runs compile would lower the totals); merge the CI runs' facts (docs/architecture/io-census.md)."
  if [[ -n "$missing_required" ]] && [[ -n "$growth_ref" || "$mode" == base-run ]]; then
    stop "--no-growth needs the lint facts of the runs in IO_CENSUS_REQUIRED_RUNS ($REQUIRED_RUNS), missing:$missing_required; merge the CI runs' facts (docs/architecture/io-census.md)."
  fi
  echo "IO census: notice — the lint facts lack these runs:$missing_runs; helper calls in code only they compile are not counted here." >&2
fi
# impl_methods <false|true|pure>: `<file>\t<start>\t<end>\t<name>` of each
# `impl Signex` method; with `true` only those whose body the method-body
# ratchet takes for a forwarder (its regex, the same text: a control checks
# it); with `pure` only those of them whose body is `name(self, ..)`, `name`
# being the method's own name.
impl_methods() {
  command ast-grep scan --rule "$HERE/signex-impl-bodies.yml" --json=stream crates/*/src | tr -d '\r' | jq -r --arg mode "$1" '
    select($mode == "false" or (.text | test("\\{\\s*[A-Za-z_][A-Za-z0-9_]*\\(\\s*([A-Za-z0-9_,\\s]|(?<![A-Za-z0-9_])\\([A-Za-z0-9_,\\s]*\\)|(?<![A-Za-z0-9_])\\[[A-Za-z0-9_,\\s]*\\])*\\)\\s*\\}\\s*$")))
    | (.text | capture("(^|\\s)fn\\s+(?<n>[A-Za-z_][A-Za-z0-9_]*)") | .n) as $n
    | select($mode != "pure" or (.text | test("\\{\\s*" + $n + "\\(\\s*self\\b[^{}]*\\}\\s*$")))
    | [(.file | gsub("\\\\"; "/")), (.range.start.line + 1), (.range.end.line + 1), $n] | @tsv'
}
# Pure forwarders (#4050): a `pure` impl method whose one call, resolved by
# type, lands on an IO function k is transparent: a call of the method counts
# as a helper call of k, and its own call of k is a `link` row, watched by
# the edit rule but in no total (docs/architecture/io-census.md, "Pure
# forwarders").
pure_fwds="$(impl_methods pure)" || stop "ast-grep could not list the forwarder methods."
# Each call whose callee, or the impl it statically lands on, is an IO
# function is a `helper` hit, unless it sits inside that IO function
# (recursion). A `dyn` or generic call of a trait method is a port call: it
# counts only when the trait method's own default body is IO, never by its
# impls (an impl's direct IO counts in the impl). A call the lint marks
# `unresolved` (a concrete receiver it could not resolve) counts when any
# impl of its trait method is IO, so a static call is never taken for a
# port call. Rows of test files, shell-own paths and the adapter and io-block crates are left out by
# in_scope, calls inside test items below. A helper hit does not make its
# caller an IO function.
derived="$(awk -F'\t' -v OFS='\t' '
  # io_at(f, l, n): the innermost IO function named n in file f holding line l.
  function io_at(f, l, n,   m, a, j, x, best) {
    m = split(byname[n], a, " "); best = 0
    for (j = 1; j <= m; j++) { x = a[j]; if (iof[x] == f && ios[x] <= l && l <= ioe[x] && (!best || ios[x] >= ios[best])) best = x }
    return best
  }
  # resolve(c): the IO function call c lands on, by type, or 0.
  function resolve(c,   k) {
    k = (cu[c] != "-" && (cu[c] in ioimpl)) ? ioimpl[cu[c]] : 0
    return k ? k : io_at(cf[c], cl[c], cn[c])
  }
  # fwd_at(f, l, n): the pure forwarder named n in file f holding line l, or 0.
  function fwd_at(f, l, n,   j) {
    for (j = 1; j <= nfw[f]; j++) if (fws[f, j] <= l && l <= fwe[f, j] && fwn[f, j] == n) return f SUBSEP j
    return 0
  }
  FNR == 1 { part++ }
  part == 1 { if (NF) { n = ++nio; iof[n] = $1; ios[n] = $2 + 0; ioe[n] = $3 + 0; ion[n] = $4; byname[$4] = byname[$4] " " n } next }
  part == 2 { if (NF) { nt[$1]++; ts[$1, nt[$1]] = $2 + 0; te[$1, nt[$1]] = $3 + 0 } next }
  part == 3 { if ($1 == "I" && !($2 in ioimpl)) { k = io_at($3, $4 + 0, $5); if (k) ioimpl[$2] = k } next }
  part == 4 { if (NF) { nfw[$1]++; fws[$1, nfw[$1]] = $2 + 0; fwe[$1, nfw[$1]] = $3 + 0; fwn[$1, nfw[$1]] = $4 } next }
  NF {
    for (i = 1; i <= nt[$1]; i++) if (ts[$1, i] <= $2 + 0 && $2 + 0 <= te[$1, i]) next
    # The lib and test builds, and a macro expanding its argument twice,
    # report one call more than once.
    if ($0 in dup) next
    dup[$0] = 1
    c = ++nc; sf[c] = $1; sl[c] = $2 + 0; se[c] = $3; sc[c] = $4; cn[c] = $5; cf[c] = $6; cl[c] = $7 + 0; cu[c] = $8
  }
  END {
    # A pure forwarder is transparent when its one call site of its own
    # name lands, by type, on IO functions; it stands for each of them (a
    # cfg-split fn has one per OS), as a direct call of them would.
    for (c = 1; c <= nc; c++) {
      m = fwd_at(sf[c], sl[c], cn[c]); if (!m) continue
      if (!((m, sl[c], sc[c]) in fsite)) { fsite[m, sl[c], sc[c]] = 1; fcalls[m]++ }
      k = resolve(c)
      if (k && !((m, k) in fkk)) { fkk[m, k] = 1; fk[m] = fk[m] " " k " " }
    }
    for (m in fk) if (fcalls[m] == 1) alias[m] = fk[m]
    for (c = 1; c <= nc; c++) {
      k = resolve(c); ks = k
      if (!k && cu[c] == "-" && (m = fwd_at(cf[c], cl[c], cn[c])) && (m in alias)) ks = alias[m]
      n = split(ks, kl, " ")
      m = fwd_at(sf[c], sl[c], cn[c])
      for (j = 1; j <= n; j++) {
        k = kl[j] + 0
        if (!k || (iof[k] == sf[c] && ios[k] <= sl[c] && sl[c] <= ioe[k])) continue
        if ((sf[c], sl[c], sc[c], k) in seen) continue
        seen[sf[c], sl[c], sc[c], k] = 1
        tag = (m && (m in alias) && index(alias[m], " " k " ")) ? "link" : "hit"
        print tag, sf[c], sl[c], "helper", se[c], sc[c], ion[k], iof[k], ios[k]
      }
    }
  }' <(printf '%s\n' "$iofns") <(printf '\n%s\n' "$test_items") <(printf '%s\n' "$facts") <(printf '\n%s\n' "$pure_fwds") \
    <(awk -F'\t' -v OFS='\t' '$1 == "C" { $1 = ""; sub(/^\t/, ""); print }' <<<"$facts" | grep -E '^crates/[^/]+/src/' | in_scope code))"
# Derived rows: `<hit|link>\t<file>\t<line>\thelper\t<end>\t<col>\t<IO fn
# name>\t<IO fn file>\t<IO fn start>`; the last two serve the edit rule's
# forwarders. A `link` (a pure forwarder's own call) is watched, never counted.
# Hit rows: `<file>\t<line>\t<kind>\t<end>\t<col>\t<callee name or ->\t<edit end>`.
hits="$(printf '%s\n%s\n' "$hits" "$(awk -F'\t' -v OFS='\t' '$1 == "hit" { print $2, $3, $4, $5, $6, $7, $5 }' <<<"$derived")" | grep -v '^$' || true)"
links="$(awk -F'\t' -v OFS='\t' '$1 == "link" { print $2, $3, $4, $5, $6, $7, $5 }' <<<"$derived")"

# watched_rows: `<file>\t<line>\t<kind>\t<callee name or ->` per line the edit
# rule watches: each hit's and link's lines from its start to its edit end, without the
# inner lines of closure and async-block bodies inside it (their first and
# last lines stay, where the call goes on).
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
    NF {
      s = $2 + 0; e = $7 + 0
      for (l = s; l <= e; l++) {
        skip = 0
        for (i = 1; i <= nb[$1] && !skip; i++)
          if (bs[$1, i] >= s && be[$1, i] <= e && bs[$1, i] < l && l < be[$1, i]) skip = 1
        if (!skip) print $1, l, $3, $6
      }
    }' <(printf '\n%s\n' "$bodies") <(printf '%s\n%s\n' "$hits" "$links")
}

# The watched lines, for the edit rule's run on the base tree. Like --hits,
# it fails when the shell-own or suppression check failed.
if [[ "$mode" == hits-all ]]; then
  verdict=fail
  (( status )) && exit 1
  watched_rows
  verdict=ok
  exit 0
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
# --sites: `S\t<file>\t<line>\t<kind>\t<fn>` per counted hit (the
# joined-path notice of --no-growth; the tag parts them from notices).
if [[ "$mode" == sites ]]; then
  awk -F'\t' -v OFS='\t' 'NF { print "S", $1, $2, $3, $4 }' <<<"$located" | sort
  verdict=ok
  (( status )) && exit 1
  exit 0
fi
if [[ "$mode" == report ]]; then
  per_fn="$(per_fn_rows)"
  if [[ -n "$report_file" ]]; then printf '%s\n' "$per_fn" > "$report_file"; else printf '%s\n' "$per_fn"; fi
  verdict=ok
  (( status )) && exit 1
  exit 0
fi

# `<crate> <kind> <count>`: the gated totals.
found="$(awk -F'\t' 'NF { split($1, p, "/"); print p[2] " " $3 }' <<<"$hits" | sort | uniq -c | awk '{ print $2, $3, $1 }')"

# The --no-growth base run, one scan of <ref>'s tree: the totals found (the
# cap) as `T <crate> <kind> <count>` and the watched lines (the edit rule) as
# `W\t<row>`. Like --hits-all, it fails on the shell-own and suppression
# checks.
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
HELPER_ADVICE="each is a call of an IO function, resolved by type; \`--report\` lists them. Call the IO through a port"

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
  echo "IO census: wrote $BASELINE ($(printf '%s\n' "$found" | grep -c . || true) lines)."
  verdict=ok
  exit 0
fi

section new "IO in production code that $BASELINE has no total for; do it through a port (crate, kind; \`--report\` lists the sites):" direct
section grown "more IO than $BASELINE lists; do the new IO through a port (crate, kind; \`--report\` lists the sites):" direct
section new "helper calls that $BASELINE has no total for: $HELPER_ADVICE (crate, kind):" helper
section grown "more helper calls than $BASELINE lists: $HELPER_ADVICE (crate, kind):" helper
section shrunk "less IO than listed; lower the total with \`bash scripts/check_io_census.sh --generate\`, in this change or a later one (crate, kind):"
section stale "no IO left for these totals; delete them with \`bash scripts/check_io_census.sh --generate\`, in this change or a later one (crate, kind):"

# The base tree's own lint facts (its calls resolve differently from this
# tree's); --no-growth needs them. CI produces them cheaply: trunk's facts
# when they are the base's, else collect_facts.sh --reuse on the base.
base_facts="${IO_CENSUS_BASE_FACTS:-}"
# unpack_base: <ref>'s crates and scripts in $base_tree, once (the trap removes it).
unpack_base() {
  [[ -n "$base_tree" ]] && return 0
  base_tree="$(mktemp -d)"
  unpack_tree "$growth_ref" "$base_tree" || stop "--no-growth: could not unpack $growth_ref's tree."
}
# base_run <args..>: this census, with this script's rules and this change's
# shell-own list (like with like, #3999), on <ref>'s tree.
# Its stdout goes to $base_out; on failure it and stderr are printed.
base_run() {
  unpack_base
  if ! base_out="$(IO_CENSUS_ROOT="$base_tree" IO_CENSUS_BASE_RUN=1 IO_CENSUS_SHELL_OWN="$own_list" IO_CENSUS_FACTS="$base_facts" bash "$HERE/check_io_census.sh" "$@" 2>"$base_tree/.census-stderr")"; then
    awk 'NF { print "    " $0 }' - "$base_tree/.census-stderr" <<<"$base_out"
    return 1
  fi
}
# joined_io: for each path this change adds to the shell-own list, the IO it
# takes out of the count, on both sides: the sites (--sites) the base's list
# counts and this change's list drops, on <ref>'s tree and on this tree,
# by path, then the calls into those paths made elsewhere. Joining is the
# direction that hides IO (#3999); new IO in a joined path shows only on this
# tree's side. Either side it cannot list fails the gate.
# The base's facts and this tree's both need the names under both lists
# (collect_facts.sh with IO_CENSUS_SHELL_OWN set to the other side's list).
joined_io() {
  local joined base_own="" base_head="" this_base="" err base_taken this_taken
  # Listed paths hold no whitespace; a base without shell-own.txt stops earlier, in the base run.
  joined="$(comm -13 <(git show "$growth_ref:$SHELL_OWN" 2>/dev/null | tr -d '\r' | grep -vE '^[[:space:]]*(#|$)' | awk '{ print $1 }' | sort -u) \
    <(printf '%s\n' "$own_paths" | grep -v '^$' | sort -u))"
  [[ -n "$joined" ]] || return 0
  unpack_base
  err="$base_tree/.census-joined-stderr"
  : > "$err"
  # The base under its own list: scope_delta's run when it got one.
  [[ -n "$base_own_ok" ]] && base_own="$base_own_sites"
  if { [[ -z "$base_own_ok" ]] && ! base_own="$(IO_CENSUS_ROOT="$base_tree" IO_CENSUS_BASE_RUN=1 IO_CENSUS_SHELL_OWN="" IO_CENSUS_FACTS="$base_facts" bash "$HERE/check_io_census.sh" --sites 2>>"$err")"; } \
    || ! base_head="$(IO_CENSUS_ROOT="$base_tree" IO_CENSUS_BASE_RUN=1 IO_CENSUS_SHELL_OWN="$own_list" IO_CENSUS_FACTS="$base_facts" bash "$HERE/check_io_census.sh" --sites 2>>"$err")" \
    || ! this_base="$(IO_CENSUS_ROOT="$PWD" IO_CENSUS_BASE_RUN=1 IO_CENSUS_SHELL_OWN="$base_tree/$SHELL_OWN" IO_CENSUS_FACTS="$FACTS" bash "$HERE/check_io_census.sh" --sites 2>>"$err")"; then
    fail "--no-growth: the IO the joined shell-own paths take out of the count could not be listed (the base's facts and this tree's need the names under both lists: collect_facts.sh with IO_CENSUS_SHELL_OWN set to the other side's list):"
    # One output per line: $(..) drops each one's last newline, and a message
    # glued to a site row would be dropped with it.
    awk 'NF && substr($0, 1, 2) != "S\t" { print "    " $0 }' - "$err" <<<"$base_own"$'\n'"$base_head"$'\n'"$this_base"
    return 0
  fi
  base_taken="$(comm -23 <(site_rows <<<"$base_own") <(site_rows <<<"$base_head"))"
  this_taken="$(comm -23 <(site_rows <<<"$this_base") <(awk -F'\t' -v OFS='\t' 'NF { print $1, $2, $3, $4 }' <<<"$located" | sort))"
  awk -F'\t' -v ref="$growth_ref" '
    FNR == 1 { part++ }
    part == 1 { if (NF) jp[++nj] = $0; next }
    NF {
      s = part - 1; j = 0
      for (i = 1; i <= nj; i++) if ($1 == jp[i] || index($1, jp[i] "/") == 1) { j = i; break }
      site[j, s] = site[j, s] "        " $1 ":" $2 "  " $4 "  " $3 "\n"; n[j, s]++
      if (!((j, s, $3) in kinds)) kl[j, s] = kl[j, s] " " $3
      kinds[j, s, $3]++
    }
    function side(j, s, name,   k, m, i, out) {
      if (!n[j, s]) { print "      " name ": none"; return }
      m = split(kl[j, s], k, " "); out = ""
      for (i = 1; i <= m; i++) out = out (out == "" ? "" : ", ") k[i] " " kinds[j, s, k[i]]
      print "      " name ": " n[j, s] " site(s) (" out "):"
      printf "%s", site[j, s]
    }
    END {
      for (i = 1; i <= nj; i++) {
        print "    shell-own path joined: " jp[i] ", out of the count:"
        side(i, 1, "of " ref); side(i, 2, "of this change")
      }
      if (n[0, 1] || n[0, 2]) {
        print "    calls into the joined paths from elsewhere, also out of the count:"
        side(0, 1, "of " ref); side(0, 2, "of this change")
      }
    }' <(printf '%s\n' "$joined") <(printf '%s\n' "$base_taken") <(printf '%s\n' "$this_taken")
}
# scope_delta: with shell-own.txt changed against <ref>, <ref>'s tree is
# counted under its own list too (--sites, kept for joined_io): own_totals,
# and delta, `<crate> <kind> <d>` per total whose count under this change's
# list (base_totals) differs (#3999; io-census.md, "The scope delta"). A
# count it cannot get fails the gate and moves nothing.
own_totals=""
delta=""
base_own_ok=""
base_own_sites=""
scope_delta() {
  own_totals="$base_totals"
  # The list the counts use ($own_list, IO_CENSUS_SHELL_OWN may name it)
  # against <ref>'s, line endings dropped.
  cmp -s <(tr -d '\r' < "$own_list") <(git show "$growth_ref:$SHELL_OWN" 2>/dev/null | tr -d '\r') && return 0
  unpack_base
  if ! base_own_sites="$(IO_CENSUS_ROOT="$base_tree" IO_CENSUS_BASE_RUN=1 IO_CENSUS_SHELL_OWN="" IO_CENSUS_FACTS="$base_facts" bash "$HERE/check_io_census.sh" --sites 2>"$base_tree/.census-own-stderr")"; then
    fail "--no-growth: $growth_ref's tree could not be counted under its own $SHELL_OWN, so the scope change moves no baseline line or cap (the base's facts need the names under both lists: collect_facts.sh with IO_CENSUS_SHELL_OWN):"
    awk 'NF && substr($0, 1, 2) != "S\t" { print "    " $0 }' - "$base_tree/.census-own-stderr" <<<"$base_own_sites"
    base_own_sites=""
    return 0
  fi
  base_own_ok=1
  own_totals="$(site_rows <<<"$base_own_sites" | awk -F'\t' 'NF { split($1, p, "/"); print p[2] " " $3 }' | sort | uniq -c | awk '{ print $2, $3, $1 }')"
  delta="$(awk '
    FNR == NR { if (NF == 3) o[$1 " " $2] = $3; next }
    NF == 3 { h[$1 " " $2] = $3 }
    END {
      for (k in h) if (h[k] != ((k in o) ? o[k] : 0)) print k, h[k] - ((k in o) ? o[k] : 0)
      for (k in o) if (!(k in h)) print k, -o[k]
    }' <(printf '%s\n' "$own_totals") <(printf '%s\n' "$base_totals") | sort)"
  if [[ -n "$delta" ]]; then
    echo "IO census: notice — this change's $SHELL_OWN counts $growth_ref's tree differently; its baseline lines rise and its caps move by that scope delta (crate, kind, delta; a fall moves only the cap):"
    awk '{ printf "    %s %s %+d\n", $1, $2, $3 }' <<<"$delta"
  fi
}
# site_rows: the --sites rows of stdin, untagged and sorted.
site_rows() { awk 'substr($0, 1, 2) == "S\t" { print substr($0, 3) }' | sort; }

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
    # One base run serves the scope delta, the cap and the edit rule below.
    [[ -n "$base_facts" ]] || stop "--no-growth needs IO_CENSUS_BASE_FACTS, the lint facts of $growth_ref's tree (collect_facts.sh on it, --reuse makes it cheap); the census does not match the base's calls by text instead."
    base_run --base-run || stop "--no-growth: the census could not run on $growth_ref's tree (its output is above)."
    base_totals="$(awk '$1 == "T" { print $2, $3, $4 }' <<<"$base_out")"
    base_hits="$(awk 'substr($0, 1, 2) == "W\t" { print substr($0, 3) }' <<<"$base_out")"
    scope_delta
    # A positive scope delta raises the base's lines: existing IO newly
    # counted. A negative one only lowers the cap below.
    was_moved="$(awk '
      FNR == NR { if (NF == 3) d[$1 " " $2] = $3; next }
      NF == 3 { k = $1 " " $2; print k, $3 + ((k in d && d[k] > 0) ? d[k] : 0); seen[k] = 1 }
      END { for (k in d) if (!(k in seen) && d[k] > 0) print k, d[k] }' <(printf '%s\n' "$delta") <(printf '%s\n' "$was"))"
    base_diff="$(diff_counts "$was_moved" "$listed")"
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
    # and the total this census finds on <ref>'s tree under <ref>'s own
    # shell-own list (with these rules), moved by the scope delta, never
    # below 0; so a later change cannot spend the slack on new IO or helper
    # calls, and a scope change hands none out.
    cap="$(awk '
      FNR == 1 { part++ }
      part == 1 { if (NF == 3) o[$1 " " $2] = $3; next }
      part == 2 { if (NF == 3) d[$1 " " $2] = $3; next }
      NF == 3 { w[$1 " " $2] = $3 }
      END {
        for (k in o) keys[k] = 1; for (k in d) keys[k] = 1; for (k in w) keys[k] = 1
        for (k in keys) {
          l = (k in w) ? w[k] : 0; c = (k in o) ? o[k] : 0
          m = (l < c ? l : c) + ((k in d) ? d[k] : 0)
          print k, (m > 0 ? m : 0)
        }
      }' <(printf '%s\n' "$own_totals") <(printf '%s\n' "$delta") <(printf '%s\n' "$was"))"
    # A fall leaves the baseline line standing above this tree's count: a
    # notice with both numbers, for a later --generate (the cap holds).
    leftover="$(awk '
      FNR == 1 { part++ }
      part == 1 { if (NF == 3 && $3 < 0) fell_by[$1 " " $2] = 1; next }
      part == 2 { if (NF == 3) line[$1 " " $2] = $3; next }
      NF == 3 { now[$1 " " $2] = $3 }
      END {
        for (k in fell_by) {
          c = (k in now) ? now[k] : 0
          if ((k in line) && line[k] > c) { split(k, p, " "); print "    " p[1] " " p[2] ": baseline line " line[k] ", could drop to " c }
        }
      }' <(printf '%s\n' "$delta") <(printf '%s\n' "$listed") <(printf '%s\n' "$found") | sort)"
    if [[ -n "$leftover" ]]; then
      echo "IO census: notice — the scope delta lowered these caps; their baseline lines stay above this tree's count, lower them with \`bash scripts/check_io_census.sh --generate\`, in this change or a later one:"
      printf '%s\n' "$leftover"
    fi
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
      # Only a missing list is an error here.
      IO_CENSUS_ROOT="$base_tree" IO_CENSUS_BASE_RUN=1 IO_CENSUS_SHELL_OWN="$own_list" IO_CENSUS_FACTS="$base_facts" bash "$HERE/check_io_census.sh" --report "$base_tree/.census-report" \
        >"$base_tree/.census-stderr" 2>&1 || true
      if [[ ! -f "$base_tree/.census-report" ]]; then
        echo "IO census: the census could not list $growth_ref's functions, so the growth above is not named per function:"
        awk 'NF { print "    " $0 }' "$base_tree/.census-stderr"
      else
        rose="$(awk '
          FNR == 1 { part++ }
          part == 1 { if (NF == 2) want[$1 " " $2] = 1; next }
          part == 2 { if (NF == 4) was[$1 " " $2 " " $3] += $4; next }
          NF == 4 { now[$1 " " $2 " " $3] += $4 }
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
        "$SHELL_OWN" "$ADAPTER_USERS" scripts/io-census/rules scripts/io-census/utils scripts/io-census/sgconfig.yml scripts/io-census/collect_facts.sh scripts/check_io_census.sh scripts/signex-impl-bodies.yml dylint.toml tools/dylint \
      | awk '{ print "    " $0 }')" || stop "git diff against $growth_ref failed."
    if [[ -n "$scope_changes" ]]; then
      echo "IO census: notice — this change edits the census scope or rules against $growth_ref; check it does not hide IO ($growth_ref is counted with this change's $SHELL_OWN):"
      printf '%s\n' "$scope_changes"
      git -c core.quotepath=false diff -U0 --no-color --no-ext-diff --no-textconv --src-prefix=a/ --dst-prefix=b/ "$growth_ref" -- "$SHELL_OWN" \
        | awk '/^[-+][^-+#]/ { print "    shell-own path " (substr($0, 1, 1) == "+" ? "added: " : "removed: ") substr($0, 2) }'
      joined_io
    fi
    # Declaring an adapter or an io-block crate takes all its IO out of the
    # census, so only a crate new against <ref> may join either list: one
    # that <ref> already has, undeclared there, fails (its IO would leave
    # without a port). A new adapter or io-block crate is shown for review.
    unpack_base
    base_declared="$(cd "$base_tree" && declared_out "$ARCH_CONFIG" | grep -vF '*' || true)"
    base_adapters="$(cd "$base_tree" && adapter_folders "$base_declared")"
    base_crates="$(cd "$base_tree" && crate_names)"
    newly_declared="$(awk -F'\t' '
      FNR == 1 { part++ }
      part == 1 { if (NF) declared[$0] = 1; next }
      part == 2 { if (NF == 2) existed[$2] = 1; next }
      NF && ($0 in existed) && !($0 in declared) { print "    " $0 }' \
      <(printf '\n%s\n' "$base_declared") <(printf '\n%s\n' "$base_crates") <(printf '%s\n' "$out_crates"))"
    # The same crate under another package name: an adapter folder that the
    # base has as an undeclared crate (the package renamed in place). And,
    # when the change declares any new adapter, no undeclared crate folder of
    # the base may be gone: a whole crate renamed (folder and package) into
    # the new adapter would otherwise leave the census, however much its
    # files changed. A module moved out of a crate that stays passes.
    added_adapters="$(awk 'FNR == 1 { part++ } part == 1 { if (NF) had[$0] = 1; next } NF && !($0 in had)' \
      <(printf '\n%s\n' "$base_adapters") <(printf '%s\n' "$out_folders"))"
    same_crate=""
    while IFS= read -r d; do
      [[ -n "$d" && -d "$base_tree/crates/$d" ]] && same_crate+="    crates/$d (the base has this folder as an undeclared crate)"$'\n'
    done <<<"$added_adapters"
    if [[ -n "$added_adapters" ]]; then
      # A crate is its manifest: a folder left with only a README or a
      # .gitkeep is a crate gone.
      restore_nullglob="$(shopt -p nullglob || true)"
      shopt -s nullglob
      for m in "$base_tree"/crates/*/Cargo.toml; do
        d="${m%/Cargo.toml}"; d="${d##*/}"
        grep -qxF -- "$d" <<<"$base_adapters" && continue
        [[ -f "crates/$d/Cargo.toml" ]] || same_crate+="    crates/$d (an undeclared crate of the base, gone while an adapter is declared)"$'\n'
      done
      eval "$restore_nullglob"
      # A crate left in place as a stub can still hand its IO to the new
      # adapter: name the base crates whose totals all fell to 0.
      emptied="$(awk 'FNR == 1 { part++ }
        part == 1 { if (NF == 3) base[$1] += $3; next }
        NF == 3 { now[$1] += $3 }
        END { for (c in base) if (base[c] > 0 && !(c in now)) print "    " c " (" base[c] " in the base, 0 now)" }' \
        <(printf '\n%s\n' "$base_totals") <(printf '%s\n' "$found") | sort)"
      if [[ -n "$emptied" ]]; then
        echo "IO census: notice — this change declares a new adapter, and these crates' IO totals fell to 0; check the IO moved behind a port, not into the adapter with its crate (ADR-0006):"
        printf '%s\n' "$emptied"
      fi
    fi
    newly_declared="$(printf '%s\n%s\n' "$newly_declared" "$same_crate" | grep -v '^$' || true)"
    if [[ -n "$newly_declared" ]]; then
      fail "$ARCH_CONFIG declares as adapter or io-block crates that $growth_ref already has, undeclared (by crate name, by folder, or a base crate gone in this change); that would take their IO out of the census without a port. Move the IO into a new adapter crate instead (ADR-0006):"
      printf '%s\n' "$newly_declared"
    fi
    new_adapters="$(awk 'FNR == 1 { part++ } part == 1 { if (NF) had[$0] = 1; next } NF && !($0 in had) { print "    crates/" $0 }' \
      <(printf '\n%s\n' "$base_adapters") <(printf '%s\n' "$out_folders"))"
    if [[ -n "$new_adapters" ]]; then
      echo "IO census: notice — adapter crates new against $growth_ref (declared in $ARCH_CONFIG), out of the census; check each is an adapter or a shared IO building block (ADR-0006):"
      printf '%s\n' "$new_adapters"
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
      # An added line the rule watches (`watched_rows`: a hit's whole call,
      # closure and async-block bodies left out, the start line only for a
      # thread call) fails, unless (#3969: an `impl Signex` body moved into a
      # free fn `name(app: &mut Signex, ..)`, the method left forwarding)
      #   - it is a move: it pairs 1:1 with a removed line the rule watched in
      #     the base whose text, leading and trailing whitespace ignored (an
      #     indentation change), is the added text as it is, or is it once
      #     the removed text's whole words `self` and `Self` read as `app` and
      #     `Signex` outside string and char literals and comments (one way:
      #     the added text is never rewritten); a line in a forwarded free
      #     fn `name` (the outermost fn holding it, `name` also a forwarder
      #     candidate here) pairs with a line or run of the base method
      #     `name` of its file before any other (two moved methods may share
      #     a line). A line inside a multi-line string or raw string (after
      #     its first line) pairs only as the same bytes, one inside a block
      #     comment only up to indentation;
      #     the first line of a multi-line string keeps its trailing
      #     whitespace;
      #   - it is in a run move: a run of up to 4 consecutive added lines,
      #     none paired yet nor inside a multi-line literal or block comment,
      #     equals such a run of up to 4 removed lines, one at least watched
      #     in the base, once each is joined by spaces and squeezed (squeeze():
      #     whitespace dropped where it parts no two word characters and no
      #     two operator characters, trailing commas ignored where they
      #     change no tokens) and the same one-way
      #     `self` reading is allowed on the removed run (rustfmt joining or
      #     splitting a moved statement), with every hit kind and callee
      #     watched in the added run also watched in the removed run; runs
      #     pair 1:1, after the single lines (in a forwarded free fn, its own
      #     lines, then its own runs, come before any other pairing); or
      #   - it is a forwarder: alone on its line as `name(self, ..)`, the
      #     body of a method `name` of an inherent `impl Signex` that
      #     scripts/check_signex_impl_bodies.sh counts as a forwarder (its
      #     rule and regex; here also with `self` first), its every hit a
      #     helper call of the free fn `name` of the same file; that fn holds
      #     no unpaired watched line and one at least that paired as a move,
      #     and each removed line those moves paired with lies in the method
      #     `name` of the same file's `impl Signex` in the base; when the base
      #     file already had a top-level free fn `name`, its every watched
      #     line is such a move; one such forwarder per free fn.
      # The base's watched lines come from the base run above (`--base-run`).
      watched="$(watched_rows)"
      forwarders="$(impl_methods true)" || stop "ast-grep could not list the forwarder methods."
      unpack_base
      base_methods="$(cd "$base_tree" && impl_methods false)" || stop "ast-grep could not list $growth_ref's impl Signex methods."
      # The base's top-level free fns: `<file>\t<start>\t<end>\t<name>\tfree`.
      base_free="$(cd "$base_tree" && gh_scan '
id: census-base-free-fn
language: rust
severity: info
message: $NAME
rule:
  kind: function_item
  has: {field: name, pattern: $NAME}
  inside: {kind: source_file}' | awk -F'\t' -v OFS='\t' '{ print $1, $2, $3, $4, "free" }')" \
        || stop "ast-grep could not list $growth_ref's free fns."
      # Multi-line string and raw-string literals (`x`) and block comments
      # (`c`), here (`N`) and in the base (`B`): `<tag>\t<file>\t<start>\t<end>\t<x|c>`.
      text_ranges() {
        gh_scan '
id: census-text-range
language: rust
severity: info
message: x
rule:
  any: [{kind: string_literal}, {kind: raw_string_literal}]
---
id: census-comment-range
language: rust
severity: info
message: c
rule:
  kind: block_comment' | awk -F'\t' -v OFS='\t' -v tag="$1" '$3 + 0 > $2 + 0 { print tag, $1, $2, $3, $4 }'
      }
      ranges="$(text_ranges N)" || stop "ast-grep could not list the multi-line literals."
      base_ranges="$(cd "$base_tree" && text_ranges B)" || stop "ast-grep could not list $growth_ref's multi-line literals."
      edited="$(awk -F'\t' -v OFS='\t' '
        function trim(s) { gsub(/^[ \t]+|[ \t]+$/, "", s); return s }
        # text <first field>: the line text, tabs inside it kept.
        function text(first,   i, t) { t = $first; for (i = first + 1; i <= NF; i++) t = t "\t" $i; return t }
        function word(c) { return c ~ /[A-Za-z0-9_]/ || c > "\177" }
        # word_sub <s> <from> <to>: <from> as a whole word replaced by <to>.
        function word_sub(s, from, to,   out, i, n, b) {
          out = ""; n = length(from)
          while ((i = index(s, from)) > 0) {
            b = (i > 1) ? substr(s, i - 1, 1) : substr(out, length(out), 1)
            if (!word(b) && !word(substr(s, i + n, 1))) out = out substr(s, 1, i - 1) to
            else out = out substr(s, 1, i - 1 + n)
            s = substr(s, i + n)
          }
          return out s
        }
        function ltrim(s) { sub(/^[ \t]+/, "", s); return s }
        # code <s> <norm>: a code stretch, `self`/`Self` read as
        # `app`/`Signex` with <norm>.
        function code(s, norm) {
          if (norm) s = word_sub(word_sub(s, "self", "app"), "Self", "Signex")
          return s
        }
        # read_line <s> <mark> <norm>: <s> with code() applied outside string,
        # raw string, byte string and char literals and comments, which are
        # kept as they are (marked with \001..\002 under <mark>, so squeeze()
        # leaves them and a run cannot move text in or out of them). A line
        # inside a multi-line literal or block comment never comes here
        # (`cls`); a literal or comment left open at the line end runs to it.
        function read_line(s, mark, norm,   out, run, n, i, j, k, c, d, p, depth, h, cl) {
          out = ""; run = ""; n = length(s); i = 1
          while (i <= n) {
            c = substr(s, i, 1); d = substr(s, i + 1, 1); j = 0
            p = (i > 1) ? substr(s, i - 1, 1) : ""
            if (c == "/" && d == "/") j = n + 1
            else if (c == "/" && d == "*") {
              depth = 1; j = i + 2
              while (j <= n && depth > 0) {
                if (substr(s, j, 2) == "/*") { depth++; j += 2 }
                else if (substr(s, j, 2) == "*/") { depth--; j += 2 }
                else j++
              }
            } else if (c == "r" && (!word(p) || ((p == "b" || p == "c") && !word(substr(s, i - 2, 1)))) && match(substr(s, i + 1), /^#*"/)) {
              h = RLENGTH; cl = "\"" substr(substr(s, i + 1), 1, h - 1)
              k = index(substr(s, i + 1 + h), cl)
              j = k ? i + h + k + length(cl) : n + 1
            } else if (c == "\"") {
              j = i + 1
              while (j <= n && substr(s, j, 1) != "\"") j += (substr(s, j, 1) == "\\") ? 2 : 1
              j++
            } else if (c == "'"'"'") {
              # A char literal; a lifetime (`'"'"'a`) is code.
              if (d == "\\") { j = i + 3; while (j <= n && substr(s, j, 1) != "'"'"'") j++; j++ }
              else if (substr(s, i + 2, 1) == "'"'"'") j = i + 3
              else if (d > "\177") { for (k = i + 2; k <= i + 5 && k <= n; k++) if (substr(s, k, 1) == "'"'"'") { j = k + 1; break } }
            }
            if (j) {
              if (j > n + 1) j = n + 1
              out = out code(run, norm) (mark ? "\001" substr(s, i, j - i) "\002" : substr(s, i, j - i))
              run = ""; i = j
            } else { run = run c; i++ }
          }
          return out code(run, norm)
        }
        # squeeze <s>: read_line() output (marked) with whitespace outside the
        # marks dropped, but one space kept between two word characters or
        # two operator characters, and a trailing comma dropped before `]` or
        # `}`, and before `)` when its group holds another top-level comma
        # and no `<` or `|` (`(a,)` keeps it); a `)` closing a group opened
        # before the run keeps its comma.
        function punct(c) { return c != "" && index("&|.:<>=!+-*/%^", c) > 0 }
        function squeeze(s,   out, n, i, c, b, lit, ws, depth, cnt, odd) {
          out = ""; n = length(s); lit = 0; ws = 0; depth = 0; cnt[0] = 0; odd[0] = 0
          for (i = 1; i <= n; i++) {
            c = substr(s, i, 1)
            if (lit) { out = out c; if (c == "\002") lit = 0; continue }
            if (c == " " || c == "\t") { ws = 1; continue }
            # One space stays between two word characters and between two
            # operator characters (`& &` is not `&&`, `: :` not `::`).
            b = substr(out, length(out), 1)
            if (ws && ((word(b) && word(c)) || (punct(b) && punct(c)))) out = out " "
            ws = 0
            if (c == "\001") { lit = 1; out = out c; continue }
            # `odd`: a `<` or `|` at the group depth (generics, closures),
            # whose commas are no top-level commas of the group.
            if (c == "(" || c == "[" || c == "{") { depth++; cnt[depth] = 0; odd[depth] = 0 }
            else if (c == ",") cnt[depth]++
            else if (c == "<" || c == "|") odd[depth] = 1
            else if (c == ")" || c == "]" || c == "}") {
              # A `)` closing a group opened before the run (depth 0) keeps
              # its comma: the run cannot see that group whole.
              if (substr(out, length(out), 1) == "," && (c != ")" || (depth > 0 && cnt[depth] >= 2 && !odd[depth]))) out = substr(out, 1, length(out) - 1)
              if (depth > 0) depth--; else { cnt[0] = 0; odd[0] = 0 }
            }
            out = out c
          }
          return out
        }
        # take <pool> <text>: pop an unpaired removed line pooled under
        # <text>, or 0.
        function take(P, t,   m, a, j) {
          m = split(P[t], a, " ")
          for (j = 1; j <= m; j++) if (!rused[a[j]]) { rused[a[j]] = 1; return a[j] + 0 }
          return 0
        }
        # pair_text <class> <text>: the text a line of <class> pairs on: as it
        # is inside a multi-line literal (`x`), indentation off at a literal
        # left open at the line end (`s`), else trailing whitespace off too.
        function pair_text(k, s) { return k == "x" ? s : k == "s" ? ltrim(s) : trim(s) }
        # group <class>: the pool a line of <class> pairs in: a line inside a
        # multi-line literal or block comment pairs only with its own kind.
        function group(k) { return k == "x" ? "x:" : k == "c" ? "c:" : "n:" }
        # in_block <class>: a line inside a multi-line literal or block
        # comment, which no run takes.
        function in_block(k) { return k == "x" || k == "c" }
        BEGIN { rank["s"] = 1; rank["c"] = 2; rank["x"] = 3 }
        FNR == 1 { part++ }
        # Watched lines now and in the base: `<file> <line> <kind> <name>`.
        part == 1 { if (NF) { if (!(($1 "\t" $2) in nowc)) nowc[$1 "\t" $2] = $3; if ($3 != "helper") direct[$1 "\t" $2] = 1; nowkn[$1 "\t" $2] = nowkn[$1 "\t" $2] SUBSEP $3 " " $4 } next }
        part == 2 { if (NF) { was[$1 "\t" $2] = 1; waskn[$1 "\t" $2] = waskn[$1 "\t" $2] SUBSEP $3 " " $4 } next }
        # Forwarder methods here: `<file> <start> <end> <name>`.
        part == 3 { if (NF) { nb[$1]++; bs[$1, nb[$1]] = $2 + 0; be[$1, nb[$1]] = $3 + 0; bn[$1, nb[$1]] = $4; fwdn[$1, $4] = 1 } next }
        # Helper calls: `<file> <start> <end> <IO fn file> <IO fn start>`.
        part == 4 { if (NF) { nh[$1]++; hs[$1, nh[$1]] = $2 + 0; he[$1, nh[$1]] = $3 + 0; hf[$1, nh[$1]] = $4; ht[$1, nh[$1]] = $5 + 0 } next }
        # Every fn: `<file> <start> <end> <name> <owner>`, owner `-` for a
        # free fn of the file module (`fend`, `fname`); all by file for home().
        part == 5 {
          if (!NF) next
          nfn[$1]++; fat[$1, nfn[$1]] = $2 + 0; fto[$1, nfn[$1]] = $3 + 0; fown[$1, nfn[$1]] = $5; fnm[$1, nfn[$1]] = $4
          if ($5 == "-") { fend[$1, $2 + 0] = $3 + 0; fname[$1, $2 + 0] = $4 }
          next
        }
        # `impl Signex` methods in the base: `<file> <start> <end> <name>`.
        # and the top-level free fns of the base: `<file> <start> <end> <name> free`.
        part == 6 {
          if (NF == 5 && $5 == "free") basefree[$1, $4] = 1
          else if (NF) { nm[$1, $4]++; ms[$1, $4, nm[$1, $4]] = $2 + 0; me[$1, $4, nm[$1, $4]] = $3 + 0 }
          next
        }
        # Multi-line literals and block comments, here (N) and in the base
        # (B): the class of each line (`cls`): `x` after the first line of a
        # string or raw string, `c` after the first line of a block comment,
        # `s` the first line of a string; the higher rank wins.
        part == 7 {
          if (!NF) next
          for (l = $3 + 0; l <= $4 + 0; l++) {
            k = (l == $3 + 0) ? ($5 == "x" ? "s" : "") : $5
            if (k != "" && rank[k] > rank[cls[$1, $2 "\t" l]]) cls[$1, $2 "\t" l] = k
          }
          next
        }
        # Every removed line (`rw`: watched in the base; pooled by its class
        # under its text and, outside multi-line literals and comments, under
        # that text with the `self` reading) and added line, by place.
        $1 == "R" {
          nr++; rf[nr] = $2; rl[nr] = $3 + 0; rt[nr] = text(7); rid[$2 "\t" rl[nr]] = nr
          rk[nr] = cls["B", $2 "\t" $3]
          if (($2 "\t" $3) in was) {
            rw[nr] = 1; t1 = group(rk[nr]) pair_text(rk[nr], rt[nr])
            pool[t1] = pool[t1] " " nr
            if (rk[nr] == "" || rk[nr] == "s") {
              t2 = group(rk[nr]) read_line(pair_text(rk[nr], rt[nr]), 0, 1)
              if (t2 != t1) pool[t2] = pool[t2] " " nr
            }
          }
          next
        }
        $1 == "A" {
          nadd++; xf[nadd] = $2; xl[nadd] = $3 + 0; xt[nadd] = text(5); xid[$2 "\t" xl[nadd]] = nadd
          xk[nadd] = cls["N", $2 "\t" $3]
          if (($2 "\t" $3) in nowc) { na++; af[na] = $2; al[na] = $3 + 0; ak[na] = nowc[$2 "\t" $3]; at[na] = trim(text(5)); ax[na] = nadd; wix[nadd] = na }
        }
        # covered <added ids> <removed ids>: each hit kind and callee watched
        # on those added lines is watched on one of those removed lines.
        function covered(xs, rs,   a, b, m, q, i, j, have, all) {
          m = split(rs, a, " "); all = ""
          for (i = 1; i <= m; i++) all = all waskn[rf[a[i]] "\t" rl[a[i]]]
          q = split(all, b, SUBSEP); for (j = 2; j <= q; j++) have[b[j]] = 1
          m = split(xs, a, " ")
          for (i = 1; i <= m; i++) {
            q = split(nowkn[xf[a[i]] "\t" xl[a[i]]], b, SUBSEP)
            for (j = 2; j <= q; j++) if (!(b[j] in have)) return 0
          }
          return 1
        }
        # run_move <i> <own>: pair the run holding watched added line i, if
        # any; with <own>, only an added run wholly in the home() fn of line
        # i, with a removed run wholly in the base method of that name.
        function run_move(i, own,   x, f, l, s, len, m, ids, rs, kk, cand, c, r, rlen, ok, t, y, ya, h) {
          x = ax[i]; f = xf[x]; l = xl[x]
          if (own && (h = home(f, l)) == "") return 0
          for (s = l - 3; s <= l; s++) for (len = l - s + 1; len <= 4; len++) {
            ids = ""; kk = ""; ok = 1
            for (m = s; m < s + len && ok; m++) {
              y = xid[f "\t" m]
              if (y == "" || xused[y] || in_block(xk[y]) || (own && home(f, m) != h)) ok = 0; else { ids = ids " " y; kk = kk " " read_line(xt[y], 1, 0) }
            }
            if (!ok) continue
            kk = squeeze(kk)
            if (!(kk in runs)) continue
            c = split(runs[kk], cand, " ")
            for (t = 1; t <= c; t++) {
              split(cand[t], r, ":"); rlen = r[2] + 0; rs = ""; ok = 1
              for (m = 0; m < rlen && ok; m++) { if (rused[r[1] + m] || (own && !in_base_method(f, h, r[1] + m))) ok = 0; else rs = rs " " (r[1] + m) }
              if (!ok || !covered(ids, rs)) continue
              for (m = 0; m < rlen; m++) rused[r[1] + m] = 1
              split(ids, ya, " ")
              for (m in ya) { xused[ya[m]] = 1; if (ya[m] in wix) partner[wix[ya[m]]] = rs }
              return 1
            }
          }
          return 0
        }
        # in_base_method <file> <name> <removed id>: the removed line lies in
        # the base method <name> of <file>.
        function in_base_method(f, name, r,   j) {
          if (!((f, name) in nm) || rf[r] != f) return 0
          for (j = 1; j <= nm[f, name]; j++) if (ms[f, name, j] <= rl[r] && rl[r] <= me[f, name, j]) return 1
          return 0
        }
        # home <file> <line>: the name of the outermost fn of <file> holding
        # <line>, if it is a free fn of the file module named as a base
        # method of <file> and as a forwarder candidate here; else "".
        function home(f, l,   j, b, n) {
          if ((f, l) in homec) return homec[f, l]
          b = 0
          for (j = 1; j <= nfn[f]; j++)
            if (fat[f, j] <= l && l <= fto[f, j] && (!b || fat[f, j] < fat[f, b] || (fat[f, j] == fat[f, b] && fto[f, j] > fto[f, b]))) b = j
          n = (b && fown[f, b] == "-" && ((f, fnm[f, b]) in nm) && ((f, fnm[f, b]) in fwdn)) ? fnm[f, b] : ""
          homec[f, l] = n
          return n
        }
        # take_own <pool> <text> <file> <name>: take() limited to removed
        # lines of the base method <name> of <file>.
        function take_own(P, t, f, name,   m, a, j) {
          m = split(P[t], a, " ")
          for (j = 1; j <= m; j++) if (!rused[a[j]] && in_base_method(f, name, a[j])) { rused[a[j]] = 1; return a[j] + 0 }
          return 0
        }
        # forwarder <i>: added line i is the one forwarder of a free fn whose
        # watched lines all paired, one at least as a move, each with a
        # removed line of the base method of the same name and file.
        function forwarder(i,   f, l, j, m, q, a, name, s, n, ok) {
          f = af[i]; l = al[i]
          if ((f "\t" l) in direct) return 0
          if (at[i] !~ /^[A-Za-z_][A-Za-z0-9_]*[(]self([ \t,][][A-Za-z0-9_, \t()]*)?[)]$/) return 0
          name = substr(at[i], 1, index(at[i], "(") - 1)
          ok = 0
          for (j = 1; j <= nb[f]; j++) if (bs[f, j] < l && l < be[f, j] && bn[f, j] == name) ok = 1
          if (!ok) return 0
          s = 0; n = 0
          for (j = 1; j <= nh[f]; j++) {
            if (hs[f, j] > l || l > he[f, j]) continue
            if (hf[f, j] != f || fname[f, ht[f, j]] != name || (s && s != ht[f, j])) return 0
            s = ht[f, j]; n++
          }
          if (!n || ((f, s) in forwarded)) return 0
          n = 0
          for (j = 1; j <= na; j++) {
            if (af[j] != f || al[j] < s || al[j] > fend[f, s]) continue
            if (bad[j] || !(j in partner)) return 0
            q = split(partner[j], a, " ")
            for (m = 1; m <= q; m++) if (!in_base_method(f, name, a[m])) return 0
            n++
          }
          if (!n) return 0
          # A free fn `name` the base already had: its every watched line is
          # an added line paired as a move, none stayed.
          if ((f, name) in basefree)
            for (m = s; m <= fend[f, s]; m++)
              if (((f "\t" m) in nowc) && (!((f "\t" m) in xid) || !xused[xid[f "\t" m]])) return 0
          forwarded[f, s] = 1
          return 1
        }
        END {
          # Own single lines first: a line in its home() fn `name` takes a
          # removed line of the base method `name` of its file before any
          # other, so identical lines of two moved methods each pair in
          # their own.
          for (i = 1; i <= na; i++) {
            x = ax[i]; h = home(af[i], al[i])
            if (h != "" && (r = take_own(pool, group(xk[x]) pair_text(xk[x], xt[x]), af[i], h))) { xused[x] = 1; partner[i] = " " r }
          }
          # Runs: every run of up to 4 consecutive removed lines, none
          # inside a multi-line literal or block comment and one at least
          # watched in the base, by its squeezed text (lines joined by a
          # space), as it is and with the `self` reading.
          for (r = 1; r <= nr; r++) {
            k1 = ""; k2 = ""; w = 0
            for (len = 1; len <= 4; len++) {
              y = rid[rf[r] "\t" (rl[r] + len - 1)]
              if (y == "" || in_block(rk[y])) break
              k1 = k1 " " read_line(rt[y], 1, 0); k2 = k2 " " read_line(rt[y], 1, 1); w = w || rw[y]
              if (!w) continue
              s1 = squeeze(k1); s2 = squeeze(k2)
              runs[s1] = runs[s1] " " r ":" len
              if (s2 != s1) runs[s2] = runs[s2] " " r ":" len
            }
          }
          # Own runs before any line pairs elsewhere: an identical removed
          # line outside the method must not take a line whose own partner
          # is a run of its method.
          for (i = 1; i <= na; i++) if (!xused[ax[i]]) run_move(i, 1)
          # Then the rest: single lines, then runs, with any partner.
          for (i = 1; i <= na; i++) {
            x = ax[i]; if (xused[x]) continue
            r = take(pool, group(xk[x]) pair_text(xk[x], xt[x]))
            if (r) { xused[x] = 1; partner[i] = " " r } else bad[i] = 1
          }
          for (i = 1; i <= na; i++) if (bad[i] && !xused[ax[i]] && run_move(i, 0)) bad[i] = 0
          for (i = 1; i <= na; i++) if (bad[i] && xused[ax[i]]) bad[i] = 0
          for (i = 1; i <= na; i++) if (bad[i] && !forwarder(i)) print "    " af[i] ":" al[i] "  " ak[i]
        }' <(printf '\n%s\n' "$watched") <(printf '\n%s\n' "$base_hits") <(printf '\n%s\n' "$forwarders") \
          <(printf '\n%s\n' "$(awk -F'\t' -v OFS='\t' '$1 == "hit" || $1 == "link" { print $2, $3, $5, $8, $9 }' <<<"$derived")") \
          <(printf '\n%s\n' "$fns") <(printf '\n%s\n%s\n' "$base_methods" "$base_free") \
          <(printf '\n%s\n%s\n' "$ranges" "$base_ranges") <(printf '%s\n' "$changed") | sort -u)"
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
