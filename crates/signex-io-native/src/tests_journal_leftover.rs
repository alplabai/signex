//! #4173: the temporary file a crash left when it stopped a rotation is
//! removed only with the three proofs (`journal_leftover`): the rotation's
//! record in the lock file, the file at exactly its marked name, and bytes
//! the journal holds from the recorded offset. A file a person made at a
//! matching name, a link there, or one that holds other bytes stays; a
//! removal that fails is said once and never stops the append.

use std::fs::{File, OpenOptions};
use std::path::{Path, PathBuf};

use signex_io::{Appended, JournalKind};

use crate::journal_leftover::{Record, read_record, write_record};
use crate::tests_journal::{append, bound};

const MARK: &str = "4173aaaabbbbccccddddeeeeffff0000";

fn signex(dir: &Path) -> PathBuf {
    dir.join(".signex")
}

fn journal(dir: &Path) -> PathBuf {
    signex(dir).join("agent-edits.jsonl")
}

fn marked(dir: &Path) -> PathBuf {
    signex(dir).join(format!("agent-edits.jsonl.{MARK}.tmp"))
}

fn lock(dir: &Path) -> File {
    OpenOptions::new()
        .read(true)
        .write(true)
        .open(signex(dir).join("agent-journal.lock"))
        .expect("the lock file")
}

/// A project whose edit journal holds five lines, and the offset of its
/// second line: where an interrupted rotation's temporary file would start.
fn five_lines(dir: &Path) -> (crate::NativeJournalSink, signex_io::EffectScope, u64) {
    let (_fs, sink, scope, _) = bound(dir);
    for n in 0..5 {
        append(&sink, &scope, dir, JournalKind::Edits, &n.to_string(), 100).expect("appended");
    }
    let bytes = std::fs::read(journal(dir)).expect("the journal");
    let second = bytes
        .iter()
        .position(|byte| *byte == b'\n')
        .expect("a line")
        + 1;
    (sink, scope, second as u64)
}

/// The journal's bytes from `start`, cut `short` bytes before their end (a
/// crash in the middle of the copy).
fn journal_run(dir: &Path, start: u64, short: usize) -> Vec<u8> {
    let bytes = std::fs::read(journal(dir)).expect("the journal");
    bytes[start as usize..bytes.len() - short].to_vec()
}

fn record(start: u64) -> Record {
    Record {
        mark: MARK.to_string(),
        start,
    }
}

fn next_line(
    sink: &crate::NativeJournalSink,
    scope: &signex_io::EffectScope,
    dir: &Path,
) -> Appended {
    append(sink, scope, dir, JournalKind::Edits, "next", 100).expect("the line is written")
}

#[test]
fn a_leftover_of_ours_is_removed_and_its_record_cleared() {
    let dir = tempfile::tempdir().expect("a folder");
    let (sink, scope, start) = five_lines(dir.path());
    std::fs::write(marked(dir.path()), journal_run(dir.path(), start, 7)).expect("a leftover");
    write_record(&lock(dir.path()), JournalKind::Edits, Some(&record(start))).expect("recorded");

    let appended = next_line(&sink, &scope, dir.path());

    assert_eq!(appended.cleanup, None);
    assert!(!marked(dir.path()).exists(), "the leftover is removed");
    let left = read_record(&lock(dir.path()), JournalKind::Edits).expect("read");
    assert_eq!(left, None, "the record is cleared");
    let text = std::fs::read_to_string(journal(dir.path())).expect("the journal");
    assert_eq!(text.lines().count(), 6, "the line is appended");
}

/// A file a person made at a name of the same shape is never removed: not
/// one with a process id and counter, not one with a mark no record names.
#[test]
fn a_file_with_a_matching_name_and_no_record_stays() {
    let dir = tempfile::tempdir().expect("a folder");
    let (sink, scope, start) = five_lines(dir.path());
    let run = journal_run(dir.path(), start, 0);
    let pid_style = signex(dir.path()).join("agent-edits.jsonl.4173-0.tmp");
    std::fs::write(&pid_style, &run).expect("a user file");
    std::fs::write(marked(dir.path()), &run).expect("a user file");

    let appended = next_line(&sink, &scope, dir.path());

    assert_eq!(appended.cleanup, None);
    assert_eq!(std::fs::read(&pid_style).expect("kept"), run);
    assert_eq!(std::fs::read(marked(dir.path())).expect("kept"), run);
}

/// The record's name with other bytes than the journal's is not ours to
/// remove: it stays, and the record is cleared, so it is not tried again.
#[test]
fn a_file_at_the_recorded_name_with_other_bytes_stays() {
    let dir = tempfile::tempdir().expect("a folder");
    let (sink, scope, start) = five_lines(dir.path());
    let other = b"{\"v\":1,\"text\":\"a person's own line\"}\n".to_vec();
    std::fs::write(marked(dir.path()), &other).expect("a user file");
    write_record(&lock(dir.path()), JournalKind::Edits, Some(&record(start))).expect("recorded");

    let appended = next_line(&sink, &scope, dir.path());

    assert_eq!(appended.cleanup, None);
    assert_eq!(std::fs::read(marked(dir.path())).expect("kept"), other);
    let left = read_record(&lock(dir.path()), JournalKind::Edits).expect("read");
    assert_eq!(left, None);
}

