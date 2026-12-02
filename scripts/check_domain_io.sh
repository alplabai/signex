#!/usr/bin/env bash
#
# Domain IO, the type-resolved half of the IO census (#2431, #3478, ADR-0006
# "One IO path"). Both halves enforce one rule with one baseline: the census
# (scripts/check_io_census.sh) counts every production IO site against
# scripts/io-census-baseline.txt; this script makes sure the census sees every
# call clippy's bans resolve in the DOMAIN crates (scripts/check_arch_guard.sh),
# so a renamed or glob import cannot hide one. It has no list of its own.
#
# Clippy's `disallowed-methods` with the ban list in
# scripts/domain-clippy/clippy.toml (std::fs, Path probes,
# Instant/SystemTime/chrono ::now, Uuid::now_v7/new_v4,
# reqwest::blocking::get and blocking Client::get/post/execute) runs over
# their lib and bin targets, so tests are exempt. Every hit must sit on a
# line the census counts (`check_io_census.sh --hits`); a hit the census does
# not see fails, and the fix is to write the call so the census rules see it
# (a plain path, no renamed import) or to extend a rule in
# scripts/io-census/rules/. Whether the counted site may exist at all is the
# census baseline's question, not this script's.
#
# Usage: scripts/check_domain_io.sh
# DOMAIN_IO_CLIPPY_JSON=<file> reads clippy's JSON from a file and
# DOMAIN_IO_CENSUS_HITS=<file> reads the census hits from a file
# (scripts/test_check_domain_io.sh).
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
cd "$ROOT"

# The one DOMAIN list lives in check_arch_guard.sh.
domain_crates() {
  awk '/^DOMAIN=\(/ { on = 1; next } on && /^\)/ { exit } on' scripts/check_arch_guard.sh \
    | tr -s '[:space:]' '\n' | grep -v '^$'
}

clippy_json() {
  if [[ -n "${DOMAIN_IO_CLIPPY_JSON:-}" ]]; then
    cat "$DOMAIN_IO_CLIPPY_JSON"
    return
  fi
  local args=() crate
  while IFS= read -r crate; do args+=(-p "$crate"); done < <(domain_crates)
  if [[ ${#args[@]} -eq 0 ]]; then
    echo "Domain IO gate: FAIL — no DOMAIN list in scripts/check_arch_guard.sh." >&2
    exit 2
  fi
  CLIPPY_CONF_DIR="$ROOT/scripts/domain-clippy" \
    cargo clippy --locked --all-features --message-format=json "${args[@]}"
}

census_hits() {
  if [[ -n "${DOMAIN_IO_CENSUS_HITS:-}" ]]; then
    cat "$DOMAIN_IO_CENSUS_HITS"
    return
  fi
  bash scripts/check_io_census.sh --hits
}

# A build or census error must fail the gate, never read as "no hits".
if ! json="$(clippy_json)"; then
  echo "Domain IO gate: FAIL — clippy did not build the DOMAIN crates."
  exit 2
fi
if ! counted="$(census_hits)"; then
  echo "Domain IO gate: FAIL — the IO census could not list its hits."
  exit 2
fi

# `<file>:<line>\t<message>`, one row per banned call clippy resolved.
found="$(
  jq -r '
    select(.reason == "compiler-message") | .message
    | select(.code.code == "clippy::disallowed_methods")
    | (.spans[] | select(.is_primary)) as $s
    | "\($s.file_name):\($s.line_start)\t\(.message)"
  ' <<<"$json" | tr -d '\r' | sort -u
)"
# A clippy hit is counted when it sits inside the lines of a census hit in the
# same file (clippy points at a method's name, the census at the whole call).
unseen="$(awk -F'\t' '
  FNR == NR { if (NF >= 4) { n[$1]++; s[$1, n[$1]] = $2; e[$1, n[$1]] = $4 } next }
  NF {
    split($1, at, ":"); f = at[1]; l = at[2] + 0
    for (i = 1; i <= n[f]; i++) if (s[f, i] <= l && l <= e[f, i]) next
    print $1 "\t" $2
  }
' <(printf '%s\n' "$counted") <(printf '%s\n' "$found"))"

# Test code by the census's own definition (scripts/io-census/utils/in-test.yml)
# that a test feature builds into the lib target is not the census's either.
if [[ -n "$unseen" && -z "${DOMAIN_IO_CENSUS_HITS:-}" ]]; then
  files=()
  while IFS= read -r f; do files+=("$f"); done < <(cut -d: -f1 <<<"$unseen" | sort -u)
  test_lines="$(ast-grep scan -c scripts/io-census/sgconfig.yml --json=stream --inline-rules '
id: domain-io-test-line
language: rust
rule:
  kind: identifier
  matches: in-test' "${files[@]}" | jq -r '"\(.file | gsub("\\\\"; "/")):\(.range.start.line + 1)"' | sort -u)" \
    || { echo "Domain IO gate: FAIL — ast-grep could not read the test code."; exit 2; }
  unseen="$(awk -F'\t' 'FNR == NR { t[$0] = 1; next } NF && !($1 in t)' <(printf '%s\n' "$test_lines") <(printf '%s\n' "$unseen"))"
fi
unseen="$(awk -F'\t' 'NF { print "  " $1 "  " $2 }' <<<"$unseen")"

if [[ -n "$unseen" ]]; then
  echo "Domain IO gate: FAIL — IO in a DOMAIN crate that the IO census does not count (a renamed or glob import?); write the call plainly or extend scripts/io-census/rules/:"
  printf '%s\n' "$unseen"
  exit 1
fi
echo "Domain IO gate: OK — the IO census counts all $(grep -c . <<<"$found" || true) banned calls clippy finds in the DOMAIN crates."
