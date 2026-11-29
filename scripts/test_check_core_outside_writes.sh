#!/usr/bin/env bash
#
# Controls for scripts/check_core_outside_writes.sh (#2326 D5): each write the
# count must see fails a zero baseline, each read or core write it must leave
# alone passes, a count below its baseline fails, and a broken groups file or
# tree fails.
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
GATE="$ROOT/scripts/check_core_outside_writes.sh"
TMP="$(mktemp -d)"
trap 'rm -rf "$TMP"' EXIT
failures=0
APP="crates/signex-app/src"

STATE='pub struct DocumentState {
    pub engines: HashMap<PathBuf, Engine>,
    pub projects: Vec<LoadedProject>,
    pub active_path: Option<PathBuf>,
    pub tabs: Vec<TabInfo>,
}
impl DocumentState {
    pub(crate) fn mark_dirty(&mut self, p: PathBuf) { self.engines.clear(); }
}
pub struct Saves {}
impl Saves {
    pub(crate) fn begin_write(&mut self) {}
    pub(crate) fn is_saving(&self) -> bool { false }
}'

# groups <whole> <docs> <projects>: a groups file with those baselines.
groups() {
  printf '%s\n' "# what: the core. evidence: test. principle: test.
core $APP/app/core/
# what: a test-only module. evidence: test. principle: test.
test $APP/app/fixture.rs
# what: tabs. evidence: test. principle: test.
stays tabs
# what: whole. evidence: test. principle: test.
group whole_struct $1
# what: documents. evidence: test. principle: test.
group documents $2
field documents engines
field documents active_path
# what: projects. evidence: test. principle: test.
group projects $3
field projects projects"
}

# run_tree <name> <expected exit> <groups text> <file under app> <body> [<output regex>]
run_tree() {
  local name="$1" expect="$2" tree="$TMP/$1" status=0 out
  mkdir -p "$tree/scripts" "$tree/$APP/app/state" "$tree/$APP/app/core" "$tree/$APP/$(dirname "$4")"
  printf '%s\n' "$STATE" > "$tree/$APP/app/state/mod.rs"
  printf '%s\n' "fn fixture() {}" > "$tree/$APP/app/fixture.rs"
  printf '%s\n' "$3" > "$tree/scripts/core-outside-writes.txt"
  printf '%s\n' "$5" >> "$tree/$APP/$4"
  out="$(CORE_OUTSIDE_WRITES_ROOT="$tree" bash "$GATE" 2>&1)" || status=$?
  if [[ $status -ne $expect ]]; then
    echo "FAIL  $name — expected exit $expect, gate exit $status"
    failures=$((failures + 1))
  elif [[ -n "${6:-}" ]] && ! grep -Eq "$6" <<<"$out"; then
    echo "FAIL  $name — exit $status, but the output does not match /$6/"
    failures=$((failures + 1))
  else
    echo "ok    $name"
  fi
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
run_case core_op pass app/handlers.rs "$(in_fn 'self.document_state.mark_dirty(p);')"
run_case read_method_of_crate_type pass app/handlers.rs "$(in_fn 'let _ = self.document_state.projects.is_saving();')"
run_case shared_ref pass app/handlers.rs "$(in_fn 'let d = &self.document_state; let e = &self.document_state.engines;')"
run_case other_struct_writes pass app/handlers.rs "$(in_fn 'self.document_view.tabs.push(t); self.ui_state.x = 1;')"
run_case comment_only pass app/handlers.rs "// self.document_state.engines.insert(p, e) in prose.
$(in_fn 'let _ = 1;')"
run_case cfg_test_mod pass app/handlers.rs "fn g() {}
#[cfg(test)]
mod tests { $(in_fn 'self.document_state.engines.clear();') }"
run_case tests_file pass app/handlers_tests.rs "$(in_fn 'self.document_state.engines.clear();')"
run_case tests_folder pass app/tests/rig.rs "$(in_fn 'self.document_state.engines.clear();')"
run_case in_core pass app/core/docs.rs "$(in_fn 'self.document_state.engines.clear();')"
run_case in_test_module pass app/fixture.rs "$(in_fn 'self.document_state.active_path = None;')"
run_case in_state_impl pass app/state/more.rs "impl DocumentState {
    fn g(&mut self, other: &mut Signex) { other.document_state.engines.clear(); }
}"
run_case stays_field pass app/handlers.rs "$(in_fn 'self.document_state.tabs.push(t); self.document_state.tabs[0].title = s;')"
run_case destructure_reads pass app/handlers.rs "$(in_fn 'let Signex { ref document_state, .. } = *self;
        let Signex { document_state: _, ui_state, .. } = self;')"

