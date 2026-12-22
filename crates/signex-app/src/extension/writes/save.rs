//! A save an extension asks for (#4043): the normal primitive save path
//! (library write target, confinement, server libraries, the project-local
//! rule), answered once the write has finished. A document no save wrote
//! yet is saved only while nothing is at its path, so the write never
//! merges into a file that appeared meanwhile.

use std::path::{Path, PathBuf};

use iced::Task;

use super::{Asker, DocumentSaved, Requester, WriteAsk, WriteRefused};
use crate::app::{FileMsg, Message, Signex};
use crate::keymap::permission::PermissionClass;
use crate::persist::{PrimitiveSaveDone, PrimitiveSaveOutcome};

/// Check the save; a document no save wrote yet first has its path looked
/// at, the answer coming back as [`WriteAsk::SaveChecked`].
pub(super) fn save(app: &mut Signex, asker: &Asker, path: PathBuf) -> Task<Message> {
    if let Err(refused) = save_refusal(app, asker, &path) {
        return refused_reply(asker, path, refused);
    }
    if app.extensions.written.is_written(&path) {
        return start(app, asker, path);
    }
    let then = asker.clone();
    super::probe::something_at(path.clone(), move |found| {
        then.message(WriteAsk::SaveChecked { path, found })
    })
}

/// The path of an unwritten document was looked at: save while nothing is
/// there.
pub(super) fn save_checked(
    app: &mut Signex,
    asker: &Asker,
    path: PathBuf,
    found: Result<bool, String>,
) -> Task<Message> {
    let refused = match found {
        Ok(false) => save_refusal(app, asker, &path).err(),
        Ok(true) => Some(WriteRefused::Refused(format!(
            "{}: a file appeared there since the document opened; nothing was written",
            path.display()
        ))),
        Err(reason) => Some(WriteRefused::Refused(reason)),
    };
    match refused {
        Some(refused) => refused_reply(asker, path, refused),
        None => start(app, asker, path),
    }
}

/// The write finished: a written document saves without a look at its path
/// from now on, and the extension hears the result.
pub(super) fn save_finished(
    app: &mut Signex,
    asker: &Asker,
    path: PathBuf,
    result: Result<(), WriteRefused>,
) -> Task<Message> {
    if result.is_ok() {
        app.extensions.written.mark_written(&path);
    }
    asker.reply(DocumentSaved { path, result })
}

fn refused_reply(asker: &Asker, path: PathBuf, refused: WriteRefused) -> Task<Message> {
    asker.reply(DocumentSaved {
        path,
        result: Err(refused),
    })
}

/// Why the save of `path` is refused before anything is written.
fn save_refusal(app: &Signex, asker: &Asker, path: &Path) -> Result<(), WriteRefused> {
    asker.permits(PermissionClass::DiskWrite)?;
    let refused = |why: &str| Err(WriteRefused::Refused(format!("{}: {why}", path.display())));
    if !app.extensions.written.is_owner(path, &asker.owner) {
        return refused("the extension did not open this document");
    }
    if app.document_state.library_draft_revision(path).is_none() {
        return refused("the document is not open");
    }
    if app.document_state.document_saves.is_saving(path) {
        return refused("a save of this document is still running");
    }
    Ok(())
}

/// Start the save through the normal path and answer when its write has
/// finished. The requester's permission was checked before (`DiskWrite`).
fn start(app: &mut Signex, asker: &Asker, path: PathBuf) -> Task<Message> {
    let task = match save_as_requester(app, asker, &path) {
        Ok(task) => task,
        Err(error) => {
            let why = format!("{}: nothing was written: {error:#}", path.display());
            return refused_reply(asker, path, WriteRefused::Refused(why));
        }
    };
    let asker = asker.clone();
    task.then(move |message| {
        let finished = save_result(&message, &path).map(|result| {
            asker.message(WriteAsk::SaveFinished {
                path: path.clone(),
                result,
            })
        });
        match finished {
            Some(finished) => Task::done(message).chain(Task::done(finished)),
            None => Task::done(message),
        }
    })
}

/// Start the normal save of `path` for the asker's requester. The save path
/// tells a command client's save from the person's by the running origin
/// alone, which a deferred ask arrives without, so a client's save runs
/// under a client origin: the rules a command client's save meets (the
/// project-local rule among them) apply to it.
fn save_as_requester(
    app: &mut Signex,
    asker: &Asker,
    path: &Path,
) -> anyhow::Result<Task<Message>> {
    // The person's save keeps the running origin, which is the person's:
    // a message that arrives in a client's run is that client's.
    match asker.requester {
        Requester::Person => app.save_primitive_tab_at(path),
        Requester::CommandClient { .. } => app.save_primitive_tab_for_client(path),
    }
}

/// The result of the save of `path` that `message` reports, if it is one.
fn save_result(message: &Message, path: &Path) -> Option<Result<(), WriteRefused>> {
    let Message::File(FileMsg::PrimitiveSaved(done)) = message else {
        return None;
    };
    let PrimitiveSaveDone {
        path: saved,
        result,
        ..
    } = &**done;
    if saved.as_path() != path {
        return None;
    }
    let refused = |why: String| Err(WriteRefused::Refused(format!("{}: {why}", path.display())));
    Some(match result {
        Ok(PrimitiveSaveOutcome::Written(_)) => Ok(()),
        Ok(PrimitiveSaveOutcome::SamePrimitiveChanged(conflict)) => refused(format!(
            "nothing was written: changed on disk too: {}",
            conflict.names().join(", ")
        )),
        Err(error) => refused(format!("the save failed: {error}")),
    })
}
