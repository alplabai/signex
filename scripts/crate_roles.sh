#!/usr/bin/env bash
#
# The architecture role of each workspace crate, the one source of truth for
# the gates that need it (#3531, #3541). A crate declares its role in its
# Cargo.toml:
#
#   [package.metadata.signex]
#   role = "domain"
#
# The vocabulary and the rules on it are in scripts/check_arch_guard.sh and
# docs/architecture/crate-roles.md.
#
# Usage:
#   scripts/crate_roles.sh          # `<crate>\t<role>` per workspace crate
#                                   # (role empty when missing)
#   scripts/crate_roles.sh <role>   # the crates with that role, one per line
#
# ARCH_GUARD_METADATA=<file> reads metadata JSON from a file instead of
# running cargo (the controls scripts).
#
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"

if [[ -n "${ARCH_GUARD_METADATA:-}" ]]; then
  meta="$(cat "$ARCH_GUARD_METADATA")"
else
  meta="$(cd "$ROOT" && cargo metadata --format-version 1 --no-deps)"
fi

# jq.exe on Windows ends lines with CRLF; strip it so callers agree with Linux.
jq -r --arg want "${1:-}" '
  .packages[]
  | [.name, (.metadata.signex.role // "" | tostring)]
  | select($want == "" or .[1] == $want)
  | if $want == "" then join("\t") else .[0] end
' <<<"$meta" | tr -d '\r' | sort
