//! A History restore of a sheet, board or block diagram through the document
//! store, and the admission of every restore (write-ledger.md, B8). The
//! worker reads the picked version and parses it before anything is written,
//! then replaces only the version the open document was loaded from or last
//! saved as; a file that is gone is written again. The restored document
//! comes from the version read, not from a second read of the file.

use std::path::Path;
use std::sync::Arc;
use std::time::Instant;

use anyhow::{Context as _, Result};
use iced::Task;
use iced::futures::SinkExt as _;
use signex_commands::admission::Subject;
use signex_io::StoreKey;
use signex_vcs::VersionRead;

use super::save_port::{
    PortSaveMsg, StoreSave, UnboundSave, admit_replace, land_and_run_queued, no_store,
    written_by_the_store,
};
use super::store_write::{SaveExpect, StoreWrite, read_version};
use crate::app::core::ports::admission::Admitted;
use crate::app::core::ports::effect::{InstalledPorts, SAVE_OVERDUE_AFTER};
use crate::app::document_read::ReadRequest;
use crate::app::images::reencode::ReencodedWrite;
use crate::app::restore_job::{
    EditStamp, KnownContent, Replaceable, RestoreFailure, RestoredFile, Revision,
};
use crate::app::state::document_kinds::ReadAs;
use crate::app::state::{ErrorNotice, NotLetIn, key_in_project};
use crate::app::{Message, Signex};
use crate::autosave::SaveHold;
use crate::ignore::IgnoreResult as _;
use crate::io_ports::TimeLimit;
use crate::persist::{ContentHash, DocumentSaveJob, SaveClaim, SaveOutcome, SeenVersion};

/// How a restore ended: as [`restore_finished`] takes it.
///
/// [`restore_finished`]: super::history::restore_finished
pub(super) type RestoreResult = Result<Box<RestoredFile>, RestoreFailure>;

/// How a restore through the store ended.
#[derive(Debug, Clone)]
pub struct RestoreEnd {
    request: ReadRequest,
    sha: String,
    edit_stamp: EditStamp,
    result: RestoreResult,
    /// The hash of the bytes a write carried whose answer was lost.
    lost: Option<ContentHash>,
    /// What the store found instead of the expected version.
    seen: Option<SeenVersion>,
    /// Keeps quit waiting until the recovery copy's removal is registered.
    _hold: SaveHold,
}

/// What the worker hands back.
struct Answer {
    result: RestoreResult,
    lost: Option<ContentHash>,
    seen: Option<SeenVersion>,
}

impl From<RestoreFailure> for Answer {
    fn from(failure: RestoreFailure) -> Self {
        Self {
            result: Err(failure),
            lost: None,
            seen: None,
        }
    }
}

/// The restore the person or agent asked, once its document is claimed.
pub(super) struct AskedRestore {
    pub request: ReadRequest,
    pub edit_stamp: EditStamp,
    pub revision: Revision,
}

/// What an admitted restore writes its file through.
pub(super) enum RestoreRoute {
    /// The document store.
    Store(Box<StoreSave>),
    /// The library's own writer (`RestoreJob`), for a symbol, footprint or library file,
    /// asked by the subject and claimed on the save ledger; the version comes from the
    /// project's history.
    Library(Subject, SaveClaim, VersionSource),
}

/// A file's versions in its project's history, read through the port.
pub(crate) struct VersionSource {
    ports: Arc<InstalledPorts>,
    document: StoreKey,
    deadline: Instant,
}

impl VersionSource {
    /// The file's bytes at `revision`, read under `admitted`, the admission
    /// of the restore that asks; else why not. Blocking.
    pub(crate) fn read(
        self,
        admitted: Option<&Admitted>,
        revision: &str,
    ) -> Result<Vec<u8>, String> {
        let admitted = admitted.ok_or("it was not admitted")?;
        let read = VersionRead {
            document: self.document,
            revision: revision.to_owned(),
            deadline: self.deadline,
        };
        read_version(&self.ports, admitted, read)
    }
}

/// How a restore of the file at `path`, read back as `read_as`, goes, for
/// the subject that asked.
pub(super) fn admit_restore(app: &Signex, path: &Path, read_as: ReadAs) -> Result<RestoreRoute> {
    route_of(app, path, read_as, app.command_subject()).with_context(|| {
        let name = crate::app::state::sheet_refs::file_label(path);
        format!("{name} was not restored")
    })
}

fn route_of(app: &Signex, path: &Path, read_as: ReadAs, asked_by: Subject) -> Result<RestoreRoute> {
    if read_as.is_stored_whole() {
        let save = admit_replace(app, path, asked_by)?;
        return Ok(RestoreRoute::Store(Box::new(save)));
    }

    let ports = app.effect_ports.clone().ok_or_else(no_store)?;
    let stamp = app.admit_into_project_folder(path, &asked_by)?;
    let document = (app.document_state.project_owning(path))
        .and_then(|project| key_in_project(project.dir(), path))
        .ok_or_else(|| NotLetIn::NoKey.of_save(path))?;
    let version = VersionSource {
        ports,
        document,
        deadline: Signex::path_op_deadline(),
    };
    let claim = app.document_state.document_saves.claim(path, stamp);
    Ok(RestoreRoute::Library(asked_by, claim, version))
}

