//! What no real folder gives on demand: a listing in which one entry cannot
//! be read, and a volume that refuses to keep the permissions of a copy.

use std::io;
use std::sync::Arc;
use std::time::{Duration, SystemTime};

use signex_io_platform_fs::{ConfineError, Root};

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
    let swept = work.sweep_listed(listed, Duration::ZERO, SystemTime::now());

    assert_eq!((swept.removed, swept.failed), (1, 1));
    assert!(!stranded.exists());
    let kept = swept.first_failure.expect("a reason");
    assert_eq!((kept.name, kept.why), (None, unread().to_string()));
}

/// The sweep judges a temp file's age at the `now` it is given, not at the
/// time it reads (#4427).
#[test]
fn the_sweep_judges_age_at_the_time_it_is_given() {
    const HOUR: Duration = Duration::from_secs(3600);
    let tmp = tempfile::tempdir().expect("a temp folder");
    let (fresh, aged) = ("a.recovery.1-0.tmp", "b.recovery.1-0.tmp");
    for name in [fresh, aged] {
        std::fs::write(tmp.path().join(name), b"x").expect("written");
    }
    let real = SystemTime::now();
    std::fs::File::options()
        .write(true)
        .open(tmp.path().join(aged))
        .and_then(|file| file.set_modified(real - 2 * HOUR))
        .expect("aged");
    let case = CaseRule {
        undecided: false,
        probe: Box::new(|_| Ok(None)),
    };
    let work = Work {
        folder: Folder::ByPath(tmp.path().to_path_buf()),
        case: &case,
        notes: Vec::new(),
    };
    let sweep = |name: &str, now: SystemTime| {
        let listed = Listed::of([Ok(name.into())].into_iter()).with("tmp");
        work.sweep_listed(listed, HOUR, now).removed
    };

    assert_eq!(sweep(aged, real - 2 * HOUR), 0, "young at the given time");
    assert!(tmp.path().join(aged).exists());
    assert_eq!(sweep(fresh, real), 0, "young at the real time");
    assert_eq!(sweep(fresh, real + 2 * HOUR), 1, "old at the given time");
    assert!(!tmp.path().join(fresh).exists());
}

/// Autosave goes on where the permissions cannot be kept; any other refusal
/// leaves the older copy.
#[test]
fn a_copy_is_written_where_its_permissions_cannot_be_kept() {
    let tmp = tempfile::tempdir().expect("a temp folder");
    let copy = tmp.path().join("a.recovery");
    std::fs::write(&copy, b"older").expect("written");
    let root = Arc::new(Root::open(tmp.path()).expect("held"));
    let folder = Folder::Held(Arc::clone(&root));
    let refused = || io::Error::other("the volume sets no permissions");
    let again = |refusal| folder.write_again(&root, "a.recovery", b"newer", refusal);

    let why = again(ConfineError::Io(refused())).expect_err("no second try");
    assert_eq!(why.text, refused().to_string());
    again(ConfineError::Link).expect_err("no link is there");
    assert_eq!(std::fs::read(&copy).expect("the copy"), b"older");

    again(ConfineError::PermissionsNotKept(refused())).expect("written");
    assert_eq!(std::fs::read(&copy).expect("the copy"), b"newer");
}
