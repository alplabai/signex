//! `NativeJournalSink`: an append lands in one of the three journals under
//! the project's `.signex` folder and nowhere else, follows no link, ends a
//! cut last line first, rotates to its cap, and is refused once the bind
//! its scope is tied to is released (IO grant series S4).

use std::path::Path;
use std::sync::{Arc, Mutex};

use signex_io::{
    AppendCutoff, Appended, BindEpoch, EffectScope, Failure, JournalAppend, JournalKind,
    JournalOutcome, JournalSink, NotAppended, Reply,
};

use crate::tests::{root_key, scope_at};
use crate::{NativeJournalSink, ScopedFs};

/// A sink over `dir`, bound once, and a scope tied to that bind.
pub(crate) fn bound(dir: &Path) -> (Arc<ScopedFs>, NativeJournalSink, EffectScope, BindEpoch) {
    let fs = Arc::new(ScopedFs::default());
    let epoch = fs.bind(root_key(dir)).expect("bound");
    let scope = scope_at(dir, epoch).held_by(root_key(dir), epoch);
    (Arc::clone(&fs), NativeJournalSink::new(fs), scope, epoch)
}

pub(crate) fn line(text: &str) -> String {
    format!(
        "{{\"v\":1,\"text\":\"{text}\",\"pad\":\"{}\"}}",
        "x".repeat(64)
    )
}

pub(crate) fn append(
    sink: &NativeJournalSink,
    scope: &EffectScope,
    dir: &Path,
    kind: JournalKind,
    text: &str,
    max_lines: u32,
) -> JournalOutcome {
    append_raw(sink, scope, dir, kind, line(text), max_lines)
}

/// [`append`] of `raw` as given.
fn append_raw(
    sink: &NativeJournalSink,
    scope: &EffectScope,
    dir: &Path,
    kind: JournalKind,
    raw: String,
    max_lines: u32,
) -> JournalOutcome {
    append_until(
        sink,
        scope,
        dir,
        kind,
        raw,
        max_lines,
        AppendCutoff::default(),
    )
}

/// [`append_raw`] that stops at `cutoff`.
fn append_until(
    sink: &NativeJournalSink,
    scope: &EffectScope,
    dir: &Path,
    kind: JournalKind,
    raw: String,
    max_lines: u32,
    cutoff: AppendCutoff,
) -> JournalOutcome {
    let answer = Arc::new(Mutex::new(None));
    let kept = Arc::clone(&answer);
    let request = JournalAppend {
        project: root_key(dir),
        kind,
        line: raw,
        max_lines,
        cutoff,
    };
    sink.append(
        scope,
        request,
        Reply::new(move |done| *kept.lock().expect("lock") = Some(done)),
    );
    let done = answer
        .lock()
        .expect("lock")
        .take()
        .expect("answered inline");
    done.expect("not lost")
}

fn names_in(dir: &Path) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(dir)
        .expect("listed")
        .map(|entry| {
            entry
                .expect("an entry")
                .file_name()
                .to_string_lossy()
                .into_owned()
        })
        .collect();
    names.sort();
    names
}

#[test]
fn the_three_journals_and_their_lock_are_the_only_files_an_append_makes() {
    let dir = tempfile::tempdir().expect("a folder");
    let (_fs, sink, scope, _) = bound(dir.path());

    for kind in [
        JournalKind::Edits,
        JournalKind::Access,
        JournalKind::Admission,
    ] {
        append(&sink, &scope, dir.path(), kind, "a", 100).expect("appended");
    }

    assert_eq!(names_in(dir.path()), [".signex"]);
    assert_eq!(
        names_in(&dir.path().join(".signex")),
        [
            "agent-access.jsonl",
            "agent-admission.jsonl",
            "agent-edits.jsonl",
            "agent-journal.lock",
        ]
    );
    let edits = std::fs::read_to_string(dir.path().join(".signex/agent-edits.jsonl"))
        .expect("the edit journal");
    assert_eq!(edits, format!("{}\n", line("a")));
}

