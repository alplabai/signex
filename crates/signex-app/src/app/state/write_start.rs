//! May a write that is no plain save begin now (ADR-0006), as core operations
//! of [`DocumentState`]: a file written with no document open for it, a
//! restore's replacement, a command's write, a library's file, and a symbol's
//! or footprint's save over one still running. Each refuses or waits as its
//! own kind does. Plain saves are `save_plan.rs`; the shell runs the writes.

use std::path::{Path, PathBuf};

use anyhow::Result;
use signex_commands::admission::{ScopeRefusal, ScopeTarget, Subject};
use signex_io::StoreKey;

use super::save_plan::{SAVE_DOCUMENT, is_within_write_roots};
use super::scope::{CaseFold, rebase_under};
use super::{AdmittedSave, DocumentState, FileSaveAnswers, ProjectId, SaveCause, SavePlace};
use crate::app::core::ports::admission::{Action, Admitted, EffectTarget, NotAdmitted};
use crate::app::core::unbound_save::UnboundSave;
use crate::app::root_binding::folder_key;
use crate::persist::FileWriteTicket;

/// Why a shell that installed no ports saves nothing.
pub(crate) fn no_store() -> anyhow::Error {
    anyhow::anyhow!("nothing was written: no document store is installed")
}

/// How the write of a file no open document's save makes goes.
pub(crate) enum FileWritePlan {
    /// It is written now, under this stamp.
    Write(Box<AdmittedSave>),
    /// It waits for the write of its file still running, or for the bind of
    /// its project's folder; the shell keeps its bytes under the ticket.
    Waits(FileWriteTicket),
    /// Not begun: it was made from other documents, and a tab holds the file.
    OpenInTab,
}

/// Why a file is not let into its project's folder.
#[derive(Debug)]
pub(crate) enum NotLetIn {
    /// The folder's bind has not come back yet.
    Binding,
    NoKey,
    Unbound(UnboundSave),
    Refused(NotAdmitted),
}

impl NotLetIn {
    /// The reason alone, for a job on a file that is already saved.
    pub(crate) fn reason(&self) -> String {
        match self {
            Self::Binding => {
                "its project folder is still being bound, try again in a moment".to_owned()
            }
            Self::NoKey => "it cannot be named as a store key".to_owned(),
            Self::Unbound(unbound) => format!(
                "its project folder {} is not bound for writing ({})",
                unbound.folder.display(),
                unbound.why()
            ),
            Self::Refused(refused) => refused.to_string(),
        }
    }

    /// What a refused save of the file at `path` says.
    pub(crate) fn of_save(self, path: &Path) -> anyhow::Error {
        let path = path.display();
        match self {
            Self::Binding => anyhow::anyhow!(
                "{path} was not saved: its project folder is still being bound. Save again in a moment."
            ),
            Self::NoKey => anyhow::anyhow!("{path} cannot be named as a store key"),
            Self::Unbound(unbound) => unbound.into(),
            Self::Refused(refused) => {
                anyhow::anyhow!("{path} was not saved: it was not admitted: {refused}")
            }
        }
    }
}

/// A save of a symbol or footprint, as it was asked.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum PrimitiveAsk {
    Save {
        cause: SaveCause,
        agent_asked: bool,
    },
    /// It comes from the person's dialog only.
    SaveAs,
    /// The conflict card's Overwrite, the person's choice.
    Overwrite,
}

impl PrimitiveAsk {
    pub(crate) fn cause(self) -> SaveCause {
        match self {
            Self::Save { cause, .. } => cause,
            Self::SaveAs | Self::Overwrite => SaveCause::Explicit,
        }
    }

    pub(crate) fn is_agents(self) -> bool {
        matches!(
            self,
            Self::Save {
                agent_asked: true,
                ..
            }
        )
    }

    /// Whether the file is written whole, over what it holds. Every other
    /// save merges into it, and only such a one moves the library rows that
    /// use what it writes.
    pub(crate) fn replaces_the_file(self) -> bool {
        self == Self::SaveAs
    }

    /// Whether it writes over another writer's change to the same symbol or
    /// footprint (#3197).
    pub(crate) fn overwrites_their_changes(self) -> bool {
        self == Self::Overwrite
    }
}

