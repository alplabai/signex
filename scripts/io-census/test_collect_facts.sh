#!/usr/bin/env bash
#
# Control for scripts/io-census/collect_facts.sh on REAL lint output (not
# canned facts): a fixture repository with a root workspace and a nested one
# (crates/signex-cell-worker, as in signex) that calls into a root crate by
# path. The facts must name every file relative to the repository root, so
# the census counts the nested workspace's calls, its own and those into the
# root crate. Needs the lint toolchain (cargo-dylint, dylint-link, the
# nightly in tools/dylint/signex_arch/rust-toolchain.toml); CI runs it on
# Linux next to the lint's own tests.
set -euo pipefail

HERE="$(cd "$(dirname "$0")" && pwd)"
CENSUS="$HERE/../check_io_census.sh"
COLLECT="$HERE/collect_facts.sh"
TMP="$(mktemp -d)"
trap 'rm -rf "$TMP"' EXIT
t="$TMP/repo"
put() { mkdir -p "$(dirname "$t/$1")"; printf '%s\n' "$2" > "$t/$1"; }

put Cargo.toml '[workspace]
resolver = "2"
members = ["crates/demo", "crates/tr", "crates/imp", "crates/user"]
exclude = ["crates/signex-cell-worker"]'
# A trait (tr), an impl of it (imp) and a dyn caller (user) that depends on
# the trait only, not on the impl.
put crates/tr/Cargo.toml '[package]
name = "tr"
version = "0.1.0"
edition = "2021"'
put crates/tr/src/lib.rs 'pub trait Runner { fn run(&self) -> usize; }'
put crates/imp/Cargo.toml '[package]
name = "imp"
version = "0.1.0"
edition = "2021"

[dependencies]
tr = { path = "../tr" }'
put crates/imp/src/lib.rs 'pub struct Imp;
impl tr::Runner for Imp { fn run(&self) -> usize { 0 } }'
put crates/user/Cargo.toml '[package]
name = "user"
version = "0.1.0"
edition = "2021"

[dependencies]
tr = { path = "../tr" }'
put crates/user/src/lib.rs 'pub fn go(r: &dyn tr::Runner) -> usize { r.run() }
pub fn g<R: tr::Runner>(r: &R) -> usize { r.run() }'
put crates/demo/Cargo.toml '[package]
name = "demo"
version = "0.1.0"
edition = "2021"'
put crates/demo/src/lib.rs 'pub fn read_it() -> usize { std::fs::read("a").map(|v| v.len()).unwrap_or(0) }
pub fn load() -> usize { read_it() }'
put crates/signex-cell-worker/Cargo.toml '[package]
name = "signex-cell-worker"
version = "0.1.0"
edition = "2021"

[workspace]

[dependencies]
demo = { path = "../demo" }'
put crates/signex-cell-worker/src/main.rs 'fn own() -> usize { std::fs::read("b").map(|v| v.len()).unwrap_or(0) }
fn main() { let _ = own() + demo::read_it(); }'
put scripts/io-census/shell-own.txt '# no shell-own paths'
put scripts/io-census-baseline.txt 'demo file 1
demo helper 1
signex-cell-worker file 1
signex-cell-worker helper 2'
# Lockfiles first, as a real tree commits them (they are part of the keys).
(cd "$t" && cargo generate-lockfile -q && cd crates/signex-cell-worker && cargo generate-lockfile -q)
git -C "$t" init -q
git -C "$t" -c user.name=t -c user.email=t@t add -A
git -C "$t" -c user.name=t -c user.email=t@t commit -qm fixture

failures=0
check() { if "$@"; then :; else echo "FAIL  $*"; failures=$((failures + 1)); fi; }

