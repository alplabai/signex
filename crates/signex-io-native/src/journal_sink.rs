//! `NativeJournalSink`: the `JournalSink` port on the local file system,
//! through the shared [`ScopedFs`] (IO grant series S4). One append, under
//! the scope's confine and its bind: the `.signex` folder made beneath the
//! held root when it is missing and refused when it is a link; the shared
//! lock taken on its sibling lock file; a cut last line ended first, so the
//! new line never fuses with it; the line appended in one write; and the
//! journal rotated to its cap while the lock is held, by a temporary file
//! renamed over it. Every file is reached through `signex-io-platform-fs`,
//! which follows no link at a name and refuses a hard-linked file. See
//! `docs/AGENT_JOURNALS.md`, "Append".

use std::fs::{File, TryLockError};
use std::io::{self, Read as _, Seek as _, SeekFrom};
use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, Instant};

use signex_io::{
    AppendCutoff, Appended, EffectScope, Failure, JOURNAL_FOLDER, JOURNAL_LOCK_FILE,
    JOURNAL_MAX_LINE_BYTES, JOURNAL_MIN_LINE_BYTES, JournalAppend, JournalKind, JournalOutcome,
    JournalSink, NotAppended, Reply,
};
use signex_io_platform_fs::{ConfineError, Landing, Links, PlaceKind, Root, Unwritten, Written};

use crate::ScopedFs;
use crate::journal_leftover::{
    Record, SaidLeftovers, fresh_mark, remove_own_rotation_leftover, write_record,
};
use crate::scoped_fs::failure_of;

/// How much is read at a time while counting or skipping lines.
const CHUNK: usize = 64 * 1024;

/// How often a held journal lock is tried again.
const LOCK_POLL: Duration = Duration::from_millis(20);

/// The native journal sink: the journals under the roots of `fs`.
#[derive(Debug, Clone)]
pub struct NativeJournalSink {
    fs: Arc<ScopedFs>,
    /// Rotation leftovers whose failed removal was already said (#4173).
    said_leftovers: Arc<SaidLeftovers>,
}

impl NativeJournalSink {
    pub fn new(fs: Arc<ScopedFs>) -> Self {
        Self {
            fs,
            said_leftovers: Arc::default(),
        }
    }

    /// Every step before the line's own write refuses (`NotAppended::Refused`);
    /// a write that began and did not finish is `Unconfirmed`; a rotation
    /// that fails after the line landed leaves it `Appended`, saying why.
    fn append_now(&self, scope: &EffectScope, append: &JournalAppend) -> JournalOutcome {
        require_one_line(&append.line).map_err(NotAppended::Refused)?;
        let key = append
            .project
            .join(JOURNAL_FOLDER)
            .and_then(|folder| folder.join(append.kind.file_name()))
            .map_err(|_| NotAppended::Refused(Failure::UnsupportedKey))?;
        let scoped = self
            .fs
            .for_write_or_unbound(scope, &key)
            .map_err(NotAppended::Refused)?;
        let root = scoped.root();
        let journal = scoped.path();
        let (lock, bytes) =
            prepare(root, journal, &append.line, &append.cutoff).map_err(NotAppended::Refused)?;
        // The caller may have stopped waiting while the lock was taken.
        if append.cutoff.has_passed(Instant::now()) {
            return Err(NotAppended::Refused(Failure::TimedOut));
        }
        line_written(append_racing(root, journal, &bytes))?;
        // After the line: a failed cleanup never stops an append (#4173).
        let said = &self.said_leftovers;
        let cleanup = remove_own_rotation_leftover(root, &lock, journal, append.kind, said).err();
        let marked = Some((&lock, append.kind));
        let rotation = rotate_landing(root, journal, append.max_lines, marked).err();
        drop(lock);
        Ok(Appended { rotation, cleanup })
    }
}

/// One line, within [`JOURNAL_MAX_LINE_BYTES`] with its newline: a line
/// break inside it would forge a second entry.
pub(crate) fn require_one_line(line: &str) -> Result<(), Failure> {
    if line.contains(['\n', '\r']) {
        return Err(Failure::Io("the line holds a line break".into()));
    }
    if line.len() >= JOURNAL_MAX_LINE_BYTES {
        return Err(Failure::Io(format!(
            "the line is longer than {} bytes with its newline",
            JOURNAL_MAX_LINE_BYTES
        )));
    }
    Ok(())
}

/// The line's own write: refused while nothing was written, unconfirmed
/// once its bytes may have landed.
pub(crate) fn line_written(written: Result<(), ConfineError>) -> Result<(), NotAppended> {
    match written {
        Ok(()) => Ok(()),
        Err(ConfineError::WriteUnconfirmed(cause)) => {
            Err(NotAppended::Unconfirmed(Failure::Io(cause.to_string())))
        }
        Err(error) => Err(NotAppended::Refused(journal_failure(error))),
    }
}

