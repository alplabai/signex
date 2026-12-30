//! A listing in which one entry cannot be read, which no real folder gives
//! on demand.

use std::io;
use std::time::Duration;

use super::Work;
use super::case_rule::CaseRule;
use super::folder::{Folder, Listed};

#[test]
fn an_entry_that_cannot_be_read_hides_no_other_and_the_sweep_counts_it() {
    let tmp = tempfile::tempdir().expect("a temp folder");
    let stranded = tmp.path().join("a.recovery.1-0.tmp");
    std::fs::write(&stranded, b"x").expect("written");
    let unread = || io::Error::other("the entry is damaged");
    let entries = [
        Err(unread()),
        Ok("a.recovery.1-0.tmp".into()),
        Ok("b.recovery".into()),
    ];
    let listed = Listed::of(entries.into_iter()).with("tmp");
    assert_eq!(listed.names, ["a.recovery.1-0.tmp"]);

    let case = CaseRule {
        undecided: false,
        probe: Box::new(|_| Ok(None)),
    };
    let work = Work {
        folder: Folder::ByPath(tmp.path().to_path_buf()),
        case: &case,
        notes: Vec::new(),
    };
    let swept = work.sweep_listed(listed, Duration::ZERO);

    assert_eq!((swept.removed, swept.failed), (1, 1));
    assert!(!stranded.exists());
    let kept = swept.first_failure.expect("a reason");
    assert_eq!((kept.name, kept.why), (None, unread().to_string()));
}
