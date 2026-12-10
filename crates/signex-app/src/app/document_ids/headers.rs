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
pub(crate) fn read_header_id(path: &Path) -> Option<DocumentId> {
    try_read_header_id(path).ok().flatten()
}

/// [`read_header_id`] saying why a file could not be read: `Err` for a file
/// that is missing or does not read, `Ok(None)` for one that holds no id.
pub(crate) fn try_read_header_id(path: &Path) -> std::io::Result<Option<DocumentId>> {
    let Some(extension) = path.extension().and_then(|e| e.to_str()) else {
        return Ok(None);
    };
    let extension = extension.to_ascii_lowercase();
    let mut bytes = Vec::new();
    std::fs::File::open(path)?
        .take(HEAD_BYTES)
        .read_to_end(&mut bytes)?;
    if bytes.len() as u64 == HEAD_BYTES {
        // Cut at a line end: the read may have stopped inside a line.
        let end = bytes.iter().rposition(|b| *b == b'\n').unwrap_or(0);
        bytes.truncate(end);
    }
    Ok(signex_types::format::document_id_in_header(
        &extension, &bytes,
    ))
}

/// One file whose head a worker may read. The stats (the modification-time
/// comparison and the confinement check) run in the worker, not in `update`.
#[derive(Debug, Clone)]
pub(crate) struct HeadProbe {
    pub path: PathBuf,
    /// A held head's read time: the head is read again only when the file's
    /// time now differs. `None`: read without asking.
    pub recheck: Option<Option<std::time::SystemTime>>,
    /// The project folder the file must stay inside, when reads are confined.
    pub confine: Option<PathBuf>,
}

/// What a head probe asks of the filesystem.
trait HeadFs {
    /// The file's modification time; `None` when it cannot be read.
    fn modified(&self, path: PathBuf) -> Option<std::time::SystemTime>;
    /// The id at the head of the file.
    fn id(&self, path: PathBuf) -> Option<DocumentId>;
}

struct RealHeadFs;

impl HeadFs for RealHeadFs {
    fn modified(&self, path: PathBuf) -> Option<std::time::SystemTime> {
        std::fs::metadata(&path)
            .and_then(|meta| meta.modified())
            .ok()
    }

    fn id(&self, path: PathBuf) -> Option<DocumentId> {
        read_header_id(&path)
    }
}

/// Blocking: read the heads of the probes whose file changed and may be read.
pub(crate) fn read_probed_heads(probes: Vec<HeadProbe>) -> Vec<HeaderRead> {
    let mut reads = Vec::new();
    for probe in probes {
        let modified = HeadFs::modified(&RealHeadFs, probe.path.clone());
        if let Some(read_at) = probe.recheck {
            // A file whose time cannot be read keeps its head.
            if modified.is_none_or(|now| read_at == Some(now)) {
                continue;
            }
        }
        if let Some(dir) = &probe.confine
            && let Err(reason) = super::confined_read(dir, &probe.path)
        {
            crate::diagnostics::log_warning(reason);
            continue;
        }
        reads.push(HeaderRead {
            id: HeadFs::id(&RealHeadFs, probe.path.clone()),
            modified,
            path: probe.path,
        });
    }
    reads
}

/// Read the heads of `probes` on a blocking worker.
fn spawn_reads(project_id: ProjectId, probes: Vec<HeadProbe>) -> Task<Message> {
    if probes.is_empty() {
        return Task::none();
    }
    Task::perform(
        async move {
            crate::io_ports::worker::run_job(move || read_probed_heads(probes))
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
        let confine = self.read_confinement(project.dir());
        let probes = referenced_files(project)
            .into_iter()
            .map(|(path, _)| path)
            .filter(|path| !docs.engines.contains_key(path))
            .map(|path| HeadProbe {
                recheck: docs.document_ids.header_recheck(&path),
                confine: confine.clone(),
                path,
            })
            .collect();
        spawn_reads(id, probes)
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
            let id = read_header_id(&path);
            let modified = std::fs::metadata(&path)
                .and_then(|meta| meta.modified())
                .ok();
            self.document_state
                .document_ids
                .set_header(path, id, modified);
        }
    }
}
