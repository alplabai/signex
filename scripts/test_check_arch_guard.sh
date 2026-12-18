#!/usr/bin/env bash
#
# Controls for scripts/check_arch_guard.sh: each shape the gate claims to catch
# must fail it, and each shape it must leave alone must pass. Runs the gate on
# hand-written `cargo metadata` JSON, so no cargo or network is needed.
#
# Usage: scripts/test_check_arch_guard.sh
#
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
GATE="$ROOT/scripts/check_arch_guard.sh"
TMP="$(mktemp -d)"
trap 'rm -rf "$TMP"' EXIT

failures=0

# with_roles <packages JSON array>: the metadata JSON, where a package that
# carries no `metadata` key gets the role its name has in the real tree
# (signex-app: app; signex-widgets, signex-i18n: mixed; any other: domain).
# The io-block crate of the rule 8 cases (signex-io-shared) is a fixture only.
# A package with an explicit `metadata` (even null) keeps it.
with_roles() {
  jq -c '{packages: map(if has("metadata") then . else .metadata = {signex: {role: (
    if .name == "signex-app" then "app"
    elif .name == "signex-widgets" or .name == "signex-i18n" then "mixed"
    else "domain" end)}} end)}' <<<"$1"
}

# fixture_files <prefix>: from <prefix>.json, writes the role table
# <prefix>.roles (ROLE_TABLE when set, else `<crate> <role>` for every crate
# with a role) and <prefix>.dylint (DYLINT_TOML when set, else the app,
# adapter and io-block crates as dylint names, plus a module-path `view` entry the gate
# must skip).
fixture_files() {
  local p="$1"
  if [[ -n "${ROLE_TABLE+set}" ]]; then
    printf '%s\n' "$ROLE_TABLE" > "$p.roles"
  else
    jq -r '.packages[] | select((.metadata.signex.role? // "") != "")
      | "\(.name) \(.metadata.signex.role)"' "$p.json" > "$p.roles"
  fi
  if [[ -n "${DYLINT_TOML+set}" ]]; then
    printf '%s\n' "$DYLINT_TOML" > "$p.dylint"
    return
  fi
  names() {
    jq -r --arg r "$1" '[.packages[] | select(.metadata.signex.role? == $r)
      | "\"" + (.name | gsub("-"; "_")) + "\""] | join(", ")' "$p.json"
  }
  printf '%s\n' '[signex_arch.roles]' "adapter = [$(names adapter)]" "io-block = [$(names io-block)]" \
    "app = [$(names app)]" 'view = ["signex_app::app::view"]' > "$p.dylint"
}

# run_case <name> <expected: fail|pass> <edges file body> <packages JSON array> [message]
#
# The exit code alone is not enough: a gate that crashes under `set -e` also
# exits 1, so a "must fail" case would pass without testing its rule. A fail
# case must print `message`; a pass case must print the OK line.
run_case() {
  local name="$1" expect="$2" edges="$3" packages="$4" want="${5:-}" status out
  printf '%s\n' "$edges" > "$TMP/$name.edges"
  with_roles "$packages" > "$TMP/$name.json"
  fixture_files "$TMP/$name"
  # BASE_TABLE / BASE_GUARD: the base commit's scripts/arch-roles.txt and
  # scripts/check_arch_guard.sh, committed to a scratch repository the case
  # runs `--no-growth` against.
  local repo="$TMP/$name.git" args=()
  if [[ -n "${BASE_TABLE+set}" || -n "${BASE_GUARD+set}" ]]; then
    mkdir -p "$repo/scripts"
    if [[ -n "${BASE_TABLE+set}" ]]; then printf '%s\n' "$BASE_TABLE" > "$repo/scripts/arch-roles.txt"; fi
    if [[ -n "${BASE_GUARD+set}" ]]; then printf '%s\n' "$BASE_GUARD" > "$repo/scripts/check_arch_guard.sh"; fi
    git -C "$repo" init -q
    git -C "$repo" add -A
    git -C "$repo" -c user.name=control -c user.email=control@invalid -c commit.gpgsign=false \
      commit -qm base
    args=(--no-growth HEAD)
  fi
  status=0
  out="$(ARCH_GUARD_EDGES="$TMP/$name.edges" ARCH_GUARD_METADATA="$TMP/$name.json" \
    ARCH_GUARD_ROLES="$TMP/$name.roles" ARCH_GUARD_DYLINT="$TMP/$name.dylint" \
    ARCH_GUARD_GIT="$repo" bash "$GATE" ${args[@]+"${args[@]}"} 2>&1)" || status=$?
  # A pass case must print the OK line, and `message` too when one is given.
  if [[ "$expect" == pass && -n "$want" && "$out" != *"$want"* ]]; then
    echo "FAIL  $name — output lacks '$want': $out"
    failures=$((failures + 1))
    return
  fi
  [[ "$expect" == pass ]] && want="Arch guard: OK"
  if [[ "$expect" == fail && $status -ne 1 ]] || [[ "$expect" == pass && $status -ne 0 ]]; then
    echo "FAIL  $name — expected $expect, gate exit $status"
    failures=$((failures + 1))
  elif [[ -n "$want" && "$out" != *"$want"* ]]; then
    echo "FAIL  $name — output lacks '$want': $out"
    failures=$((failures + 1))
  else
    echo "ok    $name"
  fi
}

