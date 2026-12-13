#!/usr/bin/env bash
#
# Controls for scripts/check_legacy_english.sh: each shape the gate claims to
# catch must fail it, and each shape it must leave alone must pass. A gate
# that is never shown a violation can go dead and still say "OK".
#
# Usage: scripts/test_check_legacy_english.sh
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
GATE="$ROOT/scripts/check_legacy_english.sh"
TMP="$(mktemp -d)"
trap 'rm -rf "$TMP"' EXIT

failures=0

# put <tree> <relative path> <body>
put() {
  mkdir -p "$(dirname "$1/$2")"
  printf '%s\n' "$3" > "$1/$2"
}

# new_tree <name> — one call of each constructor and a baseline of 1 each.
new_tree() {
  local tree="$TMP/$1"
  mkdir -p "$tree/scripts"
  put "$tree" scripts/legacy-english-baseline.txt 'command_outcome_disabled=1
translatable_legacy_english=1
notice_legacy_english=1
translatable_verbatim_literal=1'
  put "$tree" crates/a/src/lib.rs 'fn a() { let _ = CommandOutcome::disabled("no"); }
fn b() { let _ = Translatable::legacy_english("no"); }
fn n() { let _ = Notice::legacy_english(NoticeLevel::Warning, "no"); }
fn v() { let _ = Translatable::verbatim(UserText::new("no")); }'
  echo "$tree"
}

# expect <name> <fail|pass> <tree>
expect() {
  local name="$1" want="$2" tree="$3" status=0
  LEGACY_ENGLISH_ROOT="$tree" bash "$GATE" >/dev/null 2>&1 || status=$?
  if [[ "$want" == fail && $status -ne 1 ]] || [[ "$want" == pass && $status -ne 0 ]]; then
    echo "FAIL  $name — expected $want, gate exit $status"
    failures=$((failures + 1))
  else
    echo "ok    $name"
  fi
}

# --- positive controls: the gate must flag these -------------------------

t="$(new_tree a_new_disabled_call)"
put "$t" crates/b/src/lib.rs 'fn c() { let _ = CommandOutcome::disabled("new"); }'
expect a_new_disabled_call fail "$t"

t="$(new_tree a_qualified_legacy_call)"
put "$t" crates/b/src/lib.rs 'fn c() { let _ = signex_i18n_ids::Translatable::legacy_english("new"); }'
expect a_qualified_legacy_call fail "$t"

t="$(new_tree a_new_notice_legacy_call)"
put "$t" crates/b/src/lib.rs 'fn c() { let _ = crate::app::core::event::Notice::legacy_english(level, "new"); }'
expect a_new_notice_legacy_call fail "$t"

t="$(new_tree a_paid_debt_not_locked_in)"
put "$t" crates/a/src/lib.rs 'fn b() { let _ = Translatable::legacy_english("no"); }'
expect a_paid_debt_not_locked_in fail "$t"

# #2707: a literal made into a Translatable through UserText.
t="$(new_tree a_new_verbatim_literal)"
put "$t" crates/b/src/lib.rs 'fn c() { let _ = Translatable::verbatim(UserText::new("new")); }'
expect a_new_verbatim_literal fail "$t"

t="$(new_tree a_qualified_verbatim_raw_literal)"
put "$t" crates/b/src/lib.rs 'fn c() { let _ = signex_i18n::Translatable::verbatim(signex_i18n::UserText::new(r#"new"#)); }'
expect a_qualified_verbatim_raw_literal fail "$t"

t="$(new_tree a_verbatim_const)"
put "$t" crates/b/src/lib.rs 'const LABEL: &str = "new";
fn c() { let _ = Translatable::verbatim(UserText::new(LABEL)); }
fn d() { let _ = Translatable::verbatim(UserText::new(Self::TITLE)); }'
expect a_verbatim_const fail "$t"

t="$(new_tree a_verbatim_format)"
put "$t" crates/b/src/lib.rs 'fn c() { let _ = Translatable::verbatim(UserText::new(format!("{n} new"))); }'
expect a_verbatim_format fail "$t"

t="$(new_tree a_verbatim_converted_literal)"
put "$t" crates/b/src/lib.rs 'fn c() { let _ = Translatable::verbatim(UserText::new("new".to_string())); }
fn d() { let _ = Translatable::verbatim(UserText::new(String::from("new"))); }'
expect a_verbatim_converted_literal fail "$t"

