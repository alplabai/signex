//! Path operations that wait for the saves begun before them (write-ledger.md,
//! B2 and Stage G). The operation takes its slot in `pending_path_ops` at
//! once, so a save asked for later is refused; one already running, and the
//! saves queued behind it, finish first. Only the operation's own files
//! matter: a save of another file never delays it. A closed project's folder
//! waits the other way round: it is let go once no operation works in it.

use std::path::{Path, PathBuf};

use iced::Task;

use crate::app::state::ProjectId;
use crate::app::{Message, Signex};

type Start = Box<dyn FnOnce(&mut Signex) -> Task<Message> + Send>;

/// A step that waits until none of its files or folders is busy.
pub(crate) struct HeldPathOp {
    files: Vec<PathBuf>,
    is_busy: fn(&Signex, &Path) -> bool,
    start: Start,
}

impl Signex {
    /// Run `start`, whose slot is taken, once no save at or under `files`
    /// runs: now, or at the end of the update that told the last one's end.
    pub(crate) fn start_once_saved(
        &mut self,
        files: Vec<PathBuf>,
        start: impl FnOnce(&mut Self) -> Task<Message> + Send + 'static,
    ) -> Task<Message> {
        start_once_saved(self, files, start)
    }

    /// Let the store root of the closed `project` go once no rename or
    /// delete works in its `folder`: one still running may have to undo what
    /// it did there.
    pub(crate) fn release_closed_project(
        &mut self,
        project: ProjectId,
        folder: Option<PathBuf>,
    ) -> Task<Message> {
        release_closed_project(self, project, folder)
    }

    /// Start the held steps whose files are free.
    pub(crate) fn start_held_path_ops(&mut self) -> Task<Message> {
        start_held_path_ops(self)
    }
}

impl HeldPathOp {
    fn is_waiting(&self, app: &Signex) -> bool {
        self.files.iter().any(|file| (self.is_busy)(app, file))
    }
}

fn start_once_saved(
    app: &mut Signex,
    files: Vec<PathBuf>,
    start: impl FnOnce(&mut Signex) -> Task<Message> + Send + 'static,
) -> Task<Message> {
    let held = HeldPathOp {
        files,
        is_busy: |app, file| {
            let saves = &app.document_state.document_saves;
            saves.is_saving_at_or_under(file)
        },
        start: Box::new(start),
    };
    start_or_hold(app, held)
}

fn release_closed_project(
    app: &mut Signex,
    project: ProjectId,
    folder: Option<PathBuf>,
) -> Task<Message> {
    let held = HeldPathOp {
        files: folder.into_iter().collect(),
        is_busy: |app, folder| {
            let running = &app.document_state.pending_path_ops;
            running.blocking_start(folder).is_some()
        },
        start: Box::new(move |app| app.release_project_root(project).unwrap_or_else(Task::none)),
    };
    start_or_hold(app, held)
}

fn start_or_hold(app: &mut Signex, held: HeldPathOp) -> Task<Message> {
    if held.is_waiting(app) {
        app.held_path_ops.push(held);
        return Task::none();
    }
    (held.start)(app)
}

fn start_held_path_ops(app: &mut Signex) -> Task<Message> {
    let (waiting, ready): (Vec<_>, Vec<_>) = std::mem::take(&mut app.held_path_ops)
        .into_iter()
        .partition(|held| held.is_waiting(app));
    app.held_path_ops = waiting;
    Task::batch(ready.into_iter().map(|held| (held.start)(app)))
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, Ordering};

    use super::*;

    /// The older saves of its own file are waited for, a save queued behind
    /// one included, and a save of another file is not.
    #[test]
    fn an_operation_starts_once_no_save_of_its_files_runs() {
        let mut app = Signex::new().0;
        let (sheet, other) = (Path::new("/p/a.snxsch"), Path::new("/p/b.snxsch"));
        let saves = &mut app.document_state.document_saves;
        let _running = saves.begin_work(sheet.to_path_buf());
        let _elsewhere = saves.begin_work(other.to_path_buf());
        let started = Arc::new(AtomicBool::new(false));
        let start = Arc::clone(&started);
        let _task = app.start_once_saved(vec![sheet.to_path_buf()], move |_| {
            start.store(true, Ordering::Relaxed);
            Task::none()
        });
        let after_update = |app: &mut Signex| {
            let _tasks = app.update(Message::noop());
            started.load(Ordering::Relaxed)
        };
        assert!(!after_update(&mut app), "its save still runs");

        let saves = &mut app.document_state.document_saves;
        let _queued = saves.begin_work(sheet.to_path_buf());
        saves.finish(sheet);
        assert!(!after_update(&mut app), "the queued save runs now");

        app.document_state.document_saves.finish(sheet);
        assert!(after_update(&mut app));
        assert!(app.held_path_ops.is_empty());
    }
}