dep() { printf '{"name": "%s", "kind": %s}' "$1" "${2:-null}"; }

TYPES='{"name": "signex-types", "dependencies": []}'
NET_OK="{\"name\": \"signex-net\", \"dependencies\": [$(dep signex-types)]}"

# --- negative controls: the gate must pass these --------------------------

run_case matching_table pass \
  'signex-net -> signex-types' \
  "[$TYPES, $NET_OK]"

run_case trailing_comment_and_blank_lines pass \
  '# header

signex-net -> signex-types  # why this edge exists' \
  "[$TYPES, $NET_OK]"

run_case dev_dependency_is_exempt pass \
  'signex-net -> signex-types' \
  "[$TYPES, {\"name\": \"signex-net\", \"dependencies\": [$(dep signex-types), $(dep iced '"dev"'), $(dep signex-app '"dev"')]}, {\"name\": \"signex-app\", \"dependencies\": []}]"

run_case external_non_ui_dep_is_fine pass \
  'signex-net -> signex-types' \
  "[$TYPES, {\"name\": \"signex-net\", \"dependencies\": [$(dep signex-types), $(dep serde)]}]"

run_case app_may_use_iced pass \
  'signex-app -> signex-types' \
  "[$TYPES, {\"name\": \"signex-app\", \"dependencies\": [$(dep signex-types), $(dep iced), $(dep wgpu)]}]"

# --- positive controls: the gate must flag these ---------------------------

run_case new_edge_not_in_table fail \
  'signex-net -> signex-types' \
  "[$TYPES, $NET_OK, {\"name\": \"signex-erc\", \"dependencies\": [$(dep signex-net)]}]" \
  "new workspace edge 'signex-erc -> signex-net'"

run_case table_lists_a_removed_edge fail \
  'signex-net -> signex-types
signex-erc -> signex-net' \
  "[$TYPES, $NET_OK, {\"name\": \"signex-erc\", \"dependencies\": []}]" \
  "no Cargo.toml has any more"

run_case domain_crate_on_iced fail \
  'signex-net -> signex-types' \
  "[$TYPES, {\"name\": \"signex-net\", \"dependencies\": [$(dep signex-types), $(dep iced)]}]" \
  "domain crate 'signex-net' depends on 'iced'"

run_case domain_crate_on_iced_prefixed fail \
  'signex-net -> signex-types' \
  "[$TYPES, {\"name\": \"signex-net\", \"dependencies\": [$(dep signex-types), $(dep iced_aw)]}]" \
  "domain crate 'signex-net' depends on 'iced_aw'"

run_case domain_crate_on_wgpu fail \
  '# no workspace edges' \
  "[{\"name\": \"signex-types\", \"dependencies\": [$(dep wgpu)]}]" \
  "domain crate 'signex-types' depends on 'wgpu'"

run_case domain_crate_on_widgets fail \
  'signex-library -> signex-widgets' \
  "[{\"name\": \"signex-widgets\", \"dependencies\": []}, {\"name\": \"signex-library\", \"dependencies\": [$(dep signex-widgets)]}]" \
  "domain crate 'signex-library' depends on 'signex-widgets'"

run_case domain_crate_on_i18n fail \
  'signex-library -> signex-i18n' \
  "[{\"name\": \"signex-i18n\", \"dependencies\": []}, {\"name\": \"signex-library\", \"dependencies\": [$(dep signex-i18n)]}]" \
  "domain crate 'signex-library' depends on 'signex-i18n'"

run_case domain_crate_on_wgpu_subcrate fail \
  'signex-net -> signex-types' \
  "[$TYPES, {\"name\": \"signex-net\", \"dependencies\": [$(dep signex-types), $(dep wgpu-types)]}]" \
  "domain crate 'signex-net' depends on 'wgpu-types'"

run_case domain_crate_on_naga fail \
  'signex-net -> signex-types' \
  "[$TYPES, {\"name\": \"signex-net\", \"dependencies\": [$(dep signex-types), $(dep naga)]}]" \
  "domain crate 'signex-net' depends on 'naga'"

run_case domain_crate_on_glyphon fail \
  'signex-net -> signex-types' \
  "[$TYPES, {\"name\": \"signex-net\", \"dependencies\": [$(dep signex-types), $(dep glyphon)]}]" \
  "domain crate 'signex-net' depends on 'glyphon'"

# --- crate roles (#3531): the role, not the name, picks the rules ----------

role() { printf '"metadata": {"signex": {"role": "%s"}}' "$1"; }
CLI="{\"name\": \"signex-cli\", $(role app), \"dependencies\": []}"
RENDERER="{\"name\": \"signex-renderer\", $(role mixed), \"dependencies\": []}"

