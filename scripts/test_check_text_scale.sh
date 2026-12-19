#!/usr/bin/env bash
#
# Controls for scripts/check_text_scale.sh (#4084): each shape the gate claims
# to count must fail it, and each shape it must leave alone must pass. A grep
# gate that is never shown a violation can go dead and still say "OK".
#
# Usage: scripts/test_check_text_scale.sh
#
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
GATE="$ROOT/scripts/check_text_scale.sh"
TMP="$(mktemp -d)"
trap 'rm -rf "$TMP"' EXIT

failures=0
APP=crates/signex-app/src
WIDGETS=crates/signex-widgets/src

# put <tree> <relative path> <body>
put() {
  mkdir -p "$(dirname "$1/$2")"
  printf '%s\n' "$3" > "$1/$2"
}

# new_tree <name> — a clean tree with an empty baseline; echoes its path.
new_tree() {
  local tree="$TMP/$1"
  mkdir -p "$tree/scripts" "$tree/$APP" "$tree/$WIDGETS"
  put "$tree" scripts/text-scale-baseline.txt '# empty'
  echo "$tree"
}

# expect <name> <fail|pass> <tree> [gate args]
expect() {
  local name="$1" want="$2" tree="$3" status=0
  shift 3
  TEXT_SCALE_ROOT="$tree" bash "$GATE" "$@" >/dev/null 2>&1 || status=$?
  if [[ "$want" == fail && $status -ne 1 ]] || [[ "$want" == pass && $status -ne 0 ]]; then
    echo "FAIL  $name — expected $want, gate exit $status"
    failures=$((failures + 1))
  else
    echo "ok    $name"
  fi
}

# --- positive controls: the gate must flag these -------------------------

t="$(new_tree raw_size_int)"
put "$t" $APP/x.rs 'fn v() { text(label).size(11) }'
expect raw_size_int fail "$t"

t="$(new_tree raw_size_float_in_widgets)"
put "$t" $WIDGETS/x.rs 'fn v() { text(label).size( 12.5) }'
expect raw_size_float_in_widgets fail "$t"

t="$(new_tree default_ts_const)"
put "$t" $APP/x.rs 'const TS: TypeScale = TypeScale::DEFAULT;'
expect default_ts_const fail "$t"

t="$(new_tree default_sp_const_with_path)"
put "$t" $APP/x.rs 'pub(super) const SP: styles::Spacing = styles::Spacing::DEFAULT;'
expect default_sp_const_with_path fail "$t"

t="$(new_tree length_from_the_default_scale)"
put "$t" $APP/x.rs 'pub(crate) const W: f32 = TypeScale::DEFAULT.body * 14.0;'
expect length_from_the_default_scale fail "$t"

t="$(new_tree const_derived_from_ts)"
put "$t" $APP/x.rs 'const CAPTION_W: f32 = TS.body * 14.0 / 3.0;'
expect const_derived_from_ts fail "$t"

t="$(new_tree const_derived_from_sp)"
put "$t" $APP/x.rs 'const GAP: f32 = SP.s + SP.xs;'
expect const_derived_from_sp fail "$t"

t="$(new_tree type_scale_default_call)"
put "$t" $APP/x.rs 'fn v() { let ts = TypeScale::default(); }'
put "$t" scripts/text-scale-baseline.txt '# a baseline cannot allow it'
expect type_scale_default_call fail "$t"

t="$(new_tree spacing_default_call_in_widgets)"
put "$t" $WIDGETS/x.rs 'fn v() { let sp = Spacing::default(); }'
expect spacing_default_call_in_widgets fail "$t"

t="$(new_tree text_scale_default_call)"
put "$t" $APP/x.rs 'fn v() { let scale = TextScale::default(); }'
expect text_scale_default_call fail "$t"

t="$(new_tree inline_type_scale_default_read)"
put "$t" $APP/x.rs 'fn v() { text(l).size(TypeScale::DEFAULT.body) }'
expect inline_type_scale_default_read fail "$t"

