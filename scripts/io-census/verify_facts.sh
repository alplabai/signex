#!/usr/bin/env bash
#
# verify_facts.sh <facts file> <commit> [--same-rules-as <rev>]: exit 0 when
# every run in the facts file was collected on <commit>'s tree (its meta tree
# key equals the key of <commit>'s tree), 1 otherwise. With --same-rules-as,
# also 1 when <commit> and <rev> differ in what decides the facts' names and
# their reading (scripts/io-census/, scripts/check_io_census.sh, tools/dylint,
# dylint.toml): facts collected under other rules cannot stand in for facts
# collected under <rev>'s. CI checks facts it downloads with it (trunk's
# Linux facts, used as the base's facts and for collect_facts.sh --reuse):
# facts that do not pass are dropped, never trusted. Run in the repository;
# the commits must be fetched. docs/architecture/io-census.md, "CI".
set -euo pipefail

[[ $# -eq 2 || ( $# -eq 4 && "$3" == --same-rules-as ) ]] \
  || { echo "usage: verify_facts.sh <facts file> <commit> [--same-rules-as <rev>]" >&2; exit 2; }
facts="$1"
commit="$2"
rules_rev="${4:-}"
HERE="$(cd "$(dirname "$0")" && pwd)"
CENSUS="$HERE/../check_io_census.sh"
[[ -f "$facts" ]] || { echo "verify_facts: $facts is not a file." >&2; exit 1; }
git cat-file -e "$commit^{commit}" 2>/dev/null || { echo "verify_facts: $commit is no commit here." >&2; exit 1; }

if [[ -n "$rules_rev" ]] && ! git diff --quiet "$commit" "$rules_rev" -- scripts/io-census scripts/check_io_census.sh tools/dylint dylint.toml; then
  echo "verify_facts: $commit and $rules_rev differ in the census rules, the lint or its config; the facts are not used." >&2
  exit 1
fi

tree="$(mktemp -d)"
trap 'rm -rf "$tree"' EXIT
IO_CENSUS_ROOT="$PWD" bash "$CENSUS" --unpack-tree "$commit" "$tree" >/dev/null 2>&1 \
  || { echo "verify_facts: could not unpack $commit." >&2; exit 1; }
key="$(IO_CENSUS_ROOT="$tree" bash "$CENSUS" --tree-key 2>/dev/null)"
metas="$(jq -r 'select(.fact == "meta") | .tree' "$facts" 2>/dev/null || true)"
if [[ -z "$metas" ]]; then
  echo "verify_facts: $facts holds no lint run." >&2
  exit 1
fi
if grep -qvxF -- "$key" <<<"$metas"; then
  echo "verify_facts: $facts was not collected on $commit's tree; not used." >&2
  exit 1
fi
echo "verify_facts: $facts is $commit's."
