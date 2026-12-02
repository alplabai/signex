#!/usr/bin/env bash
#
# Controls for scripts/check_io_census.sh: each shape the census must catch
# fails it and each shape it must leave alone passes, on small fixture trees.
# The cases marked "domain IO" and "native side effects" are the checks of the
# two gates the census replaced (check_domain_io.sh, check_io_ports.sh).
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
GATE="$ROOT/scripts/check_io_census.sh"
TMP="$(mktemp -d)"
trap 'rm -rf "$TMP"' EXIT
failures=0
LIB=crates/demo/src/lib.rs
APP=crates/signex-app/src

# tree <name>: a fixture with one shell-own folder and an empty baseline.
tree() {
  local t="$TMP/$1"
  mkdir -p "$t/scripts/io-census" "$t/crates/demo/src" "$t/$APP/keymap" "$t/$APP/io_ports"
  printf '%s\n' '# what: keymap files' '# evidence: fixture' '# principle: shell-own' "$APP/keymap" \
    > "$t/scripts/io-census/shell-own.txt"
  : > "$t/scripts/io-census-baseline.txt"
  printf '%s\n' "$t"
}

# put <tree> <file> <body>
put() { mkdir -p "$(dirname "$1/$2")"; printf '%s\n' "$3" > "$1/$2"; }

# expect <name> <exit> <tree> [gate args...]
expect() {
  local name="$1" want="$2" t="$3" status=0
  shift 3
  (cd "$t" && IO_CENSUS_ROOT="$t" bash "$GATE" "$@") >"$TMP/$name.out" 2>&1 || status=$?
  if [[ $status -ne $want ]]; then
    echo "FAIL  $name — expected exit $want, gate exit $status"
    sed 's/^/      /' "$TMP/$name.out"
    failures=$((failures + 1))
  else
    echo "ok    $name"
  fi
}

# case_one <name> <exit> <file> <body> [baseline line]
case_one() {
  local t
  t="$(tree "$1")"
  put "$t" "$3" "$4"
  [[ -n "${5:-}" ]] && printf '%s\n' "$5" > "$t/scripts/io-census-baseline.txt"
  expect "$1" "$2" "$t"
}

# ---- the ratchet
case_one clean 0 "$LIB" 'fn f() -> u32 { 1 }'
case_one new_fs_call 1 "$LIB" 'fn f() { std::fs::read("a"); }'
case_one listed_exact 0 "$LIB" 'fn f() { std::fs::read("a"); }' 'demo src/lib.rs::f file 1'
case_one raised_count 1 "$LIB" 'fn f() { std::fs::read("a"); std::fs::write("b", ""); }' 'demo src/lib.rs::f file 1'
case_one lower_count 1 "$LIB" 'fn f() { std::fs::read("a"); }' 'demo src/lib.rs::f file 2'
case_one stale_line 1 "$LIB" 'fn f() {}' 'demo src/lib.rs::f file 1'
case_one moved_to_other_fn 1 "$LIB" 'fn g() { std::fs::read("a"); }' 'demo src/lib.rs::f file 1'
case_one top_level_key 0 "$LIB" 'static T: std::sync::LazyLock<std::time::Instant> = std::sync::LazyLock::new(|| std::time::Instant::now());' 'demo src/lib.rs::<top> clock 1'
case_one inner_fn_key 0 "$LIB" 'fn f() { fn g() { std::fs::read("a"); } }' 'demo src/lib.rs::g file 1'
case_one bad_baseline_line 1 "$LIB" 'fn f() {}' 'demo f file 1'
case_one helper_caller 1 "$LIB" 'fn f(p: &Path) { signex_types::atomic_io::atomic_write(p, b""); }'
case_one fn_pointer_fs 1 "$LIB" 'fn f(p: Option<&Path>) { p.map_or(Ok(()), fs::create_dir_all); }'
case_one suppression 1 "$LIB" 'fn f() {
    // ast-grep-ignore: io-file
    std::fs::read("a");
}'
case_one bare_suppression 1 "$LIB" 'fn f() {
    // ast-grep-ignore
    std::fs::read("a");
}'

