#!/usr/bin/env bash
#
# Controls for scripts/check_engine_ids.sh: each shape the gate must catch
# fails it, and each shape it must leave alone passes.
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
GATE="$ROOT/scripts/check_engine_ids.sh"
TMP="$(mktemp -d)"
trap 'rm -rf "$TMP"' EXIT
failures=0

# run_case <name> <expected: fail|pass> <file under engine src> <body> [allowlist]
run_case() {
  local name="$1" expect="$2" file="$3" body="$4" allow="${5:-}" tree status
  tree="$TMP/$name"
  mkdir -p "$tree/crates/signex-engine/src/$(dirname "$file")" "$tree/scripts"
  printf '%s\n' "$body" > "$tree/crates/signex-engine/src/$file"
  printf '%s\n' "$allow" > "$tree/scripts/engine-ids-allowlist.txt"
  status=0
  ENGINE_IDS_ROOT="$tree" bash "$GATE" >/dev/null 2>&1 || status=$?
  if [[ "$expect" == fail && $status -ne 1 ]] || [[ "$expect" == pass && $status -ne 0 ]]; then
    echo "FAIL  $name — expected $expect, gate exit $status"
    failures=$((failures + 1))
  else
    echo "ok    $name"
  fi
}

run_case now_v7 fail exec/place.rs 'fn place() { let id = Uuid::now_v7(); }'
run_case new_v4 fail lib.rs 'fn make() { let id = uuid::Uuid::new_v4(); }'
run_case fn_pointer fail lib.rs 'fn make() { x.unwrap_or_else(Uuid::now_v7) }'
run_case new_v7_with_time fail lib.rs 'fn make(ts: Timestamp) { Uuid::new_v7(ts); }'
run_case now_v6 fail lib.rs 'fn make() { Uuid::now_v6(&node); }'
run_case uuid_builder fail lib.rs 'fn make() { uuid::Builder::from_random_bytes(bytes).into_uuid(); }'
run_case random_from_u128 fail lib.rs 'fn make() { Uuid::from_u128(rand::random()); }'
run_case constant_from_u128 pass lib.rs 'fn make() { Uuid::from_u128(7); }'
run_case v5_derived pass lib.rs 'fn make() { Uuid::new_v5(&NS, name); }'
run_case regex_builder pass lib.rs 'fn make() { regex::RegexBuilder::new(x); }'
run_case label_new fail sheet_entry.rs 'fn child() { Label::new("A", at, LabelType::Hierarchical); }'
run_case label_struct_update fail sheet_sync.rs 'fn sync() {
    Label { uuid: ids.next_id(), ..Label::new("A", at, kind) };
}'
run_case label_with_id pass sheet_sync.rs 'fn sync() { Label::with_id(ids.next_id(), "A", at, kind); }'
run_case document_id_new fail lib.rs 'fn make() { DocumentId::new(); }'
# The production source drawn inside the engine is minting too.
run_case uuid_v7_ids_draw fail sheet.rs 'use signex_types::object_id::{IdSource, UuidV7Ids};
fn reconcile() { let id = IdSource::next_id(&mut UuidV7Ids); }'
run_case uuid_v7_ids_boxed fail derived_ids.rs 'fn make() -> Box<dyn IdSource> { Box::new(UuidV7Ids) }'
run_case uuid_v7_ids_import_only pass lib.rs 'use signex_types::object_id::UuidV7Ids;
fn f(ids: &mut dyn IdSource) { ids.next_id(); }'
run_case uuid_v7_ids_import_multiline pass lib.rs 'use signex_types::object_id::{
    IdSource, UuidV7Ids,
};
fn f(ids: &mut dyn IdSource) { ids.next_id(); }'
# A use after a wrapped import still counts.
run_case uuid_v7_ids_after_multiline_import fail lib.rs 'use signex_types::object_id::{
    IdSource, UuidV7Ids,
};
fn f() { IdSource::next_id(&mut UuidV7Ids); }'
run_case uuid_v7_ids_listed pass derived_ids.rs 'fn v7_stand_in() -> Box<dyn IdSource> { Box::new(UuidV7Ids) }
fn default() -> Self { Self::new(v7_stand_in()) }' 'derived_ids.rs:v7_stand_in 1'
# The engine's stand-in source taken by default is minting too (#2681).
run_case derived_ids_default fail lib.rs 'fn new_with_path() -> Self { Self { derived_ids: derived_ids::DerivedIds::default() } }'
run_case derived_ids_default_field fail lib.rs 'fn open() -> Self { Self { derived_ids: Default::default() } }'
run_case derived_ids_from_host pass lib.rs 'fn set_id_source(&mut self, ids: Ids) { self.derived_ids = derived_ids::DerivedIds::new(ids); }'
# A second caller of the stand-in grows its count.
run_case stand_in_new_caller fail derived_ids.rs 'fn v7_stand_in() -> Self { Self { ids: Box::new(UuidV7Ids) } }
fn new_with_path() { DerivedIds::v7_stand_in(); }
fn open() { DerivedIds::v7_stand_in(); }' 'derived_ids.rs:v7_stand_in 1'
run_case stand_in_one_caller pass derived_ids.rs 'fn v7_stand_in() -> Self { Self { ids: Box::new(UuidV7Ids) } }
fn new_with_path() { DerivedIds::v7_stand_in(); }' 'derived_ids.rs:v7_stand_in 1'
# A `fn` named in a doc comment does not become the enclosing fn of a hit.
run_case doc_comment_fn fail sheet.rs 'fn listed() { Uuid::now_v7(); }
fn other() {
    /// Like fn listed, this mints.
    Uuid::now_v7();
}' 'sheet.rs:listed'
# Code after an inline test module is production code.
run_case mid_file_test_mod fail lib.rs 'fn f() {}
#[cfg(test)]
mod tests {
    fn t() { Uuid::now_v7(); }
}
fn after() { Uuid::now_v7(); }'
run_case other_fn_same_file fail sheet.rs 'fn listed() { Uuid::now_v7(); }
pub(crate) fn other() { Uuid::now_v7(); }' 'sheet.rs:listed'
run_case stale_entry fail sheet.rs 'fn listed() {}' 'sheet.rs:listed'
run_case allowlisted pass transform/autoplace.rs 'fn junction_at() {
    let id = Uuid::now_v7();
}' 'transform/autoplace.rs:junction_at'
run_case comment pass lib.rs '// Never call Uuid::now_v7 here.
fn f() {}'
run_case trailing_test_mod pass lib.rs 'fn f() {}
#[cfg(test)]
mod tests {
    fn t() { Uuid::now_v7(); }
}'
run_case test_file pass place_tests.rs 'fn t() { Uuid::now_v7(); }'
run_case clean pass lib.rs 'fn f(ids: &mut dyn IdSource) { ids.next_id(); }'
# A listed helper mints for whoever calls it: a new caller grows its count.
run_case helper_new_caller fail transform/autoplace.rs 'fn junction_at() { Uuid::now_v7(); }
fn other() { junction_at(); }' 'transform/autoplace.rs:junction_at'
run_case helper_counted_caller pass transform/autoplace.rs 'fn junction_at() { Uuid::now_v7(); }
fn other() { junction_at(); }' 'transform/autoplace.rs:junction_at 1'
run_case helper_fn_pointer fail transform/autoplace.rs 'fn junction_at() { Uuid::now_v7(); }
fn other() { xs.map(super::autoplace::junction_at) }' 'transform/autoplace.rs:junction_at'
run_case helper_count_stale fail transform/autoplace.rs 'fn junction_at() { Uuid::now_v7(); }' 'transform/autoplace.rs:junction_at 1'
run_case helper_caller_in_test pass transform/autoplace.rs 'fn junction_at() { Uuid::now_v7(); }
#[cfg(test)]
mod tests {
    fn t() { junction_at(); }
}' 'transform/autoplace.rs:junction_at'

