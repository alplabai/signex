//! A journal's report from the bytes a read answers (S5a): no journal and
//! an empty one are the empty report, and a cut last line, a newer line
//! and a damaged line are said as before.

use std::path::Path;

use crate::app::agent::journal::read::report;

type Line = serde_json::Value;

#[test]
fn no_journal_and_an_empty_one_are_the_empty_report() {
    let none = report::<Line>(None);
    let empty = report::<Line>(Some(b""));

    assert_eq!(none, empty);
    assert!(none.entries.is_empty());
    assert!(none.problems(Path::new("j.jsonl")).is_empty());
}

#[test]
fn a_cut_tail_a_newer_line_and_a_damaged_line_are_said() {
    let bytes = b"{\"v\":1}\n{\"v\":999}\nnot json\n{\"v\":1,\"cut\"";

    let read = report::<Line>(Some(bytes));

    assert_eq!(read.entries.len(), 1);
    assert_eq!(
        read.problems(Path::new("j.jsonl")),
        [
            "j.jsonl ends in a partial line (a crash cut it short); it was skipped",
            "j.jsonl has 1 line(s) from a newer Signex; they were skipped and left as they are",
            "j.jsonl has 1 line(s) that are not journal entries; they were skipped",
        ]
    );
}