#[test]
fn a_project_outside_the_scope_is_refused_and_nothing_is_made_there() {
    let dir = tempfile::tempdir().expect("a folder");
    let other = tempfile::tempdir().expect("a folder");
    let (fs, sink, scope, _) = bound(dir.path());
    fs.bind(root_key(other.path())).expect("another root bound");

    let refused = append(&sink, &scope, other.path(), JournalKind::Edits, "a", 100);

    assert_eq!(
        refused,
        Err(NotAppended::Refused(Failure::RefusedReference))
    );
    assert!(names_in(other.path()).is_empty());
}

#[test]
fn a_cut_last_line_is_ended_before_the_next_one() {
    let dir = tempfile::tempdir().expect("a folder");
    let (_fs, sink, scope, _) = bound(dir.path());
    append(&sink, &scope, dir.path(), JournalKind::Edits, "a", 100).expect("appended");
    let path = dir.path().join(".signex/agent-edits.jsonl");
    let mut cut = std::fs::read(&path).expect("read");
    cut.truncate(cut.len() - 5);
    std::fs::write(&path, &cut).expect("cut");

    append(&sink, &scope, dir.path(), JournalKind::Edits, "b", 100).expect("appended");

    let text = std::fs::read_to_string(&path).expect("read");
    assert!(text.ends_with(&format!("\n{}\n", line("b"))), "{text}");
}

#[test]
fn a_journal_over_its_cap_keeps_its_newest_lines() {
    let dir = tempfile::tempdir().expect("a folder");
    let (_fs, sink, scope, _) = bound(dir.path());

    for n in 0..130 {
        append(
            &sink,
            &scope,
            dir.path(),
            JournalKind::Edits,
            &n.to_string(),
            100,
        )
        .expect("appended");
    }

    let text = std::fs::read_to_string(dir.path().join(".signex/agent-edits.jsonl")).expect("read");
    let lines: Vec<&str> = text.lines().collect();
    assert!(lines.len() <= 100, "{} lines", lines.len());
    assert_eq!(lines.last().copied(), Some(line("129").as_str()));
    assert_eq!(
        names_in(&dir.path().join(".signex")).len(),
        2,
        "no temporary file left"
    );
}

#[cfg(unix)]
#[test]
fn a_signex_folder_that_is_a_link_is_refused_and_its_target_untouched() {
    let dir = tempfile::tempdir().expect("a folder");
    let inside = dir.path().join("elsewhere");
    std::fs::create_dir(&inside).expect("a folder inside");
    std::os::unix::fs::symlink(&inside, dir.path().join(".signex")).expect("a link");
    let (_fs, sink, scope, _) = bound(dir.path());

    let refused = append(&sink, &scope, dir.path(), JournalKind::Edits, "a", 100);

    assert_eq!(
        refused,
        Err(NotAppended::Refused(Failure::RefusedReference)),
        "a link on the way to the journals is not one at their names"
    );
    assert!(names_in(&inside).is_empty());
}

#[cfg(unix)]
#[test]
fn a_journal_that_is_a_link_is_refused_and_its_target_untouched() {
    let dir = tempfile::tempdir().expect("a folder");
    std::fs::create_dir(dir.path().join(".signex")).expect("the folder");
    let target = dir.path().join("design.snxsch");
    std::fs::write(&target, "keep me\n").expect("a file");
    std::os::unix::fs::symlink(&target, dir.path().join(".signex/agent-edits.jsonl"))
        .expect("a link");
    let (_fs, sink, scope, _) = bound(dir.path());

    let refused = append(&sink, &scope, dir.path(), JournalKind::Edits, "a", 100);

    assert!(refused.is_err());
    assert_eq!(std::fs::read_to_string(&target).expect("read"), "keep me\n");
}

