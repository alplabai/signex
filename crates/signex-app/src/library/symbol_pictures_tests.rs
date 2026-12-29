use signex_library::adapter::CommitOutcome;

use super::report_picture_commit;

/// #4381 re-review: pictures written but not committed are said in
/// Messages, with the library and git's reason; a store that committed, or
/// had nothing to commit, says nothing.
#[test]
fn pictures_saved_but_not_committed_are_said_in_messages() {
    let library = "Pictures-4381-NotCommitted";
    let needle = format!("{library}: the symbol's pictures are saved but not committed");
    let whole = format!("{needle} (index.lock is held); Commit now records them.");
    let before = crate::diagnostics::logged_count(&needle);
    let whole_before = crate::diagnostics::logged_count(&whole);

    report_picture_commit(library, &CommitOutcome::Committed);
    report_picture_commit(library, &CommitOutcome::NothingToCommit);
    assert_eq!(crate::diagnostics::logged_count(&needle), before, "silent");

    let outcome = CommitOutcome::NotCommitted {
        reason: "index.lock is held".into(),
    };
    report_picture_commit(library, &outcome);
    assert_eq!(crate::diagnostics::logged_count(&needle), before + 1);
    assert_eq!(
        crate::diagnostics::logged_count(&whole),
        whole_before + 1,
        "the line names the reason and what records them"
    );
}
