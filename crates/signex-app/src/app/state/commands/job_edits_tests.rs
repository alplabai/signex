//! The words an Export Job edit is refused with, and what it answers.

use signex_types::output_job::{JobProfile, OnErrors};

use super::super::{job_gerber, job_profiles};
use super::*;

/// A PDF and a Gerber output; the default profile ticks the PDF.
fn job() -> OutputJob {
    OutputJob {
        outputs: vec![
            JobOutput::new("PDF", OutputKind::SchematicPdf),
            JobOutput::new("Gerber", OutputKind::Gerber),
        ],
        profiles: vec![JobProfile::new("Release", vec!["PDF".into()])],
        default_profile: Some("Release".into()),
        ..OutputJob::default()
    }
}

fn texts(operands: &[(&str, &str)]) -> OperandValues {
    operands
        .iter()
        .map(|(name, text)| ((*name).to_string(), OperandValue::Text((*text).to_string())))
        .collect()
}

/// Why `plan` reads no edit from `operands`.
fn unread(
    plan: fn(&OperandValues) -> Result<JobEdit, String>,
    operands: &[(&str, &str)],
) -> String {
    plan(&texts(operands))
        .err()
        .expect("the operands are refused")
}

/// What the edit `plan` reads from `operands` answers on `job`.
fn edited(
    job: &mut OutputJob,
    plan: fn(&OperandValues) -> Result<JobEdit, String>,
    operands: &[(&str, &str)],
) -> Result<Value, String> {
    plan(&texts(operands)).and_then(|edit| edit(job))
}

#[test]
fn operands_that_make_no_edit_are_refused_in_the_same_words() {
    assert_eq!(unread(add_output, &[]), "needs the operand `kind`");
    assert_eq!(unread(change_output, &[]), "needs the operand `name`");
    assert_eq!(
        unread(change_output, &[("name", "PDF"), ("dpi", "5000")]),
        format!("`dpi` is a whole number from {MIN_PNG_DPI} to {MAX_PNG_DPI}, not `5000`")
    );
    assert_eq!(
        unread(job_profiles::change_profile, &[]),
        "needs the operand `profile`"
    );
    // The first bad value is the one named.
    assert_eq!(
        unread(
            job_profiles::change_profile,
            &[
                ("profile", "Release"),
                ("on_errors", "maybe"),
                ("on_warnings", "maybe")
            ]
        ),
        "`on_errors` is one of stop, ask, not `maybe`"
    );
    assert_eq!(
        unread(
            job_profiles::change_triggers,
            &[
                ("profile", "Release"),
                ("before_close", "no"),
                ("wait", "soon")
            ]
        ),
        "`before_close` is one of off, ask, always, not `no`"
    );
    assert_eq!(
        unread(job_gerber::change_units, &[("units", "mm")]),
        "needs the operand `name`: the Gerber output"
    );
    assert_eq!(
        unread(job_gerber::change_units, &[("name", "Gerber")]),
        "needs the operand `units`"
    );
}

#[test]
fn an_edit_the_job_does_not_take_is_refused_in_the_same_words() {
    let mut job = job();
    assert_eq!(
        edited(&mut job, add_output, &[("kind", "bom"), ("name", "PDF")]),
        Err("the job has an output named \"PDF\" already".to_string())
    );
    assert_eq!(
        edited(&mut job, add_output, &[("kind", "bom"), ("profile", "X")]),
        Err("the job has no profile named \"X\"".to_string())
    );
    assert_eq!(
        edited(&mut job, change_output, &[("name", "X")]),
        Err("the job has no output named \"X\"".to_string())
    );
    assert_eq!(
        edited(
            &mut job,
            job_gerber::change_units,
            &[("name", "PDF"), ("units", "mil")]
        ),
        Err("output \"PDF\" is not a Gerber output".to_string())
    );
    assert_eq!(
        edited(
            &mut job,
            job_gerber::change_units,
            &[("name", "Gerber"), ("units", " mil ")]
        ),
        Err("`units` is mm or inch, not `mil`".to_string())
    );
}

#[test]
fn a_new_output_takes_a_free_name_and_the_answer_says_it() {
    let mut job = job();
    let answer = edited(&mut job, add_output, &[("kind", "gerber")]);
    assert_eq!(answer, Ok(json!({"output": "Gerber 2", "kind": "gerber"})));
    assert!(job.output("Gerber 2").is_some());
}

/// A renamed default stays the default; a setting left out stays.
#[test]
fn a_profile_edit_changes_what_it_names_only() {
    let mut job = job();
    let answer = edited(
        &mut job,
        job_profiles::change_profile,
        &[
            ("profile", "release"),
            ("to", "Fab"),
            ("on_errors", "ask"),
            ("folder", ""),
        ],
    )
    .expect("the profile takes it");
    assert_eq!(answer["name"], "Fab");
    assert_eq!(job.default_profile.as_deref(), Some("Fab"));
    let profile = job.profile("Fab").expect("the renamed profile");
    assert_eq!(profile.outputs, ["PDF"]);
    assert_eq!(profile.on_errors, OnErrors::Ask);
    assert_eq!(profile.folder, None);
}
