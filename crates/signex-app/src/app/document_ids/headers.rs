//! The ids of project files nobody has opened, read off the UI thread.
//!
//! A project lists its sheets and board before any of them is open. Their ids
//! sit at the head of each file, so a bounded read of the head is enough:
//! nothing is parsed in full and no tab or engine is made.

use std::path::{Path, PathBuf};
use std::time::SystemTime;

use iced::Task;
use signex_types::document_id::DocumentId;
use signex_types::listed_files::{may_read_as_board, may_read_as_sheet};

use super::DocumentKind;
use super::entries::referenced_files;
use crate::app::state::ProjectId;
use crate::app::{Message, ProjectMsg, Signex};
use crate::io_ports::FileHead;

/// The most of a file's head that is read: the id is among the first lines.
const HEAD_BYTES: u64 = 64 * 1024;

/// One file's id as read from its head.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HeaderRead {
    pub path: PathBuf,
    pub id: Option<DocumentId>,
    /// The file's modification time when the head was read.
    pub modified: Option<std::time::SystemTime>,
}

/// The id at the head of the file at `path`; `None` for a file that is
/// missing, unreadable, of a kind without an id, or holds none.
#[cfg(test)]
pub(crate) fn read_header_id(path: &Path) -> Option<DocumentId> {
    try_read_header_id(path).ok().flatten()
}

/// [`read_header_id`] saying why a file could not be read: `Err` for a file
/// that is missing, is not a regular file or does not read, `Ok(None)` for
/// one that holds no id.
pub(crate) fn try_read_header_id(path: &Path) -> std::io::Result<Option<DocumentId>> {
    let Some(extension) = id_extension(path) else {
        return Ok(None);
    };
    Ok(id_in_head(&extension, read_head(path)?.bytes))
}

/// The id at the head of the file at `path` and the file's modification
/// time, both from one opened handle (#3750). The time is taken before the
/// head is read: a write in between leaves a time older than the id, so the
/// file is read again later. `(None, None)` for a file that does not read.
pub(crate) fn read_header(path: &Path) -> (Option<DocumentId>, Option<SystemTime>) {
    let Ok(head) = read_head(path) else {
        return (None, None);
    };
    let id = id_extension(path).and_then(|extension| id_in_head(&extension, head.bytes));
    (id, head.modified)
}

/// The extension that says where a file keeps its id, lower-cased.
fn id_extension(path: &Path) -> Option<String> {
    let extension = path.extension().and_then(|e| e.to_str())?;
    Some(extension.to_ascii_lowercase())
}

/// The first [`HEAD_BYTES`] of the file at `path`, with its time. The port
/// opens once without blocking and judges the opened handle: a pipe named
/// like a sheet is refused, never waited on, and a longer file is not
/// opened a second time.
fn read_head(path: &Path) -> std::io::Result<FileHead> {
    use crate::app::state::untrusted_file::UntrustedRead;
    use crate::io_ports::{LocalRegularFiles, RegularFileRead};
    let disk: &dyn RegularFileRead = &LocalRegularFiles;
    disk.read_head(path, HEAD_BYTES).map_err(|why| match why {
        UntrustedRead::NotARegularFile => {
            std::io::Error::new(std::io::ErrorKind::InvalidInput, "not a regular file")
        }
        // Not returned by a head read, which never refuses a long file.
        UntrustedRead::TooLarge { .. } => std::io::ErrorKind::FileTooLarge.into(),
        UntrustedRead::Io(error) => error,
    })
}

/// The id in `bytes`, the head of a file of kind `extension`.
fn id_in_head(extension: &str, mut bytes: Vec<u8>) -> Option<DocumentId> {
    if bytes.len() as u64 == HEAD_BYTES {
        // Cut at a line end: the read may have stopped inside a line.
        let end = bytes.iter().rposition(|b| *b == b'\n').unwrap_or(0);
        bytes.truncate(end);
    }
    signex_types::format::document_id_in_header(extension, &bytes)
}

/// May the file at `path` be read as the `kind` its project lists it as? One
/// that may not is listed without an id.
fn may_read_as(kind: DocumentKind, path: &Path) -> Result<(), String> {
    match kind {
        DocumentKind::Schematic => may_read_as_sheet(path),
        DocumentKind::Pcb => may_read_as_board(path),
        _ => Ok(()),
    }
}

/// [`may_read_as`], the reason in Messages when `said`.
fn may_read_as_said(kind: DocumentKind, path: &Path, said: bool) -> bool {
    let Err(why) = may_read_as(kind, path) else {
        return true;
    };
    if said {
        crate::diagnostics::log_warning(format!("{} {why}", path.display()));
    }
    false
}

/// `paths` split into the ones a run confined to `confine` may read and the
/// reasons the rest may not; all of them when nothing confines the run.
fn confined_paths(paths: Vec<PathBuf>, confine: Option<&Path>) -> (Vec<PathBuf>, Vec<String>) {
    let Some(dir) = confine else {
        return (paths, Vec::new());
    };
    let mut refused = Vec::new();
    let paths = paths
        .into_iter()
        .filter(|path| match super::confined_read(dir, path) {
            Ok(()) => true,
            Err(reason) => {
                refused.push(reason);
                false
            }
        })
        .collect();
    (paths, refused)
}