/// A journal name that is a second name of a file kept outside the project:
/// the cut-line check, the rotation and the append all refuse it, and the
/// outside file keeps its bytes.
#[test]
fn a_journal_with_a_second_name_outside_is_read_and_written_by_nothing() {
    let dir = tempfile::tempdir().expect("a folder");
    let outside = tempfile::tempdir().expect("another folder");
    let kept = outside.path().join("notes.txt");
    let body = format!("{}cut", "an outside line of some length\n".repeat(200));
    std::fs::write(&kept, &body).expect("a file");
    std::fs::create_dir(dir.path().join(".signex")).expect("the folder");
    let journal_name = dir.path().join(".signex/agent-edits.jsonl");
    std::fs::hard_link(&kept, &journal_name).expect("a second name");
    let (fs, sink, scope, _) = bound(dir.path());
    let key = crate::tests::key_in(dir.path(), &[".signex", "agent-edits.jsonl"]);
    let scoped = fs.for_write_or_unbound(&scope, &key).expect("in scope");

    let cut = crate::journal_sink::ends_mid_line(scoped.root(), scoped.path());
    let rotated = crate::journal_sink::rotate_landing(scoped.root(), scoped.path(), 10, None);
    let appended = append(&sink, &scope, dir.path(), JournalKind::Edits, "a", 10);

    assert_eq!(cut, Err(Failure::LinkAtName));
    assert_eq!(rotated, Err(Failure::LinkAtName));
    assert_eq!(appended, Err(NotAppended::Refused(Failure::LinkAtName)));
    assert_eq!(std::fs::read_to_string(&kept).expect("read"), body);
}

#[test]
fn an_append_tied_to_a_released_bind_is_refused_while_the_co_holder_still_binds() {
    let dir = tempfile::tempdir().expect("a folder");
    let (fs, sink, scope, closed) = bound(dir.path());
    let other = fs
        .bind(root_key(dir.path()))
        .expect("a second project binds it");
    assert!(fs.release(&root_key(dir.path()), closed));

    let refused = append(&sink, &scope, dir.path(), JournalKind::Edits, "a", 100);

    assert_eq!(
        refused,
        Err(NotAppended::Refused(Failure::RefusedReference))
    );
    assert!(names_in(dir.path()).is_empty(), "nothing was written");
    let live = scope_at(dir.path(), other).held_by(root_key(dir.path()), other);
    append(&sink, &live, dir.path(), JournalKind::Edits, "b", 100).expect("the co-holder");
}

#[test]
fn an_append_to_an_unbound_project_is_not_bound() {
    let dir = tempfile::tempdir().expect("a folder");
    let (fs, sink, scope, epoch) = bound(dir.path());
    assert!(fs.release(&root_key(dir.path()), epoch));

    let refused = append(&sink, &scope, dir.path(), JournalKind::Access, "a", 100);

    assert_eq!(refused, Err(NotAppended::Refused(Failure::NotBound)));
    assert!(names_in(dir.path()).is_empty());
}

/// A rotation refused after the line landed (the `.signex` folder takes no
/// new file, so no temporary file for the rotation) leaves the line
/// written: the outcome is `Appended`, carrying the rotation's failure.
#[cfg(unix)]
#[test]
fn a_rotation_that_fails_after_the_append_leaves_the_line_written() {
    use std::os::unix::fs::PermissionsExt as _;
    let dir = tempfile::tempdir().expect("a folder");
    let (_fs, sink, scope, _) = bound(dir.path());
    for n in 0..20 {
        append(
            &sink,
            &scope,
            dir.path(),
            JournalKind::Edits,
            &n.to_string(),
            100,
        )
        .expect("appended");
    }
    let folder = dir.path().join(".signex");
    let mode = |bits| std::fs::Permissions::from_mode(bits);
    std::fs::set_permissions(&folder, mode(0o555)).expect("read-only folder");
    if std::fs::File::create(folder.join("probe")).is_ok() {
        // shortcut: a user every permission is granted to (root) cannot
        // see the refusal; the test passes vacuously there.
        std::fs::set_permissions(&folder, mode(0o755)).expect("writable again");
        return;
    }

    let answered = append(&sink, &scope, dir.path(), JournalKind::Edits, "new", 10);

    std::fs::set_permissions(&folder, mode(0o755)).expect("writable again");
    let Ok(Appended {
        rotation: Some(failure),
        ..
    }) = answered
    else {
        panic!("the line is written and the rotation failed: {answered:?}");
    };
    assert!(
        matches!(failure, Failure::PermissionNeeded(_)),
        "{failure:?}"
    );
    let text = std::fs::read_to_string(folder.join("agent-edits.jsonl")).expect("read");
    assert!(text.ends_with(&format!("{}\n", line("new"))), "{text}");
}

