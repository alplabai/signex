#!/usr/bin/env bash
#
# Controls for scripts/check_uifree_state.sh: each shape the gate claims to
# catch must fail it, and each shape it must leave alone must pass. Every case
# runs on a small synthetic signex-app tree (the DOMAIN crates are read from
# this repository's workspace), a rule file naming `Doc` and the listed UI-free
# module `app/clean.rs`, canned `type_uses` facts keyed to that tree, and the
# baseline the unmodified tree generates. The source files feed the syntax
# guard; the facts stand for what the lint resolves in them.
#
# Usage: scripts/test_check_uifree_state.sh
# With UIFREE_FACTS=<facts of this tree> it also checks the real tree.
#
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
GATE="$ROOT/scripts/check_uifree_state.sh"
CENSUS="$ROOT/scripts/check_io_census.sh"
TMP="$(mktemp -d)"
trap 'rm -rf "$TMP"' EXIT

# The workspace's crate roles, read once for every run.
if [[ -z "${ARCH_GUARD_METADATA:-}" ]]; then
  (cd "$ROOT" && cargo metadata --format-version 1 --no-deps) > "$TMP/metadata.json"
  export ARCH_GUARD_METADATA="$TMP/metadata.json"
fi

# Rerun all controls once per awk at hand (BSD awk, plus mawk and gawk).
if [[ -z "${UIFREE_AWK:-}" ]]; then
  status=0 ran=0
  for awk_bin in /usr/bin/awk mawk gawk; do
    command -v "$awk_bin" >/dev/null 2>&1 || continue
    echo "== $awk_bin"
    ran=$((ran + 1))
    UIFREE_AWK="$awk_bin" bash "$0" || status=1
  done
  if (( ran == 0 )); then
    echo "FAIL  no awk found (looked for /usr/bin/awk, mawk, gawk)"
    exit 1
  fi
  exit "$status"
fi

failures=0
SRC=crates/signex-app/src
# The field globs of the real rule file's UiState line, so the controls on the
# 4b rule-profile choice run on the line the gate runs on. The line must name
# the choice (#4200).
UISTATE_GLOBS="$(awk '$1 == "struct" && $3 == "UiState" { print $4 }' "$ROOT/scripts/uifree-state.txt")"
if [[ ",$UISTATE_GLOBS," == *",default_rule_profile,"* ]]; then
  echo "ok    ui_state_line_names_default_rule_profile"
else
  echo "FAIL  ui_state_line_names_default_rule_profile — scripts/uifree-state.txt: '$UISTATE_GLOBS'"
  failures=$((failures + 1))
fi
DOC=signex_app::app::state::Doc
COLOR=iced_core::color::Color
CORE_ID=signex_app::app::core::id::CoreId
SETTINGS_ID=signex_app::app::core::settings::CoreSettings