t="$(new_tree a_translatable_from_literal)"
put "$t" crates/b/src/lib.rs 'fn c() { let _ = Translatable::from(UserText::new("new")); }'
expect a_translatable_from_literal fail "$t"

# #3852: the `untranslated(..)` wrapper of `Translatable::verbatim(UserText::new(..))`.
t="$(new_tree a_new_untranslated_literal)"
put "$t" crates/b/src/lib.rs 'fn c() { let _ = crate::app::state::untranslated(format!("Library {} is no longer open.", p)); }'
expect a_new_untranslated_literal fail "$t"

t="$(new_tree a_bare_untranslated_literal)"
put "$t" crates/b/src/lib.rs 'fn c() { let _ = untranslated("new"); }'
expect a_bare_untranslated_literal fail "$t"

# #3852: `impl From<UserText> for Translatable` reached through `.into()`
# in a `let` typed `Translatable`.
t="$(new_tree a_user_text_literal_into)"
put "$t" crates/b/src/lib.rs 'fn c() { let t: Translatable = UserText::new(format!("New English {x}")).into(); }'
expect a_user_text_literal_into fail "$t"

t="$(new_tree a_qualified_user_text_converted_literal_into)"
put "$t" crates/b/src/lib.rs 'fn c() { let t: signex_i18n_ids::Translatable = signex_i18n::UserText::new("new".to_owned()).into(); }'
expect a_qualified_user_text_converted_literal_into fail "$t"

# The test-module skip reaches only a `mod` right after `#[cfg(test)]`.
t="$(new_tree a_mod_after_a_cfg_test_fn)"
put "$t" crates/b/src/lib.rs '#[cfg(test)]
fn helper() {}
mod real { fn f() { let _ = untranslated("x"); } }'
expect a_mod_after_a_cfg_test_fn fail "$t"

# #3883: the skip reaches only a `mod` right after `#[cfg(test)]` for every
# key.
t="$(new_tree a_disabled_call_in_a_mod_after_a_cfg_test_fn)"
put "$t" crates/b/src/lib.rs '#[cfg(test)]
fn helper() {}
mod real { fn f() { let _ = CommandOutcome::disabled("x"); } }'
expect a_disabled_call_in_a_mod_after_a_cfg_test_fn fail "$t"

t="$(new_tree a_notice_call_in_a_cfg_unix_mod)"
put "$t" crates/b/src/lib.rs '#[cfg(unix)]
mod real { fn f() { let _ = Notice::legacy_english(level, "x"); } }'
expect a_notice_call_in_a_cfg_unix_mod fail "$t"

# #3883: app English shown through a Label built from UserText of a literal.
t="$(new_tree a_label_from_literal)"
put "$t" crates/b/src/lib.rs 'fn c() -> Label<'"'"'static> { Label::from(UserText::new("New English")) }'
expect a_label_from_literal fail "$t"

t="$(new_tree a_qualified_text_from_format)"
put "$t" crates/b/src/lib.rs 'fn c(n: usize) { let _ = primitive::Text::from(signex_i18n_ids::UserText::new(format!("{n} parts placed"))); }'
expect a_qualified_text_from_format fail "$t"

t="$(new_tree a_label_from_converted_literal)"
put "$t" crates/b/src/lib.rs 'fn c() { let _ = signex_widgets::Label::from(UserText::new("New".to_owned())); }'
expect a_label_from_converted_literal fail "$t"

t="$(new_tree a_paid_verbatim_debt_not_locked_in)"
put "$t" crates/a/src/lib.rs 'fn a() { let _ = CommandOutcome::disabled("no"); }
fn b() { let _ = Translatable::legacy_english("no"); }
fn n() { let _ = Notice::legacy_english(NoticeLevel::Warning, "no"); }'
expect a_paid_verbatim_debt_not_locked_in fail "$t"

t="$(new_tree a_missing_baseline)"
rm "$t/scripts/legacy-english-baseline.txt"
expect a_missing_baseline fail "$t"

# --- negative controls: the gate must leave these alone ------------------

t="$(new_tree the_baseline_as_it_is)"
expect the_baseline_as_it_is pass "$t"

