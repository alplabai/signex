//! Which save of an Export Job is written next, and for whom.

use std::path::Path;

use signex_commands::admission::Subject;

use super::WaitedJobSave;
use crate::app::handlers::menu::export::tests::app_workspace;
use crate::app::state::DocumentState;

const JOB: &str = "/w/foo/fab.snxout";

fn docs() -> DocumentState {
    app_workspace("/w/foo", &[]).document_state
}

fn person() -> Subject {
    Subject::person(signex_io::ActorId::opaque("person").expect("an id"))
}

fn agent() -> Subject {
    Subject::agent(signex_io::ActorId::opaque("agent").expect("an id"))
}

fn save_for(asked_by: Subject, overwrite: bool) -> Option<WaitedJobSave> {
    Some(WaitedJobSave {
        asked_by,
        overwrite,
    })
}

#[test]
fn a_save_waits_only_while_the_file_of_its_job_is_written() {
    let (mut docs, job) = (docs(), Path::new(JOB));
    assert!(!docs.queue_output_job_save(job, &person(), false));
    docs.output_job_save_begun(Path::new("/w/foo/other.snxout"));
    assert!(!docs.queue_output_job_save(job, &person(), false));
    assert!(!docs.has_output_job_save(job));

    docs.output_job_save_begun(job);
    assert!(docs.queue_output_job_save(job, &person(), false));
    let next = docs.output_job_save_ended(job).next(true, true);
    assert_eq!(next, save_for(person(), false));
    assert!(!docs.has_output_job_save(job), "the waiting save is taken");
}

#[test]
fn a_waiting_save_runs_for_the_person_and_keeps_an_overwrite() {
    let (mut docs, job) = (docs(), Path::new(JOB));
    docs.output_job_save_begun(job);
    assert!(docs.queue_output_job_save(job, &agent(), false));
    assert!(docs.queue_output_job_save(job, &person(), true));
    assert!(docs.queue_output_job_save(job, &agent(), false));
    let next = docs.output_job_save_ended(job).next(true, true);
    assert_eq!(next, save_for(person(), true));
}

#[test]
fn nothing_follows_a_write_that_failed_or_a_draft_let_go() {
    for (is_written, is_held) in [(false, true), (true, false)] {
        let (mut docs, job) = (docs(), Path::new(JOB));
        docs.output_job_save_begun(job);
        assert!(docs.queue_output_job_save(job, &person(), false));
        let ended = docs.output_job_save_ended(job);
        assert_eq!(ended.next(is_written, is_held), None);
        assert!(!docs.has_output_job_save(job));
    }
}

#[test]
fn nothing_is_queued_behind_a_write_the_store_does_not_answer() {
    let (mut docs, job) = (docs(), Path::new(JOB));
    docs.output_job_save_begun(job);
    docs.document_saves.store_write_started(job);
    docs.document_saves.store_write_overdue(job);
    assert!(!docs.queue_output_job_save(job, &person(), false));
}

#[test]
fn a_save_waits_for_the_last_of_the_run_records() {
    let (mut docs, job) = (docs(), Path::new(JOB));
    docs.output_job_record_begun(job);
    docs.output_job_record_begun(job);
    assert!(docs.is_output_job_recording(job));
    assert!(!docs.has_output_job_save(job), "a record is no save");
    assert!(docs.queue_output_job_save(job, &person(), false));

    docs.output_job_record_ended(job);
    assert_eq!(docs.take_save_after_records(job), None, "one still runs");
    docs.output_job_record_ended(job);
    assert!(!docs.is_output_job_recording(job));
    assert_eq!(docs.take_save_after_records(job), save_for(person(), false));
    assert_eq!(docs.take_save_after_records(job), None);
}

#[test]
fn a_save_behind_a_record_waits_for_a_write_of_the_draft_too() {
    let (mut docs, job) = (docs(), Path::new(JOB));
    docs.output_job_record_begun(job);
    assert!(docs.queue_output_job_save(job, &person(), false));
    docs.output_job_save_begun(job);

    docs.output_job_record_ended(job);
    assert_eq!(docs.take_save_after_records(job), None, "a write runs");
    let next = docs.output_job_save_ended(job).next(true, true);
    assert_eq!(next, save_for(person(), false), "left for the write's end");
    assert!(!docs.has_output_job_save(job));
}

#[test]
fn a_record_ended_during_a_write_goes_with_the_next_one() {
    let (mut docs, job) = (docs(), Path::new(JOB));
    assert!(!docs.write_record_with_next_save(job, &agent()), "no write");
    docs.output_job_save_begun(job);
    assert!(docs.write_record_with_next_save(job, &agent()));
    assert!(docs.write_record_with_next_save(job, &person()));
    let next = docs.output_job_save_ended(job).next(true, true);
    assert_eq!(
        next,
        save_for(agent(), false),
        "for the one that came first"
    );
}
