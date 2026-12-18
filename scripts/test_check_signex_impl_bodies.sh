#!/usr/bin/env bash
#
# Controls for scripts/check_signex_impl_bodies.sh: each shape the gate must
# catch fails it, and each shape it must leave alone passes.
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
GATE="$ROOT/scripts/check_signex_impl_bodies.sh"
TMP="$(mktemp -d)"
trap 'rm -rf "$TMP"' EXIT
failures=0

# run_case <name> <expected: fail|pass> <file under src> <body> <baseline>
run_case() {
  local name="$1" expect="$2" file="$3" body="$4" baseline="$5" tree status
  tree="$TMP/$name"
  mkdir -p "$tree/crates/signex-app/src/$(dirname "$file")" "$tree/scripts"
  printf '%s\n' "$body" > "$tree/crates/signex-app/src/$file"
  printf '%s\n' "$baseline" > "$tree/scripts/signex-impl-bodies-baseline.txt"
  status=0
  SIGNEX_IMPL_BODIES_ROOT="$tree" bash "$GATE" >/dev/null 2>&1 || status=$?
  if [[ "$expect" == fail && $status -ne 1 ]] || [[ "$expect" == pass && $status -ne 0 ]]; then
    echo "FAIL  $name — expected $expect, gate exit $status"
    failures=$((failures + 1))
  else
    echo "ok    $name"
  fi
}

run_case body fail app/x.rs 'impl Signex { fn f(&mut self) { self.a = 1; } }' 0
run_case one_call_body fail app/x.rs 'impl Signex { fn f(&self) -> bool { self.g() } }' 0
run_case call_with_expr fail app/x.rs 'impl Signex { fn f(&self) -> u8 { g(self, 1 + 2) } }' 0
run_case tuple_forwarder pass app/x.rs 'impl Signex { fn f(&self, (a, b): (u8, u8)) -> u8 { f(self, (a, b)) } }' 0
run_case array_forwarder pass app/x.rs 'impl Signex { fn f(&self, [a, b]: [u8; 2]) -> u8 { f(self, [a, b]) } }' 0
run_case indexed_arg fail app/x.rs 'impl Signex { fn f(&self, a: [u8; 2]) -> u8 { f(self, a[0]) } }' 0
run_case wrapped_arg fail app/x.rs 'impl Signex { fn f(&self, a: u8) -> u8 { f(self, Some(a)) } }' 0
run_case call_in_tuple fail app/x.rs 'impl Signex { fn f(&self) -> u8 { g(self, (h(), 1)) } }' 0
run_case forwarder pass app/x.rs 'impl Signex { fn f(&mut self, at: Point) { f(self, at) } }
fn f(app: &mut Signex, at: Point) { app.a = at; }' 0
run_case wrapped_forwarder pass app/x.rs 'impl Signex {
    pub(super) fn f(&self, a: u8, b: u8) -> u8 {
        f_body(
            self,
            a,
            b,
        )
    }
}' 0
run_case at_baseline pass app/x.rs 'impl Signex { fn f(&mut self) { self.a = 1; } }' 1
run_case below_baseline fail app/x.rs 'impl Signex { fn f(&mut self, a: u8) { f(self, a) } }' 1
run_case other_type pass app/x.rs 'impl UiState { fn f(&mut self) { self.a = 1; } }' 0
run_case path_impl_body fail app/x.rs 'impl crate::app::Signex { fn f(&mut self) { self.a = 1; } }' 0
run_case path_other_type pass app/x.rs 'impl crate::app::NotSignex { fn f(&mut self) { self.a = 1; } }' 0
run_case trait_impl pass app/x.rs 'impl Default for Signex { fn default() -> Self { todo!() } }' 0
run_case test_fn pass app/x.rs 'impl Signex {
    #[cfg(test)]
    fn f(&mut self) { self.a = 1; }
}' 0
run_case test_mod pass app/x.rs '#[cfg(test)]
mod tests { impl Signex { fn f(&mut self) { self.a = 1; } } }' 0
run_case tests_file pass app/x_tests.rs 'impl Signex { fn f(&mut self) { self.a = 1; } }' 0
run_case tests_dir pass app/agent/tests/x.rs 'impl Signex { fn f(&mut self) { self.a = 1; } }' 0

# A tree without the app sources is an error, never a pass.
mkdir -p "$TMP/no_app/scripts"
echo 0 > "$TMP/no_app/scripts/signex-impl-bodies-baseline.txt"
status=0
SIGNEX_IMPL_BODIES_ROOT="$TMP/no_app" bash "$GATE" >/dev/null 2>&1 || status=$?
if [[ $status -ne 2 ]]; then
  echo "FAIL  no_app — expected exit 2, gate exit $status"
  failures=$((failures + 1))
else
  echo "ok    no_app"
fi

if [[ $failures -ne 0 ]]; then
  echo "check_signex_impl_bodies controls: $failures case(s) failed"
  exit 1
fi
echo "check_signex_impl_bodies controls: OK"