IO_CENSUS_ROOT="$t" bash "$COLLECT" -o "$TMP/facts.jsonl" --cell-worker
# Every call fact names its file under the repository root.
bad="$(jq -r 'select(.fact == "call" and (.file | startswith("crates/") | not)) | .file' "$TMP/facts.jsonl" | sort -u)"
check test -z "$bad"
[[ -z "$bad" ]] || printf '      not root-relative: %s\n' $bad
# The nested workspace's call into the root crate resolves to its place.
into_root="$(jq -r 'select(.fact == "call" and .file == "crates/signex-cell-worker/src/main.rs" and .callee_file == "crates/demo/src/lib.rs") | .name' "$TMP/facts.jsonl")"
check test "$into_root" = read_it
status=0
(cd "$t" && IO_CENSUS_ROOT="$t" IO_CENSUS_FACTS="$TMP/facts.jsonl" bash "$CENSUS" --report "$TMP/report") >"$TMP/out" 2>&1 || status=$?
check test "$status" -eq 0
check grep -qxF 'signex-cell-worker src/main.rs::main helper 2' "$TMP/report"
check grep -qxF 'demo src/lib.rs::load helper 1' "$TMP/report"
(cd "$t" && IO_CENSUS_ROOT="$t" IO_CENSUS_FACTS="$TMP/facts.jsonl" bash "$CENSUS") >>"$TMP/out" 2>&1 || status=$?
check test "$status" -eq 0

# Incremental (--reuse): change the root crate the worker depends on (its IO
# function moves two lines down). The worker is relinted as a dependent, and
# the facts equal a full run's on the changed tree.
put crates/demo/src/lib.rs '// moved
// down
pub fn read_it() -> usize { std::fs::read("a").map(|v| v.len()).unwrap_or(0) }
pub fn load() -> usize { read_it() }'
IO_CENSUS_ROOT="$t" bash "$COLLECT" -o "$TMP/incremental.jsonl" --cell-worker --reuse "$TMP/facts.jsonl" 2>"$TMP/incremental.err" || cat "$TMP/incremental.err" >> "$TMP/out"
check grep -q 'relinting 2 crate(s): demo signex-cell-worker' "$TMP/incremental.err"
IO_CENSUS_ROOT="$t" bash "$COLLECT" -o "$TMP/full.jsonl" --cell-worker 2>/dev/null
check cmp -s <(jq -c 'select(.fact == "call" or .fact == "impl")' "$TMP/incremental.jsonl" | sort) \
  <(jq -c 'select(.fact == "call" or .fact == "impl")' "$TMP/full.jsonl" | sort)
