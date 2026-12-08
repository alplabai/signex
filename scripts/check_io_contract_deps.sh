#!/usr/bin/env bash
#
# signex-io dependency allowlist (ADR-0006, "Crates of the IO path", decided
# 2026-12-07). The IO contract crate depends only on serde and sha2, plus
# unicode-normalization once a key fold lives in it. Any other normal or
# build dependency (optional ones, which features turn on, included) fails;
# adding one needs a maintainer's approval and an edit of ALLOWED below.
# Dev-dependencies are exempt.
#
# Usage:
#   scripts/check_io_contract_deps.sh    # exit 1 on a dependency off the list
#
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
CRATE=signex-io
ALLOWED='["serde", "sha2"]'

meta="$(cd "$ROOT" && cargo metadata --format-version 1 --no-deps)"

# jq.exe on Windows ends lines with CRLF; strip it.
found="$(jq -r --arg crate "$CRATE" '[.packages[] | select(.name == $crate)] | length' <<<"$meta" | tr -d '\r')"
if [[ "$found" != 1 ]]; then
  echo "signex-io deps: crate $CRATE not found in the workspace" >&2
  exit 1
fi

extra="$(jq -r --arg crate "$CRATE" --argjson allowed "$ALLOWED" '
  .packages[] | select(.name == $crate) | .dependencies[]
  | select(.kind != "dev")
  | select(.name as $n | $allowed | index($n) | not)
  | "\(.name) (\(.kind // "normal"))"
' <<<"$meta" | tr -d '\r')"

if [[ -n "$extra" ]]; then
  echo "signex-io deps: dependencies off the ADR-0006 allowlist ($ALLOWED):" >&2
  printf '%s\n' "$extra" | sed 's/^/  /' >&2
  exit 1
fi
echo "signex-io deps: OK"