/// How that save goes.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum PrimitiveStart {
    Now,
    /// It runs when the one still running ends; `is_news` when this ask
    /// changed what waits.
    AfterTheRunning {
        is_news: bool,
    },
}

/// The key a file at `path`, which `project_owning` found in the open project
/// of `dir`, is admitted under. `dir` is spelled as given: a library opened
/// under another case, or through a `..`, is still in the bound folder.
pub(crate) fn key_in_project(dir: &Path, path: &Path) -> Option<StoreKey> {
    folder_key(&rebase_under(path, dir, dir))
}

impl SavePlace {
    /// Whether the bind of its project's folder still runs.
    fn is_binding(&self, is_binding: impl Fn(ProjectId) -> bool) -> bool {
        self.project.is_some_and(is_binding)
    }
}

impl DocumentState {
    /// How `asked_by`'s write of `path` goes, a file no open document's save
    /// writes. `derived` is the case rule of its path when the write is a
    /// block diagram made from the sheets: one open in a tab is not written
    /// under it (#4508), whatever else the write would wait for or be refused
    /// for. Then a project folder that moves, then the store. It is asked
    /// again each time a write that waited would begin.
    pub(crate) fn plan_unopened_write(
        &mut self,
        path: &Path,
        asked_by: &Subject,
        derived: Option<CaseFold>,
        answers: FileSaveAnswers<'_>,
    ) -> Result<FileWritePlan> {
        if derived.is_some_and(|fold| self.open_diagram_at(path, fold).is_some()) {
            return Ok(FileWritePlan::OpenInTab);
        }
        if let Some(moves) = self.folder_moves(path, answers.moved_away.as_ref()) {
            anyhow::bail!(moves.line(path, "write"));
        }
        let store = answers.store;
        self.plan_file_write(path, asked_by, store.has_store, store.is_binding)
    }

    /// The store's part of [`Self::plan_unopened_write`]. `has_store` is
    /// whether the shell installed one, `is_binding` as in
    /// [`Self::plan_save`]. One that waits takes a ticket here.
    fn plan_file_write(
        &mut self,
        path: &Path,
        asked_by: &Subject,
        has_store: bool,
        is_binding: impl Fn(ProjectId) -> bool,
    ) -> Result<FileWritePlan> {
        if self.document_saves.is_store_write_overdue(path) {
            anyhow::bail!(
                "{} was not written: the store has not answered the last write of that file yet",
                path.display()
            );
        }
        if !self.document_saves.is_store_writing(path) {
            if !has_store {
                return Err(no_store());
            }
            let place = self.save_place(path, None);
            if !place.is_binding(is_binding) {
                let asked_by = asked_by.clone();
                return (self.admit_save(path, &place, asked_by, EffectTarget::Exact))
                    .map(|save| FileWritePlan::Write(Box::new(save)));
            }
        }
        Ok(FileWritePlan::Waits(self.document_saves.hold_file_write()))
    }

    /// The writes that waited, in the order they were asked; each is planned
    /// again, and one that still must wait takes a new ticket.
    pub(crate) fn take_waiting_file_writes(&mut self) -> Vec<FileWriteTicket> {
        self.document_saves.take_file_writes()
    }

    /// The stamp under which `asked_by` replaces the open document's file at
    /// `path` with other content. Refused while it is not known what the
    /// write would replace or whether it may write.
    pub(crate) fn admit_replace(
        &self,
        path: &Path,
        asked_by: Subject,
        is_binding: impl Fn(ProjectId) -> bool,
    ) -> Result<AdmittedSave> {
        let place = self.save_place(path, None);
        anyhow::ensure!(
            !place.is_binding(is_binding),
            "its project folder is still being bound; try again in a moment"
        );
        anyhow::ensure!(
            self.document_saves.lost_store_write(path).is_none(),
            "its last write was not answered, so what its file holds is not known; save it \
             first, then restore"
        );
        self.admit_save(path, &place, asked_by, EffectTarget::Exact)
    }