# ---- canned facts, one JSON line each (the contract of the type_uses lint).
# adt <def> <struct|enum> <file under src/>
adt() {
  jq -nc --arg d "$1" --arg k "$2" --arg f "$SRC/$3" \
    '{fact: "adt", crate: "signex_app", kind: $k, def: $d, module: ($d | split("::")[:-1] | join("::")), file: $f, line: 1}'
}
# field <owner> <variant|-> <field> <file under src/> <line> <uses..>
field() {
  local o="$1" v="$2" n="$3" f="$4" l="$5"
  shift 5
  jq -nc --arg o "$o" --arg v "$v" --arg n "$n" --arg f "$SRC/$f" --argjson l "$l" \
    '{fact: "field", crate: "signex_app", owner: $o, variant: (if $v == "-" then null else $v end), field: $n, file: $f, line: $l, uses: $ARGS.positional}' \
    --args "$@"
}
# docf <field> <line> <uses..>: a field of `Doc`.
docf() { local n="$1" l="$2"; shift 2; field "$DOC" - "$n" app/state.rs "$l" "$@"; }
# modf <module> <file under src/> <def>[@<via>,<via>..]..
modf() {
  jq -nc --arg m "$1" --arg f "$SRC/$2" \
    '{fact: "module", crate: "signex_app", module: $m, file: $f,
      uses: [$ARGS.positional[] | split("@") | {def: .[0], via: ((.[1] // "") | split(",") | map(select(. != "")))}]}' \
    --args "${@:3}"
}
# cleanf <def>[@<via>..]..: names used by the listed module app/clean.rs.
cleanf() { modf signex_app::app::clean app/clean.rs "$@"; }

# The facts of the base tree besides `Doc`'s fields.
{
  adt "$DOC" struct app/state.rs
  adt signex_app::app::kept::Inner struct app/kept.rs
  field signex_app::app::kept::Inner - n app/kept.rs 1
  adt signex_app::app::kept::Kind enum app/kept.rs
  field signex_app::app::kept::Kind Tuple 0 app/kept.rs 2
  field signex_app::app::kept::Kind Named at app/kept.rs 2 std::path::PathBuf
  adt signex_app::app::clean::Clean struct app/clean.rs
  field signex_app::app::clean::Clean - at app/clean.rs 5 std::path::PathBuf
  field signex_app::app::clean::Clean - p app/clean.rs 5 signex_types::schematic::Point
  field signex_app::app::clean::Clean - id app/clean.rs 5 "$CORE_ID"
  adt "$CORE_ID" struct app/core/id.rs
  adt "$SETTINGS_ID" struct app/core/settings.rs
  field "$SETTINGS_ID" - undo_depth app/core/settings.rs 1 core::primitive::usize
  adt signex_app::canvas::Camera struct canvas.rs
  cleanf std::path::PathBuf@std::path signex_types::schematic::Point@signex_types::schematic "$CORE_ID"
  modf signex_app::app::state app/state.rs signex_app::canvas::Camera@signex_app::canvas
} > "$TMP/base-facts"

# `Doc`'s fields in the base tree: two of them count (iced, an unlisted
# signex-app module).
BASE_DOC="$(docf plain 6 std::collections::hash::map::HashMap alloc::string::String core::option::Option
  docf domain 7 signex_types::schematic::Point
  docf ui 8 std::collections::hash::map::HashMap iced_core::window::Id
  docf cam 9 signex_app::canvas::Camera)"
BASE_FIELDS='    pub plain: HashMap<String, Option<u64>>,
    pub domain: signex_types::schematic::Point,
    pub ui: HashMap<window::Id, u8>,
    pub cam: Camera,'

# The scanned struct `Inner` and enum `Kind` of app/kept.rs; nothing counts.
BASE_KEPT='pub struct Inner { pub n: u64 }
pub enum Kind { Unit, Tuple(u8), Named { at: std::path::PathBuf } }'

# make_tree <dir>: the synthetic tree, from the case variables
#   DOC_SRC (Doc's fields), CLEAN (extra production code of app/clean.rs),
#   STATE (extra code after `Doc` in app/state.rs), KEPT (app/kept.rs),
#   LIB (extra code at the end of lib.rs), CHILD (app/clean/child.rs),
#   CLEAN_DECL (the `mod clean` declaration in app.rs), RULES_EXTRA (rule lines),
#   SETTINGS_SRC (app/core/settings.rs, the scanned 4c CoreSettings).
make_tree() {
  local t="$1" src="$1/$SRC"
  mkdir -p "$t/scripts" "$src/app/core"
  printf '%s\n' '[package]' 'name = "signex-app"' '' '[dependencies]' \
    'signex-types = { workspace = true }' 'iced = { workspace = true }' 'uuid = "1"' \
    > "$t/crates/signex-app/Cargo.toml"
  printf '%s\n' 'struct crates/signex-app/src/app/state.rs Doc *,!skip_*' \
    'struct crates/signex-app/src/app/kept.rs Inner' 'enum crates/signex-app/src/app/kept.rs Kind' \
    'struct crates/signex-app/src/app/core/settings.rs CoreSettings' \
    'module crates/signex-app/src/app/clean.rs  # listed UI-free' 'crate uuid' "$RULES_EXTRA" \
    > "$t/scripts/uifree-state.txt"
  printf '%s\n' 'pub mod app;' 'pub mod canvas;' "$LIB" > "$src/lib.rs"
  printf '%s\n' "$CLEAN_DECL" 'pub mod core;' 'pub mod kept;' 'pub mod state;' > "$src/app.rs"
  printf '%s\n' "$KEPT" > "$src/app/kept.rs"
  printf '%s\n' 'pub struct CoreId;' > "$src/app/core/id.rs"
  printf '%s\n' "$SETTINGS_SRC" > "$src/app/core/settings.rs"
  printf '%s\n' 'pub struct Camera;' 'pub fn fit() {}' > "$src/canvas.rs"
  printf '%s\n' 'use std::collections::HashMap;' 'use iced::window;' \
    'use crate::canvas::Camera;' '' 'pub struct Doc {' "$DOC_SRC" '}' "$STATE" > "$src/app/state.rs"
  printf '%s\n' 'use std::path::PathBuf;' 'use signex_types::schematic::Point;' \
    'use crate::app::core::id::CoreId;' '' \
    'pub struct Clean { pub at: PathBuf, pub p: Point, pub id: CoreId }' '' \
    '#[cfg(test)]' 'mod tests {' '    use iced::Color;' '    use crate::canvas::Camera;' '}' \
    "$CLEAN" > "$src/app/clean.rs"
  if [[ -n "$CHILD" ]]; then
    mkdir -p "$src/app/clean"
    printf '%s\n' "$CHILD" > "$src/app/clean/child.rs"
  fi
}

# write_facts <tree> <file>: the meta line keyed to <tree> (KEY overrides the
# key, OS the OS), the base facts (DROP_CLEAN drops the module and type facts
# of app/clean.rs), DOC_FACTS and FACTS.
write_facts() {
  local key="${KEY:-$(IO_CENSUS_ROOT="$1" bash "$CENSUS" --tree-key 2>/dev/null)}"
  {
    jq -nc --arg os "${OS:-linux}" --arg tree "$key" '{fact: "meta", os: $os, tree: $tree, runs: ["workspace"]}'
    if [[ -z "$META_ONLY" ]]; then
      if [[ -n "$DROP_CLEAN" ]]; then
        jq -c 'select(.module != "signex_app::app::clean")' "$TMP/base-facts"
      else
        cat "$TMP/base-facts"
      fi
      printf '%s\n' "$DOC_FACTS" "$FACTS" | grep -v '^$' || true
    fi
  } > "$2"
}

reset_case() {
  DOC_SRC="$BASE_FIELDS" DOC_FACTS="$BASE_DOC" FACTS="" CLEAN="" STATE="" KEPT="$BASE_KEPT"
  LIB="" CHILD="" KEY="" OS="" META_ONLY="" NO_FACTS="" DROP_CLEAN="" RULES_EXTRA=""
  CLEAN_DECL='pub mod clean;'
  SETTINGS_SRC='pub struct CoreSettings { pub undo_depth: usize }'
}

reset_case
make_tree "$TMP/base"
write_facts "$TMP/base" "$TMP/base.jsonl"
UIFREE_FACTS="$TMP/base.jsonl" UIFREE_ROOT="$TMP/base" bash "$GATE" --generate >/dev/null

# run_case <name> <pass|fail|stop> [message]: builds the tree and facts from
# the case variables, then resets them. fail = exit 1, stop = exit 2 (no or
# unusable facts). A fail or stop case must print `message`; a pass case the
# OK line or `message`.
run_case() {
  local name="$1" expect="$2" want="${3:-}" tree="$TMP/$1" status=0 out code
  make_tree "$tree"
  cp "$TMP/base/scripts/uifree-state-baseline.txt" "$tree/scripts/"
  write_facts "$tree" "$tree.jsonl"
  if [[ -n "$NO_FACTS" ]]; then
    out="$(env -u UIFREE_FACTS -u IO_CENSUS_FACTS UIFREE_ROOT="$tree" bash "$GATE" 2>&1)" || status=$?
  else
    out="$(UIFREE_FACTS="$tree.jsonl" UIFREE_ROOT="$tree" bash "$GATE" 2>&1)" || status=$?
  fi
  [[ "$expect" == pass && -z "$want" ]] && want="UI-free state: OK"
  case "$expect" in pass) code=0 ;; fail) code=1 ;; *) code=2 ;; esac
  if (( status != code )); then
    echo "FAIL  $name — expected $expect (exit $code), gate exit $status: $out"
    failures=$((failures + 1))
  elif [[ "$out" != *"$want"* ]]; then
    echo "FAIL  $name — output lacks '$want': $out"
    failures=$((failures + 1))
  else
    echo "ok    $name"
  fi
  reset_case
}

