#!/usr/bin/env bash
#
# Controls for scripts/check_raw_scrollable.sh: each shape the gate claims to
# count must fail it, and each shape it must leave alone must pass. A grep
# gate that is never shown a violation can go dead and still say "OK".
#
# Usage: scripts/test_check_raw_scrollable.sh
#
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
GATE="$ROOT/scripts/check_raw_scrollable.sh"
TMP="$(mktemp -d)"
trap 'rm -rf "$TMP"' EXIT

failures=0
PANELS=crates/signex-app/src/panels

# put <tree> <relative path> <body>
put() {
  mkdir -p "$(dirname "$1/$2")"
  printf '%s\n' "$3" > "$1/$2"
}

# new_tree <name> — a clean tree with a zero baseline; echoes its path.
new_tree() {
  local tree="$TMP/$1"
  mkdir -p "$tree/scripts" "$tree/$PANELS"
  put "$tree" scripts/raw-scrollable-baseline.txt 'raw_scrollable=0'
  echo "$tree"
}

# expect <name> <fail|pass> <tree> [gate args]
expect() {
  local name="$1" want="$2" tree="$3" status=0
  shift 3
  RAW_SCROLLABLE_ROOT="$tree" bash "$GATE" "$@" >/dev/null 2>&1 || status=$?
  if [[ "$want" == fail && $status -ne 1 ]] || [[ "$want" == pass && $status -ne 0 ]]; then
    echo "FAIL  $name — expected $want, gate exit $status"
    failures=$((failures + 1))
  else
    echo "ok    $name"
  fi
}

# --- positive controls: the gate must flag these -------------------------

t="$(new_tree bare_call)"
put "$t" $PANELS/x.rs 'fn v() { scrollable(body) }'
expect bare_call fail "$t"

t="$(new_tree path_call)"
put "$t" $PANELS/x.rs 'fn v() { iced::widget::scrollable(body) }'
expect path_call fail "$t"

t="$(new_tree scrollable_new)"
put "$t" $PANELS/x.rs 'fn v() { Scrollable::new(body) }'
expect scrollable_new fail "$t"

t="$(new_tree hit_before_inline_test_module)"
put "$t" $PANELS/x.rs 'fn v() { scrollable(body) }
#[cfg(test)]
mod tests {
    fn probe() { scrollable(body) }
}'
expect hit_before_inline_test_module_is_counted fail "$t"
put "$t" scripts/raw-scrollable-baseline.txt 'raw_scrollable=1'
expect only_the_hit_before_the_module_is_counted pass "$t"

# An early `#[cfg(test)] mod x_tests;` covers only that line (#3529).
t="$(new_tree hit_after_early_test_mod_decl)"
put "$t" $PANELS/x.rs '#[cfg(test)]
mod x_tests;

fn v() { scrollable(body) }'
expect hit_after_early_test_mod_decl fail "$t"

# A `#[cfg(test)]` function covers its own body, braces counted, not the rest.
t="$(new_tree hit_after_test_fn)"
put "$t" $PANELS/x.rs '#[cfg(test)]
#[allow(dead_code)]
fn probe(
    b: u8,
) {
    if true { scrollable(b) }
}
fn v() { scrollable(body) }'
expect hit_after_test_fn fail "$t"
put "$t" scripts/raw-scrollable-baseline.txt 'raw_scrollable=1'
expect only_the_hit_after_the_test_fn_is_counted pass "$t"

# A `#[cfg(test)]` on a field covers that field, not the struct's `}` or the
# item after it (#3529 review; as in components_panel/table/cache.rs).
t="$(new_tree hit_after_test_field)"
put "$t" $PANELS/x.rs 'struct S {
    #[cfg(test)]
    a: u8,
}
fn v() { scrollable(b) }'
expect hit_after_test_field fail "$t"

t="$(new_tree hit_after_test_last_field)"
put "$t" $PANELS/x.rs 'struct S {
    b: u8,
    #[cfg(test)]
    a: u8
}
fn v() { scrollable(b) }'
expect hit_after_test_last_field fail "$t"