run_case new_domain_crate_on_iced fail \
  '# no workspace edges' \
  "[{\"name\": \"signex-newcrate\", $(role domain), \"dependencies\": [$(dep iced)]}]" \
  "domain crate 'signex-newcrate' depends on 'iced'"

run_case crate_without_role fail \
  '# no workspace edges' \
  "[{\"name\": \"signex-types\", \"metadata\": null, \"dependencies\": []}]" \
  "workspace crate 'signex-types' has no role"

run_case crate_with_signex_table_but_no_role fail \
  '# no workspace edges' \
  "[{\"name\": \"signex-types\", \"metadata\": {\"signex\": {}}, \"dependencies\": []}]" \
  "workspace crate 'signex-types' has no role"

run_case crate_with_unknown_role fail \
  '# no workspace edges' \
  "[{\"name\": \"signex-types\", $(role core), \"dependencies\": []}]" \
  "workspace crate 'signex-types' has the unknown role 'core'"

run_case domain_crate_on_app_crate fail \
  'signex-net -> signex-cli' \
  "[$CLI, {\"name\": \"signex-net\", \"dependencies\": [$(dep signex-cli)]}]" \
  "domain crate 'signex-net' depends on 'signex-cli', whose role is 'app'"

run_case domain_crate_on_mixed_crate fail \
  'signex-net -> signex-renderer' \
  "[$RENDERER, {\"name\": \"signex-net\", \"dependencies\": [$(dep signex-renderer)]}]" \
  "domain crate 'signex-net' depends on 'signex-renderer', whose role is 'mixed'"

run_case domain_crate_dev_dep_on_mixed_is_exempt pass \
  '# no workspace edges' \
  "[$RENDERER, {\"name\": \"signex-net\", \"dependencies\": [$(dep signex-renderer '"dev"')]}]"

run_case app_crate_on_mixed_and_app_is_fine pass \
  'signex-cli -> signex-renderer
signex-app -> signex-cli' \
  "[{\"name\": \"signex-cli\", $(role app), \"dependencies\": [$(dep signex-renderer)]}, $RENDERER, {\"name\": \"signex-app\", \"dependencies\": [$(dep signex-cli)]}]"

# --- rule 8: the IO crates (ADR-0006; decided 2026-12-16, Hakan) ------------

BLOCK="{\"name\": \"signex-io-shared\", $(role io-block), \"dependencies\": [$(dep libc)]}"
adapter_on() {
  printf '{"name": "%s", %s, "dependencies": [%s]}' "$1" "$(role adapter)" "$2"
}

run_case adapter_on_io_block_passes pass \
  'signex-io-native -> signex-io-shared' \
  "[$BLOCK, $(adapter_on signex-io-native "$(dep signex-io-shared)")]"

run_case adapter_build_dep_on_io_block_passes pass \
  '# no workspace edges' \
  "[$BLOCK, $(adapter_on signex-io-native "$(dep signex-io-shared '"build"')")]"

# No dev-dependency exemption towards an io-block crate (none was decided);
# an adapter's dev-dependency on one is fine.
run_case app_dev_dep_on_io_block fail \
  '# no workspace edges' \
  "[$BLOCK, {\"name\": \"signex-app\", \"dependencies\": [$(dep signex-io-shared '"dev"')]}]" \
  "'signex-app' (role 'app') depends on the io-block crate 'signex-io-shared' (dev dependency)"

run_case adapter_dev_dep_on_io_block_passes pass \
  '# no workspace edges' \
  "[$BLOCK, $(adapter_on signex-io-native "$(dep signex-io-shared '"dev"')")]"

run_case io_block_on_workspace_crate fail \
  'signex-io-shared -> signex-types' \
  "[$TYPES, {\"name\": \"signex-io-shared\", $(role io-block), \"dependencies\": [$(dep signex-types)]}]" \
  "io-block crate 'signex-io-shared' depends on the workspace crate 'signex-types'"

run_case io_block_on_io_block fail \
  'signex-io-shared -> signex-io-base' \
  "[{\"name\": \"signex-io-base\", $(role io-block), \"dependencies\": []}, {\"name\": \"signex-io-shared\", $(role io-block), \"dependencies\": [$(dep signex-io-base)]}]" \
  "'signex-io-shared' (role 'io-block') depends on the io-block crate 'signex-io-base'"

run_case app_on_io_block fail \
  'signex-app -> signex-io-shared' \
  "[$BLOCK, {\"name\": \"signex-app\", \"dependencies\": [$(dep signex-io-shared)]}]" \
  "'signex-app' (role 'app') depends on the io-block crate 'signex-io-shared'"

run_case domain_on_io_block fail \
  'signex-net -> signex-io-shared' \
  "[$BLOCK, {\"name\": \"signex-net\", \"dependencies\": [$(dep signex-io-shared)]}]" \
  "'signex-net' (role 'domain') depends on the io-block crate 'signex-io-shared'"

