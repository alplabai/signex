//! The exact wording of every recovery failure and note, and that each one
//! leaves the copy where it was. A returned reason is compared whole; a
//! logged line as the Messages panel shows it, cut by its own rule.

use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use signex_io::{RecoveryNote, RecoveryRefusal};

use super::keys::{self, KeyForm};
use super::pending_move::{self, MAX_ENTRIES_PER_PASS};
use super::recovery::{STRANDED_TEMP_MIN_AGE, reconcile, sweep_stranded_temp_files};
use super::sidecar::{self, sidecar_path};
use super::wording::{self, Step};
use crate::diagnostics::{Capture, compact_message};

/// A recovery folder and two documents, under a path short enough that a
/// line naming a few files keeps its wording inside the Messages cut.
struct Bench {
    root: PathBuf,
    rec: PathBuf,
    old: PathBuf,
    new: PathBuf,
    _tmp: tempfile::TempDir,
}

fn bench() -> Bench {
    let _ = crate::diagnostics::init_logging();
    let mut builder = tempfile::Builder::new();
    builder.prefix("R");
    #[cfg(unix)]
    let tmp = builder.tempdir_in("/tmp").expect("tempdir");
    #[cfg(not(unix))]
    let tmp = builder.tempdir().expect("tempdir");
    let root = tmp.path().to_path_buf();
    Bench {
        rec: root.join("r"),
        old: root.join("A.snxsch"),
        new: root.join("X.snxsch"),
        root,
        _tmp: tmp,
    }
}

fn put(path: &Path, bytes: &[u8]) {
    std::fs::create_dir_all(path.parent().expect("a folder")).expect("folder");
    std::fs::write(path, bytes).expect("file");
}

fn put_aged(path: &Path, bytes: &[u8], secs_ago: u64) {
    put(path, bytes);
    std::fs::File::options()
        .write(true)
        .open(path)
        .expect("open")
        .set_modified(SystemTime::now() - Duration::from_secs(secs_ago))
        .expect("time");
}

fn read(path: &Path) -> Vec<u8> {
    std::fs::read(path).expect("the file is there")
}

/// `path` with `suffix` after its whole name.
fn suffixed(path: &Path, suffix: &str) -> PathBuf {
    let mut name = path.as_os_str().to_os_string();
    name.push(suffix);
    PathBuf::from(name)
}

/// The Messages lines `work` logs.
fn lines_of(work: impl FnOnce()) -> Vec<String> {
    let caught = Capture::begin();
    work();
    let lines = caught.finish();
    lines.into_iter().map(|line| line.message).collect()
}

fn assert_line(lines: &[String], expected: &str) {
    assert_eq!(lines, [compact_message(expected)]);
}

/// Neither can be brought about on every volume, so the texts alone.
#[test]
fn an_age_that_cannot_be_read_and_a_copy_with_two_names_say_which_files() {
    let (dir, why) = (Path::new("r"), String::from("denied"));
    let shown = |name: &str| dir.join(name).display().to_string();
    let (copy, to) = (String::from("a.recovery"), String::from("b.recovery"));

    let unread = RecoveryRefusal::AgeUnreadable {
        copy: copy.clone(),
        why: why.clone(),
    };
    assert_eq!(
        wording::refusal(dir, Step::Copies, &unread),
        format!("denied: could not read the age of {}", shown(&copy))
    );
    let (old, new) = (shown(&copy), shown(&to));
    assert_eq!(
        wording::note(
            dir,
            Step::Copies,
            &RecoveryNote::LeftWithTwoNames { copy, to, why }
        ),
        format!("denied: {old} now also exists as {new}")
    );
}

#[test]
fn a_failed_write_and_a_failed_removal_name_the_reason_first_and_the_copy_last() {
    let b = bench();
    // A file where the recovery folder should be fails every write.
    put(&b.rec, b"not a folder");
    let copy = sidecar_path(&b.rec, &b.old);
    let e = signex_types::atomic_io::atomic_write(&copy, b"x").expect_err("fails");
    assert_eq!(
        sidecar::write(&b.rec, &b.old, b"x"),
        Err(format!(
            "{e}: could not write recovery copy {}",
            copy.display()
        ))
    );
    let record = suffixed(&copy, ".move");
    let e = signex_types::atomic_io::atomic_write(&record, b"x").expect_err("fails");
    assert_eq!(
        pending_move::record(&b.rec, &b.old, &b.new),
        Err(format!(
            "{e}: could not journal the recovery copy move from {}",
            record.display()
        ))
    );

    std::fs::remove_file(&b.rec).expect("unblock");
    std::fs::create_dir_all(copy.join("inside")).expect("a folder at the copy's name");
    let e = std::fs::remove_file(&copy).expect_err("a folder is no file");
    assert_eq!(
        sidecar::remove(&b.rec, &b.old),
        Err(format!(
            "{e}: could not remove recovery copy {}",
            copy.display()
        ))
    );
}

