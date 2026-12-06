#!/usr/bin/env bash
#
# Controls for scripts/check_kit_only.sh: each shape the guard claims to
# catch must fail it, and each shape it must leave alone must pass.
#
# Usage: scripts/test_check_kit_only.sh
#
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
GATE="$ROOT/scripts/check_kit_only.sh"
TMP="$(mktemp -d)"
trap 'rm -rf "$TMP"' EXIT

failures=0
F=crates/signex-app/src/view/x.rs

# put <tree> <relative path> <body>
put() {
  mkdir -p "$(dirname "$1/$2")"
  printf '%s\n' "$3" > "$1/$2"
}

# new_tree <name> <file body> [baseline body] — one listed file; echoes the tree.
new_tree() {
  local tree="$TMP/$1"
  mkdir -p "$tree/scripts"
  put "$tree" scripts/kit-only-files.txt "# list
$F"
  put "$tree" "$F" "$2"
  put "$tree" scripts/kit-only-baseline.txt "# baseline
${3:-}"
  echo "$tree"
}

# expect <name> <fail|pass> <tree> [gate args]
expect() {
  local name="$1" want="$2" tree="$3" status=0 out
  shift 3
  out="$(KIT_ONLY_ROOT="$tree" bash "$GATE" "$@" 2>&1)" || status=$?
  if [[ "$want" == fail && $status -ne 1 ]] || [[ "$want" == pass && $status -ne 0 ]]; then
    echo "FAIL  $name — expected $want, gate exit $status"
    echo "$out" | sed 's/^/        /'
    failures=$((failures + 1))
  else
    echo "ok    $name"
  fi
}

# --- must pass --------------------------------------------------------------

t="$(new_tree clean_file 'fn v() { kit::card(tokens, body) }')"
expect clean_file pass "$t"

t="$(new_tree debt_at_baseline 'fn v() { w.style(|t| s(t)) }' "$F inline_style_closures 1")"
expect debt_at_baseline pass "$t"

t="$(new_tree test_module_ignored 'fn v() {}
#[cfg(test)]
mod tests {
    fn p() { w.style(|t| s(t)); Color::from_rgb(1.0, 0.0, 0.0); w.padding(4) }
}')"
expect test_module_ignored pass "$t"

t="$(new_tree comment_ignored '// w.style(|t| s(t)) and Color::from_rgb8(1, 2, 3)')"
expect comment_ignored pass "$t"

t="$(new_tree alpha_over_token 'fn v() { let a = Color { a: 0.4, ..ink }; }')"
expect alpha_over_token pass "$t"

t="$(new_tree alpha_over_base 'fn v() { let a = Color { a: 0.4, ..base }; }')"
expect alpha_over_base pass "$t"

t="$(new_tree alpha_over_token_call 'fn v() {
    let a = Color {
        a: 0.4,
        ..ti(tokens.text)
    };
    let b = Color { a: 0.5, ..kit::swatch::opaque([r, g, b]) };
}')"
expect alpha_over_token_call pass "$t"

t="$(new_tree split_literal_counts_once 'fn v() -> Color {
    Color {
        g: 0.3,
        r: 0.2,
        b: 0.4,
        a: 1.0,
    }
}' "$F raw_colors 1")"
expect split_literal_counts_once pass "$t"

t="$(new_tree parse_hex_on_typed_text 'pub(crate) fn parse_hex(text: &str) -> Option<Color> {
    None
}
fn bad(h: &str) -> bool { parse_hex(h).is_none() }')"
expect parse_hex_on_typed_text pass "$t"

t="$(new_tree colour_impl_body 'impl Color {
    const fn grey(v: f32) -> Self { v.into() }
}')"
expect colour_impl_body pass "$t"

t="$(new_tree colour_returning_body 'fn ink(t: &T) -> Color {
    t.text
}
impl From<Rgb> for iced::Color {
    fn from(c: Rgb) -> Self { c.into() }
}')"
expect colour_returning_body pass "$t"

# --- must fail --------------------------------------------------------------

t="$(new_tree debt_fell 'fn v() { kit::card(tokens, body) }' "$F inline_style_closures 2")"
expect debt_fell fail "$t"

t="$(new_tree debt_fell_partly 'fn v() { w.style(|t| s(t)) }' "$F inline_style_closures 2")"
expect debt_fell_partly fail "$t"

t="$(new_tree added_style_closure 'fn v() { w.style(|t| s(t)) }')"
expect added_style_closure fail "$t"

t="$(new_tree added_style_struct 'fn v() { container::Style { ..d } }')"
expect added_style_struct fail "$t"

