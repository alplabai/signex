//! The ids of project files nobody has opened, read off the UI thread.
//!
//! A project lists its sheets and board before any of them is open. Their ids
//! sit at the head of each file, so a bounded read of the head is enough:
//! nothing is parsed in full and no tab or engine is made.

use std::io::Read;
use std::path::{Path, PathBuf};

use iced::Task;
use signex_types::document_id::DocumentId;

use super::entries::referenced_files;
use crate::app::state::ProjectId;
use crate::app::{Message, ProjectMsg, Signex};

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

/// The id at the head of `path`, saying why a file could not be read: `Err`
/// for a file that is missing, is not a regular file or does not read,
/// `Ok(None)` for one that holds no id.
pub(crate) fn try_read_header_id(path: &Path) -> std::io::Result<Option<DocumentId>> {
    try_read_header(path).map(|(id, _)| id)
}

/// The id at the head of `path` and the file's modification time. Both come
/// from the one opened handle, the time taken before the read, so a write
/// during the read leaves a time older than the bytes and the file is read
/// again later. Without a handle time, or when the file does not read, the
/// time is taken by path.
pub(crate) fn read_header(path: &Path) -> (Option<DocumentId>, Option<std::time::SystemTime>) {
    let (id, modified) = try_read_header(path).unwrap_or((None, None));
    let modified = modified.or_else(|| {
        std::fs::metadata(path)
            .and_then(|meta| meta.modified())
            .ok()
    });
    (id, modified)
}

/// [`try_read_header_id`] with the modification time of the opened handle.
fn try_read_header(
    path: &Path,
) -> std::io::Result<(Option<DocumentId>, Option<std::time::SystemTime>)> {
    let Some(extension) = path.extension().and_then(|e| e.to_str()) else {
        return Ok((None, None));
    };
    let extension = extension.to_ascii_lowercase();
    // Opened without blocking and judged on the handle: a pipe named like a
    // sheet cannot hold the worker.
    let file = crate::app::state::untrusted_file::open_nonblocking(path)?;
    let meta = file.metadata()?;
    if !meta.is_file() {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            "not a regular file",
        ));
    }
    let modified = meta.modified().ok();
    let mut bytes = Vec::new();
    file.take(HEAD_BYTES).read_to_end(&mut bytes)?;
    if bytes.len() as u64 == HEAD_BYTES {
        // Cut at a line end: the read may have stopped inside a line.
        let end = bytes.iter().rposition(|b| *b == b'\n').unwrap_or(0);
        bytes.truncate(end);
    }
    Ok((
        signex_types::format::document_id_in_header(&extension, &bytes),
        modified,
    ))
}

/// Read the heads of `paths` on a blocking worker.
fn spawn_reads(project_id: ProjectId, paths: Vec<PathBuf>) -> Task<Message> {
    if paths.is_empty() {
        return Task::none();
    }
    Task::perform(
        async move {
            tokio::task::spawn_blocking(move || {
                paths
                    .into_iter()
                    .map(|path| {
                        let (id, modified) = read_header(&path);
                        HeaderRead { path, id, modified }
                    })
                    .collect::<Vec<_>>()
            })
            .await
            .unwrap_or_default()
        },
        move |reads| Message::Project(ProjectMsg::DocumentHeadersRead { project_id, reads }),
    )
}

impl Signex {
    /// Start reading the heads of the files project `id` references that are
    /// not loaded and whose head has not been read. Nothing when there is
    /// nothing to read.
    pub(crate) fn read_missing_document_headers(&self, id: ProjectId) -> Task<Message> {
        let docs = &self.document_state;
        let Some(project) = docs.project_by_id(id) else {
            return Task::none();
        };
        let paths = referenced_files(project)
            .into_iter()
            .map(|(path, _)| path)
            .filter(|path| !docs.engines.contains_key(path))
            .filter(|path| docs.document_ids.header_wanted(path))
            .filter(|path| self.may_read_referenced(project, path))
            .collect();
        spawn_reads(id, paths)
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
                    .map(move |(path, _)| (project, path))
            })
            .filter(|(_, path)| !docs.engines.contains_key(path))
            .filter(|(_, path)| docs.document_ids.header_wanted(path))
            .filter(|(project, path)| self.may_read_referenced_said(project, path, said))
            .map(|(_, path)| path)
            .collect();
        for path in wanted {
            let (id, modified) = read_header(&path);
            self.document_state
                .document_ids
                .set_header(path, id, modified);
        }
    }
}