# Assignments, plain and compound, through a field or index chain.
run_case assign_field fail app/handlers.rs "$(in_fn 'self.document_state.active_path = None;')"
run_case assign_split fail app/handlers.rs "$(in_fn 'self
            .document_state
            .active_path = None;')"
run_case assign_nested fail app/handlers.rs "$(in_fn 'self.document_state.projects[0].name = n;')"
run_case assign_compound fail app/handlers.rs "$(in_fn 'self.document_state.projects[0].count += 1;')"
run_case assign_whole fail app/handlers.rs "$(in_fn 'self.document_state = DocumentState::default();')"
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

# Exact: a count below its baseline fails, equal passes, per group.
run_tree exact_equal 0 "$(groups 1 2 0)" app/handlers.rs "$(in_fn 'let d = &mut self.document_state;
        self.document_state.engines.clear();
        self.document_state.active_path = None;')"
run_tree below_baseline 1 "$(groups 1 3 0)" app/handlers.rs "$(in_fn 'let d = &mut self.document_state;
        self.document_state.engines.clear();
        self.document_state.active_path = None;')" "group documents has 2 outside writes, below its baseline 3"
run_tree wrong_group 1 "$(groups 1 0 2)" app/handlers.rs "$(in_fn 'let d = &mut self.document_state;
        self.document_state.engines.clear();
        self.document_state.active_path = None;')" "group documents has 2 outside writes, above"

# The groups file: every field classified once, each scope and baseline line
# explained, no stale path.
PLAIN="$(in_fn 'let _ = 1;')"
run_tree unclassified_field 1 "$(groups 0 0 0 | grep -v 'field projects projects')" app/handlers.rs "$PLAIN"
run_tree stale_field 1 "$(groups 0 0 0)
field projects gone" app/handlers.rs "$PLAIN"
run_tree field_twice 1 "$(groups 0 0 0)
field documents projects" app/handlers.rs "$PLAIN"
run_tree group_without_why 1 "$(groups 0 0 0)

group extra 0" app/handlers.rs "$PLAIN"
run_tree core_without_why 1 "$(groups 0 0 0)

core $APP/app/handlers.rs" app/handlers.rs "$PLAIN"
run_tree why_incomplete 1 "$(groups 0 0 0)

# what: x. evidence: y.
stays nothing" app/handlers.rs "$PLAIN"
run_tree stale_core_path 1 "$(groups 0 0 0)
# what: x. evidence: y. principle: z.
core $APP/app/gone/" app/handlers.rs "$PLAIN"
run_tree no_whole_group 1 "$(groups 0 0 0 | grep -v 'group whole_struct')" app/handlers.rs "$PLAIN"
run_tree field_in_whole 1 "$(groups 0 0 0)
field whole_struct projects" app/handlers.rs "$PLAIN"
run_tree bad_line 1 "$(groups 0 0 0)
grup documents 0" app/handlers.rs "$PLAIN"

