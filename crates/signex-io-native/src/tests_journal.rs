//! `NativeJournalSink`: an append lands in one of the three journals under
//! the project's `.signex` folder and nowhere else, follows no link, ends a
//! cut last line first, rotates to its cap, and is refused once the bind
//! its scope is tied to is released (IO grant series S4).

use std::path::Path;
use std::sync::{Arc, Mutex};

use signex_io::{
    BindEpoch, EffectScope, Failure, JournalAppend, JournalKind, JournalOutcome, JournalSink, Reply,
};

use crate::tests::{root_key, scope_at};
use crate::{NativeJournalSink, ScopedFs};

/// A sink over `dir`, bound once, and a scope tied to that bind.
fn bound(dir: &Path) -> (Arc<ScopedFs>, NativeJournalSink, EffectScope, BindEpoch) {
    let fs = Arc::new(ScopedFs::default());
    let epoch = fs.bind(root_key(dir)).expect("bound");
    let scope = scope_at(dir, epoch).held_by(root_key(dir), epoch);
    (Arc::clone(&fs), NativeJournalSink::new(fs), scope, epoch)
}

fn line(text: &str) -> String {
    format!(
        "{{\"v\":1,\"text\":\"{text}\",\"pad\":\"{}\"}}",
        "x".repeat(64)
    )
}

fn append(
    sink: &NativeJournalSink,
    scope: &EffectScope,
    dir: &Path,
    kind: JournalKind,
    text: &str,
    max_lines: u32,
) -> JournalOutcome {
    let answer = Arc::new(Mutex::new(None));
    let kept = Arc::clone(&answer);
    let request = JournalAppend {
        project: root_key(dir),
        kind,
        line: line(text),
        max_lines,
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

    assert_eq!(refused, Err(Failure::RefusedReference));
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

    assert_eq!(refused, Err(Failure::LinkAtName));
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
    let rotated = crate::journal_sink::rotate_if_over(scoped.root(), scoped.path(), 10);
    let appended = append(&sink, &scope, dir.path(), JournalKind::Edits, "a", 10);

    assert_eq!(cut, Err(Failure::LinkAtName));
    assert_eq!(rotated, Err(Failure::LinkAtName));
    assert_eq!(appended, Err(Failure::LinkAtName));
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

    assert_eq!(refused, Err(Failure::RefusedReference));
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

    assert_eq!(refused, Err(Failure::NotBound));
    assert!(names_in(dir.path()).is_empty());
}