# --- negative controls: the gate must pass these --------------------------

run_case base_tree pass 'OK — 2 counted fields (baseline 2), 1 UI-free modules'

FACTS="$(docf id 10 "$CORE_ID"; docf ids 11 alloc::vec::Vec uuid::Uuid
  docf at 12 core::option::Option signex_types::schematic::Point; docf n 13)"
run_case core_and_domain_fields pass

FACTS="$(docf clean 10 signex_app::app::clean::Clean)"
run_case listed_module_type pass

DOC_FACTS="$(docf plain 6 core::primitive::u64; docf ui 7 std::collections::hash::map::HashMap iced_core::window::Id)"
DOC_SRC='    pub plain: u64,
    pub ui: HashMap<window::Id, u8>,'
run_case below_baseline_passes pass 'below the baseline of 2. Lower it'

# The lint sees production code only: a test helper has no facts.
CLEAN='
#[cfg(test)]
fn helper() { let _ = crate::canvas::fit(); }'
run_case listed_module_test_code_ignored pass

FACTS="$(docf skip_colour 10 "$COLOR")"
run_case excluded_field_glob pass

FACTS="$(docf at 10 signex_types::schematic::Point)"
STATE='use signex_types::schematic::Point;
fn to_screen() { use iced::Point; let _ = Point::ORIGIN; }'
run_case fn_scope_use_does_not_count pass

DOC_SRC="$BASE_FIELDS
    #[cfg(test)]
    pub probe: iced::Color,"
run_case test_field_does_not_count pass

KEPT='pub struct Inner { pub n: u64 }
pub enum Kind {
    Unit,
    Tuple(u8),
    Named { at: std::path::PathBuf },
    #[cfg(test)]
    Probe(iced::Color),
}'
run_case test_variant_does_not_count pass

KEPT='use std::collections::*;
pub struct Inner { pub n: u64, pub r: Result<u8, u8> }
pub enum Kind { Unit, Tuple(u8), Named { at: std::path::PathBuf } }'
FACTS="$(field signex_app::app::kept::Inner - r app/kept.rs 2 core::result::Result)"
run_case std_glob_keeps_prelude pass

CLEAN='
pub fn f() -> std::path::PathBuf { let _ = crate::app::core::id::CoreId; PathBuf::new() }'
# `via` lists re-export modules only: a plain `crate::app::core::..` path has none.
FACTS="$(cleanf std::path::PathBuf::new "$CORE_ID")"
run_case listed_module_uses_core_and_std pass

