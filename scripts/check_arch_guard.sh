#!/usr/bin/env bash
#
# Architecture guard (ADR-0001 D5: "a boundary that is not machine-checked
# erodes"). Five rules, all read from `cargo metadata`:
#
#   1. Workspace edges are an allow-list. Every normal (non-dev, non-build)
#      dependency from one workspace crate on another must appear in
#      scripts/arch-edges.txt. Adding an edge is allowed — but it is a
#      deliberate, reviewed line in that file, not a side effect of a
#      Cargo.toml edit. Removing an edge from the code without removing its
#      line also fails, so the table stays the true graph.
#   2. Every workspace crate has a role from a closed vocabulary (ROLES
#      below), declared in its Cargo.toml as `[package.metadata.signex] role`
#      and read through scripts/crate_roles.sh (#3531, #3541).
#   3. Domain crates (role "domain") stay UI-free: no direct dependency on the
#      UI / GPU stack (UI_STACK below).
#   4. A domain crate depends only on domain crates (normal deps).
#   5. "mixed" only shrinks: the mixed crates are exactly those listed in
#      scripts/arch-mixed-crates.txt. A crate that becomes mixed (new, or from
#      a stricter role) fails; a listed crate that is no longer mixed fails
#      until its line is deleted.
#   Vocabulary and plan: docs/architecture/crate-roles.md.
#
# jq.exe on Windows ends lines with CRLF; it is stripped so a local run
# agrees with Linux CI.
#
# Dev-dependencies are exempt: a test may pull in anything.
#
# Usage:
#   scripts/check_arch_guard.sh            # check (CI); exit 1 on a violation
#   scripts/check_arch_guard.sh --generate # rewrite arch-edges.txt from the tree
#
# ARCH_GUARD_METADATA=<file> reads metadata JSON from a file instead of running
# cargo, and ARCH_GUARD_MIXED=<file> replaces the mixed list (both used by
# scripts/test_check_arch_guard.sh).
#
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
EDGES="${ARCH_GUARD_EDGES:-$ROOT/scripts/arch-edges.txt}"
MIXED="${ARCH_GUARD_MIXED:-$ROOT/scripts/arch-mixed-crates.txt}"

# The closed role vocabulary. `view`, `port` and `core` join when the first
# crate or module of that kind exists (#3531).
ROLES=(domain adapter app mixed)
# signex-cell-runtime is mixed, not domain: it is the host side of Python cells
# (worker processes, confinement, the runtime install), so it does IO by design.
# scripts/arch-edges.txt still keeps UI crates out of it (DECISIONS, 2026-11-28).
# Matched as exact names or, with a trailing *, as a prefix.
UI_STACK=(iced 'iced_*' wgpu 'wgpu-*' naga winit cryoglyph glyphon rfd signex-widgets signex-i18n signex-app)

metadata() {
  if [[ -n "${ARCH_GUARD_METADATA:-}" ]]; then
    cat "$ARCH_GUARD_METADATA"
  else
    (cd "$ROOT" && cargo metadata --format-version 1 --no-deps)
  fi
}

META="$(metadata)"

# "from -> to" for every normal intra-workspace dependency, sorted.
current_edges() {
  jq -r '
    [.packages[].name] as $ws
    | .packages[]
    | .name as $from
    | .dependencies[]
    | select(.kind == null)
    | select(.name as $n | $ws | index($n))
    | "\($from) -> \(.name)"
  ' <<<"$META" | tr -d '\r' | sort -u
}

# A table file's entries, one per line, without comments or blanks. `grep -v`
# exits 1 when every line is a comment, which `set -e` / pipefail would turn
# into a silent abort, so an all-comment table must read as empty.
table_lines() {
  [[ -f "$1" ]] || return 0
  { grep -v '^[[:space:]]*#' "$1" || true; } | tr -d '\r' \
    | sed 's/[[:space:]]*#.*$//; s/[[:space:]]*$//; /^[[:space:]]*$/d' | sort -u
}
table_edges() { table_lines "$EDGES"; }

if [[ "${1:-}" == "--generate" ]]; then
  # Keep the trailing `# ...` note of every edge that is still present, so a
  # regenerate does not drop recorded debt (e.g. `# known debt (#664)`).
  # Bash 3.2 (stock macOS) has no associative arrays, so the notes go
  # through a tab-separated temp file and awk does the lookup.
  notes_file="$(mktemp)"
  trap 'rm -f "$notes_file"' EXIT
  if [[ -f "$EDGES" ]]; then
    awk '!/^[[:space:]]*#/ && /#/ {
      i = index($0, "#"); edge = substr($0, 1, i - 1); sub(/[[:space:]]+$/, "", edge)
      print edge "\t  #" substr($0, i + 1)
    }' "$EDGES" > "$notes_file"
  fi
  generated="$(current_edges)"
  {
    echo "# Allowed workspace dependency edges (normal deps only)."
    echo "# Checked by scripts/check_arch_guard.sh. Add a line to add an edge."
    awk -F'\t' 'FILENAME == ARGV[1] { note[$1] = $2; next } $0 != "" { print $0 note[$0] }' \
      "$notes_file" - <<<"$generated"
  } > "$EDGES.tmp"
  mv "$EDGES.tmp" "$EDGES"
  echo "Wrote $(table_edges | grep -c .) edges to ${EDGES#"$ROOT"/}"
  exit 0
