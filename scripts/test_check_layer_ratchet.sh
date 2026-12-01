#!/usr/bin/env bash
#
# Controls for scripts/check_layer_ratchet.sh: each shape the gate claims to
# catch must fail it, and each shape it must leave alone must pass. A grep
# gate that is never shown a violation can go dead and still say "OK".
#
# Usage: scripts/test_check_layer_ratchet.sh
#
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
GATE="$ROOT/scripts/check_layer_ratchet.sh"
TMP="$(mktemp -d)"
trap 'rm -rf "$TMP"' EXIT

failures=0

# put <tree> <relative path> <body>
put() {
  mkdir -p "$(dirname "$1/$2")"
  printf '%s\n' "$3" > "$1/$2"
}

# new_tree <name> — a clean tree with a zero baseline; echoes its path.
new_tree() {
  local tree="$TMP/$1"
  mkdir -p "$tree/scripts" "$tree/crates"
  put "$tree" scripts/layer-ratchet-baseline.txt 'symbol_transform_outside_types=0
union_find_outside_net=0
app_library_editor_internals=0'
  echo "$tree"
}

# facade_tree <name> <footprint/mod.rs body> — new_tree plus the footprint
# facade file the widened editor rule reads its item names from.
facade_tree() {
  local tree
  tree="$(new_tree "$1")"
  put "$tree" crates/signex-app/src/library/editor/footprint/mod.rs "$2"
  echo "$tree"
}

# expect <name> <fail|pass> <tree> [gate args]
expect() {
  local name="$1" want="$2" tree="$3" status=0
  shift 3
  LAYER_RATCHET_ROOT="$tree" bash "$GATE" "$@" >/dev/null 2>&1 || status=$?
  if [[ "$want" == fail && $status -ne 1 ]] || [[ "$want" == pass && $status -ne 0 ]]; then
    echo "FAIL  $name — expected $want, gate exit $status"
    failures=$((failures + 1))
  else
    echo "ok    $name"
  fi
}

# --- positive controls: the gate must flag these -------------------------

t="$(new_tree symbol_transform_copy)"
put "$t" crates/signex-app/src/x.rs 'pub struct SymbolTransform { a: u8 }'
expect symbol_transform_copy fail "$t"

t="$(new_tree union_find_named_helper)"
put "$t" crates/signex-erc/src/x.rs 'fn uf_find(parent: &mut [usize], x: usize) -> usize { x }'
expect union_find_named_helper fail "$t"

t="$(new_tree union_find_path_halving)"
put "$t" crates/signex-bom/src/x.rs 'fn go() { parent[x] = parent[parent[x]]; }'
expect union_find_path_halving fail "$t"

t="$(new_tree editor_internals_grew)"
put "$t" crates/signex-app/src/app/x.rs 'use crate::library::editor::footprint::state::EditorMode;'
expect editor_internals_grew fail "$t"

t="$(new_tree editor_internals_shrank_without_regenerate)"
put "$t" scripts/layer-ratchet-baseline.txt 'symbol_transform_outside_types=0
union_find_outside_net=0
app_library_editor_internals=3'
put "$t" crates/signex-app/src/app/x.rs 'use crate::library::editor::symbol::canvas::SymbolTool;'
expect editor_internals_shrank_without_regenerate fail "$t"

t="$(new_tree missing_baseline)"
rm "$t/scripts/layer-ratchet-baseline.txt"
expect missing_baseline fail "$t"

# The footprint facade (#2736): naming an item mod.rs re-exports from `state`
# or `updates` counts like a `state::` path. The names come from mod.rs.
t="$(facade_tree facade_reach_in_grew 'pub use state::EditorMode;')"
put "$t" crates/signex-app/src/app/x.rs 'use crate::library::editor::footprint::EditorMode;'
expect facade_reach_in_grew fail "$t"

t="$(facade_tree facade_reach_in_updates_fn 'pub(crate) use updates::pads_needed;')"
put "$t" crates/signex-app/src/app/x.rs 'use crate::library::editor::footprint::pads_needed;'
expect facade_reach_in_updates_fn fail "$t"

t="$(facade_tree facade_group_member 'pub use canvas::FootprintCanvas;
pub use state::{AlignOp, GridDef};')"
put "$t" crates/signex-app/src/app/x.rs 'use crate::library::editor::footprint::{AlignOp, FootprintCanvas};'
expect facade_group_member fail "$t"

t="$(facade_tree facade_group_wrapped 'pub use canvas::FootprintCanvas;
pub use state::{AlignOp, GridDef};')"
put "$t" crates/signex-app/src/app/x.rs 'use crate::library::editor::footprint::{
    FootprintCanvas,
    sketch_mode::Thing,
    AlignOp,
};'
expect facade_group_wrapped fail "$t"

t="$(facade_tree facade_nested_path_item 'pub use state::mode::ModeSwitch;')"
put "$t" crates/signex-app/src/app/x.rs 'use crate::library::editor::footprint::ModeSwitch;'
expect facade_nested_path_item fail "$t"