# A core type re-exported by a listed module: the via is allowed.
CLEAN='pub use crate::app::core::id::CoreId as Id;
pub fn f() { let _ = self::Id; }'
FACTS="$(cleanf "$CORE_ID@signex_app::app::clean")"
run_case listed_module_via_listed_module_self pass
# A child of the listed module names it through the listed parent's re-export.
CLEAN='pub use crate::app::core::id::CoreId;
mod child;'
CHILD='pub fn f() { let _ = super::CoreId; }'
FACTS="$(modf signex_app::app::clean::child app/clean/child.rs "$CORE_ID@signex_app::app::clean")"
run_case listed_module_via_listed_module pass
# A child listed on its own line is an allowed field origin.
RULES_EXTRA='module crates/signex-app/src/app/clean/child.rs'
CLEAN='mod child;'
CHILD='pub struct Thing;'
FACTS="$(adt signex_app::app::clean::child::Thing struct app/clean/child.rs; docf thing 10 signex_app::app::clean::child::Thing)"
run_case listed_child_type_as_field pass

CLEAN='
#[allow(clippy::too_many_arguments)]
#[expect(clippy::needless_return)]
#[rustfmt::skip]
#[allow(
    clippy::type_complexity,
    clippy::large_enum_variant
)]
pub fn f() {}'
run_case listed_module_tool_attributes_pass pass

CLEAN='
pub fn g() -> std::io::Result<()> { use std::io; Err(io::Error::other("x")) }'
FACTS="$(cleanf std::io::error::Error::other@std::io std::io::error::Result@std::io)"
run_case listed_module_fn_scope_use_binds pass

# The 4c settings struct is a scanned core type: a document field may hold it.
FACTS="$(docf settings 10 "$SETTINGS_ID")"
run_case core_settings_as_document_field pass

# The 4b rule-profile choice (#4200) is a plain name in CoreSettings.
SETTINGS_SRC='pub struct CoreSettings { pub undo_depth: usize, pub default_rule_profile: Option<String> }'
FACTS="$(field "$SETTINGS_ID" - default_rule_profile app/core/settings.rs 1 core::option::Option alloc::string::String)"
run_case core_settings_holds_the_default_rule_profile pass

# The UiState line of the real rule file: GUI fields are excluded by name,
# and `default_rule_profile` is named. `Gui` stands for UiState; its `erc_`
# field counts nothing, so the line has a field to scan.
GUI_ID=signex_app::app::kept::Gui
GUI_RULE="struct crates/signex-app/src/app/kept.rs Gui $UISTATE_GLOBS"
GUI_BASE='pub struct Gui { pub erc_rows: u8, pub erc_dialog_open: bool, pub profile_manager: iced::Color }'
GUI_FACTS="$(adt "$GUI_ID" struct app/kept.rs
  field "$GUI_ID" - erc_rows app/kept.rs 3 core::primitive::u8
  field "$GUI_ID" - erc_dialog_open app/kept.rs 3 core::primitive::bool
  field "$GUI_ID" - profile_manager app/kept.rs 3 "$COLOR")"
KEPT="$BASE_KEPT
$GUI_BASE"
RULES_EXTRA="$GUI_RULE"
FACTS="$GUI_FACTS"
run_case ui_state_line_leaves_excluded_gui_fields pass

# A core type that holds itself: the transitive walk ends.
FACTS="$(field "$CORE_ID" - next app/core/id.rs 1 alloc::boxed::Box "$CORE_ID"; docf id 10 "$CORE_ID")"
run_case transitive_cycle_terminates pass

# --- positive controls: the gate must flag these ---------------------------

FACTS="$(docf colour 10 "$COLOR")"
run_case iced_field fail 'state.rs:10 Doc.colour uses iced_core::color::Color'
FACTS="$(docf colours 10 alloc::vec::Vec "$COLOR")"
run_case iced_generic_argument fail 'Doc.colours uses iced_core::color::Color'
FACTS="$(docf w 10 iced_core::window::settings::Settings)"
run_case iced_through_use_alias fail 'Doc.w uses iced_core::window::settings::Settings'
FACTS="$(docf cam2 10 core::option::Option signex_app::canvas::Camera)"
run_case unlisted_app_type fail 'Doc.cam2 uses signex_app::canvas::Camera'
FACTS="$(docf doc 10 alloc::boxed::Box "$DOC")"
run_case same_file_type_counts fail 'Doc.doc uses signex_app::app::state::Doc'
FACTS="$(docf cam3 10 signex_app::canvas::Camera)"
run_case super_path_resolves fail 'Doc.cam3 uses signex_app::canvas::Camera'

# A glob import supplies a GUI type under a plain name.
STATE='use crate::canvas::*;'
FACTS="$(docf thing 10 signex_app::canvas::Mystery)"
run_case glob_import_supplies_gui_type fail 'Doc.thing uses signex_app::canvas::Mystery'
KEPT='use iced::*;
pub struct Inner { pub n: u64, pub r: Result }
pub enum Kind { Unit, Tuple(u8), Named { at: std::path::PathBuf } }'
FACTS="$(field signex_app::app::kept::Inner - r app/kept.rs 2 core::result::Result iced::error::Error)"
run_case glob_import_shadows_prelude fail 'Inner.r uses iced::error::Error'

