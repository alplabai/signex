#!/usr/bin/env bash
#
# Signex method-body ratchet (#3969): rustc compiles every method of an
# `impl Signex` block in the codegen unit of the module that defines Signex
# (app/state), wherever the block is written, so a one-line edit in any of
# them rebuilds that one large unit. A method whose body is a single
# forwarding call to a free function of its own module keeps the work in that
# module's unit. The count of `impl Signex` methods with any other body may
# only fall: it must equal scripts/signex-impl-bodies-baseline.txt. More
# fails, and fewer fails until the same change lowers the baseline.
#
# The methods come from ast-grep (scripts/signex-impl-bodies.yml): inherent
# `impl Signex` methods, the type named plainly or by path
# (`impl crate::app::Signex`), not under `#[cfg(test)]`. A forwarder is a body that
# is one call of a plain function name with plain arguments, like
# `route_clicked(self, at)`, or tuples or arrays of them, like
# `page_via(self, via, (from, to))`. Test files (`tests.rs`, `*_tests.rs`, anything
# under a `tests/` or `*_tests/` directory) are skipped. Blind spot: a block
# naming the type by an alias (`type App = Signex; impl App`).
#
# Usage: scripts/check_signex_impl_bodies.sh   (SIGNEX_IMPL_BODIES_ROOT
# overrides the tree, for scripts/test_check_signex_impl_bodies.sh)
set -euo pipefail

ROOT="${SIGNEX_IMPL_BODIES_ROOT:-$(cd "$(dirname "$0")/.." && pwd)}"
RULE="$(cd "$(dirname "$0")" && pwd)/signex-impl-bodies.yml"
SRC="crates/signex-app/src"
BASELINE="scripts/signex-impl-bodies-baseline.txt"

cd "$ROOT"
for tool in ast-grep jq; do
  if ! command -v "$tool" >/dev/null 2>&1; then
    echo "Signex method-body ratchet: FAIL — $tool is not installed."
    exit 2
  fi
done
if [[ ! -d "$SRC" || ! -f "$BASELINE" ]]; then
  echo "Signex method-body ratchet: FAIL — no $SRC or $BASELINE under $ROOT."
  exit 2
fi

if ! scan="$(ast-grep scan --rule "$RULE" --json=compact "$SRC")"; then
  echo "Signex method-body ratchet: FAIL — ast-grep could not run $RULE."
  exit 2
fi
hits="$(printf '%s' "$scan" | jq -r '.[]
  | select(.file | test("(^|/|_)tests/|(^|/|_)tests\\.rs$") | not)
  | select(.text | test("\\{\\s*[A-Za-z_][A-Za-z0-9_]*\\(\\s*([A-Za-z0-9_,\\s]|(?<![A-Za-z0-9_])\\([A-Za-z0-9_,\\s]*\\)|(?<![A-Za-z0-9_])\\[[A-Za-z0-9_,\\s]*\\])*\\)\\s*\\}\\s*$") | not)
  | "\(.file):\(.range.start.line + 1)"' | sort)"
found="$(printf '%s\n' "$hits" | grep -c . || true)"
allowed="$(grep -vE '^[[:space:]]*(#|$)' "$BASELINE" | head -n 1 | tr -d '[:space:]')"

if [[ ! "$allowed" =~ ^[0-9]+$ ]]; then
  echo "Signex method-body ratchet: FAIL — $BASELINE holds no count."
  exit 2
fi
if (( found > allowed )); then
  echo "Signex method-body ratchet: FAIL — $found impl Signex methods with a body under $SRC, baseline $allowed."
  echo "Put the body in a free function of the module, fn name(app: &mut Signex, ..),"
  echo "and leave the method as one call of it. The methods with a body:"
  printf '%s\n' "$hits" | awk 'NF { print "  " $0 }' | head -n 50
  exit 1
fi
if (( found < allowed )); then
  echo "Signex method-body ratchet: FAIL — $found impl Signex methods with a body, baseline $allowed; lower $BASELINE to $found."
  exit 1
fi
echo "Signex method-body ratchet: OK — $found impl Signex methods with a body under $SRC (baseline $allowed)."
