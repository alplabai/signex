#!/usr/bin/env bash
#
# Controls for scripts/check_footprint_state_imports.sh: each shape the guard
# claims to catch must fail it, and each shape it must leave alone must pass.
# A grep gate that is never shown a violation can go dead and still say "OK".
#
# Usage: scripts/test_check_footprint_state_imports.sh
#
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
GATE="$ROOT/scripts/check_footprint_state_imports.sh"
TMP="$(mktemp -d)"
trap 'rm -rf "$TMP"' EXIT

FP="crates/signex-app/src/library/editor/footprint"
ALLOWED='pub properties_hover: signex_widgets::property_illustration::IllustrationHover,'

failures=0

# put <tree> <relative path> <body>
put() {
  mkdir -p "$(dirname "$1/$2")"
  printf '%s\n' "$3" > "$1/$2"
}

# new_tree <name> — a tree with an empty state dir; echoes its path.
new_tree() {
  local tree="$TMP/$1"
  mkdir -p "$tree/$FP/state"
  : > "$tree/$FP/state/ok.rs"
  echo "$tree"
}

# expect <name> <fail|pass> <tree>
expect() {
  local name="$1" want="$2" tree="$3" status=0
  FOOTPRINT_STATE_ROOT="$tree" bash "$GATE" >/dev/null 2>&1 || status=$?
  if [[ "$want" == fail && $status -ne 1 ]] || [[ "$want" == pass && $status -ne 0 ]]; then
    echo "FAIL  $name — expected $want, guard exit $status"
    failures=$((failures + 1))
  else
    echo "ok    $name"
  fi
}

# --- positive controls: the guard must flag these ------------------------

t="$(new_tree iced_use)"
put "$t" "$FP/state/x.rs" 'use iced::Color;'
expect iced_use fail "$t"

t="$(new_tree iced_path_inline)"
put "$t" "$FP/state/x.rs" 'fn f() { let c: iced::Color; }'
expect iced_path_inline fail "$t"

t="$(new_tree i18n_render_group)"
put "$t" "$FP/state/x.rs" 'use signex_i18n::{Arg, I18n, ids};'
expect i18n_render_group fail "$t"

t="$(new_tree i18n_render_group_wrapped)"
put "$t" "$FP/state/x.rs" 'use signex_i18n::{
    MessageId,
    I18n,
    ids,
};'
expect i18n_render_group_wrapped fail "$t"

t="$(new_tree i18n_inline_path)"
put "$t" "$FP/state/x.rs" 'pub struct S { x: signex_i18n::I18n }'
expect i18n_inline_path fail "$t"

t="$(new_tree bare_i18n_param)"
put "$t" "$FP/state/x.rs" 'fn f(i: &I18n) {}'
expect bare_i18n_param fail "$t"

t="$(new_tree widget_other)"
put "$t" "$FP/state/x.rs" 'use signex_widgets::other::X;'
expect widget_other fail "$t"

t="$(new_tree allowlist_wrong_file)"
put "$t" "$FP/state/other.rs" "    $ALLOWED"
expect allowlist_wrong_file fail "$t"

t="$(new_tree allowlist_changed_text)"
put "$t" "$FP/state/mod.rs" '    pub properties_hover: signex_widgets::property_illustration::OtherType,'
expect allowlist_changed_text fail "$t"

t="$(new_tree allowlist_second_use)"
put "$t" "$FP/state/mod.rs" "    $ALLOWED
    pub second_hover: signex_widgets::property_illustration::IllustrationHover,"
expect allowlist_second_use fail "$t"

t="$(new_tree iced_in_nested_dir)"
put "$t" "$FP/state/sub/x.rs" 'use iced::Color;'
expect iced_in_nested_dir fail "$t"

t="$(new_tree iced_before_test_mod_still_counts)"
put "$t" "$FP/state/x.rs" 'use iced::Color;

#[cfg(test)]
mod tests {
    use super::*;
}'
expect iced_before_test_mod_still_counts fail "$t"

t="$(new_tree external_test_decl_does_not_cut)"
put "$t" "$FP/state/x.rs" '#[cfg(test)]
mod foo_tests;
use iced::Y;'
expect external_test_decl_does_not_cut fail "$t"

t="$TMP/missing_dir"
mkdir -p "$t"
expect missing_dir fail "$t"

# --- negative controls: the guard must leave these alone -----------------

t="$(new_tree ids_only)"
put "$t" "$FP/state/x.rs" 'use signex_i18n::{MessageId, ids};'
expect ids_only pass "$t"

t="$(new_tree message_id_inline)"
put "$t" "$FP/state/x.rs" 'pub kind_name: signex_i18n::MessageId,'
expect message_id_inline pass "$t"

t="$(new_tree translatable_ok)"
put "$t" "$FP/state/x.rs" 'use signex_i18n::{MessageId, Translatable, ids};'
expect translatable_ok pass "$t"

t="$(new_tree allowlisted_by_name)"
put "$t" "$FP/state/mod.rs" "    $ALLOWED"
expect allowlisted_by_name pass "$t"

t="$(new_tree iced_in_line_comment)"
put "$t" "$FP/state/x.rs" '// uses iced'
expect iced_in_line_comment pass "$t"

t="$(new_tree iced_in_doc_comment)"
put "$t" "$FP/state/x.rs" '/// iced update loop'
expect iced_in_doc_comment pass "$t"

t="$(new_tree iced_in_tests_file)"
put "$t" "$FP/state/foo_tests.rs" 'use iced::X;'
put "$t" "$FP/state/tests.rs" 'use iced::X;'
expect iced_in_tests_file pass "$t"

t="$(new_tree iced_in_trailing_test_mod)"
put "$t" "$FP/state/x.rs" 'pub struct A;

#[cfg(test)]
mod tests {
    use iced::X;
}'
expect iced_in_trailing_test_mod pass "$t"

t="$(new_tree iced_outside_state)"
put "$t" "$FP/canvas/x.rs" 'use iced::Color;'
expect iced_outside_state pass "$t"

t="$(new_tree clean_tree)"
put "$t" "$FP/state/x.rs" 'pub struct Plain { pub n: u32 }'
expect clean_tree pass "$t"

if (( failures )); then
  echo "check_footprint_state_imports controls: $failures case(s) failed"
  exit 1
fi
echo "check_footprint_state_imports controls: OK"