#[test]
fn a_failed_move_names_both_copies_and_keeps_the_copy_and_its_record() {
    let b = bench();
    put(&b.new, b"saved");
    let (src, dst) = (sidecar_path(&b.rec, &b.old), sidecar_path(&b.rec, &b.new));
    put(&src, b"edits");
    std::fs::create_dir_all(dst.join("inside")).expect("a folder at the new name");
    let e = sidecar::move_no_replace(&src, &dst).expect_err("fails");

    assert_eq!(
        sidecar::rename(&b.rec, &b.old, &b.new),
        Err(format!(
            "could not move recovery copy {} to {}: {e}",
            src.display(),
            dst.display()
        ))
    );
    assert_eq!(read(&src), b"edits");
    let owed = vec![(b.old.clone(), b.new.clone())];
    assert_eq!(pending_move::owed(&b.rec), owed);

    // The next start says the move is still owed; opening says it is later.
    let still_owed = format!(
        "{e}: the recovery copy {} is still owed a move to {}; retried.",
        src.display(),
        dst.display()
    );
    let lines = lines_of(|| {
        let done = pending_move::finish_all(&b.rec);
        assert_eq!((done.moved, done.failed), (0, owed.clone()));
    });
    assert_line(&lines, &still_owed);
    let lines = lines_of(|| {
        reconcile(&b.rec, &b.new, SystemTime::now()).expect_err("a folder is no copy");
    });
    let later = format!(
        "the recovery copy of {} is still under the name of {} and could not be moved; it stays \
         under the old name and is moved later, keeping the newest copy.",
        b.new.display(),
        b.old.display()
    );
    assert_eq!(
        lines,
        [compact_message(&still_owed), compact_message(&later)]
    );
    assert_eq!(read(&src), b"edits");
    assert_eq!(pending_move::owed(&b.rec), owed);
}

#[test]
fn a_collision_says_which_copy_was_older_and_where_it_was_kept() {
    for (moved_age, taken_age) in [(60, 600), (600, 60)] {
        let b = bench();
        let (src, dst) = (sidecar_path(&b.rec, &b.old), sidecar_path(&b.rec, &b.new));
        put_aged(&src, b"moved", moved_age);
        put_aged(&dst, b"there", taken_age);
        let (loser, winner) = if moved_age < taken_age {
            (&dst, &src)
        } else {
            (&src, &dst)
        };
        let aside = suffixed(&dst, ".older");

        let lines = lines_of(|| sidecar::rename(&b.rec, &b.old, &b.new).expect("moves"));

        assert_line(
            &lines,
            &format!(
                "The recovery copy {} of {} was older than {}; it was kept as {}.",
                loser.display(),
                b.new.display(),
                winner.display(),
                aside.display()
            ),
        );
        let (kept, set_aside): (&[u8], &[u8]) = if moved_age < taken_age {
            (b"moved", b"there")
        } else {
            (b"there", b"moved")
        };
        assert_eq!(read(&dst), kept);
        assert_eq!(read(&aside), set_aside);
    }
}

#[test]
fn a_collision_with_no_free_name_left_moves_nothing() {
    let b = bench();
    let (src, dst) = (sidecar_path(&b.rec, &b.old), sidecar_path(&b.rec, &b.new));
    put_aged(&src, b"moved", 600);
    put_aged(&dst, b"there", 60);
    put(&suffixed(&dst, ".older"), b"0");
    for n in 1..100 {
        put(&suffixed(&dst, &format!(".older.{n}")), b"n");
    }
    assert_eq!(
        sidecar::rename(&b.rec, &b.old, &b.new),
        Err(format!(
            "no free name to set aside the recovery copy {}",
            dst.display()
        ))
    );
    assert_eq!(read(&src), b"moved");
    assert_eq!(read(&dst), b"there");
    assert_eq!(pending_move::owed(&b.rec), [(b.old, b.new)]);
}