/// A recorded offset that is not a line's start proves nothing: the file
/// stays.
#[test]
fn bytes_from_the_middle_of_a_line_stay() {
    let dir = tempfile::tempdir().expect("a folder");
    let (sink, scope, start) = five_lines(dir.path());
    let inside = start + 3;
    std::fs::write(marked(dir.path()), journal_run(dir.path(), inside, 0)).expect("a file");
    write_record(&lock(dir.path()), JournalKind::Edits, Some(&record(inside))).expect("recorded");

    let _ = next_line(&sink, &scope, dir.path());

    assert!(marked(dir.path()).exists());
}

/// A finished rotation leaves no temporary file and no record.
#[test]
fn a_finished_rotation_leaves_no_record_and_no_temporary_file() {
    let dir = tempfile::tempdir().expect("a folder");
    let (_fs, sink, scope, _) = bound(dir.path());
    for n in 0..30 {
        let appended = append(
            &sink,
            &scope,
            dir.path(),
            JournalKind::Edits,
            &n.to_string(),
            10,
        )
        .expect("appended");
        assert_eq!(appended.rotation, None, "line {n}");
    }
    let left = read_record(&lock(dir.path()), JournalKind::Edits).expect("read");
    assert_eq!(left, None);
    let temps: Vec<_> = std::fs::read_dir(signex(dir.path()))
        .expect("the folder")
        .filter_map(Result::ok)
        .filter(|entry| entry.file_name().to_string_lossy().ends_with(".tmp"))
        .collect();
    assert!(temps.is_empty(), "{temps:?}");
}

/// A link at the recorded name, to a file holding the journal's bytes, is
/// never removed, nor is the file it points at.
#[cfg(unix)]
#[test]
fn a_link_at_the_recorded_name_stays_and_so_does_its_target() {
    let dir = tempfile::tempdir().expect("a folder");
    let (sink, scope, start) = five_lines(dir.path());
    let run = journal_run(dir.path(), start, 0);
    let target = dir.path().join("copy.jsonl");
    std::fs::write(&target, &run).expect("a journal-shaped file");
    std::os::unix::fs::symlink(&target, marked(dir.path())).expect("a link");
    write_record(&lock(dir.path()), JournalKind::Edits, Some(&record(start))).expect("recorded");

    let appended = next_line(&sink, &scope, dir.path());

    assert_eq!(appended.cleanup, None);
    let link = std::fs::symlink_metadata(marked(dir.path())).expect("the link stays");
    assert!(link.file_type().is_symlink());
    assert_eq!(std::fs::read(&target).expect("the target stays"), run);
}

/// A proven leftover the system will not let go of is said once in the
/// append's answer; the line is written all the same, and the next append
/// says nothing.
#[cfg(unix)]
#[test]
fn a_failed_removal_is_said_once_and_never_stops_the_append() {
    use std::os::unix::fs::PermissionsExt as _;
    let dir = tempfile::tempdir().expect("a folder");
    let (sink, scope, start) = five_lines(dir.path());
    std::fs::write(marked(dir.path()), journal_run(dir.path(), start, 0)).expect("a leftover");
    write_record(&lock(dir.path()), JournalKind::Edits, Some(&record(start))).expect("recorded");
    let folder = signex(dir.path());
    let mode = |bits| std::fs::Permissions::from_mode(bits);
    std::fs::set_permissions(&folder, mode(0o555)).expect("read-only folder");
    if File::create(folder.join("probe")).is_ok() {
        // shortcut: a user every permission is granted to (root) cannot
        // see the refusal; the test passes vacuously there.
        std::fs::set_permissions(&folder, mode(0o755)).expect("writable again");
        return;
    }

    let first = next_line(&sink, &scope, dir.path());
    let second = next_line(&sink, &scope, dir.path());

    std::fs::set_permissions(&folder, mode(0o755)).expect("writable again");
    assert!(first.cleanup.is_some(), "{first:?}");
    assert_eq!(second.cleanup, None, "said once");
    assert!(marked(dir.path()).exists(), "the file stays");
    let text = std::fs::read_to_string(journal(dir.path())).expect("the journal");
    assert_eq!(text.lines().count(), 7, "both lines are appended");
}

