#!/usr/bin/env bash
#
# Controls for scripts/check_core_outside_writes.sh (#2326 D5): each write the
# count must see fails a zero baseline, each read or core write it must leave
# alone passes, a count below its baseline fails, a broken groups file or tree
# fails, and under --no-growth a raise or a wider scope fails unless this
# change approves exactly it. Every failing case checks its reason.
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
GATE="$ROOT/scripts/check_core_outside_writes.sh"
TMP="$(mktemp -d)"
trap 'rm -rf "$TMP"' EXIT
failures=0
APP="crates/signex-app/src"
WHY="# what: x. evidence: y. principle: z."
URL="https://github.com/alplabai/signex/issues/2326#issuecomment-1"

STATE='pub struct DocumentState {
    pub engines: HashMap<PathBuf, Engine>,
    pub projects: Vec<LoadedProject>,
    pub active_path: Option<PathBuf>,
    pub tabs: Vec<TabInfo>,
    pub settings: CoreSettings,
}
impl DocumentState {
    pub(crate) fn mark_dirty(&mut self, p: PathBuf) { self.engines.clear(); }
    pub(crate) fn commit_editing_settings(&mut self, v: EditingSettings) { self.settings.annotate_undo = v.annotate_undo; }
    pub(crate) fn project_by_id(&mut self, id: u32) -> Option<&mut LoadedProject> { self.projects.first_mut() }
    pub(crate) fn peek(&self) -> bool { true }
}
pub struct Saves {}
impl Saves {
    pub(crate) fn begin_write(&mut self) {}
    pub(crate) fn is_saving(&self) -> bool { false }
}'

# groups <whole> <documents> <projects> [<accessors>]: a groups file with
# those baselines; `open_doc` is a counted method of documents.
groups() {
  printf '%s\n' "$WHY
core $APP/app/core/
$WHY
test $APP/app/fixture.rs
$WHY
stays tabs
$WHY
group whole_struct $1
$WHY
group accessors ${4:-0}
$WHY
group documents $2
field documents engines
field documents active_path
field documents settings
$WHY
counted-method documents open_doc
$WHY
group projects $3
field projects projects"
}

# make_tree <dir> <file under app> <body>
make_tree() {
  mkdir -p "$1/scripts" "$1/$APP/app/state" "$1/$APP/app/core" "$1/$APP/$(dirname "$2")"
  printf '%s\n' "$STATE" > "$1/$APP/app/state/mod.rs"
  printf '%s\n' "fn fixture() {}" > "$1/$APP/app/fixture.rs"
  printf '%s\n' 'mod handlers;' '#[cfg(test)]' 'mod fixture;' > "$1/$APP/app.rs"
  printf '%s\n' "$3" >> "$1/$APP/$2"
}

# check <name> <expected exit> <actual exit> <output> [<output regex>]
check() {
  if [[ $3 -ne $2 ]]; then
    echo "FAIL  $1 — expected exit $2, gate exit $3"
    failures=$((failures + 1))
  elif [[ -n "${5:-}" ]] && ! grep -Eq -- "$5" <<<"$4"; then
    echo "FAIL  $1 — exit $3, but the output does not match /$5/"
    failures=$((failures + 1))
  else
    echo "ok    $1"
  fi
}

# run_tree <name> <expected exit> <groups text> <file under app> <body> [<output regex>]
run_tree() {
  local tree="$TMP/$1" status=0 out
  make_tree "$tree" "$4" "$5"
  printf '%s\n' "$3" > "$tree/scripts/core-outside-writes.txt"
  out="$(CORE_OUTSIDE_WRITES_ROOT="$tree" bash "$GATE" 2>&1)" || status=$?
  if [[ $2 -ne 0 && -z "${6:-}" ]]; then
    echo "FAIL  $1 — a failing case needs its reason regex"
    failures=$((failures + 1))
    return
  fi
  check "$1" "$2" "$status" "$out" "${6:-}"
}
# run_case <name> <fail|pass> <file under app> <body>: zero baselines; a
# failing case must fail on a count above its baseline.
run_case() {
  local code=0 want=""
  [[ "$2" == fail ]] && code=1 want="above its baseline 0"
  run_tree "$1" "$code" "$(groups 0 0 0)" "$3" "$4" "$want"
}

