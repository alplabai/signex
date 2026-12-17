#!/usr/bin/env bash
#
# Domain IO, the type-resolved half of the IO census (#2431, #3478, ADR-0006
# "One IO path"). Both halves enforce one rule with one baseline: the census
# (scripts/check_io_census.sh) counts every production IO site against
# scripts/io-census-baseline.txt; this script makes sure the census sees every
# call clippy's bans resolve in the DOMAIN crates (role "domain", read by
# scripts/crate_roles.sh),
# so a renamed or glob import cannot hide one. It has no list of its own.
#
# Clippy's `disallowed-methods` with the ban list in
# scripts/domain-clippy/clippy.toml (std::fs, Path probes,
# Instant/SystemTime/chrono ::now, Uuid::now_v7/new_v4,
# reqwest::blocking::get and blocking Client::get/post/execute) runs over
# their lib and bin targets, so tests are exempt. Every hit must be counted by
# its own census hit of the same kind (`check_io_census.sh --hits`, matching
# below); a hit the census does not count fails, and the fix is to write the call so the census rules see it
# (a plain path, no renamed import) or to extend a rule in
# scripts/io-census/rules/. Whether the counted site may exist at all is the
# census baseline's question, not this script's.
#
# Usage: scripts/check_domain_io.sh
# DOMAIN_IO_CLIPPY_JSON=<file> reads clippy's JSON from a file,
# DOMAIN_IO_CENSUS_HITS=<file> reads the census hits from a file and
# DOMAIN_IO_SHELL_OWN=<file> replaces scripts/io-census/shell-own.txt
# (scripts/test_check_domain_io.sh).
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
cd "$ROOT"

# The domain crates: role "domain" in their Cargo.toml (scripts/crate_roles.sh).
domain_crates() {
  bash scripts/crate_roles.sh domain
}

clippy_json() {
  if [[ -n "${DOMAIN_IO_CLIPPY_JSON:-}" ]]; then
    cat "$DOMAIN_IO_CLIPPY_JSON"
    return
  fi
  local args=() crate
  while IFS= read -r crate; do args+=(-p "$crate"); done < <(domain_crates)
  if [[ ${#args[@]} -eq 0 ]]; then
    echo "Domain IO gate: FAIL — no crate has role \"domain\" (scripts/crate_roles.sh)." >&2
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
    | "\($s.file_name):\($s.line_start):\($s.column_start)\t\(.message)"
  ' <<<"$json" | tr -d '\r' | sort -u | sort -t: -k1,1 -k2,2n -k3,3n
)"
# A clippy hit is counted by one census hit of its kind (fs and Path calls:
# file; `now`: clock; Uuid: random; reqwest: network) in the same file whose
# lines hold it (clippy points at a method's name, the census at the whole
# call). The innermost such hit is taken and each census hit counts one call,
# so a renamed call inside a counted call of another kind, or a second call
# on the line of a counted one, is still unseen.
unseen="$(awk -F'\t' '
  FNR == NR { if (NF >= 4) { n[$1]++; s[$1, n[$1]] = $2 + 0; k[$1, n[$1]] = $3; e[$1, n[$1]] = $4 + 0 } next }
  NF {
    split($1, at, ":"); f = at[1]; l = at[2] + 0
    if ($2 ~ /std::fs::|std::path::Path::/) want = "file"
    else if ($2 ~ /::now`/) want = "clock"
    else if ($2 ~ /uuid::Uuid::/) want = "random"
    else if ($2 ~ /reqwest::/) want = "network"
    else want = ""
    best = 0
    for (i = 1; i <= n[f]; i++) {
      if (k[f, i] != want || used[f, i] || s[f, i] > l || l > e[f, i]) continue
      if (!best || e[f, i] - s[f, i] < e[f, best] - s[f, best]) best = i
    }
    if (best) used[f, best] = 1
    else print f ":" l "\t" $2
  }
' <(printf '%s\n' "$counted") <(printf '%s\n' "$found"))"

# A shell-own path (scripts/io-census/shell-own.txt) is left out of the census
# on purpose, so its calls are not the census's to count either. The census
# checks that file's form and prints every change to it for review. A domain
# crate holds such a path only until ADR-0006 slice 5a moves its adapter out
# (crates/signex-library/src/io_ports).
shell_own_file="${DOMAIN_IO_SHELL_OWN:-scripts/io-census/shell-own.txt}"
# A list that cannot be read must fail the gate, never read as "no path" or
# "every path".
if [[ ! -f "$shell_own_file" || ! -r "$shell_own_file" ]]; then
  echo "Domain IO gate: FAIL — cannot read the shell-own list $shell_own_file."
  exit 2
fi
if [[ -n "$unseen" ]]; then
  unseen="$(awk -F'\t' '
    FILENAME == ARGV[1] { sub(/\r$/, ""); if ($0 !~ /^[[:space:]]*(#|$)/) own[$1] = 1; next }
    NF {
      split($1, at, ":")
      for (p in own) if (at[1] == p || index(at[1], p "/") == 1) next
      print
    }
  ' "$shell_own_file" <(printf '%s\n' "$unseen"))"
fi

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