fi

fail=0

allowed="$(table_edges)"
actual="$(current_edges)"

while IFS= read -r edge; do
  [[ -z "$edge" ]] && continue
  echo "Arch guard: new workspace edge '$edge' is not in scripts/arch-edges.txt."
  echo "  If it is intended, add that line in the same PR so the review sees it."
  fail=1
done < <(comm -13 <(echo "$allowed") <(echo "$actual"))

while IFS= read -r edge; do
  [[ -z "$edge" ]] && continue
  echo "Arch guard: scripts/arch-edges.txt lists '$edge', which no Cargo.toml has any more."
  echo "  Delete the line so the table stays the real graph."
  fail=1
done < <(comm -23 <(echo "$allowed") <(echo "$actual"))

# `<crate>\t<role>` per workspace crate, from the one reader of the roles.
role_table="$(ARCH_GUARD_METADATA=<(printf '%s\n' "$META") bash "$ROOT/scripts/crate_roles.sh")"
# The role of a crate: "-" when it is not a workspace crate.
role_of() {
  awk -F'\t' -v c="$1" '$1 == c { print $2; found = 1 } END { if (!found) print "-" }' <<<"$role_table"
}

while IFS=$'\t' read -r crate role; do
  [[ -z "$crate" ]] && continue
  if [[ -z "$role" ]]; then
    echo "Arch guard: workspace crate '$crate' has no role."
    echo "  Add [package.metadata.signex] role = \"...\" to its Cargo.toml, one of: ${ROLES[*]}."
    echo "  See docs/architecture/crate-roles.md."
    fail=1
  elif [[ " ${ROLES[*]} " != *" $role "* ]]; then
    echo "Arch guard: workspace crate '$crate' has the unknown role '$role'; the roles are: ${ROLES[*]}."
    fail=1
  fi
done <<<"$role_table"

for crate in $(awk -F'\t' '$2 == "domain" { print $1 }' <<<"$role_table"); do
  deps="$(jq -r --arg c "$crate" '
    .packages[] | select(.name == $c) | .dependencies[]
    | select(.kind == null) | .name
  ' <<<"$META" | tr -d '\r')"
  while IFS= read -r dep; do
    [[ -z "$dep" ]] && continue
    for banned in "${UI_STACK[@]}"; do
      # shellcheck disable=SC2053 # glob match on purpose
      if [[ "$dep" == $banned ]]; then
        echo "Arch guard: domain crate '$crate' depends on '$dep' (UI/GPU stack)."
        echo "  Domain crates stay UI-free (ADR-0001); move the code to an app-side crate."
        fail=1
      fi
    done
    dep_role="$(role_of "$dep")"
    if [[ "$dep_role" != - && "$dep_role" != domain ]]; then
      echo "Arch guard: domain crate '$crate' depends on '$dep', whose role is '${dep_role:-none}'."
      echo "  A domain crate depends only on domain crates (#3531); move the code it needs into one."
      fail=1
    fi
  done <<<"$deps"
done

listed_mixed="$(table_lines "$MIXED")"
actual_mixed="$(awk -F'\t' '$2 == "mixed" { print $1 }' <<<"$role_table" | sort -u)"
while IFS= read -r crate; do
  [[ -z "$crate" ]] && continue
  echo "Arch guard: crate '$crate' is mixed but not listed in scripts/arch-mixed-crates.txt."
  echo "  The mixed crates only shrink (#3531): give it a stricter role (domain, adapter or app)."
  fail=1
done < <(comm -13 <(echo "$listed_mixed") <(echo "$actual_mixed"))
while IFS= read -r crate; do
  [[ -z "$crate" ]] && continue
  echo "Arch guard: scripts/arch-mixed-crates.txt lists '$crate', which is no longer a mixed crate."
  echo "  Delete the line so the list only shrinks."
  fail=1
done < <(comm -23 <(echo "$listed_mixed") <(echo "$actual_mixed"))

if [[ $fail -eq 0 ]]; then
  echo "Arch guard: OK — $(echo "$actual" | grep -c .) workspace edges match the table; every crate has a role; domain crates are UI-free and depend only on domain crates; $(echo "$actual_mixed" | grep -c .) mixed crates, as listed."
fi
exit $fail