FACTS="$(docf scan_colour 10 "$COLOR")"
run_case glob_scans_other_fields fail 'Doc.scan_colour uses iced_core::color::Color'
STATE='use iced::Point;
fn to_doc() {
    use signex_types::schematic::Point;
    let _ = Point::default();
}'
FACTS="$(docf at 10 iced_core::point::Point)"
run_case fn_scope_use_does_not_rebind fail 'Doc.at uses iced_core::point::Point'
STATE='use iced::Color;
mod convert {
    use std::string::String as Color;
    pub fn f(_: Color) {}
}'
FACTS="$(docf c 10 "$COLOR")"
run_case inline_mod_use_does_not_rebind fail 'Doc.c uses iced_core::color::Color'

# A non-test cfg: the Linux facts see one arm only.
STATE='#[cfg(feature = "a")]
use signex_types::Color;
#[cfg(not(feature = "a"))]
use iced::Color;'
FACTS="$(docf c 10 signex_types::schematic::Color)"
run_case cfg_in_scanned_file fail 'state.rs:11 uses a non-test cfg'
STATE='#[cfg_attr(feature = "a", derive(Debug))]
pub struct Extra;'
run_case cfg_attr_in_scanned_file fail 'uses a non-test cfg'
# The one feature cfg allowed (Hakan, 2026-12-16): exactly the
# integration-test feature next to `test`, on a scanned file and on a listed
# module's declaration. Any other name or shape stays a non-test cfg.
STATE='#[cfg(any(test, feature = "__internal_tests"))]
pub struct Observed;'
run_case internal_tests_cfg_passes pass
CLEAN_DECL='#[cfg(any(test, feature = "__internal_tests"))]
pub mod clean;'
run_case internal_tests_cfg_on_listed_decl_passes pass
STATE='#[cfg(any(test, feature = "other"))]
pub struct Observed;'
run_case other_feature_cfg fail 'uses a non-test cfg'
STATE='#[cfg_attr(any(test, feature = "__internal_tests"), derive(Debug))]
pub struct Observed;'
run_case internal_tests_cfg_attr fail 'uses a non-test cfg'
STATE='#[cfg(not(any(test, feature = "__internal_tests")))]
pub struct Observed;'
run_case internal_tests_cfg_negated fail 'uses a non-test cfg'
STATE='#[cfg(any(test, feature = "__internal_tests", feature = "a"))]
pub struct Observed;'
run_case internal_tests_cfg_widened fail 'uses a non-test cfg'
STATE='#[cfg(any(test, feature = "__internal_tests"))] #[cfg(any(test, feature = "a"))] pub struct Observed;'
run_case internal_tests_cfg_beside_another fail 'uses a non-test cfg'
# A `use` splits the line into several lexer records; one match allows one
# rewrite on the whole line, not one per record.
STATE='#[cfg(any(test, feature = "__internal_tests"))] use std::fmt; #[cfg(any(test, feature = "a"))] pub struct Observed;'
run_case internal_tests_cfg_split_by_use fail 'uses a non-test cfg'
CLEAN_DECL='#[cfg(any(test, feature = "__internal_tests"))] use std::fmt; #[cfg(any(test, feature = "a"))] pub mod clean;'
run_case internal_tests_cfg_split_by_use_on_decl fail 'uses a non-test cfg'
CLEAN_DECL='use std::fmt; #[cfg(feature = "a")] pub mod clean;'
run_case cfg_on_decl_after_use fail 'uses a non-test cfg'
CLEAN_DECL='#[cfg(any(test, feature = "a"))] pub mod clean; use std::fmt; #[cfg(any(test, feature = "__internal_tests"))] fn x() {}'
run_case internal_tests_cfg_after_decl_on_its_line fail 'uses a non-test cfg'
# The allowed attribute must stand alone on its line in rustfmt form.
STATE='#[cfg(any(test,feature="__internal_tests"))]
pub struct Observed;'
run_case internal_tests_cfg_not_rustfmt_form fail 'uses a non-test cfg'

# The 4c settings block: a UI dependency in CoreSettings fails the gate, as
# its own field and through the document field that holds it.
SETTINGS_SRC='pub struct CoreSettings { pub undo_depth: usize, pub colour: iced::Color }'
FACTS="$(field "$SETTINGS_ID" - colour app/core/settings.rs 1 "$COLOR")"
run_case core_settings_gains_iced fail 'CoreSettings.colour uses iced_core::color::Color'
SETTINGS_SRC='pub struct CoreSettings { pub undo_depth: usize, pub colour: iced::Color }'
FACTS="$(field "$SETTINGS_ID" - colour app/core/settings.rs 1 "$COLOR"; docf settings 10 "$SETTINGS_ID")"
run_case core_settings_document_field_gains_iced fail "Doc.settings uses $SETTINGS_ID > iced_core::color::Color"
SETTINGS_SRC='pub struct CoreSettings { pub undo_depth: usize, pub cam: Camera }'
FACTS="$(field "$SETTINGS_ID" - cam app/core/settings.rs 1 signex_app::canvas::Camera)"
run_case core_settings_gains_unlisted_app_type fail 'CoreSettings.cam uses signex_app::canvas::Camera'

