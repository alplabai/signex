#!/usr/bin/env bash
#
# Controls for scripts/check_length_factors.sh: the ratchet logic on a small
# tree. The rule shapes themselves are tested by
#   ast-grep test -c scripts/length-factor/sgconfig.yml --skip-snapshot-tests
#
# Usage: scripts/test_check_length_factors.sh
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
GATE="$ROOT/scripts/check_length_factors.sh"
TMP="$(mktemp -d)"
trap 'rm -rf "$TMP"' EXIT
TAB=$'\t'
failures=0

# put <tree> <relative path> <body>
put() {
  mkdir -p "$(dirname "$1/$2")"
  printf '%s\n' "$3" > "$1/$2"
}

# new_tree <name>: one known site of each ratchet rule, in the baseline.
new_tree() {
  local tree="$TMP/$1"
  put "$tree" crates/a/src/lib.rs 'fn inch(mm: f64) -> f64 { mm / 25.4 }
const PT: f64 = 72.0 / 25.4;'
  put "$tree" scripts/length-factor-baseline.txt "# header

# what: a; evidence: b; principle: c.
no-length-factor-arith${TAB}crates/a/src/lib.rs${TAB}mm / 25.4
# what: a; evidence: b; principle: c.
no-length-factor-arith${TAB}crates/a/src/lib.rs${TAB}72.0 / 25.4
# what: a; evidence: b; principle: c.
no-pt-factor-arith${TAB}crates/a/src/lib.rs${TAB}72.0 / 25.4"
  echo "$tree"
}

# expect <name> <fail|pass> <tree>
expect() {
  local name="$1" want="$2" tree="$3" status=0
  LENGTH_FACTORS_ROOT="$tree" bash "$GATE" >/dev/null 2>&1 || status=$?
  if [[ "$want" == fail && $status -ne 1 ]] || [[ "$want" == pass && $status -ne 0 ]]; then
    echo "FAIL  $name — expected $want, gate exit $status"
    failures=$((failures + 1))
  else
    echo "ok    $name"
  fi
}

# --- must pass ----------------------------------------------------------

expect the_baseline_tree pass "$(new_tree the_baseline_tree)"

t="$(new_tree a_site_moved_down)"
put "$t" crates/a/src/lib.rs '

fn inch(mm: f64) -> f64 { mm / 25.4 }

const PT: f64 = 72.0 / 25.4;'
expect a_site_moved_down pass "$t"

t="$(new_tree a_site_and_its_line_removed)"
put "$t" crates/a/src/lib.rs 'const PT: f64 = 72.0 / 25.4;'
put "$t" scripts/length-factor-baseline.txt "# header

# what: a; evidence: b; principle: c.
no-length-factor-arith${TAB}crates/a/src/lib.rs${TAB}72.0 / 25.4
# what: a; evidence: b; principle: c.
no-pt-factor-arith${TAB}crates/a/src/lib.rs${TAB}72.0 / 25.4"
expect a_site_and_its_line_removed pass "$t"

t="$(new_tree a_report_only_nm_key)"
put "$t" crates/b/src/lib.rs 'fn nm(mm: f64) -> i64 { (mm * 1e6).round() as i64 }'
expect a_report_only_nm_key pass "$t"

t="$(new_tree a_factor_in_test_code)"
put "$t" crates/b/src/lib.rs '#[cfg(test)]
mod tests { fn t(mm: f64) -> f64 { mm * 25.4 } }'
put "$t" crates/b/src/foo_tests.rs 'fn t(mm: f64) -> f64 { mm * 25.4 }'
expect a_factor_in_test_code pass "$t"

t="$(new_tree a_factor_in_the_authority)"
put "$t" crates/signex-types/src/measure.rs 'fn f(mm: f64) -> f64 { mm / 25.4 }'
expect a_factor_in_the_authority pass "$t"

# --- must fail ----------------------------------------------------------

t="$(new_tree a_site_removed_but_its_line_kept)"
put "$t" crates/a/src/lib.rs 'const PT: f64 = 72.0 / 25.4;'
expect a_site_removed_but_its_line_kept fail "$t"