run_case mixed_on_io_block fail \
  'signex-renderer -> signex-io-shared' \
  "[$BLOCK, {\"name\": \"signex-renderer\", $(role mixed), \"dependencies\": [$(dep signex-io-shared)]}]" \
  "'signex-renderer' (role 'mixed') depends on the io-block crate 'signex-io-shared'"

run_case app_build_dep_on_io_block fail \
  '# no workspace edges' \
  "[$BLOCK, {\"name\": \"signex-app\", \"dependencies\": [$(dep signex-io-shared '"build"')]}]" \
  "'signex-app' (role 'app') depends on the io-block crate 'signex-io-shared'"

run_case adapter_on_adapter fail \
  'signex-io-native -> signex-io-fs' \
  "[$(adapter_on signex-io-fs ''), $(adapter_on signex-io-native "$(dep signex-io-fs)")]" \
  "adapter crate 'signex-io-native' depends on the adapter crate 'signex-io-fs'"

run_case adapter_build_dep_on_adapter fail \
  '# no workspace edges' \
  "[$(adapter_on signex-io-fs ''), $(adapter_on signex-io-native "$(dep signex-io-fs '"build"')")]" \
  "adapter crate 'signex-io-native' depends on the adapter crate 'signex-io-fs'"

run_case adapter_dev_dep_on_adapter fail \
  '# no workspace edges' \
  "[$(adapter_on signex-io-fs ''), $(adapter_on signex-io-native "$(dep signex-io-fs '"dev"')")]" \
  "adapter crate 'signex-io-native' depends on the adapter crate 'signex-io-fs' (dev dependency)"

DYLINT_TOML='[signex_arch.roles]
adapter = []
app = ["signex_app"]' run_case io_block_missing_from_dylint fail \
  '# no workspace edges' \
  "[$BLOCK, {\"name\": \"signex-app\", \"dependencies\": []}]" \
  "does not list 'signex_io_shared' under 'io-block'"

# --- rule 9: no source included across a rule 8 boundary (decided by Hakan) -

# A fixture tree: an io-block crate, two adapters, an app crate, and the
# neutral tests/shared/ folder. include_case <name> <fail|pass> <file under
# the tree> <Rust source> [message [<second file> <its source> [<third
# file> <its source>]]] writes the files and runs the gate on the tree's
# metadata (every package has a manifest_path, so rule 9 reads it).
INC="$TMP/include-tree"
include_case() {
  local name="$1" expect="$2" file="$3" source="$4" want="${5:-}" other="${6:-}" other_source="${7:-}"
  local third="${8:-}" third_source="${9:-}"
  rm -rf "$INC"
  mkdir -p "$INC/tests/shared" "$INC/tools" "$INC/crates/signex-io-shared/src" \
    "$INC/crates/signex-io-fs/src" "$INC/crates/signex-io-native/src" \
    "$INC/crates/signex-app/src" "$INC/crates/signex-app/tests"
  printf '// scenarios\n' > "$INC/tests/shared/scenarios.rs"
  printf '// mechanism\n' > "$INC/tools/mechanism.rs"
  printf '// mechanism\n' > "$INC/crates/signex-io-shared/src/lib.rs"
  printf '// adapter\n' > "$INC/crates/signex-io-fs/src/lib.rs"
  printf '// app\n' > "$INC/crates/signex-app/src/lib.rs"
  printf '%s\n' "$source" > "$INC/$file"
  if [[ -n "$other" ]]; then printf '%s\n' "$other_source" > "$INC/$other"; fi
  if [[ -n "$third" ]]; then printf '%s\n' "$third_source" > "$INC/$third"; fi
  local pkg packages=()
  for pkg in "signex-io-shared io-block" "signex-io-fs adapter" "signex-io-native adapter" "signex-app app"; do
    packages+=("$(printf '{"name": "%s", %s, "manifest_path": "%s/crates/%s/Cargo.toml", "dependencies": []}' \
      "${pkg% *}" "$(role "${pkg#* }")" "$INC" "${pkg% *}")")
  done
  export ARCH_GUARD_SHARED="$INC/tests/shared"
  run_case "$name" "$expect" '# no workspace edges' \
    "[$(IFS=,; echo "${packages[*]}")]" "$want"
  unset ARCH_GUARD_SHARED
}

include_case app_path_into_io_block fail crates/signex-app/src/lib.rs \
  '#[path = "../../signex-io-shared/src/lib.rs"]
mod borrowed;' \
  "'signex-app' (role 'app') includes"

include_case app_include_str_into_io_block fail crates/signex-app/src/lib.rs \
  'const TEXT: &str = include_str!("../../signex-io-shared/src/lib.rs");' \
  "from the io-block crate 'signex-io-shared'"

include_case adapter_include_from_adapter fail crates/signex-io-native/src/lib.rs \
  'include!("../../signex-io-fs/src/lib.rs");' \
  "'signex-io-native' (role 'adapter') includes"

include_case io_block_path_into_app_crate fail crates/signex-io-shared/src/lib.rs \
  '#[path = "../../signex-app/src/lib.rs"]