# The 4b rule-profile choice (#4200): the choice coming back on UiState with a
# GUI type fails, because the UiState line names it. The control just above
# (`ui_state_line_leaves_excluded_gui_fields`) is the same tree without it.
SETTINGS_SRC='pub struct CoreSettings { pub undo_depth: usize, pub default_rule_profile: Option<Camera> }'
FACTS="$(field "$SETTINGS_ID" - default_rule_profile app/core/settings.rs 1 core::option::Option signex_app::canvas::Camera)"
run_case core_settings_default_rule_profile_gains_gui_type fail 'CoreSettings.default_rule_profile uses signex_app::canvas::Camera'
KEPT="$BASE_KEPT
pub struct Gui { pub erc_rows: u8, pub erc_dialog_open: bool, pub profile_manager: iced::Color, pub default_rule_profile: Option<Camera> }"
RULES_EXTRA="$GUI_RULE"
FACTS="$GUI_FACTS
$(field "$GUI_ID" - default_rule_profile app/kept.rs 3 core::option::Option signex_app::canvas::Camera)"
run_case ui_state_default_rule_profile_comes_back fail 'Gui.default_rule_profile uses signex_app::canvas::Camera'
# Without the name in the line the same field is not scanned: this is why the
# UiState line names it (the gap the 2026-12-12 amendment of ADR-0006 closes).
KEPT="$BASE_KEPT
pub struct Gui { pub erc_rows: u8, pub erc_dialog_open: bool, pub profile_manager: iced::Color, pub default_rule_profile: Option<Camera> }"
RULES_EXTRA="struct crates/signex-app/src/app/kept.rs Gui ${UISTATE_GLOBS/default_rule_profile,/}"
FACTS="$GUI_FACTS
$(field "$GUI_ID" - default_rule_profile app/kept.rs 3 core::option::Option signex_app::canvas::Camera)"
run_case ui_state_line_without_the_name_misses_it pass

# The 4c editing and output values (#4201) are CoreSettings fields; the UiState
# line names each, so one coming back on UiState with a GUI type fails.
MOVED_4C="annotate_undo cross_out_not_fitted pcb_dimension_defaults paste_designators"
for moved in $MOVED_4C; do
  if [[ ",$UISTATE_GLOBS," == *",$moved,"* ]]; then
    echo "ok    ui_state_line_names_$moved"
  else
    echo "FAIL  ui_state_line_names_$moved — scripts/uifree-state.txt: '$UISTATE_GLOBS'"
    failures=$((failures + 1))
  fi
done
SETTINGS_SRC='pub struct CoreSettings { pub undo_depth: usize, pub annotate_undo: AnnotateUndo, pub cross_out_not_fitted: bool, pub pcb_dimension_defaults: DimensionDefaults, pub paste_designators: PasteDesignators }'
FACTS="$(field "$SETTINGS_ID" - annotate_undo app/core/settings.rs 1 signex_types::project::annotate_undo::AnnotateUndo
  field "$SETTINGS_ID" - cross_out_not_fitted app/core/settings.rs 1 core::primitive::bool
  field "$SETTINGS_ID" - pcb_dimension_defaults app/core/settings.rs 1 signex_types::pcb_dimension_style::DimensionDefaults
  field "$SETTINGS_ID" - paste_designators app/core/settings.rs 1 signex_types::paste_designators::PasteDesignators)"
run_case core_settings_holds_the_four_editing_values pass
# The type stays in signex-types: the old home, an unlisted app module, fails.
SETTINGS_SRC='pub struct CoreSettings { pub undo_depth: usize, pub paste_designators: PasteDesignators }'
FACTS="$(field "$SETTINGS_ID" - paste_designators app/core/settings.rs 1 signex_app::paste_prefs::PasteDesignators)"
run_case core_settings_paste_designators_in_an_app_module fail 'CoreSettings.paste_designators uses signex_app::paste_prefs::PasteDesignators'
for moved in $MOVED_4C; do
  # run_case resets the variables, so each case sets them again.
  KEPT="$BASE_KEPT
pub struct Gui { pub erc_rows: u8, pub erc_dialog_open: bool, pub profile_manager: iced::Color, pub $moved: Option<Camera> }"
  RULES_EXTRA="$GUI_RULE"
  FACTS="$GUI_FACTS
$(field "$GUI_ID" - "$moved" app/kept.rs 3 core::option::Option signex_app::canvas::Camera)"
  run_case "ui_state_${moved}_comes_back" fail "Gui.$moved uses signex_app::canvas::Camera"
  # Without the name in the line the same field is not scanned.
  KEPT="$BASE_KEPT
pub struct Gui { pub erc_rows: u8, pub erc_dialog_open: bool, pub profile_manager: iced::Color, pub $moved: Option<Camera> }"
  RULES_EXTRA="struct crates/signex-app/src/app/kept.rs Gui ${UISTATE_GLOBS/$moved,/}"
  FACTS="$GUI_FACTS