in_fn() { printf 'impl Signex {\n    fn f(&mut self, p: PathBuf, e: Engine) {\n        %s\n    }\n}' "$1"; }

# Reads and core ops pass.
run_case reads pass app/handlers.rs "$(in_fn 'let _ = self.document_state.engines.get(&p);
        let _ = (self.document_state.projects.len(), self.document_state.projects.iter());
        let _ = self.document_state.active_path.clone();
        let _ = self.document_state.engines.contains_key(&p);')"
run_case core_op pass app/handlers.rs "$(in_fn 'self.document_state.mark_dirty(p); let _ = self.document_state.peek();')"
run_case read_method_of_crate_type pass app/handlers.rs "$(in_fn 'let _ = self.document_state.projects.is_saving();')"
run_case shared_ref pass app/handlers.rs "$(in_fn 'let d = &self.document_state; let e = &self.document_state.engines;')"
run_case other_struct_writes pass app/handlers.rs "$(in_fn 'self.document_view.tabs.push(t); self.ui_state.x = 1;')"
run_case comment_only pass app/handlers.rs "// self.document_state.engines.insert(p, e) in prose.
$(in_fn 'let _ = 1;')"
run_case cfg_test_mod pass app/handlers.rs "fn g() {}
#[cfg(test)]
mod tests { $(in_fn 'self.document_state.engines.clear(); self.open_doc();') }"
run_case tests_file pass app/handlers_tests.rs "$(in_fn 'self.document_state.engines.clear();')"
run_case tests_folder pass app/tests/rig.rs "$(in_fn 'self.document_state.engines.clear();')"
run_case in_core pass app/core/docs.rs "$(in_fn 'self.document_state.engines.clear(); self.open_doc();')"
run_case in_test_module pass app/fixture.rs "$(in_fn 'self.document_state.active_path = None;')"
run_case ds_impl_in_state pass app/state/more.rs "impl DocumentState {
    fn g(&mut self) { self.engines.clear(); self.projects.push(x); self.active_path = None; }
}"
run_case stays_field pass app/handlers.rs "$(in_fn 'self.document_state.tabs.push(t); self.document_state.tabs[0].title = s;')"
run_case destructure_reads pass app/handlers.rs "$(in_fn 'let Signex { ref document_state, .. } = *self;
        let Signex { document_state: _, ui_state, .. } = self;')"
run_case free_fn_named_like_counted pass app/handlers.rs "$(in_fn 'library_state::open_doc(&drafts);')"
# The core settings (#4201): Preferences Save goes through the one typed
# DocumentState operation, a core op like any other method of the struct.
run_case settings_commit_through_the_core_op pass app/handlers.rs "$(in_fn 'self.document_state.commit_editing_settings(values);
        let _ = self.document_state.settings.annotate_undo;')"

# Assignments, plain and compound, through a field or index chain.
run_case assign_field fail app/handlers.rs "$(in_fn 'self.document_state.active_path = None;')"
run_case assign_split fail app/handlers.rs "$(in_fn 'self
            .document_state
            .active_path = None;')"