/// Everything before the line's own write: the `.signex` folder, the shared
/// lock taken (returned, held until the append and its rotation are done),
/// and the bytes to write, a newline first when a crash cut the last line.
fn prepare(
    root: &Root,
    journal: &Path,
    line: &str,
    cutoff: &AppendCutoff,
) -> Result<(File, Vec<u8>), Failure> {
    let folder = journal.parent().ok_or(Failure::UnsupportedKey)?;
    make_folder(root, folder)?;
    let lock_path = folder.join(JOURNAL_LOCK_FILE);
    let lock = racing(|| root.open_lock(&lock_path)).map_err(journal_failure)?;
    wait_for_lock(&lock, cutoff)?;
    let mut bytes = Vec::with_capacity(line.len() + 2);
    if ends_mid_line(root, journal)? {
        bytes.push(b'\n');
    }
    bytes.extend_from_slice(line.as_bytes());
    bytes.push(b'\n');
    Ok((lock, bytes))
}

/// Take the journals' lock, waiting while another holder has it, until
/// `cutoff` comes: then `Failure::TimedOut`, nothing written.
fn wait_for_lock(lock: &File, cutoff: &AppendCutoff) -> Result<(), Failure> {
    loop {
        match lock.try_lock() {
            Ok(()) => return Ok(()),
            Err(TryLockError::WouldBlock) if cutoff.has_passed(Instant::now()) => {
                return Err(Failure::TimedOut);
            }
            Err(TryLockError::WouldBlock) => std::thread::sleep(LOCK_POLL),
            Err(TryLockError::Error(error)) => {
                return Err(Failure::Io(format!("cannot lock the journals: {error}")));
            }
        }
    }
}

impl JournalSink for NativeJournalSink {
    fn append(&self, scope: &EffectScope, append: JournalAppend, reply: Reply<JournalOutcome>) {
        reply.send(self.append_now(scope, &append));
    }
}

/// The `.signex` folder, made when it is missing. A link there, or anything
/// but a folder, is refused: the journals are never written through one. A
/// link on the way to the journals is a refused reference, not a link at
/// the journal's or the lock's name.
fn make_folder(root: &Root, folder: &Path) -> Result<(), Failure> {
    let probed = root.probe(folder).map_err(failure_of)?;
    if probed.link {
        return Err(Failure::RefusedReference);
    }
    match probed.kind {
        PlaceKind::Folder => Ok(()),
        PlaceKind::Nothing => match root.create_folders(folder) {
            // Another append made it meanwhile: checked again, as found.
            Err(ConfineError::AlreadyExists) => require_folder(root, folder),
            made => made.map_err(failure_of),
        },
        PlaceKind::File | PlaceKind::Other => Err(not_a_folder(folder)),
    }
}

/// The `.signex` folder that is there now, refused when it is a link or
/// not a folder.
fn require_folder(root: &Root, folder: &Path) -> Result<(), Failure> {
    let probed = root.probe(folder).map_err(failure_of)?;
    match (probed.link, probed.kind) {
        (true, _) => Err(Failure::RefusedReference),
        (false, PlaceKind::Folder) => Ok(()),
        _ => Err(not_a_folder(folder)),
    }
}

pub(crate) fn not_a_folder(folder: &Path) -> Failure {
    Failure::Io(format!("{} is not a folder", folder.display()))
}

/// Append `bytes` to `path`, racing another append that creates it.
fn append_racing(root: &Root, path: &Path, bytes: &[u8]) -> Result<(), ConfineError> {
    racing(|| root.append(path, bytes))
}

/// `open` once more when it answered `AlreadyExists`: a new file is created
/// exclusively, so another append that made it first answers that, and then
/// it is there.
fn racing<T>(open: impl Fn() -> Result<T, ConfineError>) -> Result<T, ConfineError> {
    match open() {
        Err(ConfineError::AlreadyExists) => open(),
        opened => opened,
    }
}

/// A failure at the journal's or the lock's own name: a link there, or a
/// file with a second name, is said as such, not as a reference out of the
/// confine.
pub(crate) fn journal_failure(error: ConfineError) -> Failure {
    match error {
        ConfineError::Link => Failure::LinkAtName,
        other => failure_of(other),
    }
}

/// Does the journal end without a newline (a crash cut its last line)?
pub(crate) fn ends_mid_line(root: &Root, journal: &Path) -> Result<bool, Failure> {
    let mut file = match root.open_read_own(journal) {
        Ok(file) => file,
        Err(ConfineError::NotFound) => return Ok(false),
        Err(error) => return Err(journal_failure(error)),
    };
    let io = |error: io::Error| Failure::Io(format!("cannot read the journal: {error}"));
    if file.metadata().map_err(io)?.len() == 0 {
        return Ok(false);
    }
    file.seek(SeekFrom::End(-1)).map_err(io)?;
    let mut last = [0_u8; 1];
    file.read_exact(&mut last).map_err(io)?;
    Ok(last[0] != b'\n')
}