t="$(new_tree inline_spacing_default_read_with_path)"
put "$t" $APP/x.rs 'fn v() { r.padding(crate::styles::Spacing::DEFAULT.m) }'
expect inline_spacing_default_read_with_path fail "$t"

t="$(new_tree inline_text_scale_default_read)"
put "$t" $APP/x.rs 'fn v() -> TextScale { TextScale::DEFAULT }'
expect inline_text_scale_default_read fail "$t"

t="$(new_tree text_scale_default_const)"
put "$t" $APP/x.rs 'const SCALE: TextScale = TextScale::DEFAULT;'
expect text_scale_default_const fail "$t"

# A child reading its parent's const through an import: no const of its own.
t="$(new_tree parent_const_read_through_an_import)"
put "$t" $APP/x/child.rs 'use super::{SP, TS};
fn v() { text(l).size(TS.caption).padding(SP.m) }'
expect parent_const_read_through_an_import fail "$t"

# A second read of a const that is already in the baseline is new debt.
t="$(new_tree another_read_of_a_counted_const)"
put "$t" scripts/text-scale-baseline.txt "default_scale_const $APP/x.rs 1
scale_const_use $APP/x.rs 1"
put "$t" $APP/x.rs 'const TS: TypeScale = TypeScale::DEFAULT;
fn v() { text(a).size(TS.body); text(b).size(TS.caption) }'
expect another_read_of_a_counted_const fail "$t"

t="$(new_tree chrome_catalog_is_counted)"
put "$t" crates/chrome-catalog/src/x.rs 'const TS: TypeScale = TypeScale::DEFAULT;'
expect chrome_catalog_is_counted fail "$t"

# --- negative controls: the gate must leave these alone ------------------

t="$(new_tree threaded_view)"
put "$t" $APP/x.rs 'fn v(scale: TextScale) { text(l).size(scale.type_scale.body).padding(scale.spacing.m) }
fn row_height(scale: TextScale) -> f32 { scale.chrome_px(42.0) }'
expect threaded_view pass "$t"

t="$(new_tree size_from_a_token_or_field)"
put "$t" $APP/x.rs 'fn v() { text(l).size(ts.body).size(self.size).size(SIZE_2) }'
expect size_from_a_token_or_field pass "$t"

# Its `TS.body` is a use, and only that: not a derived const.
t="$(new_tree const_fn_is_not_a_const_item)"
put "$t" scripts/text-scale-baseline.txt "scale_const_use $APP/x.rs 1"
put "$t" $APP/x.rs 'pub const fn px(at: f32) -> f32 { at * TS.body }'
expect const_fn_is_not_a_const_item pass "$t"

t="$(new_tree threaded_scale_fields_are_not_const_uses)"
put "$t" $APP/x.rs 'fn v(ts: TypeScale, sp: Spacing, PADS: u8) { f(ts.body, sp.m, self.TS.x, MY_TS.body, PADS.max) }'
expect threaded_scale_fields_are_not_const_uses pass "$t"

t="$(new_tree a_text_scale_field_is_not_a_default_read)"
put "$t" $APP/x.rs 'fn v(scale: TextScale) -> f32 { scale.type_scale.body + Self::DEFAULT_GAP }'
expect a_text_scale_field_is_not_a_default_read pass "$t"

t="$(new_tree const_not_from_the_scale)"
put "$t" $APP/x.rs 'const BAR_W: f32 = 2.0;
const STEPS: usize = ITEMS.len();'
expect const_not_from_the_scale pass "$t"

t="$(new_tree comment_line)"
put "$t" $APP/x.rs '// was .size(11) and const TS: TypeScale = TypeScale::DEFAULT; and TypeScale::default()'
expect comment_line pass "$t"

t="$(new_tree test_files_are_exempt)"
put "$t" $APP/x_tests.rs 'const TS: TypeScale = TypeScale::DEFAULT; fn t() { TypeScale::default(); }'
put "$t" $APP/tests.rs 'fn t() { text(l).size(11) }'
put "$t" $APP/tests/y.rs 'const SP: Spacing = Spacing::DEFAULT;'
expect test_files_are_exempt pass "$t"