# ---- test code passes
case_one test_mod 0 "$LIB" '#[cfg(test)]
mod tests { fn f() { std::fs::read("a"); } }'
case_one test_fn 0 "$LIB" '#[test]
fn f() { std::fs::read("a"); }'
case_one test_feature 0 "$LIB" '#[cfg(any(test, feature = "test-support"))]
fn f() { std::fs::read("a"); }'
case_one test_file 0 crates/demo/src/a/tests.rs 'fn f() { std::fs::read("a"); }'
t="$(tree outline_test_mod)"
put "$t" "$LIB" '#[cfg(test)]
mod fixtures;'
put "$t" crates/demo/src/fixtures.rs 'pub fn f() { std::fs::read("a"); }'
expect outline_test_mod 0 "$t"
t="$(tree outline_mod_not_test)"
put "$t" "$LIB" 'mod fixtures;'
put "$t" crates/demo/src/fixtures.rs 'pub fn f() { std::fs::read("a"); }'
expect outline_mod_not_test 1 "$t"

# ---- shell-own paths
case_one shell_own_path 0 "$APP/keymap/storage.rs" 'fn f() { std::fs::read("a"); }'
case_one beside_shell_own 1 "$APP/keymapper.rs" 'fn f() { std::fs::read("a"); }'
t="$(tree shell_own_without_reason)"
printf '%s\n' "$APP/keymap" > "$t/scripts/io-census/shell-own.txt"
expect shell_own_without_reason 1 "$t"
t="$(tree shell_own_missing_path)"
printf '%s\n' '# what: x' '# evidence: x' '# principle: x' "$APP/gone" >> "$t/scripts/io-census/shell-own.txt"
expect shell_own_missing_path 1 "$t"

# ---- domain IO (the checks of check_domain_io.sh)
for c in 'read_to_string("a")' 'std::fs::write("a", "")' 'fs::read_dir("a")' 'fs::metadata("a")' \
         'std::fs::File::open("a")' 'File::create("a")' 'OpenOptions::new()' 'Path::new("a").exists()' \
         'p.is_file()' 'p.canonicalize()' 'std::time::Instant::now()' 'SystemTime::now()' \
         'chrono::Utc::now()' 'Local::now()' 'uuid::Uuid::now_v7()' 'Uuid::new_v4()' \
         'reqwest::blocking::get("u")'; do
  name="domain_$(printf '%s' "$c" | tr -c 'A-Za-z0-9' '_')"
  case_one "$name" 1 crates/signex-types/src/a.rs "fn f(p: &Path) { $c; }"
done
case_one domain_blocking_client_call 1 crates/signex-library/src/a.rs 'use reqwest::blocking::Client;
fn f(c: &Client) { c.post("u").send(); }'
# Shapes the type-resolved half (check_domain_io.sh) found the census missing.
case_one domain_clock_as_value 0 crates/signex-library/src/a.rs 'fn f(t: Option<DateTime<Utc>>) { t.unwrap_or_else(Utc::now); }' 'signex-library src/a.rs::f clock 1'
case_one domain_open_options_open 0 crates/signex-library/src/a.rs 'fn f() { fs::OpenOptions::new().read(true).open("a"); }' 'signex-library src/a.rs::f file 2'
case_one domain_client_request 0 crates/signex-library/src/a.rs 'use reqwest::blocking::Client;
fn f(&self) { self.client.post(url); }' 'signex-library src/a.rs::f network 1'
case_one domain_io_in_macro 0 crates/signex-library/src/a.rs 'fn f() { format!("{}", Uuid::now_v7().simple()); }' 'signex-library src/a.rs::f macro 1'
case_one domain_engine_fs 1 crates/signex-engine/src/b.rs 'fn f() { std::fs::read("a"); }'
case_one domain_comment 0 crates/signex-types/src/a.rs '// std::fs::read("a") in a comment
fn f() {}'