/// The line's own write: a failure before any byte is a refusal, a failure
/// once bytes may have landed is unconfirmed, never a refusal.
#[test]
fn a_write_that_began_is_unconfirmed_and_one_refused_before_is_refused() {
    use signex_io_platform_fs::ConfineError;
    let began = crate::journal_sink::line_written(Err(ConfineError::WriteUnconfirmed(
        std::io::Error::other("disk gone"),
    )));
    let refused = crate::journal_sink::line_written(Err(ConfineError::Link));

    assert!(
        matches!(&began, Err(NotAppended::Unconfirmed(Failure::Io(why))) if why.contains("disk gone")),
        "{began:?}"
    );
    assert_eq!(refused, Err(NotAppended::Refused(Failure::LinkAtName)));
    assert_eq!(crate::journal_sink::line_written(Ok(())), Ok(()));
}

/// The port takes one line only: a line break inside it would forge a
/// second entry, and a line over the cap is refused, before anything is
/// made.
#[test]
fn a_line_with_a_break_or_over_the_cap_is_refused_and_nothing_is_made() {
    let dir = tempfile::tempdir().expect("a folder");
    let (_fs, sink, scope, _) = bound(dir.path());
    let broken = format!("{}\n{}", line("a"), line("forged"));
    let carriage = format!("{}\r{}", line("a"), line("forged"));
    let long = "x".repeat(signex_io::JOURNAL_MAX_LINE_BYTES);

    for raw in [broken, carriage, long] {
        let refused = append_raw(&sink, &scope, dir.path(), JournalKind::Edits, raw, 100);
        assert!(
            matches!(refused, Err(NotAppended::Refused(Failure::Io(_)))),
            "{refused:?}"
        );
    }

    assert!(names_in(dir.path()).is_empty(), "nothing was made");
    let longest = "x".repeat(signex_io::JOURNAL_MAX_LINE_BYTES - 1);
    append_raw(&sink, &scope, dir.path(), JournalKind::Edits, longest, 100)
        .expect("a line at the cap with its newline");
}

/// A reader holding the journal open (the agent log, the viewer) does not
/// stop the rotation that replaces it.
#[test]
fn a_reader_holding_the_journal_open_does_not_stop_its_rotation() {
    let dir = tempfile::tempdir().expect("a folder");
    let (_fs, sink, scope, _) = bound(dir.path());
    for n in 0..20 {
        append(
            &sink,
            &scope,
            dir.path(),
            JournalKind::Edits,
            &n.to_string(),
            100,
        )
        .expect("appended");
    }
    let journal = dir.path().join(".signex/agent-edits.jsonl");
    let reader = std::fs::File::open(&journal).expect("a reader");

    let answered = append(&sink, &scope, dir.path(), JournalKind::Edits, "new", 10);

    drop(reader);
    assert_eq!(
        answered,
        Ok(Appended {
            rotation: None,
            cleanup: None
        })
    );
    let text = std::fs::read_to_string(&journal).expect("read");
    assert!(text.lines().count() <= 10, "{text}");
    assert!(text.ends_with(&format!("{}\n", line("new"))), "{text}");
}

/// Another process's hold on the journals' lock, taken through a handle of
/// its own: the `.signex` folder made by a first append.
fn lock_held_elsewhere(dir: &Path) -> std::fs::File {
    let lock = std::fs::OpenOptions::new()
        .write(true)
        .open(dir.join(".signex/agent-journal.lock"))
        .expect("the lock file");
    lock.lock().expect("locked");
    lock
}

