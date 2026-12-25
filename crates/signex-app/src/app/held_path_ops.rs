//! Path operations that wait for the saves begun before them (write-ledger.md,
//! B2 and Stage G). The operation takes its slot in `pending_path_ops` at
//! once, so a save asked for later is refused; one already running, and the
//! saves queued behind it, finish first. Only the operation's own files
//! matter: a save of another file never delays it.

use std::path::PathBuf;

use iced::Task;

use crate::app::{Message, Signex};

type Start = Box<dyn FnOnce(&mut Signex) -> Task<Message> + Send>;

/// A registered operation whose files are still being saved.
pub(crate) struct HeldPathOp {
    files: Vec<PathBuf>,
    start: Start,
}

impl Signex {
    /// Run `start`, whose slot is taken, once no save of `files` runs: now,
    /// or at the end of the update that told the last one's end.
    pub(crate) fn start_once_saved(
        &mut self,
        files: Vec<PathBuf>,
        start: impl FnOnce(&mut Self) -> Task<Message> + Send + 'static,
    ) -> Task<Message> {
        let held = HeldPathOp {
            files,
            start: Box::new(start),
        };
        if held.is_saving(self) {
            self.held_path_ops.push(held);
            return Task::none();
        }
        (held.start)(self)
    }

    /// Start the held operations whose saves ended.
    pub(crate) fn start_held_path_ops(&mut self) -> Task<Message> {
        start_held_path_ops(self)
    }
}

impl HeldPathOp {
    fn is_saving(&self, app: &Signex) -> bool {
        let saves = &app.document_state.document_saves;
        self.files.iter().any(|file| saves.is_saving(file))
    }
}

fn start_held_path_ops(app: &mut Signex) -> Task<Message> {
    let (waiting, ready): (Vec<_>, Vec<_>) = std::mem::take(&mut app.held_path_ops)
        .into_iter()
        .partition(|held| held.is_saving(app));
    app.held_path_ops = waiting;
    Task::batch(ready.into_iter().map(|held| (held.start)(app)))
}

#[cfg(test)]
mod tests {
    use std::path::Path;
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