# ---- native side effects (the checks of check_io_ports.sh)
case_one launch_rfd 1 "$APP/app/menu.rs" 'fn f() { rfd::AsyncFileDialog::new(); }'
case_one launch_webbrowser 1 "$APP/about.rs" 'fn f() { webbrowser::open("x"); }'
case_one launch_xdg_open 1 "$APP/opener.rs" 'fn f() { Command::new("xdg-open"); }'
case_one launch_other_crate 1 "$LIB" 'fn f() { rfd::FileDialog::new(); }'
case_one launch_use 1 "$APP/app/menu.rs" 'use rfd::FileDialog;'
case_one launch_in_test 1 "$APP/app/menu.rs" '#[cfg(test)]
mod tests { fn f() { rfd::FileDialog::new(); } }'
case_one launch_in_shell_own 1 "$APP/keymap/x.rs" 'fn f() { webbrowser::open("x"); }'
case_one launch_in_adapter 0 "$APP/io_ports/native.rs" 'fn f() { rfd::AsyncFileDialog::new(); webbrowser::open("x"); Command::new("open"); }'
case_one launch_doc_comment 0 "$APP/app/menu.rs" '/// Runs `rfd::AsyncFileDialog` behind the picker.
fn f() {}'

# ---- --generate only shrinks
t="$(tree generate_shrinks)"
put "$t" "$LIB" 'fn f() { std::fs::read("a"); }'
printf '%s\n' 'demo src/lib.rs::f file 3' 'demo src/lib.rs::gone clock 1' > "$t/scripts/io-census-baseline.txt"
expect generate_shrinks 0 "$t" --generate
expect generate_shrinks_then_passes 0 "$t"
t="$(tree generate_refuses_growth)"
put "$t" "$LIB" 'fn f() { std::fs::read("a"); std::fs::read("b"); }'
printf '%s\n' 'demo src/lib.rs::f file 1' > "$t/scripts/io-census-baseline.txt"
expect generate_refuses_growth 1 "$t" --generate
if ! grep -q 'file 1$' "$t/scripts/io-census-baseline.txt"; then
  echo "FAIL  generate_refuses_growth — the baseline was rewritten"
  failures=$((failures + 1))
fi

# ---- --no-growth <ref>: the baseline only shrinks, an edited baselined line fails
repo() {
  local t
  t="$(tree "$1")"
  put "$t" "$LIB" 'fn f() {
    let x = 1;
    std::fs::read("a");
}'
  printf '%s\n' 'demo src/lib.rs::f file 1' > "$t/scripts/io-census-baseline.txt"
  git -C "$t" init -q
  git -C "$t" -c user.name=t -c user.email=t@t add -A
  git -C "$t" -c user.name=t -c user.email=t@t commit -qm base
  printf '%s\n' "$t"
}
t="$(repo no_growth_unchanged)"
expect no_growth_unchanged 0 "$t" --no-growth HEAD
t="$(repo no_growth_baseline_added)"
put "$t" "$LIB" 'fn f() {
    let x = 1;
    std::fs::read("a");
}
fn g() { std::fs::read("b"); }'
printf '%s\n' 'demo src/lib.rs::f file 1' 'demo src/lib.rs::g file 1' > "$t/scripts/io-census-baseline.txt"
expect no_growth_baseline_added 1 "$t" --no-growth HEAD
t="$(repo no_growth_line_edited)"
put "$t" "$LIB" 'fn f() {
    let x = 1;
    std::fs::read("b");
}'
expect no_growth_line_edited 1 "$t" --no-growth HEAD
t="$(repo no_growth_fn_edited_is_notice)"
put "$t" "$LIB" 'fn f() {
    let x = 2;
    std::fs::read("a");
}'
expect no_growth_fn_edited_is_notice 0 "$t" --no-growth HEAD
if ! grep -q 'notice' "$TMP/no_growth_fn_edited_is_notice.out"; then
  echo "FAIL  no_growth_fn_edited_is_notice — no notice printed"
  failures=$((failures + 1))
fi
t="$(repo no_growth_bad_ref)"
expect no_growth_bad_ref 1 "$t" --no-growth no-such-ref

# ---- a tree with nothing to scan is an error, never a pass
mkdir -p "$TMP/no_crates"
expect no_crates 2 "$TMP/no_crates"

if [[ $failures -ne 0 ]]; then
  echo "check_io_census controls: $failures case(s) failed"
  exit 1
fi
echo "check_io_census controls: OK"