/// A candidate longer than the journal's run from the recorded offset holds
/// bytes the journal does not: it stays.
#[test]
fn a_candidate_longer_than_the_journals_run_stays() {
    let dir = tempfile::tempdir().expect("a folder");
    let (sink, scope, start) = five_lines(dir.path());
    let mut longer = journal_run(dir.path(), start, 0);
    longer.extend_from_slice(b"{\"v\":1,\"text\":\"one line more\"}\n");
    std::fs::write(marked(dir.path()), &longer).expect("a file");
    write_record(&lock(dir.path()), JournalKind::Edits, Some(&record(start))).expect("recorded");

    let appended = next_line(&sink, &scope, dir.path());

    assert_eq!(appended.cleanup, None);
    assert_eq!(std::fs::read(marked(dir.path())).expect("kept"), longer);
}

/// A FIFO at the recorded name is never opened as a file, read or removed.
#[cfg(unix)]
#[test]
fn a_fifo_at_the_recorded_name_stays() {
    use std::os::unix::ffi::OsStrExt as _;
    let dir = tempfile::tempdir().expect("a folder");
    let (sink, scope, start) = five_lines(dir.path());
    let fifo = std::ffi::CString::new(marked(dir.path()).as_os_str().as_bytes()).expect("a path");
    // SAFETY: `fifo` is a valid C string.
    assert_eq!(unsafe { libc::mkfifo(fifo.as_ptr(), 0o600) }, 0, "a FIFO");
    write_record(&lock(dir.path()), JournalKind::Edits, Some(&record(start))).expect("recorded");

    let appended = next_line(&sink, &scope, dir.path());

    assert_eq!(appended.cleanup, None);
    let kept = std::fs::symlink_metadata(marked(dir.path())).expect("the FIFO stays");
    assert!(std::os::unix::fs::FileTypeExt::is_fifo(&kept.file_type()));
}

/// A rotation stopped after its temporary file is written (as a crash
/// would stop it; here its source fails once the bytes are in, and the
/// file is kept by a second name): the record written before the write
/// names that file, with the offset it starts at, and once the record is
/// back as the crash would have left it, the next append removes the file.
#[cfg(unix)]
#[test]
fn a_rotation_stopped_after_its_temporary_file_leaves_a_record_naming_it() {
    let dir = tempfile::tempdir().expect("a folder");
    let (fs, sink, scope, _) = bound(dir.path());
    for n in 0..5 {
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
    let bytes = std::fs::read(journal(dir.path())).expect("the journal");
    let start = bytes
        .iter()
        .position(|byte| *byte == b'\n')
        .expect("a line") as u64
        + 1;
    let key = crate::tests::key_in(dir.path(), &[".signex", "agent-edits.jsonl"]);
    let scoped = fs.for_write_or_unbound(&scope, &key).expect("in scope");
    let held = lock(dir.path());
    let mut source = Interrupted {
        bytes: bytes[start as usize..].to_vec(),
        at: 0,
        journal: journal(dir.path()),
        kept: signex(dir.path()).join("kept"),
        seen: None,
    };

    let landed = crate::journal_sink::land_rotation(
        scoped.root(),
        scoped.path(),
        &mut source,
        start,
        Some((&held, JournalKind::Edits)),
    );

    assert!(landed.is_err(), "the rotation was stopped");
    let seen = source
        .seen
        .clone()
        .expect("the record was there during the write");
    assert_eq!(seen.start, start, "the record names the offset");
    let leftover =
        crate::journal_leftover::leftover_path(&journal(dir.path()), &seen.mark).expect("a name");
    std::fs::rename(&source.kept, &leftover).expect("the file back at its name");
    assert_eq!(
        std::fs::read(&leftover).expect("the leftover"),
        source.bytes
    );
    assert_eq!(read_record(&held, JournalKind::Edits).expect("read"), None);
    write_record(&held, JournalKind::Edits, Some(&seen)).expect("as the crash left it");
    drop(held);

    let appended = next_line(&sink, &scope, dir.path());

    assert_eq!(appended.cleanup, None);
    assert!(!leftover.exists(), "the leftover is removed");
}

/// The source of a rotation that a crash stops once its bytes are in: at
/// their end it reads the record from the lock file, keeps the temporary
/// file it names by a second name, and fails.
#[cfg(unix)]
struct Interrupted {
    bytes: Vec<u8>,
    at: usize,
    journal: PathBuf,
    kept: PathBuf,
    seen: Option<Record>,
}

#[cfg(unix)]
impl std::io::Read for Interrupted {
    fn read(&mut self, buffer: &mut [u8]) -> std::io::Result<usize> {
        if self.at < self.bytes.len() {
            let n = buffer.len().min(self.bytes.len() - self.at);
            buffer[..n].copy_from_slice(&self.bytes[self.at..self.at + n]);
            self.at += n;
            return Ok(n);
        }
        let dir = self
            .journal
            .parent()
            .and_then(Path::parent)
            .expect("the project");
        let record = read_record(&lock(dir), JournalKind::Edits)?.expect("recorded first");
        let temp =
            crate::journal_leftover::leftover_path(&self.journal, &record.mark).expect("a name");
        std::fs::hard_link(&temp, &self.kept)?;
        self.seen = Some(record);
        Err(std::io::Error::other("stopped as a crash would stop it"))
    }
}