/// [`append_until`] on a thread of its own: its answer, or `None` when it
/// had none within five seconds (a wait with no end).
fn append_on_thread(
    sink: &NativeJournalSink,
    scope: &EffectScope,
    dir: &Path,
    text: &str,
    cutoff: AppendCutoff,
) -> Option<JournalOutcome> {
    let (sink, scope, dir, raw) = (sink.clone(), scope.clone(), dir.to_path_buf(), line(text));
    let (answer, answered) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let outcome = append_until(&sink, &scope, &dir, JournalKind::Edits, raw, 100, cutoff);
        answer.send(outcome).ok();
    });
    answered
        .recv_timeout(std::time::Duration::from_secs(5))
        .ok()
}

/// #4223: a lock another process holds past the cutoff refuses the line
/// once the cutoff comes; nothing is written, then or later.
#[test]
fn a_lock_held_past_the_cutoff_refuses_the_line_and_writes_nothing() {
    let dir = tempfile::tempdir().expect("a folder");
    let (_fs, sink, scope, _) = bound(dir.path());
    append(&sink, &scope, dir.path(), JournalKind::Edits, "before", 100).expect("appended");
    let held = lock_held_elsewhere(dir.path());
    let cutoff = AppendCutoff::default();
    cutoff.cut_at(std::time::Instant::now() + std::time::Duration::from_millis(100));

    let answered = append_on_thread(&sink, &scope, dir.path(), "late", cutoff);

    drop(held);
    assert_eq!(
        answered,
        Some(Err(NotAppended::Refused(Failure::TimedOut))),
        "the wait for the lock ends at the cutoff"
    );
    let text = std::fs::read_to_string(dir.path().join(".signex/agent-edits.jsonl")).unwrap();
    assert!(!text.contains("late"), "{text}");
}

/// A lock held only briefly: the line waits for it and is written.
#[test]
fn a_lock_held_briefly_lets_the_line_be_written_once_it_is_free() {
    let dir = tempfile::tempdir().expect("a folder");
    let (_fs, sink, scope, _) = bound(dir.path());
    append(&sink, &scope, dir.path(), JournalKind::Edits, "before", 100).expect("appended");
    let held = lock_held_elsewhere(dir.path());
    let cutoff = AppendCutoff::default();
    cutoff.cut_at(std::time::Instant::now() + std::time::Duration::from_secs(30));
    let released = std::thread::spawn(move || {
        std::thread::sleep(std::time::Duration::from_millis(100));
        drop(held);
    });

    let answered = append_on_thread(&sink, &scope, dir.path(), "after", cutoff);

    released.join().expect("released");
    assert_eq!(
        answered,
        Some(Ok(Appended {
            rotation: None,
            cleanup: None
        }))
    );
    let text = std::fs::read_to_string(dir.path().join(".signex/agent-edits.jsonl")).unwrap();
    assert!(text.ends_with(&format!("{}\n", line("after"))), "{text}");
}

/// A cutoff already come refuses the line even with the lock free: a
/// caller that stopped waiting never sees it written afterwards.
#[test]
fn an_append_after_its_cutoff_writes_nothing() {
    let dir = tempfile::tempdir().expect("a folder");
    let (_fs, sink, scope, _) = bound(dir.path());
    let cutoff = AppendCutoff::default();
    cutoff.cut_at(std::time::Instant::now());

    let answered = append_until(
        &sink,
        &scope,
        dir.path(),
        JournalKind::Edits,
        line("late"),
        100,
        cutoff,
    );

    assert_eq!(answered, Err(NotAppended::Refused(Failure::TimedOut)));
    let journal = dir.path().join(".signex/agent-edits.jsonl");
    assert!(!journal.exists() || !std::fs::read_to_string(&journal).unwrap().contains("late"));
}
