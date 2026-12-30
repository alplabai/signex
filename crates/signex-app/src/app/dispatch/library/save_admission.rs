//! Library writes on the save ledger and admission (#2326, write-ledger.md,
//! Stage D): a write of a library inside an open project is admitted for the
//! subject that asked, counted as saving, and takes the library's order slot
//! while it writes. A library outside every open project keeps only its own
//! write order. The permit carries the way to the open library: the worker
//! asks the library store under the claim's stamp, or under a library's own
//! where there is no claim.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use signex_commands::admission::{ScopeRefusal, ScopeTarget, Subject};
use signex_io::{OriginClass, StoreKey};

use crate::app::Signex;
use crate::app::core::ports::admission::{Action, Admitted, EffectTarget, NotAdmitted};
use crate::app::handlers::document_files::UnboundSave;
use crate::app::root_binding::folder_key;
use crate::library::access::LibraryAsker;
use crate::library::writes::WritePermit;

/// The catalog row a library write is admitted as.
const SAVE_DOCUMENT: &str = "save_document";

impl Signex {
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
    /// project whose folder is not bound for writing. The stamp goes into the
    /// write's `SaveClaim`; `None` where nothing is admitted, a file of no
    /// open project.
    pub(crate) fn admit_into_project_folder(
        &self,
        path: &Path,
        asked_by: &Subject,
    ) -> anyhow::Result<Option<Admitted>> {
        admit_into_project_folder(self, path, asked_by)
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

fn admit_library_write(
    app: &Signex,
    library_path: &Path,
    asked_by: Subject,
) -> anyhow::Result<WritePermit> {
    app.refuse_save_while_path_op(library_path)?;
    app.refuse_while_project_moves(library_path, "save")?;
    app.refuse_during_branch_switch(library_path)?;
    let stamp = app.admit_into_project_folder(library_path, &asked_by)?;
    let docs = &app.document_state;
    let claim =
        (docs.project_owning(library_path)).map(|_| docs.document_saves.claim(library_path, stamp));
    let asker = LibraryAsker::new(&docs.admission, &docs.projects, asked_by.clone());
    let library = (app.library).access_to_write(library_path, &asker, claim.as_ref());
    Ok(WritePermit {
        asked_by,
        claim,
        library: library.map(Arc::new),
    })
}

fn permit_library_write(app: &mut Signex, library_path: &Path) -> Result<WritePermit, String> {
    let asked_by = app.command_subject();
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

fn admit_into_project_folder(
    app: &Signex,
    path: &Path,
    asked_by: &Subject,
) -> anyhow::Result<Option<Admitted>> {
    // A shell without ports admits nothing, as for every save.
    if app.effect_ports.is_none() {
        return Ok(None);
    }
    let Some(project) = app.document_state.project_owning(path) else {
        return Ok(None);
    };
    let id = project.id;
    if app.agent.journal_binds_running.contains(&id) {
        anyhow::bail!(
            "{} was not saved: its project folder is still being bound. Save again in a moment.",
            path.display()
        );
    }
    let key = key_in_project(project.dir(), path)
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
            Ok(Some(admitted))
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

/// The key a file at `path` in the open project of `dir` is admitted under.
pub(crate) fn key_in_project(dir: &Path, path: &Path) -> Option<StoreKey> {
    folder_key(&spelled_below(dir, path))
}

/// `path`, which lies under `dir`, with `dir` spelled as given: a library
/// opened under another case is still in the bound folder.
fn spelled_below(dir: &Path, path: &Path) -> PathBuf {
    let below = path.components().skip(dir.components().count());
    dir.components().chain(below).collect()
}