t="$(new_tree inline_test_module_is_exempt)"
put "$t" $APP/x.rs 'fn v() {}
#[cfg(test)]
mod tests {
    const TS: TypeScale = TypeScale::DEFAULT;
    fn probe() { let ts = TypeScale::default(); text(l).size(11) }
}'
expect inline_test_module_is_exempt pass "$t"

t="$(new_tree other_crates_are_exempt)"
put "$t" crates/signex-types/src/x.rs 'const TS: TypeScale = TypeScale::DEFAULT;'
expect other_crates_are_exempt pass "$t"

# --- ratchet behaviour ----------------------------------------------------

t="$(new_tree baseline_matches)"
put "$t" scripts/text-scale-baseline.txt "default_scale_const $APP/x.rs 1"
put "$t" $APP/x.rs 'const TS: TypeScale = TypeScale::DEFAULT;'
expect baseline_matches pass "$t"

# The baseline is per file: a const moved to another file is new debt there.
t="$(new_tree moved_to_another_file)"
put "$t" scripts/text-scale-baseline.txt "default_scale_const $APP/x.rs 1"
put "$t" $APP/y.rs 'const TS: TypeScale = TypeScale::DEFAULT;'
expect moved_to_another_file fail "$t"

t="$(new_tree shrank_without_regenerate)"
put "$t" scripts/text-scale-baseline.txt "default_scale_const $APP/x.rs 2"
put "$t" $APP/x.rs 'const TS: TypeScale = TypeScale::DEFAULT;'
expect shrank_without_regenerate fail "$t"

t="$(new_tree missing_baseline)"
rm "$t/scripts/text-scale-baseline.txt"
expect missing_baseline fail "$t"

# --generate rewrites the baseline so a shrunk tree passes again.
t="$(new_tree generate_relocks)"
put "$t" scripts/text-scale-baseline.txt "raw_size $APP/x.rs 3"
put "$t" $APP/x.rs 'fn v() { text(l).size(11) }'
expect generate_before fail "$t"
expect generate_run pass "$t" --generate
expect generate_after pass "$t"

# --no-growth <ref>: a baseline raised along with its debt still fails
# against the baseline committed at <ref>; one that went down passes.
git_tree() {
  git -C "$1" -c init.defaultBranch=base init -q
  git -C "$1" add -A
  git -C "$1" -c user.name=controls -c user.email=controls@example.invalid \
    commit -q -m base
}

t="$(new_tree no_growth_raised_baseline)"
put "$t" scripts/text-scale-baseline.txt "raw_size $APP/x.rs 1"
put "$t" $APP/x.rs 'fn v() { text(l).size(11) }'
git_tree "$t"
put "$t" scripts/text-scale-baseline.txt "raw_size $APP/x.rs 2"
put "$t" $APP/x.rs 'fn v() { text(l).size(11) }
fn w() { text(l).size(12) }'
expect no_growth_plain_check_passes pass "$t"
expect no_growth_raised_baseline fail "$t" --no-growth HEAD

t="$(new_tree no_growth_lowered_baseline)"
put "$t" scripts/text-scale-baseline.txt "raw_size $APP/x.rs 2"
put "$t" $APP/x.rs 'fn v() { text(l).size(11) }
fn w() { text(l).size(12) }'
git_tree "$t"
put "$t" scripts/text-scale-baseline.txt "raw_size $APP/x.rs 1"
put "$t" $APP/x.rs 'fn v() { text(l).size(11) }'
expect no_growth_lowered_baseline pass "$t" --no-growth HEAD

# A new file's hits under a key the base covers are growth, even with the
# baseline regenerated to list the file.
t="$(new_tree no_growth_new_file)"
put "$t" scripts/text-scale-baseline.txt "raw_size $APP/x.rs 1"
put "$t" $APP/x.rs 'fn v() { text(l).size(11) }'
git_tree "$t"
put "$t" $APP/new_view.rs 'fn w() { text(l).size(12) }'
put "$t" scripts/text-scale-baseline.txt "raw_size $APP/new_view.rs 1
raw_size $APP/x.rs 1"
expect no_growth_new_file_plain_check_passes pass "$t"
expect no_growth_new_file fail "$t" --no-growth HEAD