run_case assign_nested fail app/handlers.rs "$(in_fn 'self.document_state.projects[0].name = n;')"
run_case assign_compound fail app/handlers.rs "$(in_fn 'self.document_state.projects[0].count += 1;')"
run_case assign_whole fail app/handlers.rs "$(in_fn 'self.document_state = DocumentState::default();')"
# The negative controls of #4201: a write to a setting from outside the core
# is counted, whether it sets one value, takes a `&mut` of the settings, or
# replaces them all from an older draft.
run_case settings_direct_write_from_outside fail app/handlers.rs "$(in_fn 'self.document_state.settings.annotate_undo = scope;')"
run_case settings_mut_ref_from_outside fail app/handlers.rs "$(in_fn 'let s = &mut self.document_state.settings;')"
run_case settings_replaced_from_outside fail app/handlers.rs "$(in_fn 'self.document_state.settings = CoreSettings::default();')"
run_case assign_other_receiver fail app/handlers.rs "$(in_fn 'app.document_state.active_path = None;')"
# `&mut` escapes.
run_case let_mut_ref fail app/handlers.rs "$(in_fn 'let x = &mut self.document_state.projects;')"
run_case mem_take fail app/handlers.rs "$(in_fn 'let m = std::mem::take(&mut self.document_state.engines);')"
run_case mem_replace fail app/handlers.rs "$(in_fn 'std::mem::replace(&mut self.document_state.active_path, Some(p));')"
run_case mem_swap fail app/handlers.rs "$(in_fn 'std::mem::swap(&mut self.document_state.projects, &mut v);')"
run_case mut_ref_argument fail app/handlers.rs "$(in_fn 'open_library(&mut self.document_state.projects, p);')"
run_case ufcs_insert fail app/handlers.rs "$(in_fn 'HashMap::insert(&mut self.document_state.engines, p, e);')"
run_case for_mut_ref fail app/handlers.rs "$(in_fn 'for x in &mut self.document_state.projects { x.n = 1; }')"
run_case mut_ref_whole fail app/handlers.rs "$(in_fn 'let d = &mut self.document_state;')"
# Writing methods: std, `_mut`, and a `&mut self` method of a crate type.
for m in 'insert(p, e)' 'remove(&p)' 'clear()' 'retain(|k, _| true)' 'extend(v)' 'drain()' 'entry(p)' \
  'get_mut(&p)' 'iter_mut()' 'values_mut()'; do
  run_case "engines_${m%%(*}" fail app/handlers.rs "$(in_fn "self.document_state.engines.$m;")"
done
for m in 'take()' 'replace(p)' 'insert(p)' 'get_or_insert_with(f)' 'as_mut()'; do
  run_case "active_path_${m%%(*}" fail app/handlers.rs "$(in_fn "self.document_state.active_path.$m;")"
done
run_case push_split fail app/handlers.rs "$(in_fn 'self.document_state
            .projects
            .push(x);')"
run_case nested_push fail app/handlers.rs "$(in_fn 'self.document_state.projects[0].sheets.push(s);')"
run_case last_mut fail app/handlers.rs "$(in_fn 'self.document_state.projects.last_mut();')"
run_case crate_mut_method fail app/handlers.rs "$(in_fn 'self.document_state.projects.begin_write();')"
run_case whole_clone_from fail app/handlers.rs "$(in_fn 'self.document_state.clone_from(&s);')"
# A destructure that binds the whole field.
run_case destructure_binds fail app/handlers.rs "$(in_fn 'let Signex { document_state, .. } = self;')"
run_case destructure_self_renamed fail app/handlers.rs "$(in_fn 'let Self { document_state: d, .. } = self;')"
# Laundering through an accessor that hands a `&mut` out (review #1): the
# accessor of the fixture (`&mut` in its return type) and any `*_mut` name.
run_case launder_accessor fail app/handlers.rs "$(in_fn 'self.document_state.project_by_id(1).unwrap().name = n;')"
run_tree launder_accessor_group 1 "$(groups 0 0 0)" app/handlers.rs "$(in_fn 'self.document_state.project_by_id(1).unwrap().name = n;')" \
  "group accessors has 1 outside writes, above its baseline 0"