t="$(new_tree a_new_inch_factor)"
put "$t" crates/b/src/lib.rs 'fn mil(mm: f64) -> f64 { mm / 0.0254 }'
expect a_new_inch_factor fail "$t"

t="$(new_tree a_second_copy_in_the_same_file)"
put "$t" crates/a/src/lib.rs 'fn inch(mm: f64) -> f64 { mm / 25.4 }
fn inch2(mm: f64) -> f64 { mm / 25.4 }
const PT: f64 = 72.0 / 25.4;'
expect a_second_copy_in_the_same_file fail "$t"

t="$(new_tree a_new_pt_factor)"
put "$t" crates/b/src/lib.rs 'fn pt(size_pt: f64) -> f64 { size_pt / 72.0 }'
expect a_new_pt_factor fail "$t"

t="$(new_tree a_baseline_line_with_no_reason)"
put "$t" scripts/length-factor-baseline.txt "# header

no-length-factor-arith${TAB}crates/a/src/lib.rs${TAB}mm / 25.4
# what: a; evidence: b; principle: c.
no-length-factor-arith${TAB}crates/a/src/lib.rs${TAB}72.0 / 25.4
# what: a; evidence: b; principle: c.
no-pt-factor-arith${TAB}crates/a/src/lib.rs${TAB}72.0 / 25.4"
expect a_baseline_line_with_no_reason fail "$t"

t="$(new_tree a_reason_not_in_what_evidence_principle_form)"
put "$t" scripts/length-factor-baseline.txt "# header

# because it was there
no-length-factor-arith${TAB}crates/a/src/lib.rs${TAB}mm / 25.4
# what: a; evidence: b; principle: c.
no-length-factor-arith${TAB}crates/a/src/lib.rs${TAB}72.0 / 25.4
# what: a; evidence: b; principle: c.
no-pt-factor-arith${TAB}crates/a/src/lib.rs${TAB}72.0 / 25.4"
expect a_reason_not_in_what_evidence_principle_form fail "$t"

# ast-grep leaves a suppressed match out, so each of these would hide a site.
# The line under it is no site, so only the suppression check can fail it.
for name_comment in \
  'a_bare_suppression|// ast-grep-ignore' \
  'a_suppression_naming_the_rule|// ast-grep-ignore: no-length-factor-arith' \
  'a_suppression_naming_the_pt_rule|// ast-grep-ignore: no-raw-spawn, no-pt-factor-arith' \
  'a_suppression_with_no_colon|//ast-grep-ignore no-raw-spawn'; do
  name="${name_comment%%|*}"
  t="$(new_tree "$name")"
  put "$t" crates/b/src/lib.rs "${name_comment#*|}
fn s() {}"
  expect "$name" fail "$t"
done

t="$(new_tree a_suppression_of_another_rule)"
put "$t" crates/b/src/lib.rs '// ast-grep-ignore: no-raw-spawn (the reason)
fn s() { std::thread::spawn(|| {}); }'
expect a_suppression_of_another_rule pass "$t"

t="$(new_tree a_cfg_that_also_ships)"
put "$t" crates/b/src/lib.rs '#[cfg(any(test, feature = "foo"))]
pub fn a(mm: f64) -> f64 { mm / 25.4 }'
expect a_cfg_that_also_ships fail "$t"

# The three rules skip the same files: their `ignores` lists are one list
# kept in three places (ast-grep has no shared ignore list per config).
ignores_of() { awk '/^ignores:/ { on = 1; next } on && /^  - / { sub(/[[:space:]]+#.*/, ""); print }' "$1"; }
rules="$ROOT/scripts/length-factor/rules"
first="$(ignores_of "$rules/no-length-factor-arith.yml")"
for rule in no-pt-factor-arith no-hand-rolled-nm-key; do
  if [[ -z "$first" || "$(ignores_of "$rules/$rule.yml")" != "$first" ]]; then
    echo "FAIL  the_ignores_lists_agree — $rule.yml differs from no-length-factor-arith.yml"
    failures=$((failures + 1))
  else
    echo "ok    the_ignores_lists_agree ($rule)"
  fi
done

if (( failures )); then
  echo "Length-factor ratchet controls: $failures failed."
  exit 1
fi
echo "Length-factor ratchet controls: OK."