check cmp -s <(jq -c 'select(.fact == "meta")' "$TMP/incremental.jsonl") <(jq -c 'select(.fact == "meta")' "$TMP/full.jsonl")
# A change to a crate nothing depends on relints that crate only.
put crates/signex-cell-worker/src/main.rs '// edited
fn own() -> usize { std::fs::read("b").map(|v| v.len()).unwrap_or(0) }
fn main() { let _ = own() + demo::read_it(); }'
IO_CENSUS_ROOT="$t" bash "$COLLECT" -o "$TMP/incremental2.jsonl" --cell-worker --reuse "$TMP/full.jsonl" 2>"$TMP/incremental2.err" || cat "$TMP/incremental2.err" >> "$TMP/out"
check grep -q 'relinting 1 crate(s): signex-cell-worker' "$TMP/incremental2.err"
status=0
(cd "$t" && IO_CENSUS_ROOT="$t" IO_CENSUS_FACTS="$TMP/incremental2.jsonl" bash "$CENSUS") >>"$TMP/out" 2>&1 || status=$?
check test "$status" -eq 0
# Old facts of a crate the tree no longer has (deleted, or renamed to another
# folder) are dropped: here a reused file that still carries such a crate.
{ cat "$TMP/incremental2.jsonl"
  printf '%s\n' '{"fact":"crate-key","crate":"ghost","key":"x"}' \
    '{"fact":"call","file":"crates/ghost/src/lib.rs","line":1,"end":1,"col":1,"name":"read_it","callee_file":"crates/demo/src/lib.rs","callee_line":3,"dyn":false,"callee":"demo::read_it"}'
} > "$TMP/with-ghost.jsonl"
IO_CENSUS_ROOT="$t" bash "$COLLECT" -o "$TMP/no-ghost.jsonl" --cell-worker --reuse "$TMP/with-ghost.jsonl" 2>"$TMP/no-ghost.err" || cat "$TMP/no-ghost.err" >> "$TMP/out"
check grep -q 'relinting 0 crate(s)' "$TMP/no-ghost.err"
check test "$(grep -c 'crates/ghost/' "$TMP/no-ghost.jsonl" || true)" -eq 0
# The IO names grow (the impl of a trait method starts doing IO in a crate the
# dyn caller does not depend on): the earlier facts never kept calls of that
# name, so the run is full, and the dyn call is in the facts. The census
# counts the impl's direct IO in the impl, not the dyn call (a port call).
put crates/imp/src/lib.rs 'pub struct Imp;
impl tr::Runner for Imp { fn run(&self) -> usize { std::fs::read("c").map(|v| v.len()).unwrap_or(0) } }'
IO_CENSUS_ROOT="$t" bash "$COLLECT" -o "$TMP/grown.jsonl" --cell-worker --reuse "$TMP/no-ghost.jsonl" 2>"$TMP/grown.err" || cat "$TMP/grown.err" >> "$TMP/out"
check grep -q 'full run: the IO function names grew (run)' "$TMP/grown.err"
# The dyn (line 1) and generic (line 2) calls are port calls: no impl, not
# unresolved.
port_calls="$(jq -r 'select(.fact == "call" and .file == "crates/user/src/lib.rs")
  | [.line, .name, .dyn, .unresolved, (.impl_file // "-")] | map(tostring) | join(" ")' "$TMP/grown.jsonl" | sort -u | tr '\n' ';')"
check test "$port_calls" = '1 run true false -;2 run true false -;'
(cd "$t" && IO_CENSUS_ROOT="$t" IO_CENSUS_FACTS="$TMP/grown.jsonl" bash "$CENSUS" --report "$TMP/report2") >>"$TMP/out" 2>&1 || true
check grep -qxF 'imp src/lib.rs::run file 1' "$TMP/report2"
check test "$(grep -cE '^user ' "$TMP/report2" || true)" -eq 0
# Facts of another lint config are no base for reuse: a full run.
printf '%s\n' '# changed' >> "$t/Cargo.toml"
IO_CENSUS_ROOT="$t" bash "$COLLECT" -o "$TMP/incremental3.jsonl" --cell-worker --reuse "$TMP/grown.jsonl" 2>"$TMP/incremental3.err" || cat "$TMP/incremental3.err" >> "$TMP/out"
check grep -q 'full run: the lint, its config, the manifests' "$TMP/incremental3.err"
# Negative control (#3999): under the real shell-own list, a project file read
# added to io_ports/capped_read.rs is counted, in the file and as a helper
# call at its caller. Each other listed path gets an IO-free stand-in.
put Cargo.toml '[workspace]
resolver = "2"
members = ["crates/demo", "crates/tr", "crates/imp", "crates/user", "crates/signex-app"]
exclude = ["crates/signex-cell-worker"]'
cp "$HERE/shell-own.txt" "$t/scripts/io-census/shell-own.txt"
while IFS= read -r p; do
  case "$p" in
    *.rs) put "$p" 'fn shell() {}' ;;
    *) mkdir -p "$t/$p" ;;
  esac
done < <(grep -vE '^[[:space:]]*(#|$)' "$HERE/shell-own.txt")
put crates/signex-app/Cargo.toml '[package]
name = "signex-app"
version = "0.1.0"
edition = "2021"'
put crates/signex-app/src/lib.rs 'pub mod io_ports;
pub fn open_project() -> usize { io_ports::capped_read::read_capped("p.snxprj") }'
put crates/signex-app/src/io_ports/mod.rs 'pub mod capped_read;'
put crates/signex-app/src/io_ports/capped_read.rs 'pub fn read_capped(path: &str) -> usize { std::fs::read(path).map(|v| v.len()).unwrap_or(0) }'
(cd "$t" && cargo generate-lockfile -q)
IO_CENSUS_ROOT="$t" bash "$COLLECT" -o "$TMP/project-read.jsonl" --cell-worker 2>"$TMP/project-read.err" || cat "$TMP/project-read.err" >> "$TMP/out"
(cd "$t" && IO_CENSUS_ROOT="$t" IO_CENSUS_FACTS="$TMP/project-read.jsonl" bash "$CENSUS" --report "$TMP/report3") >>"$TMP/out" 2>&1 || true
check grep -qxF 'signex-app src/io_ports/capped_read.rs::read_capped file 1' "$TMP/report3"
check grep -qxF 'signex-app src/lib.rs::open_project helper 1' "$TMP/report3"
if [[ $failures -ne 0 ]]; then
  sed 's/^/      /' "$TMP/out"
  echo "collect_facts controls: $failures check(s) failed"
  exit 1
fi
echo "collect_facts controls: OK"
