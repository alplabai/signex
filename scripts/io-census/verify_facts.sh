#!/usr/bin/env bash
#
# verify_facts.sh <facts file> <commit>: exit 0 when every run in the facts
# file was collected on <commit>'s tree (its meta tree key equals the key of
# <commit>'s tree), 1 otherwise. CI checks facts it downloads with it (trunk's
# Linux facts, used as the base's facts and for collect_facts.sh --reuse):
# facts of another tree are dropped, never trusted. Run in the repository;
# <commit> must be fetched. docs/architecture/io-census.md, "CI".
set -euo pipefail

[[ $# -eq 2 ]] || { echo "usage: verify_facts.sh <facts file> <commit>" >&2; exit 2; }
facts="$1"
commit="$2"
HERE="$(cd "$(dirname "$0")" && pwd)"
CENSUS="$HERE/../check_io_census.sh"
[[ -f "$facts" ]] || { echo "verify_facts: $facts is not a file." >&2; exit 1; }
git cat-file -e "$commit^{commit}" 2>/dev/null || { echo "verify_facts: $commit is no commit here." >&2; exit 1; }

tree="$(mktemp -d)"
trap 'rm -rf "$tree"' EXIT
# The paths the census keys (check_io_census.sh, tree_key and FACT_INPUTS).
paths=(crates scripts)
for p in Cargo.toml Cargo.lock dylint.toml tools/dylint; do
  git cat-file -e "$commit:$p" 2>/dev/null && paths+=("$p")
done
git archive "$commit" -- "${paths[@]}" | tar -x -C "$tree"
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