mod borrowed;' \
  "crates/signex-app/src/lib.rs' from the app crate 'signex-app'"

include_case app_cfg_attr_path_into_io_block fail crates/signex-app/src/lib.rs \
  '#[cfg_attr(all(), path = "../../signex-io-shared/src/lib.rs")]
mod borrowed;' \
  "from the io-block crate 'signex-io-shared'"

include_case app_prod_include_from_outside_every_crate fail crates/signex-app/src/lib.rs \
  'include!("../../../tools/mechanism.rs");' \
  "outside every crate and not in tests/shared/"

include_case app_prod_path_into_tests_shared fail crates/signex-app/src/lib.rs \
  '#[path = "../../../tests/shared/scenarios.rs"]
mod scenarios;' \
  "from tests/shared/ into production code"

include_case app_absolute_include fail crates/signex-app/src/lib.rs \
  'const TEXT: &str = include_str!("/etc/hosts");' \
  "an absolute path, '/etc/hosts'"

include_case app_prod_include_str_of_rust_from_outside fail crates/signex-app/src/lib.rs \
  'const TEXT: &str = include_str!("../../../tools/mechanism.rs");' \
  "outside every crate and not in tests/shared/"

include_case app_data_file_outside_every_crate_passes pass crates/signex-app/src/lib.rs \
  'const TABLE: &str = include_str!("../../../tools/table.txt");'

include_case app_cfg_attr_doc_is_not_an_include pass crates/signex-app/src/lib.rs \
  '#[cfg_attr(all(), doc = "../../signex-io-shared/src/lib.rs")]
mod documented {}'

include_case app_include_concat_code_from_outside fail crates/signex-app/src/lib.rs \
  'include!(concat!("../../../tools/", "mechanism.rs"));' \
  "source named by 'concat!("

include_case app_include_env_code_is_not_a_plain_path fail crates/signex-app/src/lib.rs \
  'include!(env!("MECHANISM"));' \
  "not a plain string"

include_case app_data_built_by_a_macro_passes pass crates/signex-app/src/lib.rs \
  'const TEXT: &str = include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/table.txt"));'

include_case shared_file_includes_io_block_source fail tests/shared/scenarios.rs \
  'include!("../../crates/signex-io-shared/src/lib.rs");' \
  "must stand alone"

include_case shared_file_path_is_refused fail tests/shared/scenarios.rs \
  '#[path = "other.rs"]
mod other;' \
  "must stand alone"

include_case prod_file_named_like_a_test fail crates/signex-app/src/prod_tests.rs \
  '#[path = "../../../tests/shared/scenarios.rs"]
mod scenarios;' \
  "from tests/shared/ into production code" \
  crates/signex-app/src/lib.rs 'mod prod_tests;'

include_case test_named_file_aliased_into_prod fail crates/signex-app/src/prod_tests.rs \
  '#[path = "../../../tests/shared/scenarios.rs"]
mod scenarios;' \
  "under a #[path] module without #[cfg(test)]" \
  crates/signex-app/src/lib.rs '#[cfg(test)]
mod prod_tests;
#[path = "prod_tests.rs"]
mod real;'

include_case test_gated_path_alias_passes pass crates/signex-app/src/lib.rs \
  '#[cfg(all(test, unix))]
#[path = "unix_tests.rs"]
mod unix_tests;'

include_case macro_rules_literal_include fail crates/signex-app/src/lib.rs \
  'macro_rules! m { () => { include!("../../../tools/mechanism.rs"); } }
m!();' \
  "an include! or a #[path] in a macro's tokens"

include_case macro_rules_expr_include fail crates/signex-app/src/lib.rs \
  'macro_rules! inc { ($p:expr) => { include!($p) } }
inc!("../../../tools/mechanism.rs");' \
  "an include! or a #[path] in a macro's tokens"

include_case macro_rules_path fail crates/signex-app/src/lib.rs \
  'macro_rules! m { () => { #[path = "../../signex-io-shared/src/lib.rs"] mod b; } }
m!();' \
  "an include! or a #[path] in a macro's tokens"

include_case macro_rules_data_passes pass crates/signex-app/src/lib.rs \
  'macro_rules! icon { ($name:literal) => { include_bytes!(concat!("../icons/", $name)) } }
const PATH_NAME: &str = "path = not an attribute";'

include_case tt_passthrough_include fail crates/signex-app/src/lib.rs \
  'macro_rules! m { ($($t:tt)*) => { $($t)* } }
m!(include!("../../../tools/mechanism.rs"););' \
  "an include! or a #[path] in a macro's tokens"

include_case cfg_if_path fail crates/signex-app/src/lib.rs \
  'cfg_if::cfg_if! { if #[cfg(unix)] { #[path = "../../signex-io-shared/src/lib.rs"] mod b; } }' \
  "an include! or a #[path] in a macro's tokens"

include_case vec_literal_include fail crates/signex-app/src/lib.rs \
  'const V: &[u8] = &vec![include!("../../../tools/mechanism.rs")];' \
  "an include! or a #[path] in a macro's tokens"

