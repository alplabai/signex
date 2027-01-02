//! The rename's steps: read the project, state the closed sheets again, then
//! change every sheet of the rail as one undo group. Sheets that changed under
//! a read are read again; anything else that stops it changes nothing.

use std::collections::{BTreeMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use iced::Task;
use signex_i18n::{Translatable, ids, t};

use super::{
    MAX_READS, RailProblem, RailRead, RailRename, RailRenameMsg, holds_rail, nets, rail_commands,
    read_rail,
};
use crate::app::command::queries::{Purpose, ReadHold, SettledWork};
use crate::app::path_op_jobs::run_blocking;
use crate::app::project_sheets::plan_project_sheets_for;
use crate::app::sheet_write::{SheetWrite, disk_changed};
use crate::app::state::reads::ProjectReads;
use crate::app::{Message, Signex, UndoGroupKind};
use crate::library::closed_sheets::FileStamp;

const LABEL: &str = "Rename power rail";

/// The read of the running rename `job`, once its project is of one state.
struct RailReading {
    job: u64,
}

impl SettledWork for RailReading {
    fn start(self: Box<Self>, app: &mut Signex, hold: ReadHold) -> Task<Message> {
        read_running_rail(app, self.job, hold)
    }

    fn refused(self: Box<Self>, app: &mut Signex, why: Translatable) -> Task<Message> {
        if app.document_state.rail_rename.is_running(self.job) {
            app.stop_rail(&RailProblem::Unsettled(why));
        }
        Task::none()
    }

    fn purpose(&self) -> Purpose {
        Purpose::Change
    }
}

/// Read the project of the running rename `job`, which is of one state.
fn read_running_rail(app: &mut Signex, job: u64, hold: ReadHold) -> Task<Message> {
    let docs = &app.document_state;
    let running = docs.rail_rename.running.as_ref().filter(|r| r.job == job);
    // It may have been dropped with its sheet's other edits while it waited.
    let Some(rename) = running.map(|r| r.rename.clone()) else {
        return Task::none();
    };
    let Some(project) = docs.document_project(&rename.sheet).map(|p| p.id) else {
        app.stop_rail(&RailProblem::Stale);
        return Task::none();
    };
    let plan = plan_project_sheets_for(docs, &rename.sheet);
    let open: HashSet<PathBuf> = docs.engines.keys().cloned().collect();
    app.document_state.rail_rename_reads(project);
    Task::perform(
        run_blocking(move || read_rail(&plan, &open, &rename.old)),
        move |result| {
            Message::from(RailRenameMsg::Read {
                job,
                hold,
                result: result.map(Arc::new),
            })
        },
    )
}

impl Signex {
    /// The rename typing `new` on symbol `port` of `sheet` asks for, when that
    /// symbol names a rail: a named power port, not a flag or a part.
    pub(crate) fn rail_rename_on(
        &self,
        sheet: &Path,
        port: uuid::Uuid,
        new: &str,
    ) -> Option<RailRename> {
        let engine = self.document_state.engines.get(sheet)?;
        let symbol = engine.document().symbols.iter().find(|s| s.uuid == port)?;
        let names_rail = symbol.is_power
            && !signex_net::is_power_flag(&symbol.lib_id)
            && signex_types::schematic::net_join_key(&symbol.value).is_some();
        names_rail.then(|| {
            RailRename::new(
                sheet.to_path_buf(),
                port,
                symbol.value.clone(),
                new.to_string(),
            )
        })
    }

    /// Rename the rail `rename` names: at once on a loose sheet, else queued
    /// for [`Self::start_rail_rename`].
    pub(crate) fn rename_rail(&mut self, rename: RailRename) {
        if rename.new == rename.old {
            return;
        }
        if rename.new.trim().is_empty() {
            self.refuse_rail(&rename, &RailProblem::EmptyName);
            return;
        }
        if self
            .document_state
            .document_project(&rename.sheet)
            .is_some()
        {
            self.document_state.rail_rename.queue.push_back(rename);
            return;
        }
        let edits = BTreeMap::from([(rename.sheet.clone(), ())]);
        let read = Arc::new(nets::loose_read(self, &rename.sheet));
        self.write_rail(&rename, edits, &read);
    }

    /// Start the next queued rename's read, unless one is running. Run by the
    /// update loop after every message.
    pub(crate) fn start_rail_rename(&mut self) -> Task<Message> {
        let state = &mut self.document_state.rail_rename;
        if state.running.is_some() {
            return Task::none();
        }
        let Some(rename) = state.queue.pop_front() else {
            return Task::none();
        };
        let docs = &self.document_state;
        let Some(project) = docs.document_project(&rename.sheet).map(|p| p.id) else {
            self.refuse_rail(&rename, &RailProblem::Stale);
            return Task::none();
        };
        let read = docs.whole_read_of(&rename.sheet, ProjectReads::Sheets);
        let job = self.document_state.run_rail_rename(rename, project);
        self.start_settled(read, Box::new(RailReading { job }))
    }

    pub(crate) fn dispatch_rail_rename(&mut self, msg: RailRenameMsg) -> Task<Message> {
        match msg {
            RailRenameMsg::Read { job, hold, result } => self.rail_read_finished(job, hold, result),
            RailRenameMsg::DiskChecked { job, hold, result } => {
                self.rail_disk_checked(job, hold, result)
            }
            RailRenameMsg::NetsCompared(compared) => {
                nets::say_nets(self, &compared);
                Task::none()
            }
        }
    }

    fn rail_read_finished(
        &mut self,
        job: u64,
        hold: ReadHold,
        result: Result<Arc<RailRead>, String>,
    ) -> Task<Message> {
        if !self.document_state.rail_rename.is_running(job) {
            return Task::none();
        }
        let read = match result {
            Ok(read) => read,
            Err(why) => {
                self.stop_rail(&RailProblem::ReadFailed(why));
                return Task::none();
            }
        };
        if self.rail_read_is_stale(&hold) {
            return self.read_rail_again(hold);
        }
        if let Some((path, _)) = read.unreadable.first() {
            self.stop_rail(&RailProblem::Unreadable(path.clone()));
            return Task::none();
        }
        let to_check: Vec<(PathBuf, Option<FileStamp>)> =
            read.stamps.iter().map(|(p, s)| (p.clone(), *s)).collect();
        if to_check.is_empty() {
            self.write_running_rail(&read);
            return Task::none();
        }
        if let Some(running) = self.document_state.rail_rename.running.as_mut() {
            running.read = Some(read);
        }
        Task::perform(
            run_blocking(move || disk_changed(&to_check)),
            move |result| Message::from(RailRenameMsg::DiskChecked { job, hold, result }),
        )
    }

    fn rail_disk_checked(
        &mut self,
        job: u64,
        hold: ReadHold,
        result: Result<Vec<PathBuf>, String>,
    ) -> Task<Message> {
        if !self.document_state.rail_rename.is_running(job) {
            return Task::none();
        }
        match result {
            Err(why) => self.stop_rail(&RailProblem::ReadFailed(why)),
            Ok(changed) if !changed.is_empty() || self.rail_read_is_stale(&hold) => {
                return self.read_rail_again(hold);
            }
            Ok(_) => {
                let running = self.document_state.rail_rename.running.as_ref();
                if let Some(read) = running.and_then(|r| r.read.clone()) {
                    self.write_running_rail(&read);
                }
            }
        }
        Task::none()
    }

    /// A document was opened, saved, closed or moved since the read, or the
    /// project is no longer of the state it was read in.
    fn rail_read_is_stale(&self, hold: &ReadHold) -> bool {
        let docs = &self.document_state;
        let epoch = docs.documents_epoch;
        !hold.holds(docs) || (docs.rail_rename.running.as_ref()).is_some_and(|r| r.epoch != epoch)
    }

    /// Read the project of the running rename again, a bounded number of times
    /// and within the time that is left of its first wait.
    fn read_rail_again(&mut self, hold: ReadHold) -> Task<Message> {
        let Some(running) = self.document_state.rail_rename.running.take() else {
            return Task::none();
        };
        let mut rename = running.rename;
        rename.attempts += 1;
        if rename.attempts >= MAX_READS {
            self.refuse_rail(&rename, &RailProblem::Stale);
            return Task::none();
        }
        let job = self.document_state.run_rail_rename(rename, running.project);
        self.start_again_settled(hold, Box::new(RailReading { job }))
    }

    fn stop_rail(&mut self, problem: &RailProblem) {
        if let Some(running) = self.document_state.rail_rename.running.take() {
            self.refuse_rail(&running.rename, problem);
        }
    }

    /// Check the live sheets against the read, then change them.
    fn write_running_rail(&mut self, read: &Arc<RailRead>) {
        let Some(running) = self.document_state.rail_rename.running.take() else {
            return;
        };
        let rename = running.rename;
        let edits = self.rail_members(&rename, read);
        match self.rail_problem(&rename, running.project, &edits) {
            Some(problem) => self.refuse_rail(&rename, &problem),
            None => self.write_rail(&rename, edits, read),
        }
    }

    /// Every sheet holding the rail now: the open ones by their live
    /// document, the closed ones as read, and the sheet typed on.
    fn rail_members(&self, rename: &RailRename, read: &RailRead) -> BTreeMap<PathBuf, ()> {
        let engines = &self.document_state.engines;
        let open = (read.open.iter())
            .filter(|path| {
                (engines.get(*path)).is_some_and(|e| holds_rail(e.document(), &rename.old))
            })
            .cloned();
        open.chain(read.loaded.keys().cloned())
            .chain(std::iter::once(rename.sheet.clone()))
            .map(|path| (path, ()))
            .collect()
    }

    /// Why the rename cannot run: its port changed, or a sheet of the rail is
    /// also part of another open project, whose rail it would split.
    fn rail_problem(
        &self,
        rename: &RailRename,
        project: crate::app::state::ProjectId,
        members: &BTreeMap<PathBuf, ()>,
    ) -> Option<RailProblem> {
        let holds = (self.document_state.engines.get(&rename.sheet)).is_some_and(|engine| {
            let mut symbols = engine.document().symbols.iter();
            symbols.any(|s| s.uuid == rename.port && s.value == rename.old)
        });
        if !holds {
            return Some(RailProblem::PortGone);
        }
        (members.keys())
            .find(|path| self.shared_with_project_other_than(project, path))
            .map(|path| RailProblem::Shared(path.clone()))
    }

    /// One undo group over `edits`, all or nothing, then the net check.
    fn write_rail(
        &mut self,
        rename: &RailRename,
        edits: BTreeMap<PathBuf, ()>,
        read: &Arc<RailRead>,
    ) {
        let write = SheetWrite {
            label: LABEL,
            outcome: "renamed",
            kind: UndoGroupKind::RailRename,
            loaded: &read.loaded,
        };
        let (old, new) = (rename.old.as_str(), rename.new.as_str());
        let check = nets::check_before(self, rename, read);
        let edited = edits.clone();
        let written =
            self.write_sheets_as_group(&write, edits, |doc, _| rail_commands(doc, old, new));
        if written.as_ref().is_ok_and(|sheets| *sheets > 0) {
            nets::queue_check(self, check, &edited);
        }
        match written {
            Ok(sheets) if sheets > 1 => crate::diagnostics::log_info(
                t!(self.ui_state.i18n, ids::PROPERTIES_RAIL_RENAMED,
                    "old" => old,
                    "new" => new,
                    "sheets" => sheets)
                .into_string(),
            ),
            Ok(_) => {}
            Err(refusal) => self.refuse_rail(rename, &RailProblem::from(refusal)),
        }
    }

    /// Say in Messages that nothing changed and why, quoting the typed name.
    /// Kept whole: most reasons follow a full sheet path (#3489).
    pub(super) fn refuse_rail(&self, rename: &RailRename, problem: &RailProblem) {
        let why = problem.why().render(&self.ui_state.i18n);
        crate::diagnostics::log_worded_warning(
            t!(self.ui_state.i18n, ids::PROPERTIES_RAIL_RENAME_REFUSED,
                "old" => rename.old.as_str(),
                "new" => rename.new.as_str(),
                "why" => why.as_str())
            .into_string(),
        );
    }
}