/// The number of lines a rotation leaves: 90 % of `max_lines`, at least one.
pub const fn lines_kept_after_rotation(max_lines: u64) -> u64 {
    let kept = max_lines / 10 * 9;
    if kept == 0 { 1 } else { kept }
}

/// Keep the journal to its cap: when it holds more than `max_lines` lines,
/// the newest ones are streamed into a temporary file renamed over it, so a
/// reader sees the old file or the new one, never half, and memory stays
/// constant however large the journal is. It rotates down to 90 % of the
/// cap, so the very next append does not rotate again. Lines of a newer
/// version are kept as the bytes they are. With `marked` (the held lock and
/// the journal's kind), through a temporary file of a fresh mark recorded in
/// the lock file first, so a crash's leftover can be proven ours (#4173).
pub(crate) fn rotate_landing(
    root: &Root,
    journal: &Path,
    max_lines: u32,
    marked: Option<(&File, JournalKind)>,
) -> Result<(), Failure> {
    let cap = u64::from(max_lines);
    let mut file = match root.open_read_own(journal) {
        Ok(file) => file,
        Err(ConfineError::NotFound) => return Ok(()),
        Err(error) => return Err(journal_failure(error)),
    };
    let io = |error: io::Error| Failure::Io(format!("cannot rotate the journal: {error}"));
    let size = file.metadata().map_err(io)?.len();
    // A file this short cannot hold more lines than the cap: not read.
    if size / (JOURNAL_MIN_LINE_BYTES as u64) <= cap {
        return Ok(());
    }
    let total = count_lines(&mut file).map_err(io)?;
    if total <= cap {
        return Ok(());
    }
    let skip = total - lines_kept_after_rotation(cap);
    file.seek(SeekFrom::Start(0)).map_err(io)?;
    let start = offset_after_lines(&mut file, skip).map_err(io)?;
    file.seek(SeekFrom::Start(start)).map_err(io)?;
    match land_rotation(root, journal, &mut file, start, marked) {
        Ok(written) => {
            for note in &written.notes {
                tracing::warn!(journal = %journal.display(), "after the rotation: {note}");
            }
            for warning in &written.warnings {
                tracing::warn!(journal = %journal.display(), "{warning}");
            }
            Ok(())
        }
        Err(unwritten) => {
            for note in &unwritten.notes {
                tracing::warn!(journal = %journal.display(), "cleanup after a refused rotation: {note}");
            }
            Err(journal_failure(unwritten.cause))
        }
    }
}

/// Land the rotation's bytes, `source` from the journal offset `start`, over
/// `journal`. With `marked` and a fresh mark, the record of the rotation is
/// written to the lock file first and set back to none once the write
/// returned, landed or not; a record that cannot be written leaves the
/// rotation unmarked, as before #4173 (its leftover then stays).
pub(crate) fn land_rotation(
    root: &Root,
    journal: &Path,
    source: &mut dyn io::Read,
    start: u64,
    marked: Option<(&File, JournalKind)>,
) -> Result<Written, Unwritten> {
    let recorded = marked.zip(fresh_mark()).and_then(|((lock, kind), mark)| {
        let record = Record { mark, start };
        match write_record(lock, kind, Some(&record)) {
            Ok(()) => Some((lock, kind, record.mark)),
            Err(error) => {
                tracing::warn!(journal = %journal.display(), "the rotation is not recorded: {error}");
                None
            }
        }
    });
    let Some((lock, kind, mark)) = recorded else {
        return root.write_from(journal, source, Landing::Replace, Links::Refuse);
    };
    let landed = root.write_from_marked(journal, source, Landing::Replace, Links::Refuse, &mark);
    if let Err(error) = write_record(lock, kind, None) {
        tracing::warn!(journal = %journal.display(), "the rotation record stays: {error}");
    }
    landed
}

fn count_lines(file: &mut std::fs::File) -> io::Result<u64> {
    let mut buffer = vec![0_u8; CHUNK];
    let mut lines = 0_u64;
    loop {
        let read = file.read(&mut buffer)?;
        if read == 0 {
            return Ok(lines);
        }
        lines += buffer[..read].iter().filter(|byte| **byte == b'\n').count() as u64;
    }
}

/// The offset just past the first `skip` lines of `file`, read from where
/// it stands.
fn offset_after_lines(file: &mut std::fs::File, mut skip: u64) -> io::Result<u64> {
    let mut buffer = vec![0_u8; CHUNK];
    let mut offset = 0_u64;
    while skip > 0 {
        let read = file.read(&mut buffer)?;
        if read == 0 {
            break;
        }
        let mut chunk = &buffer[..read];
        let mut used = 0_usize;
        while skip > 0 {
            let Some(end) = chunk.iter().position(|byte| *byte == b'\n') else {
                used = read;
                break;
            };
            used += end + 1;
            chunk = &chunk[end + 1..];
            skip -= 1;
        }
        offset += used as u64;
    }
    Ok(offset)
}