# Shrink-only against a base commit (--no-growth): the base commit holds
# <base groups>, the work tree <groups> with one `documents` write, so only
# the comparison can fail.
# growth_case <name> <expected exit> <base groups or -> <groups> [<ref>] [<output regex>]
growth_case() {
  local name="$1" expect="$2" tree="$TMP/$1" status=0 out
  mkdir -p "$tree/scripts" "$tree/$APP/app/state" "$tree/$APP/app/core"
  printf '%s\n' "$STATE" > "$tree/$APP/app/state/mod.rs"
  printf '%s\n' "fn fixture() {}" > "$tree/$APP/app/fixture.rs"
  printf '%s\n' "$(in_fn 'self.document_state.engines.clear();')" > "$tree/$APP/app/handlers.rs"
  git -C "$tree" init -q
  if [[ "$3" != - ]]; then printf '%s\n' "$3" > "$tree/scripts/core-outside-writes.txt"; fi
  git -C "$tree" add -A
  git -C "$tree" -c user.name=t -c user.email=t@example.invalid commit -q -m base
  printf '%s\n' "$4" > "$tree/scripts/core-outside-writes.txt"
  out="$(CORE_OUTSIDE_WRITES_ROOT="$tree" bash "$GATE" --no-growth "${5:-HEAD}" 2>&1)" || status=$?
  if [[ $status -ne $expect ]]; then
    echo "FAIL  $name — expected exit $expect, gate exit $status"
    failures=$((failures + 1))
  elif [[ -n "${6:-}" ]] && ! grep -Eq "$6" <<<"$out"; then
    echo "FAIL  $name — exit $status, but the output does not match /$6/"
    failures=$((failures + 1))
  else
    echo "ok    $name"
  fi
}
growth_case growth_raised 1 "$(groups 0 0 0)" "$(groups 0 1 0)" HEAD "group documents's baseline grew from 0 in HEAD to 1"
growth_case growth_lowered 0 "$(groups 0 2 0)" "$(groups 0 1 0)"
growth_case growth_unchanged 0 "$(groups 0 1 0)" "$(groups 0 1 0)"
growth_case growth_new_group 1 "$(groups 0 1 0)" "$(groups 0 1 0)
# what: x. evidence: y. principle: z.
group extra 1" HEAD "group extra's baseline grew from 0"
growth_case growth_bad_ref 1 "$(groups 0 1 0)" "$(groups 0 1 0)" no-such-ref "is no commit here"
growth_case growth_base_without_guard 0 - "$(groups 0 1 0)" HEAD "nothing to compare"

# A broken tree is an error, never a pass.
for missing in groups state; do
  tree="$TMP/no_$missing" status=0
  mkdir -p "$tree/scripts" "$tree/$APP/app/state"
  if [[ "$missing" == state ]]; then groups 0 0 0 > "$tree/scripts/core-outside-writes.txt"; else printf '%s\n' "$STATE" > "$tree/$APP/app/state/mod.rs"; fi
  CORE_OUTSIDE_WRITES_ROOT="$tree" bash "$GATE" >/dev/null 2>&1 || status=$?
  if [[ $status -ne 2 ]]; then
    echo "FAIL  no_$missing — expected exit 2, gate exit $status"
    failures=$((failures + 1))
  else
    echo "ok    no_$missing"
  fi
done
tree="$TMP/no_struct" status=0
mkdir -p "$tree/scripts" "$tree/$APP/app/state"
groups 0 0 0 > "$tree/scripts/core-outside-writes.txt"
printf '%s\n' 'pub struct DocumentModel { pub engines: u8 }' > "$tree/$APP/app/state/mod.rs"
CORE_OUTSIDE_WRITES_ROOT="$tree" bash "$GATE" >/dev/null 2>&1 || status=$?
if [[ $status -ne 2 ]]; then
  echo "FAIL  no_struct — expected exit 2, gate exit $status"
  failures=$((failures + 1))
else
  echo "ok    no_struct"
fi

if [[ $failures -ne 0 ]]; then
  echo "check_core_outside_writes controls: $failures case(s) failed"
  exit 1
fi
echo "check_core_outside_writes controls: OK"