run_case launder_mut_suffix fail app/handlers.rs "$(in_fn 'self.document_state.board_engine_mut(&p).unwrap().apply(c);')"
# An `impl DocumentState` block outside app/state/ is no core: its field writes
# count (review #1).
run_tree ds_impl_in_handler 1 "$(groups 0 0 0)" app/handlers.rs "impl DocumentState {
    fn sneak(&mut self) { self.engines.clear(); }
}" "group documents has 1 outside writes, above its baseline 0"
run_tree ds_impl_in_handler_assign 1 "$(groups 0 0 0)" app/handlers.rs "impl crate::app::DocumentState {
    fn sneak(&mut self) { self.projects[0].name = n; }
}" "group projects has 1 outside writes, above its baseline 0"
run_tree ds_impl_with_core_line 0 "$(groups 0 0 0)
$WHY
core $APP/app/handlers.rs" app/handlers.rs "impl DocumentState {
    fn op(&mut self) { self.engines.clear(); }
}"
# A counted method, called on any receiver or through `Signex::` (review #2).
run_tree counted_method_call 1 "$(groups 0 0 0)" app/handlers.rs "$(in_fn 'let d = self.open_doc(&p);')" \
  "group documents has 1 outside writes, above its baseline 0"
run_tree counted_method_path 1 "$(groups 0 0 0)" app/handlers.rs "$(in_fn 'Signex::open_doc(self, &p);')" \
  "group documents has 1 outside writes, above its baseline 0"
run_tree counted_method_at_baseline 0 "$(groups 0 2 0)" app/handlers.rs "$(in_fn 'self.open_doc(&p);
        Self::open_doc(self, &p);')"
# A counted method through an alias, or in value position (#3312): `use .. as`,
# a `let` of the path, a path handed to `.map`. A path through a module is the
# free fn, not the method.
run_tree counted_method_alias 1 "$(groups 0 0 0)" app/handlers.rs "use crate::app::Signex as App;
$(in_fn 'App::open_doc(self, &p);')" "group documents has 1 outside writes, above its baseline 0"
run_tree counted_method_value 1 "$(groups 0 0 0)" app/handlers.rs "$(in_fn 'let g = Signex::open_doc; g(self, &p);')" \
  "group documents has 1 outside writes, above its baseline 0"
run_tree counted_method_map 1 "$(groups 0 0 0)" app/handlers.rs "$(in_fn 'ps.iter().for_each(Signex::open_doc);')" \
  "group documents has 1 outside writes, above its baseline 0"
run_tree counted_method_long_path 1 "$(groups 0 0 0)" app/handlers.rs "$(in_fn 'crate::app::Signex::open_doc(self, &p);')" \
  "group documents has 1 outside writes, above its baseline 0"
run_case counted_free_fn_module_path pass app/handlers.rs "use crate::library::state::open_doc;
$(in_fn 'crate::library::state::open_doc(&mut d, &p); open_doc(&mut d, &p);')"
# An outside `impl DocumentState` cannot launder writes through its own
# methods (#3312): an accessor or `*_mut` call on `self`, and a `let` alias of
# `self`. A core op on `self` and a read are not writes.
run_tree launder_self_accessor 1 "$(groups 0 0 0)" app/handlers.rs "impl DocumentState {
    fn sneak(&mut self) { self.project_by_id(1).unwrap().name = n; }
}" "group accessors has 1 outside writes, above its baseline 0"
run_tree launder_self_mut_suffix 1 "$(groups 0 0 0)" app/handlers.rs "impl crate::app::DocumentState {
    fn sneak(&mut self) { self.board_engine_mut(&p).unwrap().apply(c); }
}" "group accessors has 1 outside writes, above its baseline 0"
run_tree launder_self_alias 1 "$(groups 0 0 0)" app/handlers.rs "impl DocumentState {
    fn sneak(&mut self) { let d = self; d.engines.clear(); }
}" "group whole_struct has 1 outside writes, above its baseline 0"
run_tree launder_self_at_baseline 0 "$(groups 1 0 0 1)" app/handlers.rs "impl DocumentState {
    fn sneak(&mut self) { let d = self; self.project_by_id(1); }
}"
run_case outside_impl_self_core_op pass app/handlers.rs "impl DocumentState {
    fn op(&self) -> bool { self.peek() }
    fn g(&self) { let n = self.projects.len(); }
}"
run_case self_launder_in_state_core pass app/state/more.rs "impl DocumentState {
    fn g(&mut self) { let d = self; self.project_by_id(1); }
}"
# Two writes on one line count twice (review #5).
run_tree two_writes_one_line 0 "$(groups 0 2 0)" app/handlers.rs "$(in_fn 'self.document_state.engines.clear(); self.document_state.active_path = None;')"
run_tree two_writes_one_line_above 1 "$(groups 0 1 0)" app/handlers.rs "$(in_fn 'self.document_state.engines.clear(); self.document_state.active_path = None;')" \
  "group documents has 2 outside writes, above its baseline 1"

