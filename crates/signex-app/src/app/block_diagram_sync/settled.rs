//! A generate or a regenerate is of one state of the project (#4445). A run of
//! the window, or the tab's Re-sync, waits while the project changes; a run
//! whose project changed since it read starts again, before the file is
//! written or the open diagram is changed. A Re-sync pressed on changes the
//! tab listed is refused instead: the person has not seen the ones there are
//! now. The commands wait in
//! `command/queries/whole_read.rs`, which answers their caller.

use std::path::{Path, PathBuf};

use iced::Task;
use signex_i18n::{Translatable, ids, t};

use super::{BlockDiagramSyncMsg, SyncLanded};
use crate::app::command::queries::{Purpose, ReadHold, SettledWork};
use crate::app::command::{CommandOutcome, OperandValue, translator};
use crate::app::state::reads::{ProjectReads, WholeRead};
use crate::app::{Message, ProjectMsg, Signex};

/// A run a person asked for.
#[derive(Debug, Clone)]
pub(crate) struct WindowRun {
    /// The diagram in view, or the one whose tab asked.
    pub(super) diagram: Option<PathBuf>,
    /// The project file.
    pub(super) project: PathBuf,
    pub(super) regenerate: bool,
    pub(super) apply: bool,
    /// Whether it merges into the tab of `diagram`, which was open when it
    /// was asked for.
    pub(super) is_merge: bool,
    /// The state the changes the tab listed were read in; `None` when it
    /// listed none.
    pub(super) listed_from: Option<Box<ReadHold>>,
}

/// Start `run` now or once its project is of one state.
pub(super) fn start_window_run(app: &mut Signex, run: WindowRun) -> Task<Message> {
    if let Some(why) = run.list_refusal(app) {
        return run.refuse_listed(app, &why);
    }
    let mut projects = app.document_state.projects.iter();
    let Some(project) = projects.find(|open| open.path == run.project) else {
        return Task::none();
    };
    let read = WholeRead::of_project(project, ProjectReads::Sheets);
    // The tab shows its Re-sync as running while that waits, too.
    run.show_resyncing(app, true);
    app.start_settled(read, Box::new(run))
}

/// The task that runs `landed` again when its project changed since it read,
/// or refuses a Re-sync of changes the tab listed; `None` when what it made
/// counts.
pub(super) fn made_again(app: &mut Signex, landed: &SyncLanded) -> Option<Task<Message>> {
    let again = if let Some(waiting) = &landed.waiting {
        app.read_again_if_changed(waiting.ticket)?
    } else {
        let (run, hold) = landed.window.as_deref()?;
        if hold.holds(&app.document_state) {
            return None;
        }
        match run.list_refusal(app) {
            Some(why) => run.refuse_listed(app, &why),
            None => app.start_again_settled(hold.clone(), Box::new(run.clone())),
        }
    };
    // A run that started again holds its file as a write of its own.
    if let Some(target) = &landed.written_to {
        app.end_project_write(target);
    }
    Some(again)
}

impl WindowRun {
    /// The diagram whose tab this run merges into.
    fn resynced(&self) -> Option<&Path> {
        self.diagram.as_deref().filter(|_| self.is_merge)
    }

    /// Whether the tab it merges into was closed while it waited. It would
    /// write the file then, which nobody asked for.
    fn has_lost_its_tab(&self, app: &Signex) -> bool {
        (self.resynced()).is_some_and(|path| app.open_diagram_view(path).is_none())
    }

    /// Why it may not merge: the person pressed on listed changes, and the
    /// project went to another state since they were read.
    fn list_refusal(&self, app: &Signex) -> Option<Translatable> {
        (self.listed_from.as_ref())?.change_refusal(&app.document_state)
    }

    /// Merge nothing, say `why`, and list the changes there are now.
    fn refuse_listed(&self, app: &mut Signex, why: &Translatable) -> Task<Message> {
        self.show_resyncing(app, false);
        let tab = (self.resynced()).and_then(|path| app.open_diagram_view_mut(path));
        if let Some(tab) = tab {
            tab.sync.expanded = true;
        }
        self.say_refused(app, why)
    }

    fn show_resyncing(&self, app: &mut Signex, is_running: bool) {
        let tab = (self.resynced()).and_then(|path| app.open_diagram_view_mut(path));
        if let Some(tab) = tab {
            tab.sync.resyncing = is_running;
        }
    }

    /// Say `why` it does not run. The tab's own status says why too (#3179):
    /// a refused fill leaves the new diagram's empty-state line with the
    /// reason.
    fn say_refused(&self, app: &mut Signex, why: &Translatable) -> Task<Message> {
        let i18n = &app.ui_state.i18n;
        let reason = why.render(i18n);
        let line = t!(i18n, ids::PROJECT_BLOCK_DIAGRAM_REFUSED, "reason" => reason);
        crate::diagnostics::log_worded_warning(line.into_string());
        match &self.diagram {
            Some(path) => app.check_block_diagram_sync(path),
            None => Task::none(),
        }
    }

    fn command(&self) -> (&'static str, Vec<(&'static str, OperandValue)>) {
        let (id, mut operands) = if self.regenerate {
            let apply = vec![("apply", OperandValue::Bool(self.apply))];
            ("regenerate_block_diagram", apply)
        } else {
            ("generate_block_diagram", Vec::new())
        };
        if let Some(path) = &self.diagram {
            let path = path.to_string_lossy().into_owned();
            operands.push(("path", OperandValue::Path(path)));
        }
        (id, operands)
    }
}

impl SettledWork for WindowRun {
    /// Run through the same handler an agent runs.
    fn start(self: Box<Self>, app: &mut Signex, hold: ReadHold) -> Task<Message> {
        let run = *self;
        if run.has_lost_its_tab(app) {
            return Task::none();
        }
        // The handler sets it again when it runs a merge.
        run.show_resyncing(app, false);
        let (id, operands) = run.command();
        let (outcome, task) = translator::run(app, id, &run.project, operands);
        if let CommandOutcome::Disabled { reason } = outcome {
            let said = run.say_refused(app, &reason);
            return Task::batch([task, said]);
        }
        task.map(move |message| with_window(message, &run, &hold))
    }

    fn refused(self: Box<Self>, app: &mut Signex, why: Translatable) -> Task<Message> {
        self.show_resyncing(app, false);
        self.say_refused(app, &why)
    }

    fn purpose(&self) -> Purpose {
        match self.resynced() {
            Some(_) => Purpose::Change,
            None => Purpose::Export,
        }
    }
}

/// `message` of a run's work, with the run and the state it read in.
fn with_window(mut message: Message, run: &WindowRun, hold: &ReadHold) -> Message {
    let landed = match &mut message {
        Message::Project(ProjectMsg::BlockDiagramSync(BlockDiagramSyncMsg::Derived(derived))) => {
            &mut derived.landed
        }
        Message::Project(ProjectMsg::BlockDiagramSync(BlockDiagramSyncMsg::Synced(landed))) => {
            landed
        }
        _ => return message,
    };
    landed.window = Some(Box::new((run.clone(), hold.clone())));
    message
}