t="$(new_tree calls_in_test_files)"
put "$t" crates/b/src/x_tests.rs 'fn c() { let _ = CommandOutcome::disabled("t"); }'
put "$t" crates/b/src/tests_print.rs 'fn c() { let _ = CommandOutcome::disabled("t"); }'
put "$t" crates/b/tests/it.rs 'fn c() { let _ = Translatable::legacy_english("t"); }'
expect calls_in_test_files pass "$t"

t="$(new_tree a_comment_and_the_definition)"
put "$t" crates/b/src/lib.rs '// CommandOutcome::disabled("x")
impl Translatable { pub fn legacy_english(t: String) -> Self { todo!() } }'
expect a_comment_and_the_definition pass "$t"

t="$(new_tree user_text_through_verbatim)"
put "$t" crates/b/src/lib.rs 'fn c(name: String, e: &Error) {
    let _ = Translatable::verbatim(UserText::new(name));
    let _ = Translatable::verbatim(UserText::new(e.to_string()));
    let _ = Translatable::from(UserText::new(*last));
    let _ = UserText::new("a label, not a Translatable");
}'
put "$t" crates/b/src/x_tests.rs 'fn t() { let _ = Translatable::verbatim(UserText::new("t")); }'
expect user_text_through_verbatim pass "$t"

# #3852: the wrapper and `.into()` of a value (the user's own data, a line
# built below) stay allowed, and so does the wrapper's own definition.
t="$(new_tree user_text_of_a_value_through_untranslated_and_into)"
put "$t" crates/b/src/lib.rs 'pub fn untranslated(text: impl Into<String>) -> Translatable {
    Translatable::verbatim(UserText::new(text))
}
fn c(line: String, name: &str, e: &Error) {
    let _ = crate::app::state::untranslated(line);
    let _ = untranslated(e.to_string());
    let _: Label = UserText::new(name.to_owned()).into();
    let _: Label = UserText::new(String::new()).into();
    let _: Label = "a str".into();
}'
put "$t" crates/b/src/x_tests.rs 'fn t() { let _ = untranslated("t"); let _ = UserText::new("t".to_owned()).into(); }'
put "$t" crates/b/src/fixture.rs 'fn shown() {}

#[cfg(test)]
mod tests {
    fn t() { let _ = UserText::new("Width").into(); let _ = untranslated(format!("{n} t")); }
}'
expect user_text_of_a_value_through_untranslated_and_into pass "$t"

# #3883: every key skips an inline `#[cfg(test)] mod`.
t="$(new_tree each_key_in_an_inline_test_mod)"
put "$t" crates/b/src/lib.rs 'fn shown() {}

#[cfg(test)]
mod tests {
    fn t() {
        let _ = CommandOutcome::disabled("t");
        let _ = Translatable::legacy_english("t");
        let _ = Notice::legacy_english(NoticeLevel::Warning, "t");
        let _ = Translatable::verbatim(UserText::new("t"));
        let _ = Label::from(UserText::new("t"));
    }
}'
expect each_key_in_an_inline_test_mod pass "$t"

# #3883: a Label of a value (the user's own text, a name) stays allowed.
t="$(new_tree a_label_from_user_text_of_a_value)"
put "$t" crates/b/src/lib.rs 'fn c(row: &Row, s: &str) {
    let _ = Label::from(UserText::new(row.label.clone()));
    let _ = Label::from(UserText::new(String::new()));
    let _ = Text::from(UserText::new(s.to_owned()));
    let _ = Label::from("a str");
}'
expect a_label_from_user_text_of_a_value pass "$t"

# #3852: `.into()` with no `Translatable` written as its target may be a
# Label, the way verbatim text is shown; a number there is not counted.
t="$(new_tree user_text_of_a_number_into_a_label)"
put "$t" crates/b/src/lib.rs 'fn c(v: f64) -> Label<'"'"'static> {
    let _: Text = UserText::new(format!("{:.2}", v)).into();
    UserText::new(format!("{:.2}", v)).into()
}'
expect user_text_of_a_number_into_a_label pass "$t"

if (( failures )); then
  echo "Legacy-English ratchet controls: $failures failed."
  exit 1
fi
echo "Legacy-English ratchet controls: OK."