# A tree without the engine crate is an error, never a pass.
mkdir -p "$TMP/no_engine"
status=0
ENGINE_IDS_ROOT="$TMP/no_engine" bash "$GATE" >/dev/null 2>&1 || status=$?
if [[ $status -ne 2 ]]; then
  echo "FAIL  no_engine — expected exit 2, gate exit $status"
  failures=$((failures + 1))
else
  echo "ok    no_engine"
fi

# An awk that rejects a newline in a `-v` string (BSD awk, #3209) still reaches
# the verdict: two counted helpers put a newline in the use counts.
REAL_AWK="$(command -v awk)"
mkdir -p "$TMP/bsd_awk_bin"
cat > "$TMP/bsd_awk_bin/awk" <<EOF
#!/usr/bin/env bash
prev=""
for arg in "\$@"; do
  if [[ "\$prev" == -v && "\$arg" == *\$'\n'* ]]; then
    echo "awk: newline in string" >&2
    exit 2
  fi
  prev="\$arg"
done
exec "$REAL_AWK" "\$@"
EOF
chmod +x "$TMP/bsd_awk_bin/awk"
tree="$TMP/bsd_awk"
mkdir -p "$tree/crates/signex-engine/src" "$tree/scripts"
printf '%s\n' 'fn mint_a() { Uuid::now_v7(); }
fn mint_b() { Uuid::now_v7(); }
fn other() { mint_a(); mint_b(); }' > "$tree/crates/signex-engine/src/lib.rs"
printf '%s\n' 'lib.rs:mint_a 1' 'lib.rs:mint_b 1' > "$tree/scripts/engine-ids-allowlist.txt"
status=0
out="$(PATH="$TMP/bsd_awk_bin:$PATH" ENGINE_IDS_ROOT="$tree" bash "$GATE" 2>&1)" || status=$?
if [[ $status -ne 0 || "$out" != *"Engine id gate: OK"* ]]; then
  echo "FAIL  bsd_awk — expected OK, gate exit $status: $out"
  failures=$((failures + 1))
else
  echo "ok    bsd_awk"
fi

# An awk that fails outright is a failure with a verdict line, never exit 0.
mkdir -p "$TMP/broken_awk_bin"
printf '%s\n' '#!/usr/bin/env bash' 'exit 2' > "$TMP/broken_awk_bin/awk"
chmod +x "$TMP/broken_awk_bin/awk"
status=0
out="$(PATH="$TMP/broken_awk_bin:$PATH" ENGINE_IDS_ROOT="$tree" bash "$GATE" 2>&1)" || status=$?
if [[ $status -eq 0 || "$out" != *"Engine id gate: FAIL"* ]]; then
  echo "FAIL  broken_awk — expected a FAIL verdict, gate exit $status: $out"
  failures=$((failures + 1))
else
  echo "ok    broken_awk"
fi

if [[ $failures -ne 0 ]]; then
  echo "check_engine_ids controls: $failures case(s) failed"
  exit 1
fi
echo "check_engine_ids controls: OK"