include_case ident_passed_to_macro fail crates/signex-app/src/lib.rs \
  'macro_rules! call { ($m:ident, $p:expr) => { $m!($p) } }
call!(include, "../../../tools/mechanism.rs");' \
  "a macro invoked through a fragment"

include_case meta_passed_to_macro fail crates/signex-app/src/lib.rs \
  'macro_rules! m { ($a:meta) => { #[$a] mod b; } }
m!(path = "../../signex-io-shared/src/lib.rs");' \
  "a fragment attribute on a mod"

include_case chain_plain_mod_test_named_then_path fail crates/signex-app/src/a_tests.rs \
  '#[path = "b_tests.rs"]
mod b;' \
  "the test-named file" \
  crates/signex-app/src/lib.rs 'mod a_tests;
#[cfg(test)]
mod b_tests;' \
  crates/signex-app/src/b_tests.rs '#[path = "../../../tests/shared/scenarios.rs"]
mod scenarios;'

include_case doc_fragment_on_items_passes pass crates/signex-app/src/lib.rs \
  'macro_rules! rows { ($($doc:meta, $name:ident),*) => { pub enum Row { $(#[$doc] $name),* } $(#[$doc] pub fn $name() {})* } }
macro_rules! gate { ($p:expr) => { if $p != 0 { 1 } else { 0 } } }'

include_case brace_include fail crates/signex-app/src/lib.rs \
  'include!{"../../signex-io-shared/src/lib.rs"}' \
  "from the io-block crate 'signex-io-shared'"

include_case bracket_include fail crates/signex-app/src/lib.rs \
  'include!["../../signex-io-shared/src/lib.rs"];' \
  "from the io-block crate 'signex-io-shared'"

include_case std_brace_include fail crates/signex-app/src/lib.rs \
  'std::include!{"../../signex-io-shared/src/lib.rs"}' \
  "from the io-block crate 'signex-io-shared'"

include_case std_scoped_include fail crates/signex-app/src/lib.rs \
  'std::include!("../../../tools/mechanism.rs");' \
  "outside every crate and not in tests/shared/"

include_case core_scoped_include_io_block fail crates/signex-app/src/lib.rs \
  '::core::include!("../../signex-io-shared/src/lib.rs");' \
  "from the io-block crate 'signex-io-shared'"

include_case app_test_file_path_into_tests_shared_passes pass crates/signex-app/src/scenarios_tests.rs \
  '#[path = "../../../tests/shared/scenarios.rs"]
mod scenarios;' \
  '' \
  crates/signex-app/src/lib.rs '#[cfg(test)]
mod scenarios_tests;'

include_case app_integration_test_path_into_tests_shared_passes pass crates/signex-app/tests/scenarios.rs \
  '#[path = "../../../tests/shared/scenarios.rs"]
mod scenarios;'

include_case same_crate_path_passes pass crates/signex-io-shared/src/lib.rs \
  '#[path = "lib.rs"]
mod again;'

include_case adapter_include_from_io_block_passes pass crates/signex-io-native/src/lib.rs \
  'const TEXT: &str = include_str!("../../signex-io-shared/src/lib.rs");'

# --- the role table: every role change is a reviewed line ------------------

ROLE_TABLE='signex-types domain' run_case new_mixed_crate_without_table_line fail \
  '# no workspace edges' \
  "[$TYPES, $RENDERER]" \
  "crate 'signex-renderer' has role 'mixed' in its Cargo.toml, but scripts/arch-roles.txt says ''"

ROLE_TABLE='signex-types domain
signex-renderer mixed' run_case domain_crate_becomes_mixed fail \
  '# no workspace edges' \
  "[{\"name\": \"signex-types\", $(role mixed), \"dependencies\": []}, $RENDERER]" \
  "crate 'signex-types' has role 'mixed' in its Cargo.toml, but scripts/arch-roles.txt says 'domain'"

ROLE_TABLE='signex-types domain' run_case domain_crate_becomes_app fail \
  '# no workspace edges' \
  "[{\"name\": \"signex-types\", $(role app), \"dependencies\": []}]" \
  "crate 'signex-types' has role 'app' in its Cargo.toml, but scripts/arch-roles.txt says 'domain'"

# Cargo.toml and table changed together pass the gate: CODEOWNERS on
# scripts/arch-roles.txt makes that a maintainer's review.
run_case role_change_with_its_table_line_passes pass \
  '# no workspace edges' \
  "[{\"name\": \"signex-types\", $(role app), \"dependencies\": []}]"

ROLE_TABLE='signex-types domain
signex-gone mixed' run_case table_line_without_crate fail \
  '# no workspace edges' \
  "[$TYPES]" \
  "lists 'signex-gone mixed', which no workspace Cargo.toml declares"

ROLE_TABLE='signex-types domain
signex-types app' run_case table_lists_crate_twice fail \
  '# no workspace edges' \
  "[$TYPES]" \
  "lists 'signex-types' more than once"

ROLE_TABLE='# header
signex-types     domain   # why