# An existing file's first hit under a key the base covers (counted there
# for another file) is growth too.
t="$(new_tree no_growth_first_hit_in_a_file)"
put "$t" scripts/text-scale-baseline.txt "raw_size $APP/x.rs 1
scale_const_use $APP/z.rs 1"
put "$t" $APP/x.rs 'fn v() { text(l).size(11) }'
put "$t" $APP/z.rs 'fn z() { text(l).size(TS.body) }'
git_tree "$t"
put "$t" $APP/x.rs 'fn v() { text(l).size(11).padding(SP.m) }'
put "$t" scripts/text-scale-baseline.txt "raw_size $APP/x.rs 1
scale_const_use $APP/x.rs 1
scale_const_use $APP/z.rs 1"
expect no_growth_first_hit_in_a_file fail "$t" --no-growth HEAD

# A key paid down to zero is still covered through the `# keys:` line.
t="$(new_tree no_growth_key_listed_but_at_zero)"
put "$t" scripts/text-scale-baseline.txt "# keys: raw_size scale_const_use
raw_size $APP/x.rs 1"
put "$t" $APP/x.rs 'fn v() { text(l).size(11) }'
git_tree "$t"
put "$t" $APP/y.rs 'fn w() { r.padding(SP.m) }'
put "$t" scripts/text-scale-baseline.txt "raw_size $APP/x.rs 1
scale_const_use $APP/y.rs 1"
expect no_growth_key_listed_but_at_zero fail "$t" --no-growth HEAD

# The slice plan's end state: the base baseline lists its keys and no count.
t="$(new_tree no_growth_base_with_keys_and_no_counts)"
put "$t" scripts/text-scale-baseline.txt "# keys: raw_size default_scale_const scale_derived_const default_scale_read scale_const_use"
put "$t" $APP/x.rs 'fn v() {}'
git_tree "$t"
put "$t" $APP/new_view.rs 'fn w() { text(l).size(TS.body) }'
put "$t" scripts/text-scale-baseline.txt "scale_const_use $APP/new_view.rs 1"
expect no_growth_base_with_keys_and_no_counts fail "$t" --no-growth HEAD

# An empty committed baseline: a new hit fails the plain check, reported as
# growth, not as a fall.
t="$(new_tree empty_baseline_new_hit)"
put "$t" $APP/x.rs 'fn v() { text(l).size(TS.body) }'
expect empty_baseline_new_hit fail "$t"
said="$(TEXT_SCALE_ROOT="$t" bash "$GATE" 2>&1 || true)"
if [[ "$said" == *"'scale_const_use' in $APP/x.rs grew from 0 to 1"* && "$said" != *"fell from"* ]]; then
  echo "ok    empty_baseline_new_hit_says_grew"
else
  echo "FAIL  empty_baseline_new_hit_says_grew — gate said: $said"
  failures=$((failures + 1))
fi

# A key the base's baseline does not cover at all (added since) is skipped.
t="$(new_tree no_growth_key_the_base_lacks)"
put "$t" scripts/text-scale-baseline.txt "raw_size $APP/x.rs 1"
put "$t" $APP/x.rs 'fn v() { text(l).size(11) }'
git_tree "$t"
put "$t" $APP/y.rs 'fn w() { r.padding(SP.m) }'
put "$t" scripts/text-scale-baseline.txt "raw_size $APP/x.rs 1
scale_const_use $APP/y.rs 1"
expect no_growth_key_the_base_lacks pass "$t" --no-growth HEAD

t="$(new_tree no_growth_without_a_base_baseline)"
rm "$t/scripts/text-scale-baseline.txt"
put "$t" $APP/README '-'
git_tree "$t"
put "$t" $APP/x.rs 'fn v() { text(l).size(11) }'
put "$t" scripts/text-scale-baseline.txt "raw_size $APP/x.rs 1"
expect no_growth_without_a_base_baseline pass "$t" --no-growth HEAD

if (( failures )); then
  echo "check_text_scale controls: $failures case(s) failed"
  exit 1
fi
echo "check_text_scale controls: OK"