$(field "$GUI_ID" - "$moved" app/kept.rs 3 core::option::Option signex_app::canvas::Camera)"
  run_case "ui_state_line_without_${moved}_misses_it" pass
done

KEPT='pub struct Inner { pub n: u64, pub ui: iced::Color }
pub enum Kind { Unit, Tuple(u8), Named { at: std::path::PathBuf } }'
FACTS="$(field signex_app::app::kept::Inner - ui app/kept.rs 1 "$COLOR")"
run_case nested_struct_gains_iced fail 'Inner.ui uses iced_core::color::Color'
FACTS="$(field signex_app::app::kept::Kind Tuple 1 app/kept.rs 2 "$COLOR")"
run_case enum_tuple_variant_gains_iced fail 'Kind::Tuple.1 uses iced_core::color::Color'
FACTS="$(field signex_app::app::kept::Kind Named c app/kept.rs 2 "$COLOR")"
run_case enum_named_variant_gains_iced fail 'Kind::Named.c uses iced_core::color::Color'

DOC_FACTS="$(docf plain 6 core::primitive::u64
  docf ui 7 std::collections::hash::map::HashMap iced_core::window::Id
  docf colour 8 "$COLOR")"
run_case swapped_field_fails fail 'Doc.colour uses iced_core::color::Color'

CLEAN='use iced::Color;'
FACTS="$(cleanf "$COLOR")"
run_case listed_module_imports_iced fail '(signex_app::app::clean) names iced_core::color::Color'
CLEAN='use crate::canvas::Camera;'
FACTS="$(cleanf signex_app::canvas::Camera@signex_app::canvas)"
run_case listed_module_imports_gui_module fail 'names signex_app::canvas::Camera'
CLEAN='use super::state::Doc;'
FACTS="$(cleanf "$DOC@signex_app::app")"
run_case listed_module_super_to_gui fail 'names signex_app::app::state::Doc'
CLEAN='pub fn f() { crate::canvas::fit(); }'
FACTS="$(cleanf signex_app::canvas::fit@signex_app::canvas)"
run_case listed_module_names_gui_inline fail 'names signex_app::canvas::fit'
CLEAN='pub fn f() -> iced::Color { todo!() }'
FACTS="$(cleanf "$COLOR")"
run_case listed_module_names_iced_inline fail 'names iced_core::color::Color'
CLEAN='include!("gen.rs");'
run_case listed_module_include fail 'clean.rs:12 pastes source with include!'
CLEAN='extern crate iced;'
run_case listed_module_extern_crate fail 'clean.rs:12 links extern crate iced'
CLEAN='#[path = "../canvas.rs"]
mod view;'
run_case listed_module_path_attr fail 'mounts a file with #[path]'
# A module under a listed module is not listed with it: naming it fails,
# and so does its type as a field origin.
CLEAN='mod child;
pub fn f() { child::run(); }'
CHILD='pub fn run() {}'
FACTS="$(cleanf signex_app::app::clean::child::run)"
run_case listed_module_unlisted_child fail '(signex_app::app::clean) names signex_app::app::clean::child::run'
CHILD='pub struct Thing;'
FACTS="$(adt signex_app::app::clean::child::Thing struct app/clean/child.rs; docf thing 10 signex_app::app::clean::child::Thing)"
run_case unlisted_child_type_as_field fail 'Doc.thing uses signex_app::app::clean::child::Thing'
# Yet the code of a module under a listed module is held to its closure and guard.
CLEAN='mod child;'
CHILD='pub fn run() -> iced::Color { todo!() }'
FACTS="$(modf signex_app::app::clean::child app/clean/child.rs "$COLOR")"
run_case listed_module_child_names_iced fail '(signex_app::app::clean::child) names iced_core::color::Color'
CLEAN='mod child;'
CHILD='#[cfg(target_os = "macos")]
pub fn run() {}'
run_case listed_module_child_cfg fail 'child.rs:1 uses a non-test cfg'
# A listed module the facts do not cover from its own file: cfg-gated off
# Linux, mounted from another file, or missing.
DROP_CLEAN=1
run_case listed_module_without_facts fail 'lists module crates/signex-app/src/app/clean.rs; the facts hold no module or type fact'
DROP_CLEAN=1
FACTS="$(modf signex_app::app::clean app/gui_clean.rs std::path::PathBuf)"
run_case listed_module_facts_from_other_file fail 'lists module crates/signex-app/src/app/clean.rs; the facts hold no module or type fact'
DROP_CLEAN=1
FACTS="$(adt signex_app::app::clean::Clean struct app/gui_clean.rs)"
run_case listed_module_type_facts_from_other_file fail 'lists module crates/signex-app/src/app/clean.rs; the facts hold no module or type fact'
CLEAN_DECL='#[cfg(target_os = "macos")]
pub mod clean;'
run_case listed_module_cfg_gated_decl fail 'app.rs:2 mod clean uses a non-test cfg'
CLEAN_DECL='#[path = "gui_clean.rs"]
pub mod clean;'
DROP_CLEAN=1
FACTS="$(adt signex_app::app::clean::Clean struct app/gui_clean.rs)"
run_case listed_module_path_mounted_decl fail 'app.rs:1 mounts a file with #[path]'
CLEAN_DECL='pub mod clean;
include!("more_mods.rs");'
run_case listed_module_parent_include fail 'app.rs:2 pastes source with include!'
RULES_EXTRA='struct crates/signex-app/src/app/state.rs Ghost'
run_case rule_struct_without_facts fail 'names struct Ghost in crates/signex-app/src/app/state.rs; the facts hold no such struct'
CLEAN='#[allow(non_upper_case_globals)]
const iced: () = ();
pub fn f() -> iced::Color { todo!() }'
FACTS="$(cleanf "$COLOR")"
run_case listed_module_const_does_not_shadow_crate fail 'names iced_core::color::Color'
CLEAN='use crate as root;'
FACTS="$(cleanf signex_app)"
run_case listed_module_imports_crate_root fail '(signex_app::app::clean) names signex_app'
CLEAN='use crate::io;
pub fn g() { use std::io; let _ = io::stdin(); }
pub fn h() {
    io::run();
}'
FACTS="$(cleanf std::io::stdio::stdin@std::io signex_app::io::run@signex_app::io)"
run_case listed_module_fn_scope_use_ends_with_block fail 'names signex_app::io::run'
CLEAN='use crate::clippy;
#[allow(clippy::too_many_arguments)]
pub fn f() { clippy::run(); }'
FACTS="$(cleanf signex_app::clippy::run@signex_app::clippy)"
run_case listed_module_tool_head_outside_attribute fail 'names signex_app::clippy::run'