t="$(facade_tree facade_alias_name 'pub(crate) use state::board_checks::mm as format_check_mm;')"
put "$t" crates/signex-app/src/app/x.rs 'use crate::library::editor::footprint::format_check_mm;'
expect facade_alias_name fail "$t"

# A new re-export is counted with no edit to the script.
t="$(facade_tree facade_name_drift 'pub use state::EditorMode;
pub use state::Newthing;')"
put "$t" crates/signex-app/src/app/x.rs 'use crate::library::editor::footprint::Newthing;'
expect facade_name_drift fail "$t"

t="$(facade_tree facade_item_used_as_path 'pub use state::EditorMode;')"
put "$t" crates/signex-app/src/app/x.rs 'fn f() { let m = crate::library::editor::footprint::EditorMode::Pad; }'
expect facade_item_used_as_path fail "$t"

# A glob re-export hides the names: the gate refuses instead of counting zero.
t="$(facade_tree facade_glob_refused 'pub use state::*;')"
expect facade_glob_refused fail "$t"

# A statement counts once: a wrapped group, and a line the old rule also matches.
t="$(facade_tree facade_wrapped_group_counts_once 'pub use state::{AlignOp, GridDef};')"
put "$t" scripts/layer-ratchet-baseline.txt 'symbol_transform_outside_types=0
union_find_outside_net=0
app_library_editor_internals=1'
put "$t" crates/signex-app/src/app/x.rs 'use crate::library::editor::footprint::{
    AlignOp,
    GridDef,
};'
expect facade_wrapped_group_counts_once pass "$t"

t="$(facade_tree facade_and_old_pattern_once 'pub use state::EditorMode;')"
put "$t" scripts/layer-ratchet-baseline.txt 'symbol_transform_outside_types=0
union_find_outside_net=0
app_library_editor_internals=1'
put "$t" crates/signex-app/src/app/x.rs 'fn f(a: crate::library::editor::footprint::state::X, b: crate::library::editor::footprint::EditorMode) {}'
expect facade_and_old_pattern_once pass "$t"

# --- negative controls: the gate must leave these alone ------------------

t="$(new_tree owners_may_hold_their_code)"
put "$t" crates/signex-types/src/x.rs 'pub struct SymbolTransform { a: u8 }'
put "$t" crates/signex-net/src/uf.rs 'pub fn find(parent: &mut HashMap<K, K>, x: K) -> K { x }'
put "$t" crates/signex-app/src/library/editor/a.rs 'use crate::library::editor::footprint::state::EditorMode;'
expect owners_may_hold_their_code pass "$t"

t="$(facade_tree facade_canvas_reexport_is_intended 'pub use canvas::FootprintCanvas;
pub use state::EditorMode;')"
put "$t" crates/signex-app/src/app/x.rs 'use crate::library::editor::footprint::FootprintCanvas;'
expect facade_canvas_reexport_is_intended pass "$t"

t="$(facade_tree facade_reach_in_inside_library_is_fine 'pub use state::EditorMode;')"
put "$t" crates/signex-app/src/library/editor/standalone/x.rs 'use crate::library::editor::footprint::EditorMode;'
expect facade_reach_in_inside_library_is_fine pass "$t"

t="$(facade_tree facade_group_of_canvas_items 'pub use canvas::{FootprintCanvas, FootprintCanvasState};
pub use renumber::RenumberMode;
pub use state::EditorMode;')"
put "$t" crates/signex-app/src/app/x.rs 'use crate::library::editor::footprint::{
    FootprintCanvas, FootprintCanvasState, RenumberMode,
};'
expect facade_group_of_canvas_items pass "$t"

t="$(facade_tree facade_qualified_member_is_not_a_facade_item 'pub use state::Thing;')"
put "$t" crates/signex-app/src/app/x.rs 'use crate::library::editor::footprint::{sketch_mode::Thing};'
expect facade_qualified_member_is_not_a_facade_item pass "$t"

t="$(facade_tree facade_canvas_text_reexport_is_intended 'pub use canvas_text::SketchCanvasText;
pub use state::EditorMode;')"
put "$t" crates/signex-app/src/app/x.rs 'use crate::library::editor::footprint::SketchCanvasText;'
expect facade_canvas_text_reexport_is_intended pass "$t"

t="$(new_tree baseline_matches)"
put "$t" scripts/layer-ratchet-baseline.txt 'symbol_transform_outside_types=0
union_find_outside_net=0
app_library_editor_internals=1'
put "$t" crates/signex-app/src/app/x.rs 'use crate::library::editor::symbol::state::SymbolSelection;'
expect baseline_matches pass "$t"

# --generate rewrites the baseline so a shrunk tree passes again.
t="$(new_tree generate_relocks)"
put "$t" scripts/layer-ratchet-baseline.txt 'symbol_transform_outside_types=0
union_find_outside_net=0
app_library_editor_internals=5'
expect generate_before fail "$t"
expect generate_run pass "$t" --generate
expect generate_after pass "$t"

if (( failures )); then
  echo "check_layer_ratchet controls: $failures case(s) failed"
  exit 1
fi
echo "check_layer_ratchet controls: OK"