signex-renderer  mixed' run_case role_table_comments_and_spacing pass \
  '# no workspace edges' \
  "[$TYPES, $RENDERER]"

# --- dylint.toml crate-level roles agree with the metadata -----------------

DYLINT_TOML='[signex_arch.roles]
adapter = []
app = []' run_case dylint_misses_an_app_crate fail \
  '# no workspace edges' \
  "[$TYPES, $CLI]" \
  "dylint.toml [signex_arch.roles] does not list 'signex_cli' under 'app'"

DYLINT_TOML='[signex_arch.roles]
adapter = []
app = ["signex_cli", "signex_types"]' run_case dylint_lists_a_domain_crate_as_app fail \
  '# no workspace edges' \
  "[$TYPES, $CLI]" \
  "dylint.toml [signex_arch.roles] lists 'signex_types' under 'app'"

DYLINT_TOML='[signex_arch.roles]
adapter = []
app = ["signex_cli"]
domain = ["signex_renderer"]' run_case dylint_other_role_entry_must_match fail \
  '# no workspace edges' \
  "[$TYPES, $CLI, $RENDERER]" \
  "lists 'signex_renderer' under 'domain'"

# Multi-line lists, comments and module paths; strings of another section
# are not roles.
DYLINT_TOML='# header
[signex_arch.roles]
adapter = []
app = [
  "signex_cli",  # the CLI
  "signex_app",
]
view = ["signex_app::app::view"]

[signex_arch.io_call_sites]
paths = ["std::fs::", "signex_types"]' run_case dylint_multiline_and_module_paths pass \
  '# no workspace edges' \
  "[$TYPES, $CLI, {\"name\": \"signex-app\", \"dependencies\": []}]"

# --- --no-growth <ref>: roles only tighten against the base ----------------

leaf() { printf '{"name": "signex-leaf", %s, "dependencies": [%s]}' "$(role "$1")" "$(dep signex-types)"; }
BASE='signex-types domain
signex-leaf domain'

# The review repro: a leaf domain crate turned mixed in Cargo.toml, the role
# table and dylint.toml together passes rules 1-6, and must fail rule 7.
BASE_TABLE="$BASE" run_case leaf_domain_to_mixed_with_every_file_edited fail \
  'signex-leaf -> signex-types' \
  "[$TYPES, $(leaf mixed)]" \
  "crate 'signex-leaf' moves from 'domain' to mixed against HEAD"

BASE_TABLE="$BASE" run_case leaf_domain_to_app fail \
  'signex-leaf -> signex-types' \
  "[$TYPES, $(leaf app)]" \
  "crate 'signex-leaf' leaves domain for 'app' against HEAD"

BASE_TABLE="$BASE" run_case leaf_domain_to_adapter fail \
  'signex-leaf -> signex-types' \
  "[$TYPES, $(leaf adapter)]" \
  "crate 'signex-leaf' leaves domain for 'adapter' against HEAD"

