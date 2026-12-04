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
members = ["crates/demo"]
exclude = ["crates/signex-cell-worker"]'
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
if [[ $failures -ne 0 ]]; then
  sed 's/^/      /' "$TMP/out"
  echo "collect_facts controls: $failures check(s) failed"
  exit 1
fi
echo "collect_facts controls: OK"