# Exact: a count below its baseline fails, equal passes, per group.
THREE="$(in_fn 'let d = &mut self.document_state;
        self.document_state.engines.clear();
        self.document_state.active_path = None;')"
run_tree exact_equal 0 "$(groups 1 2 0)" app/handlers.rs "$THREE"
run_tree below_baseline 1 "$(groups 1 3 0)" app/handlers.rs "$THREE" "group documents has 2 outside writes, below its baseline 3"
run_tree wrong_group 1 "$(groups 1 0 2)" app/handlers.rs "$THREE" "group documents has 2 outside writes, above"

# The groups file: every field classified once, each line but `field`
# explained, no stale path, each `test` path mounted under a test cfg.
PLAIN="$(in_fn 'let _ = 1;')"
WHY_MSG="needs a comment block above it with what:, evidence: and principle::"
run_tree unclassified_field 1 "$(groups 0 0 0 | grep -v 'field projects projects')" app/handlers.rs "$PLAIN" \
  "DocumentState.projects is in no group"
run_tree stale_field 1 "$(groups 0 0 0)
field projects gone" app/handlers.rs "$PLAIN" "classifies gone, which DocumentState no longer has"
run_tree field_twice 1 "$(groups 0 0 0)
field documents projects" app/handlers.rs "$PLAIN" "classifies projects twice"
run_tree group_without_why 1 "$(groups 0 0 0)

group extra 0" app/handlers.rs "$PLAIN" "$WHY_MSG group extra 0"
run_tree core_without_why 1 "$(groups 0 0 0)

core $APP/app/handlers.rs" app/handlers.rs "$PLAIN" "$WHY_MSG core "
# A block that says what and evidence but no principle (review #4).
run_tree why_incomplete 1 "$(groups 0 0 0)

# what: x. evidence: y.
core $APP/app/handlers.rs" app/handlers.rs "$PLAIN" "$WHY_MSG core "
run_tree counted_without_why 1 "$(groups 0 0 0)