BASE_TABLE="$BASE
signex-cli app" run_case app_crate_to_mixed fail \
  'signex-leaf -> signex-types' \
  "[$TYPES, $(leaf domain), {\"name\": \"signex-cli\", $(role mixed), \"dependencies\": []}]" \
  "crate 'signex-cli' moves from 'app' to mixed against HEAD"

BASE_TABLE="$BASE" run_case new_crate_starts_mixed fail \
  'signex-leaf -> signex-types' \
  "[$TYPES, $(leaf domain), $RENDERER]" \
  "new crate 'signex-renderer' starts as mixed"

BASE_TABLE="$BASE
signex-renderer mixed
signex-cli app" run_case mixed_to_domain_and_app_to_domain_pass pass \
  'signex-leaf -> signex-types' \
  "[$TYPES, $(leaf domain), {\"name\": \"signex-renderer\", $(role domain), \"dependencies\": []}, {\"name\": \"signex-cli\", $(role domain), \"dependencies\": []}]" \
  "roles only tighten against HEAD"

BASE_TABLE="$BASE
signex-renderer mixed" run_case unchanged_roles_and_new_domain_crate_pass pass \
  'signex-leaf -> signex-types
signex-net -> signex-types' \
  "[$TYPES, $(leaf domain), $RENDERER, $NET_OK]" \
  "roles only tighten against HEAD"

# First run: the base has no role table, only the DOMAIN array of the old guard.
OLD_GUARD='set -euo pipefail
DOMAIN=(
  signex-types signex-leaf
)'
BASE_GUARD="$OLD_GUARD" run_case first_run_domain_to_mixed fail \
  'signex-leaf -> signex-types' \
  "[$TYPES, $(leaf mixed)]" \
  "crate 'signex-leaf' moves from 'domain' to mixed against HEAD"

BASE_GUARD="$OLD_GUARD" run_case first_run_domain_to_app fail \
  'signex-leaf -> signex-types' \
  "[$TYPES, $(leaf app)]" \
  "crate 'signex-leaf' leaves domain for 'app' against HEAD"

# Not on the old DOMAIN list and not app: mixed at the base, so mixed passes;
# a new crate cannot be told apart on this run.
BASE_GUARD="$OLD_GUARD" run_case first_run_derives_base_roles pass \
  'signex-leaf -> signex-types' \
  "[$TYPES, $(leaf domain), $RENDERER, $CLI]" \
  "has no scripts/arch-roles.txt; its roles are its DOMAIN list"

BASE_GUARD='echo no list here' run_case base_without_table_or_domain_list fail \
  '# no workspace edges' \
  "[$TYPES]" \
  "has neither scripts/arch-roles.txt nor a DOMAIN list"

# Blind spot (#3582): a domain crate renamed to a looser one is not followed;
# it passes, but the guard must name the gone crate in a NOTE.
BASE_TABLE="$BASE" run_case gone_domain_crate_is_noted pass \
  '# no workspace edges' \
  "[$TYPES, {\"name\": \"signex-renamed\", $(role app), \"dependencies\": []}]" \
  "NOTE — domain crate 'signex-leaf' is gone since HEAD"

BASE_GUARD="$OLD_GUARD" run_case first_run_gone_domain_crate_is_noted pass \
  '# no workspace edges' \
  "[$TYPES]" \
  "NOTE — domain crate 'signex-leaf' is gone since HEAD"

# A table holding only comments is an empty table, not a crash.
run_case comment_only_table_with_no_edges pass \
  '# no workspace edges' \
  "[$TYPES]"

# --- --generate keeps the notes recorded on surviving edges -----------------

printf '%s\n' '# header' 'signex-net -> signex-types  # why this edge exists' 'signex-erc -> signex-net' \
  > "$TMP/generate.edges"
printf '{"packages": [%s, %s]}\n' "$TYPES" "$NET_OK" > "$TMP/generate.json"
# No `|| true`: a --generate that crashes must fail this control, not hide
# behind a file it never rewrote.
generate_status=0
ARCH_GUARD_EDGES="$TMP/generate.edges" ARCH_GUARD_METADATA="$TMP/generate.json" \
  bash "$GATE" --generate >/dev/null 2>&1 || generate_status=$?
if [[ "$generate_status" == 0 ]] \
  && grep -qx 'signex-net -> signex-types  # why this edge exists' "$TMP/generate.edges" \
  && ! grep -q 'signex-erc -> signex-net' "$TMP/generate.edges"; then
  echo "ok    generate_keeps_notes_and_drops_stale_edges"
else
  echo "FAIL  generate_keeps_notes_and_drops_stale_edges — got: $(cat "$TMP/generate.edges")"
  failures=$((failures + 1))
fi

# --- jq that ends lines with CRLF (Windows jq.exe) must not trip the gate ---

mkdir -p "$TMP/shim"
REAL_JQ="$(command -v jq)"
{
  echo '#!/usr/bin/env bash'
  echo "\"$REAL_JQ\" \"\$@\" | sed 's/\$/'\"\$(printf '\r')\"'/'"
} > "$TMP/shim/jq"
chmod +x "$TMP/shim/jq"
# Two edges: the trailing CR of the last line is eaten by $(...), the one
# before it is what the fix has to strip.
printf 'signex-net -> signex-types\nsignex-erc -> signex-types\n' > "$TMP/crlf.edges"
ERC_OK="{\"name\": \"signex-erc\", \"dependencies\": [$(dep signex-types)]}"
# A CR left on a role would read as an unknown role or a table mismatch; the
# role table and dylint.toml are CRLF files here too.
with_roles "[$TYPES, $NET_OK, $ERC_OK, $RENDERER, $CLI]" > "$TMP/crlf.json"
printf 'signex-types domain\r\nsignex-net domain\r\nsignex-erc domain\r\nsignex-renderer mixed\r\nsignex-cli app\r\n' \
  > "$TMP/crlf.roles"
printf '[signex_arch.roles]\r\nadapter = []\r\napp = [\r\n  "signex_cli",\r\n]\r\n' > "$TMP/crlf.dylint"
crlf_out="$(PATH="$TMP/shim:$PATH" ARCH_GUARD_EDGES="$TMP/crlf.edges" \
  ARCH_GUARD_METADATA="$TMP/crlf.json" ARCH_GUARD_ROLES="$TMP/crlf.roles" \
  ARCH_GUARD_DYLINT="$TMP/crlf.dylint" bash "$GATE" 2>&1)" || true
if [[ "$crlf_out" == *"Arch guard: OK"* ]]; then
  echo "ok    jq_crlf_output_is_tolerated"
else
  echo "FAIL  jq_crlf_output_is_tolerated - got: $crlf_out"
  failures=$((failures + 1))
fi

# --- and the real tree passes ----------------------------------------------

if bash "$GATE" >/dev/null 2>&1; then
  echo "ok    real_tree"
else
  echo "FAIL  real_tree — the gate rejects the current workspace"
  failures=$((failures + 1))
fi

if [[ $failures -ne 0 ]]; then
  echo "$failures control(s) failed"
  exit 1
fi
echo "All arch-guard controls passed."
