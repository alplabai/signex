#!/usr/bin/env bash
#
# Controls for scripts/check_style_ratchet.sh: each shape the gate claims to
# count must fail it, and each shape it must leave alone must pass. A grep
# gate that is never shown a violation can go dead and still say "OK".
#
# Usage: scripts/test_check_style_ratchet.sh
#
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
GATE="$ROOT/scripts/check_style_ratchet.sh"
TMP="$(mktemp -d)"
trap 'rm -rf "$TMP"' EXIT

failures=0
APP=crates/signex-app/src

# put <tree> <relative path> <body>
put() {
  mkdir -p "$(dirname "$1/$2")"
  printf '%s\n' "$3" > "$1/$2"
}

# new_tree <name> — a clean tree with a zero baseline; echoes its path.
new_tree() {
  local tree="$TMP/$1"
  mkdir -p "$tree/scripts" "$tree/$APP"
  put "$tree" scripts/style-ratchet-baseline.txt 'inline_style_closures=0
raw_colors=0
numeric_padding_spacing=0'
  echo "$tree"
}

# expect <name> <fail|pass> <tree> [gate args]
expect() {
  local name="$1" want="$2" tree="$3" status=0
  shift 3
  STYLE_RATCHET_ROOT="$tree" bash "$GATE" "$@" >/dev/null 2>&1 || status=$?
  if [[ "$want" == fail && $status -ne 1 ]] || [[ "$want" == pass && $status -ne 0 ]]; then
    echo "FAIL  $name — expected $want, gate exit $status"
    failures=$((failures + 1))
  else
    echo "ok    $name"
  fi
}

# --- positive controls: the gate must flag these -------------------------

t="$(new_tree style_closure)"
put "$t" $APP/x.rs 'fn v() { button(x).style(|_, _| button::Style::default()); }'
expect style_closure fail "$t"

t="$(new_tree style_move_closure)"
put "$t" $APP/x.rs 'fn v() { container(x).style(move |_| c); }'
expect style_move_closure fail "$t"

t="$(new_tree style_struct_literal)"
put "$t" $APP/x.rs 'let s = container::Style {'
expect style_struct_literal fail "$t"

t="$(new_tree color_from_rgb)"
put "$t" $APP/x.rs 'let c = Color::from_rgb(0.1, 0.2, 0.3);'
expect color_from_rgb fail "$t"

t="$(new_tree color_from_rgba8)"
put "$t" $APP/x.rs 'let c = iced::Color::from_rgba8(1, 2, 3, 0.5);'
expect color_from_rgba8 fail "$t"

t="$(new_tree kit_opaque_rgb)"
put "$t" $APP/x.rs 'let c = crate::kit::chrome_faces::paint::opaque_rgb(0.9, 0.1, 0.1);'
expect kit_opaque_rgb fail "$t"

t="$(new_tree kit_black_at)"
put "$t" $APP/x.rs 'let c = black_at(0.4);'
expect kit_black_at fail "$t"

t="$(new_tree padding_number)"
put "$t" $APP/x.rs 'column![].padding(4)'
expect padding_number fail "$t"

t="$(new_tree padding_pair_with_token)"
put "$t" $APP/x.rs 'row![].padding([0.0, SP.m])'
expect padding_pair_with_token fail "$t"

t="$(new_tree spacing_float)"
put "$t" $APP/x.rs 'row![].spacing(6.0)'
expect spacing_float fail "$t"

# --- negative controls: the gate must leave these alone ------------------

t="$(new_tree token_padding_and_spacing)"
put "$t" $APP/x.rs 'column![].padding(SP.m).spacing(SP.s).padding(pad.0).spacing(s2)'
expect token_padding_and_spacing pass "$t"

t="$(new_tree longer_name_is_not_a_kit_constructor)"
put "$t" $APP/x.rs 'let c = shade_black_at(tokens); let d = is_opaque_rgb(c);'
expect longer_name_is_not_a_kit_constructor pass "$t"

t="$(new_tree style_by_name)"
put "$t" $APP/x.rs 'button(x).style(kit::button::primary(tokens)).style(card_style)'
expect style_by_name pass "$t"