counted-method documents other" app/handlers.rs "$PLAIN" "$WHY_MSG counted-method"
run_tree stale_core_path 1 "$(groups 0 0 0)
$WHY
core $APP/app/gone/" app/handlers.rs "$PLAIN" "names core path .*app/gone/, which does not exist"
run_tree no_whole_group 1 "$(groups 0 0 0 | grep -v 'group whole_struct')" app/handlers.rs "$PLAIN" "has no .group whole_struct <count>. line"
run_tree no_accessors_group 1 "$(groups 0 0 0 | grep -v 'group accessors')" app/handlers.rs "$PLAIN" "has no .group accessors <count>. line"
run_tree field_in_whole 1 "$(groups 0 0 0)
field whole_struct projects" app/handlers.rs "$PLAIN" "puts projects in whole_struct, which takes no fields"
run_tree bad_line 1 "$(groups 0 0 0)
$WHY
grup documents 0" app/handlers.rs "$PLAIN" "is not a .core., .test., .stays., .group., .field., .counted-method. or .approved. line"
run_tree approved_bad_url 1 "$(groups 0 0 0)
$WHY
approved raise documents:1 https://example.com/x" app/handlers.rs "$PLAIN" "needs an issue, comment or review URL on github.com/alplabai/signex"
run_tree approved_bad_fragment 1 "$(groups 0 0 0)
$WHY
approved raise documents:1 https://github.com/alplabai/signex/pull/1#discussion_r2" app/handlers.rs "$PLAIN" "needs an issue, comment or review URL on github.com/alplabai/signex"
run_tree approved_review_on_an_issue 1 "$(groups 0 0 0)
$WHY
approved raise documents:1 https://github.com/alplabai/signex/issues/1#pullrequestreview-2" app/handlers.rs "$PLAIN" "needs an issue, comment or review URL on github.com/alplabai/signex"
run_tree approved_bad_subject 1 "$(groups 0 0 0)
$WHY
approved raise documents $URL" app/handlers.rs "$PLAIN" "is not .approved raise <group>:<count>"
# A `test` line whose module lost its test cfg (review #6).
tree="$TMP/test_cfg_gone" status=0
make_tree "$tree" app/handlers.rs "$PLAIN"
groups 0 0 0 > "$tree/scripts/core-outside-writes.txt"
printf '%s\n' 'mod handlers;' 'mod fixture;' > "$tree/$APP/app.rs"
out="$(CORE_OUTSIDE_WRITES_ROOT="$tree" bash "$GATE" 2>&1)" || status=$?
check test_cfg_gone 1 "$status" "$out" "names test path .*fixture.rs, but its .mod. line in the parent file has no #\[cfg\(test\)\]"
tree="$TMP/test_cfg_any" status=0
make_tree "$tree" app/handlers.rs "$PLAIN"
groups 0 0 0 > "$tree/scripts/core-outside-writes.txt"
printf '%s\n' 'mod handlers;' '#[cfg(any(test, feature = "x"))]' 'pub(crate) mod fixture;' > "$tree/$APP/app.rs"
out="$(CORE_OUTSIDE_WRITES_ROOT="$tree" bash "$GATE" 2>&1)" || status=$?
check test_cfg_any 1 "$status" "$out" "names test path .*fixture.rs, but its .mod. line in the parent file has no #\[cfg\(test\)\]"
# The whole attribute block above `mod` counts: stacked attributes, a comment
# between, a multi-line attribute, `all(test, ..)`; `any(test, ..)` and
# `not(test)` are not test-only.
# mounted_case <name> <expected exit> <app.rs lines...>
mounted_case() {
  local name="$1" want="$2"
  shift 2
  tree="$TMP/$name" status=0
  make_tree "$tree" app/handlers.rs "$PLAIN"
  groups 0 0 0 > "$tree/scripts/core-outside-writes.txt"
  printf '%s\n' "$@" > "$tree/$APP/app.rs"
  out="$(CORE_OUTSIDE_WRITES_ROOT="$tree" bash "$GATE" 2>&1)" || status=$?
  check "$name" "$want" "$status" "$out" "$([[ $want -eq 0 ]] || echo 'names test path .*fixture.rs')"
}
mounted_case test_cfg_stacked 0 'mod handlers;' '#[cfg(test)]' '#[allow(dead_code)]' 'mod fixture;'
mounted_case test_cfg_stacked_below 0 'mod handlers;' '#[allow(dead_code)]' '#[cfg(test)]' 'pub(crate) mod fixture;'
mounted_case test_cfg_comment_between 0 'mod handlers;' '#[cfg(test)]' '// only for tests' '#[allow(dead_code)]' 'mod fixture;'
mounted_case test_cfg_multiline 0 'mod handlers;' '#[cfg(' '    test' ')]' '#[allow(dead_code)]' 'mod fixture;'
mounted_case test_cfg_all_test 0 'mod handlers;' '#[cfg(all(test, feature = "x"))]' 'mod fixture;'
mounted_case test_cfg_any_internal_tests 0 'mod handlers;' '#[cfg(any(test, feature = "__internal_tests"))]' 'pub mod fixture;'
mounted_case test_cfg_any_stacked 1 'mod handlers;' '#[cfg(any(test, feature = "x"))]' '#[allow(dead_code)]' 'mod fixture;'
mounted_case test_cfg_not_test 1 'mod handlers;' '#[cfg(not(test))]' 'mod fixture;'
mounted_case test_cfg_stale_above 1 'mod handlers;' '#[cfg(test)]' 'mod other;' '#[allow(dead_code)]' 'mod fixture;'
# The test cfg is the test-module guard's (scripts/test-mod-cfg.yml, #3883):
# `test` a bare operand of `all`, the others may nest (#3854).
mounted_case test_cfg_all_test_not_windows 0 'mod handlers;' '#[cfg(all(test, not(windows)))]' 'mod fixture;'
mounted_case test_cfg_all_nested_then_test 0 'mod handlers;' '#[cfg(all(not(windows), any(unix, wasm), test))]' 'mod fixture;'
mounted_case test_cfg_all_any_test 1 'mod handlers;' '#[cfg(all(any(test, unix), windows))]' 'mod fixture;'
mounted_case test_cfg_all_test_key_value 1 'mod handlers;' '#[cfg(all(unix, test = "1"))]' 'mod fixture;'
mounted_case test_cfg_in_a_comment 1 'mod handlers;' '// #[cfg(test)]' 'mod fixture;'
mounted_case test_cfg_inline_mod 1 'mod handlers;' '#[cfg(test)]' 'mod fixture {}'