#[test]
fn an_older_copy_under_an_old_key_is_left_there_and_named() {
    let b = bench();
    let doc = b.root.join("w").join("..").join("A.snxsch");
    let legacy = keys::key_for(&b.rec, &doc, KeyForm::Raw);
    let current = sidecar_path(&b.rec, &doc);
    put_aged(&legacy, b"old", 600);
    put_aged(&current, b"new", 60);

    let lines = lines_of(|| sidecar::adopt_legacy(&b.rec, &doc).expect("adopts nothing"));

    assert_line(
        &lines,
        &format!(
            "The recovery copy {} (an older key of {}) was left on disk: a copy already sits \
             under the current key.",
            legacy.display(),
            doc.display()
        ),
    );
    assert_eq!(read(&legacy), b"old");
    assert_eq!(read(&current), b"new");
}

/// Needs two files that differ only in case, so a volume that keeps case.
#[test]
fn a_copy_that_may_be_another_files_is_left_there_and_named() {
    let b = bench();
    let twin = b.root.join("a.snxsch");
    put(&twin, b"twin");
    if b.old.exists() {
        return; // this volume reads both spellings as one file
    }
    put(&b.old, b"document");
    let merged = keys::key_for(&b.rec, &b.old, KeyForm::Keyed(true));
    put(&merged, b"whose?");

    let lines = lines_of(|| sidecar::adopt_legacy(&b.rec, &b.old).expect("adopts nothing"));
    assert_line(
        &lines,
        &format!(
            "The recovery copy {} may belong to {} or to an existing file that spells it \
             differently up to case; it was left where it is.",
            merged.display(),
            b.old.display()
        ),
    );

    std::fs::rename(&b.old, &b.new).expect("the document moves");
    pending_move::record(&b.rec, &b.old, &b.new).expect("journalled");
    let lines = lines_of(|| assert_eq!(pending_move::finish_all(&b.rec), Default::default()));
    assert_line(
        &lines,
        &format!(
            "The recovery copy {} may belong to a file that differs from {} only in case; it was \
             not moved.",
            merged.display(),
            b.old.display()
        ),
    );
    assert_eq!(read(&merged), b"whose?");
}

#[test]
fn a_copy_filed_under_no_known_key_is_named_and_left() {
    let b = bench();
    let stray = b.rec.join("A.snxsch-0123456789abcdef.recovery");
    put(&stray, b"stray");
    let lines = lines_of(|| sidecar::log_unmatched_spellings(&b.rec, &b.old));
    assert_line(
        &lines,
        &format!(
            "The recovery copy {} is named like {} but is not filed under any key of it; it was \
             not offered.",
            stray.display(),
            b.old.display()
        ),
    );
    assert_eq!(read(&stray), b"stray");
}

#[test]
fn an_unreadable_move_record_is_named_and_left_by_every_reader() {
    let b = bench();
    let record = suffixed(&sidecar_path(&b.rec, &b.old), ".move");
    put(&record, b"{");
    let why = serde_json::from_slice::<serde_json::Value>(b"{").expect_err("cut short");
    let line = format!(
        "The pending recovery copy move {} could not be read ({why}); it was left.",
        record.display()
    );
    let targets = [b.new.clone()];
    assert_line(
        &lines_of(|| pending_move::clear_if(&b.rec, &b.old, &targets)),
        &line,
    );
    assert_line(
        &lines_of(|| assert!(pending_move::owed(&b.rec).is_empty())),
        &line,
    );
    assert_line(
        &lines_of(|| assert_eq!(pending_move::finish_all(&b.rec), Default::default())),
        &line,
    );
    assert_eq!(read(&record), b"{");
}

#[test]
fn a_move_record_that_cannot_be_cleared_is_named() {
    let b = bench();
    let record = suffixed(&sidecar_path(&b.rec, &b.old), ".move");
    std::fs::create_dir_all(record.join("inside")).expect("a folder at the record's name");
    let e = std::fs::remove_file(&record).expect_err("a folder is no file");
    assert_line(
        &lines_of(|| pending_move::clear(&b.rec, &b.old)),
        &format!(
            "{e}: could not clear the finished move entry {}",
            record.display()
        ),
    );
}