DOC_SRC="$BASE_FIELDS
    pub last: std::Color,"
STATE='extern crate iced as std;'
FACTS="$(docf last 10 "$COLOR")"
run_case extern_crate_alias_rebinds fail 'Doc.last uses iced_core::color::Color'
DOC_SRC="$BASE_FIELDS
    pub last: Option!(),"
STATE='macro_rules! Option {
    () => { iced::Color };
}'
FACTS="$(docf last 10 "$COLOR")"
run_case prelude_named_macro_counts fail 'Doc.last uses iced_core::color::Color'
DOC_SRC="$BASE_FIELDS
    pub id: uuid::Color,"
LIB='extern crate iced as uuid;'
FACTS="$(docf id 10 "$COLOR")"
run_case crate_root_extern_crate_alias fail 'Doc.id uses iced_core::color::Color'
LIB='extern crate signex_types as uuid;'
run_case crate_root_extern_crate_alias_of_allowed_crate fail 'lib.rs:3 aliases an extern crate at the crate root'

# A re-export of iced through an unlisted module is judged where iced defines it.
STATE='use crate::widgets::Color;'
FACTS="$(docf colour 10 "$COLOR")"
run_case reexport_iced_through_unlisted_module fail 'Doc.colour uses iced_core::color::Color'
# A core type named through the GUI hub `crate::app` (a re-export there).
CLEAN='use crate::app::CoreId;'
FACTS="$(cleanf "$CORE_ID@signex_app::app")"
run_case via_gui_module_in_listed_module fail 'reaches signex_app::app::core::id::CoreId through signex_app::app'
# An allowed core type that holds an iced field counts for the outer field.
FACTS="$(field "$CORE_ID" - colour app/core/id.rs 1 "$COLOR"; docf id 10 "$CORE_ID")"
run_case transitive_core_type_holds_iced fail "Doc.id uses $CORE_ID > iced_core::color::Color"
FACTS="$(docf items 10 alloc::vec::Vec param:T)"
run_case generic_param_counts fail 'Doc.items uses param:T'
# A def the lint could not normalize counts (fail-safe).
FACTS="$(docf weird 10 unnormalized:signex_app::app::state::Doc.weird)"
run_case unnormalized_use_counts fail 'Doc.weird uses unnormalized:signex_app::app::state::Doc.weird'

# --- fail closed: no or unusable facts stop the gate ----------------------

NO_FACTS=1
run_case no_facts stop 'no type facts'
META_ONLY=1
run_case no_signex_app_facts stop 'holds no signex_app type facts'
KEY=0000000000000000000000000000000000000000
run_case stale_tree_key stop 'holds no linux/workspace run of this tree'
OS=macos
run_case macos_facts_only stop 'holds no linux/workspace run of this tree'

# --- and the real tree passes, given its facts ------------------------------

if [[ -n "${UIFREE_FACTS:-}" ]]; then
  if UIFREE_AWK="$UIFREE_AWK" bash "$GATE" >/dev/null 2>&1; then
    echo "ok    real_tree"
  else
    echo "FAIL  real_tree — the gate rejects the current workspace"
    failures=$((failures + 1))
  fi
else
  echo "skip  real_tree — no UIFREE_FACTS (CI checks it in the check job)"
fi

if [[ $failures -ne 0 ]]; then
  echo "$failures control(s) failed"
  exit 1
fi
echo "All UI-free state controls passed."