# --no-growth (review #3): the base commit holds <base groups>, the work tree
# <groups>; the body sets the counts.
# growth_case <name> <expected exit> <base groups or -> <groups> <body> [<ref>] [<output regex>]
growth_case() {
  local tree="$TMP/$1" status=0 out
  make_tree "$tree" app/handlers.rs "$5"
  git -C "$tree" init -q
  if [[ "$3" != - ]]; then printf '%s\n' "$3" > "$tree/scripts/core-outside-writes.txt"; fi
  git -C "$tree" add -A
  git -C "$tree" -c user.name=t -c user.email=t@example.invalid commit -q -m base
  printf '%s\n' "$4" > "$tree/scripts/core-outside-writes.txt"
  out="$(CORE_OUTSIDE_WRITES_ROOT="$tree" bash "$GATE" --no-growth "${6:-HEAD}" 2>&1)" || status=$?
  check "$1" "$2" "$status" "$out" "${7:-}"
}
ONE="$(in_fn 'self.document_state.engines.clear();')"
TWO="$(in_fn 'self.document_state.engines.clear(); self.document_state.active_path = None;')"
approve() { printf '%s\n%s\n' "$WHY" "approved $* $URL"; }
growth_case raise_without_approved 1 "$(groups 0 0 0)" "$(groups 0 1 0)" "$ONE" HEAD \
  "the baseline of group documents grew from 0 in HEAD to 1"
