//! Library writes on the save ledger and admission (#2326, write-ledger.md,
//! Stage D): a write of a library inside an open project is admitted for the
//! subject that asked and counted as saving. Its library's adapter still does
//! the IO, in its write order. A library outside every open project keeps
//! only that order.

use std::path::{Path, PathBuf};

use signex_commands::admission::{ScopeRefusal, ScopeTarget, Subject};
use signex_io::OriginClass;

use crate::app::Signex;
use crate::app::core::ports::admission::{Action, EffectTarget, NotAdmitted};
use crate::app::handlers::document_files::UnboundSave;
use crate::app::root_binding::folder_key;
use crate::library::writes::{Turn, WritePermit};

/// The catalog row a library write is admitted as.
const SAVE_DOCUMENT: &str = "save_document";

impl Signex {
    /// Who asks for the library write this update starts.
    pub(crate) fn library_write_asker(&self) -> Subject {
        library_write_asker(self)
    }

    /// Leave for `asked_by` to write the library at `library_path`, or why
    /// not. Asked before any draft is marked as saving.
    pub(crate) fn admit_library_write(
        &self,
        library_path: &Path,
        asked_by: Subject,
    ) -> anyhow::Result<WritePermit> {
        admit_library_write(self, library_path, asked_by)
    }

    /// [`Self::admit_library_write`] for an edit in the window. A refusal is
    /// said in Messages, and an unbound project folder raises the card with
    /// its way out; the text is for the form that keeps what was typed.
    pub(crate) fn permit_library_write(
        &mut self,
        library_path: &Path,
    ) -> Result<WritePermit, String> {
        permit_library_write(self, library_path)
    }

    /// Whether `asked_by` may save `path`: refused when it lies in an open
    /// project whose folder is not bound for writing.
    pub(crate) fn admit_into_project_folder(
        &self,
        path: &Path,
        asked_by: &Subject,
    ) -> anyhow::Result<()> {
        admit_into_project_folder(self, path, asked_by)
    }

    /// The next turn in the write order of the library at `root`, counted as
    /// saving while it lives when an open project holds the library.
    pub(crate) fn library_write_turn(&mut self, root: &Path) -> Turn {
        library_write_turn(self, root)
    }
}

/// Whether `subject` is an agent.
pub(super) fn is_agent(subject: &Subject) -> bool {
    subject.origin() == OriginClass::Agent
}

/// `error`, for a Save As of the file `from`: the way out of an unbound
/// folder is then another pick, not a copy of the project.
pub(super) fn for_save_as(error: anyhow::Error, from: Option<&Path>) -> anyhow::Error {
    match (error.downcast::<UnboundSave>(), from) {
        (Ok(unbound), Some(from)) => UnboundSave {
            project: None,
            sheet: from.to_path_buf(),
            ..unbound
        }
        .into(),
        (Ok(unbound), None) => unbound.into(),
        (Err(error), _) => error,
    }
}

fn library_write_asker(app: &Signex) -> Subject {
    app.subject_of(&app.agent.origin)
}

fn admit_library_write(
    app: &Signex,
    library_path: &Path,
    asked_by: Subject,
) -> anyhow::Result<WritePermit> {
    app.refuse_save_while_path_op(library_path)?;
    app.refuse_while_project_moves(library_path, "save")?;
    app.refuse_during_branch_switch(library_path)?;
    app.admit_into_project_folder(library_path, &asked_by)?;
    let docs = &app.document_state;
    let claim =
        (docs.project_owning(library_path)).map(|_| docs.document_saves.claim(library_path));
    Ok(WritePermit { asked_by, claim })
}

fn permit_library_write(app: &mut Signex, library_path: &Path) -> Result<WritePermit, String> {
    let asked_by = app.library_write_asker();
    let error = match app.admit_library_write(library_path, asked_by) {
        Ok(permit) => return Ok(permit),
        Err(error) => error,
    };
    if UnboundSave::find(&error).is_some() {
        app.report_save_failure("Failed to save the library", &error);
    } else {
        crate::diagnostics::log_warning(format!("{error:#}"));
    }
    app.sync_diagnostics_panel_ctx();
    Err(format!("{error:#}"))
}

fn admit_into_project_folder(app: &Signex, path: &Path, asked_by: &Subject) -> anyhow::Result<()> {
    // A shell without ports admits nothing, as for every save.
    if app.effect_ports.is_none() {
        return Ok(());
    }
    let Some(project) = app.document_state.project_owning(path) else {
        return Ok(());
    };
    let id = project.id;
    if app.agent.journal_binds_running.contains(&id) {
        anyhow::bail!(
            "{} was not saved: its project folder is still being bound. Save again in a moment.",
            path.display()
        );
    }
    let key = folder_key(&spelled_below(project.dir(), path))
        .ok_or_else(|| anyhow::anyhow!("{} cannot be named as a store key", path.display()))?;
    let admission = &app.document_state.admission;
    let admitted = admission.admit(
        asked_by,
        &Action::of(crate::command::catalog::metadata_for_str(SAVE_DOCUMENT)),
        None,
        Some(id),
        ScopeTarget::ProjectReference,
        EffectTarget::Exact(key.clone()),
    );
    match admitted {
        // A whole-store scope is made of every bound root: one of them must
        // hold this file.
        Ok(admitted)
            if (admitted.scope().confine().write().iter()).any(|root| key.starts_with(root)) =>
        {
            Ok(())
        }
        Ok(_) | Err(NotAdmitted::Scope(ScopeRefusal::RootNotBound(_))) => Err(UnboundSave {
            project: Some(id),
            sheet: path.to_path_buf(),
            folder: project.dir().to_path_buf(),
            reason: admission.project_refusal(id).cloned(),
        }
        .into()),
        Err(refused) => Err(anyhow::anyhow!(
            "{} was not saved: it was not admitted: {refused}",
            path.display()
        )),
    }
}

/// `path`, which lies under `dir`, with `dir` spelled as given: a library
/// opened under another case is still in the bound folder.
fn spelled_below(dir: &Path, path: &Path) -> PathBuf {
    let below = path.components().skip(dir.components().count());
    dir.components().chain(below).collect()
}

fn library_write_turn(app: &mut Signex, root: &Path) -> Turn {
    let docs = &app.document_state;
    let claim = (docs.project_owning(root)).map(|_| docs.document_saves.claim(root));
    app.library.writes.turn(root).holding(claim)
}