t="$(new_tree hit_after_test_variant)"
put "$t" $PANELS/x.rs 'enum E {
    #[cfg(test)]
    Probe { x: u8 },
}
fn v() { scrollable(b) }'
expect hit_after_test_variant fail "$t"

t="$(new_tree hit_after_test_use)"
put "$t" $PANELS/x.rs '#[cfg(test)] use crate::probe;
fn v() { scrollable(body) }'
expect hit_after_test_use fail "$t"

t="$(new_tree function_alias)"
put "$t" $PANELS/x.rs 'use iced::widget::scrollable as sc;
fn v() { sc(body) }'
expect function_alias fail "$t"

t="$(new_tree grouped_alias)"
put "$t" $PANELS/x.rs 'use iced::widget::{column, scrollable as sc, text};
fn v() { sc(body) }'
expect grouped_alias fail "$t"

t="$(new_tree type_alias)"
put "$t" $PANELS/x.rs 'use iced::widget::Scrollable as Sc;
fn v() { Sc::new(body) }'
expect type_alias fail "$t"

t="$(new_tree with_direction)"
put "$t" $PANELS/x.rs 'fn v() { Scrollable::with_direction(body, dir) }'
expect with_direction fail "$t"

# --- negative controls: the gate must leave these alone ------------------

t="$(new_tree kit_pane_scroll)"
put "$t" $PANELS/x.rs 'fn v() { crate::kit::pane_scroll(tokens, body); kit::pane_scroll_x(tokens, b); panel_scrollable(body) }'
expect kit_pane_scroll pass "$t"

t="$(new_tree method_call)"
put "$t" $PANELS/x.rs 'fn v() { next.scrollable(body) }'
expect method_call pass "$t"

t="$(new_tree comment_line)"
put "$t" $PANELS/x.rs '// was scrollable(body) and Scrollable::new(body)'
expect comment_line pass "$t"

t="$(new_tree inline_test_module_is_exempt)"
put "$t" $PANELS/x.rs 'fn v() {}
#[cfg(test)]
mod tests {
    fn probe() { scrollable(body) }
}'
expect inline_test_module_is_exempt pass "$t"

t="$(new_tree test_fn_body_is_exempt)"
put "$t" $PANELS/x.rs '#[cfg(test)]
fn probe() {
    scrollable(body)
}
fn v() {}'
expect test_fn_body_is_exempt pass "$t"

t="$(new_tree alias_only_counts_its_calls)"
put "$t" $PANELS/x.rs 'use iced::widget::scrollable as sc;
fn v() { scan(body); misc(body); next.sc(body) }'
expect alias_only_counts_its_calls pass "$t"

t="$(new_tree test_files_are_exempt)"
put "$t" $PANELS/x_tests.rs 'fn p() { scrollable(b) }'
put "$t" $PANELS/tests.rs 'fn p() { scrollable(b) }'
put "$t" $PANELS/tests/y.rs 'fn p() { scrollable(b) }'
expect test_files_are_exempt pass "$t"

t="$(new_tree outside_panels_is_exempt)"
put "$t" crates/signex-app/src/kit/x.rs 'fn v() { scrollable(body) }'
put "$t" crates/signex-widgets/src/x.rs 'fn v() { scrollable(body) }'
expect outside_panels_is_exempt pass "$t"

# --- ratchet behaviour ----------------------------------------------------

t="$(new_tree shrank_without_regenerate)"
put "$t" scripts/raw-scrollable-baseline.txt 'raw_scrollable=3'
put "$t" $PANELS/x.rs 'fn v() { scrollable(body) }'
expect shrank_without_regenerate fail "$t"

t="$(new_tree missing_baseline)"
rm "$t/scripts/raw-scrollable-baseline.txt"
expect missing_baseline fail "$t"

# --generate rewrites the baseline so a shrunk tree passes again.
t="$(new_tree generate_relocks)"
put "$t" scripts/raw-scrollable-baseline.txt 'raw_scrollable=5'
expect generate_before fail "$t"
expect generate_run pass "$t" --generate
expect generate_after pass "$t"

if (( failures )); then
  echo "check_raw_scrollable controls: $failures case(s) failed"
  exit 1
fi
echo "check_raw_scrollable controls: OK"
