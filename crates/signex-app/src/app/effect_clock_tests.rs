//! The effect checks that need the time a save was issued
//! (`core/ports/effect/tests.rs`), run from outside the core: the core reads
//! no clock, not even in a test (`scripts/check_core_guard.sh`, rule
//! `clock`), so this shell-side module reads it and passes it in, as the
//! effect runner will (write-ledger.md, B4).

use std::time::Instant;

use crate::app::core::ports::admission::journal_read_grant_tests as journal_read;
use crate::app::core::ports::effect::tests as effect;

#[test]
fn a_read_stamp_issues_no_other_effect() {
    journal_read::a_read_stamp_issues_no_other_effect(Instant::now());
}

#[test]
fn a_read_stamp_over_a_writing_scope_still_issues_no_other_effect() {
    journal_read::a_read_stamp_over_a_writing_scope_still_issues_no_other_effect(Instant::now());
}

#[test]
fn no_other_stamp_issues_a_journal_read() {
    journal_read::no_other_stamp_issues_a_journal_read(Instant::now());
}

#[test]
fn a_save_deadline_is_thirty_seconds_after_the_given_time() {
    effect::a_save_deadline_is_thirty_seconds_after_the_given_time(Instant::now());
}

#[test]
fn a_document_write_completes_with_the_stores_answer_once() {
    effect::a_document_write_completes_with_the_stores_answer_once(Instant::now());
}

#[test]
fn a_store_that_drops_the_write_reply_completes_lost_once() {
    effect::a_store_that_drops_the_write_reply_completes_lost_once(Instant::now());
}

#[test]
fn a_store_that_panics_completes_lost_once_and_the_panic_propagates() {
    effect::a_store_that_panics_completes_lost_once_and_the_panic_propagates(Instant::now());
}

#[test]
fn a_document_write_is_issued_only_from_a_save_row() {
    effect::a_document_write_is_issued_only_from_a_save_row(Instant::now());
}