#[test]
fn a_stale_move_is_dropped_with_a_note_and_the_copy_stays() {
    let b = bench();
    let src = sidecar_path(&b.rec, &b.old);
    put(&src, b"edits");
    pending_move::record(&b.rec, &b.old, &b.new).expect("journalled");
    // Nothing is at the new path: the document did not move there.
    let lines = lines_of(|| assert_eq!(pending_move::finish_all(&b.rec), Default::default()));
    assert_line(
        &lines,
        &format!(
            "The pending move of the recovery copy of {} was dropped: {} is not where the \
             document moved to. The copy stays under its old name.",
            b.old.display(),
            b.new.display()
        ),
    );
    assert_eq!(read(&src), b"edits");
    assert!(pending_move::owed(&b.rec).is_empty());
}

#[test]
fn a_pass_over_the_cap_says_how_many_moves_wait() {
    let b = bench();
    // Records of copies that are gone: finished without a line of their own.
    for n in 0..=MAX_ENTRIES_PER_PASS {
        put(
            &b.rec.join(format!("{n}.recovery.move")),
            br#"{"old":"gone.snxsch","new":"X.snxsch"}"#,
        );
    }
    let lines = lines_of(|| assert_eq!(pending_move::finish_all(&b.rec), Default::default()));
    assert_line(
        &lines,
        "257 pending recovery copy moves are journalled; 1 were left for the next start.",
    );
    assert_eq!(pending_move::owed(&b.rec).len(), 1);
}

#[test]
fn a_recovery_folder_that_cannot_be_listed_is_named() {
    let b = bench();
    put(&b.rec, b"not a folder");
    let e = std::fs::read_dir(&b.rec).expect_err("no folder");
    let lines = lines_of(|| assert_eq!(pending_move::finish_all(&b.rec), Default::default()));
    assert_line(
        &lines,
        &format!(
            "{e}: could not list {} to finish pending recovery copy moves",
            b.rec.display()
        ),
    );
    assert_eq!(
        sweep_stranded_temp_files(&b.rec, SystemTime::now(), STRANDED_TEMP_MIN_AGE),
        Err(format!(
            "{e}: could not list recovery folder {}",
            b.rec.display()
        ))
    );
}

#[cfg(unix)]
#[test]
fn a_temp_file_that_cannot_be_removed_is_named() {
    let b = bench();
    let stuck = b.rec.join("A.recovery.1-0.tmp");
    std::fs::create_dir_all(&stuck).expect("folder");
    let e = std::fs::remove_file(&stuck).expect_err("a folder is no file");
    let report = sweep_stranded_temp_files(&b.rec, SystemTime::now(), Duration::ZERO)
        .expect("the folder is listed");
    assert_eq!(
        (report.failed, report.first_failure),
        (
            1,
            Some(format!(
                "{e}: could not remove stranded temp file {}",
                stuck.display()
            ))
        )
    );
}

#[test]
fn a_check_that_cannot_read_says_which_side_and_keeps_the_copy() {
    let b = bench();
    let copy = sidecar_path(&b.rec, &b.old);
    put(&copy, b"edits");
    let e = std::fs::metadata(&b.old).expect_err("no document");
    assert_eq!(
        reconcile(&b.rec, &b.old, SystemTime::now()),
        Err(format!(
            "{e}: could not read {} to compare its recovery copy",
            b.old.display()
        ))
    );
    assert_eq!(read(&copy), b"edits");

    put(&b.old, b"saved");
    std::fs::remove_file(&copy).expect("clear");
    std::fs::create_dir(&copy).expect("a folder at the copy's name");
    let e = std::fs::read(&copy).expect_err("a folder is no file");
    assert_eq!(
        reconcile(&b.rec, &b.old, SystemTime::now()),
        Err(format!(
            "{e}: could not read recovery copy {}",
            copy.display()
        ))
    );
}

/// One differing copy through everything that runs without the user asking:
/// the boot pass, the temp sweep and the check at open.
#[test]
fn a_differing_copy_outlives_the_boot_pass_the_sweep_and_the_check() {
    let b = bench();
    let copy = sidecar_path(&b.rec, &b.old);
    put_aged(&copy, b"edits", 3 * 3600);
    put(&b.old, b"saved later");
    assert_eq!(pending_move::finish_all(&b.rec), Default::default());
    let swept = sweep_stranded_temp_files(&b.rec, SystemTime::now(), Duration::ZERO);
    assert_eq!(swept, Ok(Default::default()));
    let offer = reconcile(&b.rec, &b.old, SystemTime::now()).expect("judged");
    assert!(offer.is_some());
    assert_eq!(read(&copy), b"edits");
}