t="$(new_tree added_raw_color 'fn v() { Color::from_rgba8(1, 2, 3, 0.5) }')"
expect added_raw_color fail "$t"

t="$(new_tree added_colour_literal 'fn v() { Color { r: 0.2, g: 0.3, b: 0.4, a: 1.0 } }')"
expect added_colour_literal fail "$t"

t="$(new_tree added_split_colour_literal 'fn v() -> Color {
    Color {
        r: 0.2,
        g: 0.3,
        b: 0.4,
        a: 1.0,
    }
}')"
expect added_split_colour_literal fail "$t"

t="$(new_tree added_green_first_literal 'fn v() { Color { g: 0.3, r: 0.2, b: 0.4, a: 1.0 } }')"
expect added_green_first_literal fail "$t"

t="$(new_tree added_blue_first_literal 'fn v() { Color { b: 0.4, g: 0.3, r: 0.2, a: 1.0 } }')"
expect added_blue_first_literal fail "$t"

t="$(new_tree added_alpha_first_literal 'fn v() { Color { a: 1.0, r: 0.2, g: 0.3, b: 0.4 } }')"
expect added_alpha_first_literal fail "$t"

t="$(new_tree added_split_green_first_literal 'fn v() -> Color {
    Color {
        g: 0.3,
        r: 0.2,
        b: 0.4,
        a: 1.0,
    }
}')"
expect added_split_green_first_literal fail "$t"

t="$(new_tree added_split_alpha_first_literal 'fn v(c: Color) {
    s.with_color(Color {
        a: 1.0,
        r: c.r * 0.6,
        g: c.g * 0.6,
        b: c.b * 0.6,
    })
}')"
expect added_split_alpha_first_literal fail "$t"

t="$(new_tree added_one_channel_over_base 'fn v() { Color { b: 0.9, ..base } }')"
expect added_one_channel_over_base fail "$t"

t="$(new_tree added_alpha_over_const 'fn v() { Color { a: 0.45, ..BLACK } }')"
expect added_alpha_over_const fail "$t"

t="$(new_tree added_split_alpha_over_type_const 'fn v() {
    let dim = iced::Color {
        a: 0.22,
        ..iced::Color::BLACK
    };
}')"
expect added_split_alpha_over_type_const fail "$t"

t="$(new_tree added_parse_hex 'fn v() { Color::parse_hex("#336699") }')"
expect added_parse_hex fail "$t"

t="$(new_tree added_numeric_padding 'fn v() { col.spacing(6.0).padding(4) }')"
expect added_numeric_padding fail "$t"

t="$(new_tree raised_count 'fn v() {
    a.style(|t| s(t));
    b.style(move |t| s(t));
}' "$F inline_style_closures 1")"
expect raised_count fail "$t"

t="$(new_tree new_kind 'fn v() { w.style(|t| s(t)); Color::from_rgb(1.0, 0.0, 0.0) }' "$F inline_style_closures 1")"
expect new_kind fail "$t"

t="$(new_tree hit_before_test_module 'fn v() { w.style(|t| s(t)) }
#[cfg(test)]
mod tests {}')"
expect hit_before_test_module fail "$t"

t="$(new_tree listed_file_deleted 'fn v() {}')"
rm "$t/$F"
expect listed_file_deleted fail "$t"

# --- --generate ---------------------------------------------------------------

t="$(new_tree generate_refuses_raise 'fn v() {
    a.style(|t| s(t));
    b.style(|t| s(t));
}' "$F inline_style_closures 1")"
expect generate_refuses_raise fail "$t" --generate
if ! grep -q 'inline_style_closures 1$' "$t/scripts/kit-only-baseline.txt"; then
  echo "FAIL  generate_refuses_raise_keeps_baseline — baseline was rewritten"
  failures=$((failures + 1))
fi

t="$(new_tree generate_refuses_new_kind 'fn v() { Color::from_rgb(1.0, 0.0, 0.0) }' "$F inline_style_closures 1")"
expect generate_refuses_new_kind fail "$t" --generate

t="$(new_tree generate_lowers 'fn v() { w.style(|t| s(t)) }' "$F inline_style_closures 3
$F raw_colors 2")"
expect generate_lowers pass "$t" --generate
expect generate_lowered_then_check pass "$t"
if grep -q raw_colors "$t/scripts/kit-only-baseline.txt"; then
  echo "FAIL  generate_drops_zero_lines — raw_colors line kept"
  failures=$((failures + 1))
fi

if (( failures )); then
  echo "check_kit_only controls: $failures case(s) failed"
  exit 1
fi
echo "check_kit_only controls: OK"
