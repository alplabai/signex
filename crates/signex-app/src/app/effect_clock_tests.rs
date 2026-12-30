//! The effect checks that need the time a save was issued
//! (`core/ports/effect/tests.rs`), run from outside the core: the core reads
//! no clock, not even in a test (`scripts/check_core_guard.sh`, rule
//! `clock`), so this shell-side module reads it and passes it in, as the
//! effect runner will (write-ledger.md, B4).

use std::time::{Duration, Instant};

use crate::app::core::ports::admission::delete_tests as delete;
use crate::app::core::ports::admission::history_view_tests as history_view;
use crate::app::core::ports::admission::journal_read_grant_tests as journal_read;
use crate::app::core::ports::admission::library_grant_tests as library;
use crate::app::core::ports::admission::personal_record_tests as personal_record;
use crate::app::core::ports::admission::recovery_copy_tests as recovery_copy;
use crate::app::core::ports::admission::repository_write_tests as repository;
use crate::app::core::ports::admission::version_grant_tests as version;
use crate::app::core::ports::effect::{SAVE_OVERDUE_AFTER, tests as effect};
use crate::io_ports::TimeLimit;

#[test]
fn a_history_view_stamp_issues_no_other_effect() {
    history_view::the_stamp_issues_no_other_effect(Instant::now());
}

#[test]
fn no_other_stamp_looks_at_a_history() {
    history_view::no_other_stamp_looks_at_a_history(Instant::now());
}

#[test]
fn a_result_record_stamp_issues_its_own_effects_and_no_other() {
    personal_record::a_stamp_issues_its_own_effects_and_no_other(Instant::now());
}

#[test]
fn no_other_stamp_reaches_a_personal_record() {
    personal_record::no_other_stamp_reaches_a_personal_record(Instant::now());
}

#[test]
fn a_recovery_copy_stamp_issues_its_own_effects_and_no_other() {
    recovery_copy::a_stamp_issues_its_own_effects_and_no_other(Instant::now());
}

#[test]
fn no_other_stamp_reaches_a_recovery_copy() {
    recovery_copy::no_other_stamp_reaches_a_recovery_copy(Instant::now());
}

#[test]
fn a_library_slice_stamp_issues_its_own_effects_and_no_other() {
    library::each_stamp_issues_its_own_effects_and_no_other(Instant::now());
}

#[test]
fn a_repository_write_stamp_issues_no_other_effect() {
    repository::the_stamp_issues_no_other_effect(Instant::now());
}

#[test]
fn no_other_stamp_writes_to_a_repository() {
    repository::no_other_stamp_writes_to_a_repository(Instant::now());
}

#[test]
fn a_commit_stamp_issues_no_other_effect() {
    version::the_stamp_issues_no_other_effect(Instant::now());
}

#[test]
fn no_other_stamp_issues_a_commit() {
    version::no_other_stamp_issues_a_commit(Instant::now());
}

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
fn a_delete_stamp_issues_a_removal_below_the_root_and_nothing_else() {
    delete::a_delete_stamp_issues_a_removal_below_the_root_and_nothing_else(Instant::now());
}

#[test]
fn no_command_stamp_issues_a_removal() {
    delete::no_command_stamp_issues_a_removal(Instant::now());
}

#[test]
fn a_save_deadline_is_thirty_seconds_after_the_given_time() {
    let before = Instant::now();
    let ends = TimeLimit::starting(SAVE_OVERDUE_AFTER).ends_at();
    assert!(ends >= before + Duration::from_secs(30));
    assert!(ends <= Instant::now() + Duration::from_secs(30));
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