/// What a restore of `revision` may replace, `asked_over` being the
/// unreadable content the person was asked about.
pub(super) fn replaceable(
    app: &Signex,
    revision: &Revision,
    asked_over: Option<ContentHash>,
) -> Replaceable {
    let path = &revision.full_path;
    Replaceable {
        known: known_content(app, path, revision.kind),
        asked_over,
        is_read_again: matches!(revision.kind, ReadAs::Library)
            && app.library.refresh_in_flight(path),
    }
}

/// What the app last read from or wrote to the file at `path`, which its
/// library's writer restores (#4566); nothing for a library that is not open,
/// or whose tables are not from the file the app last saw there.
fn known_content(app: &Signex, path: &Path, read_as: ReadAs) -> Option<KnownContent> {
    match read_as {
        ReadAs::Library => {
            let library = app.library.library_at(path)?;
            let stamp = library.observed_stamp?;
            (library.dangling.read_stamp == Some(stamp)).then_some(KnownContent::Library(stamp))
        }
        ReadAs::File(reader) => reader.known_content(&app.document_state, path),
    }
}

/// Say why a restore was refused; a folder that is not bound offers the copy
/// a refused save offers (#4025).
pub(super) fn report_refused(app: &mut Signex, error: &anyhow::Error) {
    crate::diagnostics::log_warning(format!("[git] restore: {error:#}"));
    let name = format!("{error}");
    let action = UnboundSave::find(error).and_then(|_| {
        let projects = &app.document_state.projects;
        crate::app::read_only_project::save_failure_notice(projects, &name, error).action
    });
    app.document_view.error_notice = Some(ErrorNotice {
        action,
        ..ErrorNotice::restore(crate::app::state::untranslated(name)).with_error_chain(error)
    });
}

/// Run `asked` under the admitted `save`.
pub(super) fn begin_store_restore(
    app: &mut Signex,
    save: StoreSave,
    asked: AskedRestore,
) -> Task<Message> {
    let AskedRestore {
        request,
        edit_stamp,
        revision,
    } = asked;
    let path = request.path.clone();
    let recorded = app.document_state.document_saves.baseline(&path);
    let job = (app.document_state).begin_store_job(&path, Vec::new(), recorded);
    let hold = app.document_state.autosave.hold_for_save();
    let asked_by = save.asked_by.clone();
    let sha = revision.sha.clone();
    let stream = iced::stream::channel(2, async move |mut out| {
        let work = move |store| restore_through(store, &revision, job);
        let expect = SaveExpect::RecordedOrAbsent;
        let ended = written_by_the_store(&mut out, save, &path, expect, work).await;
        // A worker that stopped may have written.
        let answer = ended.unwrap_or_else(|error| {
            RestoreFailure::Unanswered(format!("the restore worker failed: {error}")).into()
        });
        let end = RestoreEnd {
            request,
            sha,
            edit_stamp,
            result: answer.result,
            lost: answer.lost,
            seen: answer.seen,
            _hold: hold,
        };
        let ended = PortSaveMsg::RestoreEnded {
            end: Box::new(end),
            asked_by,
        };
        (out.send(ended.into()).await).ignore("the runtime stopped listening");
    });
    Task::run(stream, |message| message)
}

/// The blocking half: a version that cannot be read or parsed writes nothing.
fn restore_through(mut store: StoreWrite, revision: &Revision, job: DocumentSaveJob) -> Answer {
    let version = (store.version_at(&revision.sha)).map_err(|why| revision.not_restored(why));
    let restored = match version.and_then(|bytes| revision.parsed(bytes)) {
        Ok(restored) => restored,
        Err(failure) => return failure.into(),
    };
    // Reading the version took its own time: the write gets its full one.
    store.deadline = TimeLimit::starting(SAVE_OVERDUE_AFTER).ends_at();
    let end = store.run(ReencodedWrite::new(
        job.with_bytes(restored.bytes.to_vec()),
        None,
    ));
    let result = match end.result {
        Ok(SaveOutcome::Written) => Ok(Box::new(restored)),
        Ok(SaveOutcome::DiskChanged(drift)) => Err(RestoreFailure::DiskChanged(drift)),
        Ok(SaveOutcome::Superseded) => Err(RestoreFailure::NotRestored(format!(
            "{} was not restored: a newer write to it landed first",
            revision.full_path.display()
        ))),
        Err(why) if end.lost.is_some() => Err(RestoreFailure::Unanswered(why)),
        Err(why) => Err(RestoreFailure::NotRestored(why)),
    };
    Answer {
        result,
        lost: end.lost,
        seen: end.seen,
    }
}

/// The store answered a restore, or lost it.
pub(super) fn store_restore_ended(
    app: &mut Signex,
    end: RestoreEnd,
    asked_by: Subject,
) -> Task<Message> {
    let RestoreEnd {
        request,
        sha,
        edit_stamp,
        result,
        lost,
        seen,
        // Dropped when this function returns, after the copy removal below
        // was registered for quit to wait on.
        _hold,
    } = end;
    let path = request.path.clone();
    let after = (app.document_state).store_restore_ended(&path, result.is_ok(), lost, seen);
    // The store wrote these exact bytes: the next save compares with them,
    // not with what the document was opened from.
    if let Ok(restored) = &result {
        app.record_disk_baseline(&path, ContentHash::of(&restored.bytes));
    }
    let finished = land_and_run_queued(app, vec![(path, after)], |app| {
        super::history::restore_finished(app, request, &sha, edit_stamp, result, asked_by)
    });
    // A generated diagram may have waited for this write of its file (#4509).
    Task::batch([finished, app.run_waiting_file_writes()])
}