    /// The stamp of a write `asked_by`'s command makes of `path`. It never
    /// waits: the command is refused and run again.
    pub(crate) fn admit_command_write(
        &self,
        path: &Path,
        asked_by: &Subject,
        is_binding: impl Fn(ProjectId) -> bool,
    ) -> Result<AdmittedSave> {
        let place = self.save_place(path, None);
        if self.document_saves.is_store_writing(path) || place.is_binding(is_binding) {
            anyhow::bail!(
                "{} was not written: a save of it, or the opening of its project, has not \
                 finished; run the command again",
                path.display()
            );
        }
        self.admit_save(path, &place, asked_by.clone(), EffectTarget::Exact)
    }

    /// Whether `asked_by` may write the file `path` of a library: the stamp
    /// for its claim, `None` for a file of no open project. It never waits
    /// for a bind.
    pub(crate) fn let_into_project_folder(
        &self,
        path: &Path,
        asked_by: &Subject,
        is_binding: impl Fn(ProjectId) -> bool,
    ) -> Result<Option<Admitted>, NotLetIn> {
        let Some(project) = self.project_owning(path) else {
            return Ok(None);
        };
        let id = project.id;
        if is_binding(id) {
            return Err(NotLetIn::Binding);
        }
        let key = key_in_project(project.dir(), path).ok_or(NotLetIn::NoKey)?;
        let action = Action::of(crate::command::catalog::metadata_for_str(SAVE_DOCUMENT));
        let (target, on) = (
            ScopeTarget::ProjectReference,
            EffectTarget::Exact(key.clone()),
        );
        match self.admit_document_command(asked_by, &action, Some(id), target, on) {
            // A whole-store scope is made of every bound root: one of them
            // must hold this file.
            Ok(admitted) if is_within_write_roots(&admitted, &key) => Ok(Some(admitted)),
            Ok(_) | Err(NotAdmitted::Scope(ScopeRefusal::RootNotBound(_))) => {
                Err(NotLetIn::Unbound(UnboundSave {
                    project: Some(id),
                    sheet: path.to_path_buf(),
                    folder: project.dir().to_path_buf(),
                    reason: self.admission.project_refusal(id).cloned(),
                }))
            }
            Err(refused) => Err(NotLetIn::Refused(refused)),
        }
    }

    /// How the save `ask` of the symbol or footprint at `path` goes while
    /// another of it may still run: a plain one is queued behind it, a Save
    /// As and an Overwrite are refused. While the file is restored or its
    /// branch is switched, none is queued; an Overwrite is refused for that
    /// when it starts.
    pub(crate) fn plan_primitive_save(
        &mut self,
        path: &Path,
        ask: PrimitiveAsk,
    ) -> Result<PrimitiveStart> {
        if !ask.overwrites_their_changes() {
            self.refuse_save_while_restoring(path)?;
        }
        if !self.document_saves.is_saving(path) {
            return Ok(PrimitiveStart::Now);
        }
        let file = path.display();
        let agent_asked = match ask {
            PrimitiveAsk::Save { agent_asked, .. } => agent_asked,
            PrimitiveAsk::SaveAs => {
                anyhow::bail!("{file}: a save is still running; try again once it finishes")
            }
            PrimitiveAsk::Overwrite => {
                anyhow::bail!("{file}: a save is still running; save again once it finishes")
            }
        };
        let Some(asker) = self.primitive_save_generation(path) else {
            anyhow::bail!("no open editor backs {file}; close the tab and reopen it");
        };
        let is_news =
            (self.document_saves).queue_follow_up_asked(PathBuf::from(path), asker, agent_asked);
        Ok(PrimitiveStart::AfterTheRunning { is_news })
    }

    /// The generation of the open symbol or footprint at `path`: what its
    /// last save was begun as.
    pub(crate) fn primitive_save_generation(&self, path: &Path) -> Option<u64> {
        let symbol = self.symbol_editors.get(path);
        let footprint = self.footprint_editors.get(path);
        (symbol.map(|editor| editor.draft.save_generation))
            .or_else(|| footprint.map(|editor| editor.draft.save_generation))
    }
}

#[cfg(test)]
#[path = "write_start_tests.rs"]
mod tests;
