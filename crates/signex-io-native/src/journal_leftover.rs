//! The temporary file a crash left when it stopped a journal rotation
//! (#4173), and the one way the sink removes it. Neither the file's name
//! nor a process id grants that (Hakan, 2026-12-22); the sink removes a
//! leftover only with three proofs:
//!
//! 1. A record it wrote under the journals' exclusive lock, before the
//!    rotation, in the journal's own slot of the lock file: the rotation's
//!    random mark and the journal offset its temporary file starts at. A
//!    finished rotation writes the slot back to none. The slot is written
//!    and overwritten in place through the held lock handle, one write of a
//!    fixed size, never truncated; a slot that does not parse is no proof.
//! 2. A file at exactly the name `Root::write_from_marked` gives that mark,
//!    `<journal>.<mark>.tmp`.
//! 3. Its bytes, at most the journal's bytes from the recorded offset, are
//!    the journal's own bytes from there, the offset at a line's start: the
//!    file holds nothing the journal does not, so its removal loses nothing.
//!
//! The removal is `Root::remove_file_if`: the file opened without following
//! a link, its bytes read and judged through that handle, and only the file
//! that was read removed. Anything short of the three proofs keeps the file.
//! See `docs/AGENT_JOURNALS.md`, "A rotation's leftover".

use std::fs::File;
use std::io::{self, Read as _, Seek as _, SeekFrom};
use std::path::{Path, PathBuf};

use signex_io::{Failure, JournalKind};
use signex_io_platform_fs::{ConfineError, Root, is_mark, marked_temp_name};

use crate::journal_sink::journal_failure;

/// The bytes of one journal's slot in the lock file.
const SLOT: usize = 128;

/// What a slot starts with: the record's layout, versioned.
const TAG: &str = "signex-rotation-1";

/// The mark a slot holds when no rotation is under way.
const NONE: &str = "-";

/// A rotation under way of one journal: its mark and the journal offset its
/// temporary file starts at.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Record {
    pub(crate) mark: String,
    pub(crate) start: u64,
}

/// A fresh random mark, or `None` when the system gives no randomness (the
/// rotation then writes no record and leaves no proof).
pub(crate) fn fresh_mark() -> Option<String> {
    let mut raw = [0_u8; 16];
    getrandom::fill(&mut raw).ok()?;
    Some(raw.iter().map(|byte| format!("{byte:02x}")).collect())
}

/// Where `kind`'s slot starts in the lock file.
fn slot_offset(kind: JournalKind) -> u64 {
    let index: u64 = match kind {
        JournalKind::Edits => 0,
        JournalKind::Access => 1,
        JournalKind::Admission => 2,
    };
    index * SLOT as u64
}

/// The slot's bytes for `record`, or for none.
fn slot_bytes(record: Option<&Record>) -> [u8; SLOT] {
    let text = match record {
        Some(record) => format!("{TAG} {} {}", record.mark, record.start),
        None => format!("{TAG} {NONE} 0"),
    };
    let mut slot = [b' '; SLOT];
    slot[..text.len()].copy_from_slice(text.as_bytes());
    slot[SLOT - 1] = b'\n';
    slot
}

/// The record a slot's bytes hold; `None` for none, and for bytes that do
/// not parse (no proof).
fn parse_slot(slot: &[u8]) -> Option<Record> {
    let text = std::str::from_utf8(slot).ok()?;
    let mut words = text.split_ascii_whitespace();
    if words.next()? != TAG {
        return None;
    }
    let mark = words.next()?;
    let start = words.next()?.parse().ok()?;
    (words.next().is_none() && is_mark(mark)).then(|| Record {
        mark: mark.to_string(),
        start,
    })
}

/// Write `kind`'s slot through the held `lock`: `record`, or none.
pub(crate) fn write_record(
    lock: &File,
    kind: JournalKind,
    record: Option<&Record>,
) -> io::Result<()> {
    write_at(lock, &slot_bytes(record), slot_offset(kind))
}

/// `kind`'s record in the held `lock`; `None` for none, a short or
/// unparseable slot included.
pub(crate) fn read_record(lock: &File, kind: JournalKind) -> io::Result<Option<Record>> {
    let mut slot = [0_u8; SLOT];
    let read = read_at(lock, &mut slot, slot_offset(kind))?;
    Ok(parse_slot(&slot[..read]))
}

#[cfg(unix)]
fn write_at(file: &File, bytes: &[u8], offset: u64) -> io::Result<()> {
    std::os::unix::fs::FileExt::write_all_at(file, bytes, offset)
}

#[cfg(windows)]
fn write_at(file: &File, bytes: &[u8], offset: u64) -> io::Result<()> {
    let written = std::os::windows::fs::FileExt::seek_write(file, bytes, offset)?;
    if written == bytes.len() {
        Ok(())
    } else {
        Err(io::Error::new(
            io::ErrorKind::WriteZero,
            "the record was cut",
        ))
    }
}

#[cfg(unix)]
fn read_at(file: &File, buffer: &mut [u8], offset: u64) -> io::Result<usize> {
    std::os::unix::fs::FileExt::read_at(file, buffer, offset)
}

#[cfg(windows)]
fn read_at(file: &File, buffer: &mut [u8], offset: u64) -> io::Result<usize> {
    match std::os::windows::fs::FileExt::seek_read(file, buffer, offset) {
        // Reading past the end of a file answers ERROR_HANDLE_EOF (38).
        Err(error) if error.raw_os_error() == Some(38) => Ok(0),
        read => read,
    }
}