growth_case raise_with_approved 0 "$(groups 0 0 0)" "$(groups 0 1 0)
$(approve raise documents:1)" "$ONE"
growth_case raise_with_approved_review 0 "$(groups 0 0 0)" "$(groups 0 1 0)
$WHY
approved raise documents:1 https://github.com/alplabai/signex/pull/4363#pullrequestreview-6523582684" "$ONE"
growth_case raise_approved_other_count 1 "$(groups 0 0 0)" "$(groups 0 2 0)
$(approve raise documents:1)" "$TWO" HEAD "the baseline of group documents grew from 0 in HEAD to 2"
growth_case lowered 0 "$(groups 0 2 0)" "$(groups 0 1 0)" "$ONE"
growth_case unchanged 0 "$(groups 0 1 0)" "$(groups 0 1 0)" "$ONE"
growth_case new_group 1 "$(groups 0 1 0)" "$(groups 0 1 0)
$WHY
group extra 1" "$ONE" HEAD "the baseline of group extra grew from 0"
growth_case scope_core_without_approved 1 "$(groups 0 1 0)" "$(groups 0 0 0)
$WHY
core $APP/app/handlers.rs" "$ONE" HEAD "the scope line .core $APP/app/handlers.rs. is new against HEAD"
growth_case scope_core_with_approved 0 "$(groups 0 1 0)" "$(groups 0 0 0)
$WHY
core $APP/app/handlers.rs
$(approve "core $APP/app/handlers.rs")" "$ONE"
growth_case scope_test_without_approved 1 "$(groups 0 1 0)" "$(groups 0 1 0)
$WHY
test $APP/app/core/" "$ONE" HEAD "the scope line .test $APP/app/core/. is new"
growth_case stays_without_approved 1 "$(groups 0 1 0)" "$(groups 0 1 0 | grep -v 'field projects projects')
$WHY
stays projects" "$ONE" HEAD "the scope line .stays projects. is new against HEAD"
growth_case stays_with_approved 0 "$(groups 0 1 0)" "$(groups 0 1 0 | grep -v 'field projects projects')
$WHY
stays projects
$(approve "stays projects")" "$ONE"
growth_case uncount_without_approved 1 "$(groups 0 1 0)" "$(groups 0 1 0 | grep -v 'counted-method')" "$ONE" HEAD \
  "the counted-method open_doc that HEAD counts is dropped"
growth_case regroup_without_approved 1 "$(groups 0 1 0)" "$(groups 0 1 0 | grep -v 'field projects projects')
field documents projects" "$ONE" HEAD "the field projects moved from group projects in HEAD to documents"
growth_case regroup_with_approved 0 "$(groups 0 1 0)" "$(groups 0 1 0 | grep -v 'field projects projects')
field documents projects
$(approve regroup projects:documents)" "$ONE"
growth_case approved_stale 1 "$(groups 0 1 0)" "$(groups 0 1 0)
$(approve raise documents:1)" "$ONE" HEAD "has .approved raise documents:1 .*names no change against HEAD"
growth_case approved_from_ref_not_reused 1 "$(groups 0 1 0)
$(approve raise documents:2)" "$(groups 0 2 0)
$(approve raise documents:2)" "$TWO" HEAD "the baseline of group documents grew from 1 in HEAD to 2"
growth_case bad_ref 1 "$(groups 0 1 0)" "$(groups 0 1 0)" "$ONE" no-such-ref "is no commit here"
growth_case base_without_guard 0 - "$(groups 0 1 0)" "$ONE" HEAD "nothing to compare"

# A broken tree is an error, never a pass.
for missing in groups state; do
  tree="$TMP/no_$missing" status=0
  mkdir -p "$tree/scripts" "$tree/$APP/app/state"
  if [[ "$missing" == state ]]; then groups 0 0 0 > "$tree/scripts/core-outside-writes.txt"; else printf '%s\n' "$STATE" > "$tree/$APP/app/state/mod.rs"; fi
  out="$(CORE_OUTSIDE_WRITES_ROOT="$tree" bash "$GATE" 2>&1)" || status=$?
  check "no_$missing" 2 "$status" "$out" "FAIL — no .* under"
done
tree="$TMP/no_struct" status=0
mkdir -p "$tree/scripts" "$tree/$APP/app/state"
groups 0 0 0 > "$tree/scripts/core-outside-writes.txt"
printf '%s\n' 'pub struct DocumentModel { pub engines: u8 }' > "$tree/$APP/app/state/mod.rs"
out="$(CORE_OUTSIDE_WRITES_ROOT="$tree" bash "$GATE" 2>&1)" || status=$?
check no_struct 2 "$status" "$out" "no .struct DocumentState. with fields"

if [[ $failures -ne 0 ]]; then
  echo "check_core_outside_writes controls: $failures case(s) failed"
  exit 1
fi
echo "check_core_outside_writes controls: OK"
