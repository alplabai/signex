//! What Messages says of a line, by what is known of it (Hakan 2026-12-21):
//! a line refused before any write was not written; a line written whose
//! rotation then failed was written; a line whose write may or may not
//! have landed could not be confirmed, never "was not written".

use std::path::Path;
use std::sync::mpsc::RecvTimeoutError;

use signex_io::{Appended, Failure, Lost, NotAppended};

use super::super::Journal;
use super::super::queue::{Answer, said_of};
use crate::app::core::ports::effect::EffectResult;

const UNCONFIRMED: &str = "Journal write could not be confirmed";

fn said(answer: Answer) -> Option<String> {
    said_of(Path::new("/p"), Journal::Edits, answer)
}

fn appended(outcome: signex_io::JournalOutcome) -> Answer {
    Ok(Ok(EffectResult::JournalAppended(outcome)))
}

#[test]
fn a_line_refused_before_any_write_was_not_written() {
    let said = said(appended(Err(NotAppended::Refused(Failure::LinkAtName)))).expect("said");

    assert!(said.contains("was not written"), "{said}");
    assert!(!said.contains(UNCONFIRMED), "{said}");
}

/// A root not bound is said as a refused reference is: no bind state.
#[test]
fn a_line_refused_for_a_root_not_bound_names_no_bind_state() {
    let not_bound = said(appended(Err(NotAppended::Refused(Failure::NotBound)))).expect("said");
    let refused = said(appended(Err(NotAppended::Refused(
        Failure::RefusedReference,
    ))))
    .expect("said");

    assert_eq!(not_bound, refused);
    assert!(!not_bound.contains("bound"), "{not_bound}");
}

#[test]
fn a_line_written_whose_rotation_failed_is_said_written() {
    let said = said(appended(Ok(Appended {
        rotation: Some(Failure::PermissionNeeded("denied".into())),
        cleanup: None,
    })))
    .expect("the rotation's failure is said");

    assert!(
        said.contains("was written, but the journal was not kept"),
        "{said}"
    );
    assert!(said.contains("denied"), "{said}");
    assert!(!said.contains("not written"), "{said}");
    assert!(!said.contains(UNCONFIRMED), "{said}");
}

#[test]
fn a_line_written_and_rotated_says_nothing() {
    let done = Appended {
        rotation: None,
        cleanup: None,
    };
    assert_eq!(said(appended(Ok(done))), None);
}

/// #4173: a leftover of an interrupted rotation that could not be removed
/// is said, with the line said written.
#[test]
fn a_line_written_whose_leftover_stayed_is_said_written() {
    let said = said(appended(Ok(Appended {
        rotation: None,
        cleanup: Some(Failure::PermissionNeeded("denied".into())),
    })))
    .expect("the cleanup's failure is said");

    assert!(said.contains("was written"), "{said}");
    assert!(said.contains("temporary file"), "{said}");
    assert!(said.contains("denied"), "{said}");
    assert!(!said.contains("not written"), "{said}");
}

#[test]
fn a_line_whose_write_or_answer_is_not_known_could_not_be_confirmed() {
    let unknown = [
        appended(Err(NotAppended::Unconfirmed(Failure::Io(
            "disk gone".into(),
        )))),
        Ok(Err(Lost)),
        Err(RecvTimeoutError::Timeout),
        Err(RecvTimeoutError::Disconnected),
        Ok(Ok(EffectResult::RootReleased(true))),
    ];

    for answer in unknown {
        let said = said(answer).expect("said");
        assert!(said.starts_with(UNCONFIRMED), "{said}");
        assert!(said.contains("agent-edits.jsonl"), "{said}");
        assert!(!said.contains("not written"), "{said}");
    }
}