#[cfg(not(any(unix, windows)))]
fn write_at(_file: &File, _bytes: &[u8], _offset: u64) -> io::Result<()> {
    Err(io::Error::from(io::ErrorKind::Unsupported))
}

#[cfg(not(any(unix, windows)))]
fn read_at(_file: &File, _buffer: &mut [u8], _offset: u64) -> io::Result<usize> {
    Ok(0)
}

/// The temporary file `journal`'s rotation with `mark` writes.
pub(crate) fn leftover_path(journal: &Path, mark: &str) -> Option<PathBuf> {
    let name = marked_temp_name(journal.file_name()?, mark);
    Some(journal.with_file_name(name))
}

/// The leftovers whose failed removal was said while their record could not
/// be cleared: each is said once, however often its record is read again.
pub(crate) type SaidLeftovers = std::sync::Mutex<std::collections::HashSet<PathBuf>>;

/// Remove the leftover of `kind`'s interrupted rotation, if its record
/// proves one. The record is set back to none once it has been acted on, so
/// a failure is said once and the file then stays. A record that cannot be
/// cleared is only logged when the removal worked, and a removal that failed
/// behind such a record is said once (`said`). Under the held `lock`.
pub(crate) fn remove_own_rotation_leftover(
    root: &Root,
    lock: &File,
    journal: &Path,
    kind: JournalKind,
    said: &SaidLeftovers,
) -> Result<(), Failure> {
    let unread =
        |error: io::Error| Failure::Io(format!("cannot read the rotation record: {error}"));
    let Some(record) = read_record(lock, kind).map_err(unread)? else {
        return Ok(());
    };
    let removed = remove_proven(root, journal, &record);
    let Err(error) = write_record(lock, kind, None) else {
        return removed;
    };
    tracing::warn!(journal = %journal.display(), "the rotation record could not be cleared: {error}");
    let Err(failed) = removed else {
        return Ok(());
    };
    let first = leftover_path(journal, &record.mark).is_some_and(|leftover| {
        let mut said = said
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        said.insert(leftover)
    });
    if first { Err(failed) } else { Ok(()) }
}

/// Remove the file `record` names when its bytes are `journal`'s from the
/// recorded offset; a file that is gone, larger or different is kept.
fn remove_proven(root: &Root, journal: &Path, record: &Record) -> Result<(), Failure> {
    let Some(leftover) = leftover_path(journal, &record.mark) else {
        return Ok(());
    };
    let mut held = match root.open_read_own(journal) {
        Ok(file) => file,
        // No journal: nothing proves the file redundant.
        Err(ConfineError::NotFound) => return Ok(()),
        Err(error) => return Err(journal_failure(error)),
    };
    let len = held
        .metadata()
        .map_err(|error| Failure::Io(format!("cannot read the journal: {error}")))?
        .len();
    let Some(most) = len.checked_sub(record.start) else {
        return Ok(());
    };
    let taken = root.remove_file_if(&leftover, most, |bytes| {
        is_journal_run(&mut held, record.start, bytes)
    });
    match taken {
        // Gone, larger than the journal's run, or no regular file of ours
        // (a link, a folder): kept, and nothing to say.
        Ok(_)
        | Err(
            ConfineError::NotFound
            | ConfineError::TooLarge { .. }
            | ConfineError::Link
            | ConfineError::NotAFile,
        ) => Ok(()),
        Err(error) => Err(crate::scoped_fs::failure_of(error)),
    }
}

/// Whether `bytes` are `journal`'s from `start`, `start` at a line's start.
/// An empty file is a run too: a crash right after the temporary file was
/// made leaves it empty, and removing an empty file loses nothing. Only a
/// regular file reaches here (`Root::remove_file_if` refuses anything else,
/// so a FIFO's empty read is never taken for one).
fn is_journal_run(journal: &mut File, start: u64, bytes: &[u8]) -> bool {
    let at_line_start = start == 0 || byte_at(journal, start - 1).is_ok_and(|byte| byte == b'\n');
    at_line_start && same_from(journal, start, bytes).unwrap_or(false)
}

fn byte_at(file: &mut File, at: u64) -> io::Result<u8> {
    file.seek(SeekFrom::Start(at))?;
    let mut byte = [0_u8; 1];
    file.read_exact(&mut byte)?;
    Ok(byte[0])
}

/// Whether `file`'s bytes from `start` begin with `bytes`, read in chunks.
fn same_from(file: &mut File, start: u64, bytes: &[u8]) -> io::Result<bool> {
    file.seek(SeekFrom::Start(start))?;
    let mut buffer = vec![0_u8; 64 * 1024];
    for chunk in bytes.chunks(buffer.len()) {
        let here = &mut buffer[..chunk.len()];
        if file.read_exact(here).is_err() || here != chunk {
            return Ok(false);
        }
    }
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_slot_reads_back_what_was_written_and_none_is_none() {
        let record = Record {
            mark: "0123456789abcdef0123456789abcdef".into(),
            start: 4173,
        };
        assert_eq!(parse_slot(&slot_bytes(Some(&record))), Some(record));
        assert_eq!(parse_slot(&slot_bytes(None)), None);
    }

    #[test]
    fn a_cut_or_foreign_slot_is_no_record() {
        let record = Record {
            mark: "0123456789abcdef0123456789abcdef".into(),
            start: 7,
        };
        let full = slot_bytes(Some(&record));
        assert_eq!(parse_slot(&full[..30]), None, "cut inside the mark");
        assert_eq!(parse_slot(b""), None);
        assert_eq!(parse_slot(b"signex-rotation-1 ../x 0"), None);
        assert_eq!(parse_slot(&[0xff; SLOT]), None);
    }
}