t="$(new_tree comment_line)"
put "$t" $APP/x.rs '// was Color::from_rgb(0.1, 0.2, 0.3) and .padding(4) and .style(|_| s)'
expect comment_line pass "$t"

t="$(new_tree kit_is_exempt)"
put "$t" $APP/kit/x.rs 'let c = Color::from_rgb(0.1, 0.2, 0.3); r.padding(4).style(|_| s)'
expect kit_is_exempt pass "$t"

t="$(new_tree styles_is_exempt)"
put "$t" $APP/styles/x.rs 'let c = Color::from_rgb(0.1, 0.2, 0.3); r.padding(4).style(|_| s)'
expect styles_is_exempt pass "$t"

t="$(new_tree test_files_are_exempt)"
put "$t" $APP/x_tests.rs 'let c = Color::from_rgb(0.1, 0.2, 0.3);'
put "$t" $APP/tests.rs 'r.padding(4)'
put "$t" $APP/tests/y.rs 'r.spacing(4)'
expect test_files_are_exempt pass "$t"

t="$(new_tree inline_test_module_is_exempt)"
put "$t" $APP/x.rs 'fn v() {}
#[cfg(test)]
mod tests {
    fn probe() -> button::Style { let c = Color::from_rgb(0.1, 0.2, 0.3); r.padding(4) }
}'
expect inline_test_module_is_exempt pass "$t"

# Control for the one above: a hit before the module still counts, and a
# `#[cfg(test)]` on an import or a `mod x;` does not end the production code.
t="$(new_tree hit_before_inline_test_module)"
put "$t" $APP/x.rs 'fn v() { let c = Color::from_rgb(0.1, 0.2, 0.3); }
#[cfg(test)]
mod tests {
    fn probe() { r.padding(4) }
}'
expect hit_before_inline_test_module_is_counted fail "$t"
put "$t" scripts/style-ratchet-baseline.txt 'inline_style_closures=0
raw_colors=1
numeric_padding_spacing=0'
expect only_the_hit_before_the_module_is_counted pass "$t"

t="$(new_tree cfg_test_on_an_item_does_not_end_the_file)"
put "$t" $APP/x.rs '#[cfg(test)]
use crate::probe;
#[cfg(test)]
mod tests;
fn v() { r.padding(4) }'
expect cfg_test_on_an_item_does_not_end_the_file fail "$t"

t="$(new_tree other_crates_are_exempt)"
put "$t" crates/signex-widgets/src/x.rs 'let c = Color::from_rgb(0.1, 0.2, 0.3);'
expect other_crates_are_exempt pass "$t"

# --- ratchet behaviour ----------------------------------------------------

t="$(new_tree baseline_matches)"
put "$t" scripts/style-ratchet-baseline.txt 'inline_style_closures=0
raw_colors=1
numeric_padding_spacing=0'
put "$t" $APP/x.rs 'let c = Color::from_rgb(0.1, 0.2, 0.3);'
expect baseline_matches pass "$t"

t="$(new_tree shrank_without_regenerate)"
put "$t" scripts/style-ratchet-baseline.txt 'inline_style_closures=0
raw_colors=3
numeric_padding_spacing=0'
put "$t" $APP/x.rs 'let c = Color::from_rgb(0.1, 0.2, 0.3);'
expect shrank_without_regenerate fail "$t"

t="$(new_tree missing_baseline)"
rm "$t/scripts/style-ratchet-baseline.txt"
expect missing_baseline fail "$t"

# --generate rewrites the baseline so a shrunk tree passes again.
t="$(new_tree generate_relocks)"
put "$t" scripts/style-ratchet-baseline.txt 'inline_style_closures=0
raw_colors=5
numeric_padding_spacing=0'
expect generate_before fail "$t"
expect generate_run pass "$t" --generate
expect generate_after pass "$t"

if (( failures )); then
  echo "check_style_ratchet controls: $failures case(s) failed"
  exit 1
fi
echo "check_style_ratchet controls: OK"