/// Read the heads of `paths` on a blocking worker. Under `confine` (a
/// headless run or an agent) the worker first refuses a file outside that
/// folder or not a regular file, so the update thread stats nothing (#3745).
fn spawn_reads(
    project_id: ProjectId,
    paths: Vec<PathBuf>,
    confine: Option<PathBuf>,
) -> Task<Message> {
    if paths.is_empty() {
        return Task::none();
    }
    Task::perform(
        async move {
            let joined = crate::io_ports::worker::run_job(move || {
                let (paths, refused) = confined_paths(paths, confine.as_deref());
                let reads = paths
                    .into_iter()
                    .map(|path| {
                        let (id, modified) = read_header(&path);
                        HeaderRead { path, id, modified }
                    })
                    .collect::<Vec<_>>();
                (reads, refused)
            })
            .await;
            crate::app::worker_join::joined_or_default("Document header scan", joined)
        },
        move |(reads, refused)| {
            Message::Project(ProjectMsg::DocumentHeadersRead {
                project_id,
                reads,
                refused,
            })
        },
    )
}

impl Signex {
    /// Start reading the heads of the files project `id` references that are
    /// not loaded and whose head has not been read. Nothing when there is
    /// nothing to read.
    ///
    /// A head already read is judged by the file time the last project-tree
    /// probe saw, not by a stat here: this runs on the update thread after
    /// every external query, and a slow disk must not hold the window up
    /// (#3828). A file the probe has no time for keeps its head. The
    /// confinement of a headless run or an agent is checked by the worker.
    pub(crate) fn read_missing_document_headers(&self, id: ProjectId) -> Task<Message> {
        let docs = &self.document_state;
        let Some(project) = docs.project_by_id(id) else {
            return Task::none();
        };
        let paths = referenced_files(project)
            .into_iter()
            .filter(|(path, kind)| may_read_as(*kind, path).is_ok())
            .map(|(path, _)| path)
            .filter(|path| !docs.engines.contains_key(path))
            .filter(|path| {
                let probed = docs.project_fs.facts.modified(path);
                docs.document_ids.header_wanted_given(path, || {
                    probed.ok_or_else(|| std::io::ErrorKind::NotFound.into())
                })
            })
            .collect();
        spawn_reads(id, paths, self.read_confinement(project.dir()))
    }

    /// The same for every open project.
    pub(crate) fn read_all_missing_document_headers(&self) -> Task<Message> {
        Task::batch(
            self.document_state
                .projects
                .iter()
                .map(|project| self.read_missing_document_headers(project.id)),
        )
    }

    /// Name in Messages each file a confined head read did not read.
    pub(crate) fn note_refused_header_reads(&self, refused: Vec<String>) {
        for reason in refused {
            crate::diagnostics::log_warning(reason);
        }
    }

    /// Store the heads a worker read, unless the project closed meanwhile.
    pub(crate) fn handle_document_headers_read(
        &mut self,
        project_id: ProjectId,
        reads: Vec<HeaderRead>,
    ) -> Task<Message> {
        if self.document_state.project_by_id(project_id).is_none() {
            return Task::none();
        }
        for read in reads {
            self.document_state
                .document_ids
                .set_header(read.path, read.id, read.modified);
        }
        Task::none()
    }
}

impl Signex {
    /// [`Self::read_wanted_document_headers_said`], naming in Messages each
    /// file it does not read.
    #[cfg(test)]
    pub(crate) fn read_wanted_document_headers_now(&mut self) {
        self.read_wanted_document_headers_said(true);
    }

    /// Read, now, the heads that are wanted (never read, holding no id, or
    /// forgotten after a write or a close). For the headless entry, whose
    /// answer must name what the files hold at the time it is given; a GUI
    /// reads them on a worker ([`Self::read_missing_document_headers`]). A
    /// file it does not read is named in Messages only when `said`.
    pub(crate) fn read_wanted_document_headers_said(&mut self, said: bool) {
        let docs = &self.document_state;
        let wanted: Vec<PathBuf> = docs
            .projects
            .iter()
            .flat_map(|project| {
                referenced_files(project)
                    .into_iter()
                    .map(move |(path, kind)| (project, path, kind))
            })
            .filter(|(_, path, _)| !docs.engines.contains_key(path))
            .filter(|(_, path, _)| docs.document_ids.header_wanted(path))
            .filter(|(_, path, kind)| may_read_as_said(*kind, path, said))
            .filter(|(project, path, _)| self.may_read_referenced_said(project, path, said))
            .map(|(_, path, _)| path)
            .collect();
        for path in wanted {
            // The time and the id from one read (see `read_header`).
            let (id, modified) = read_header(&path);
            self.document_state
                .document_ids
                .set_header(path, id, modified);
        }
    }
}
