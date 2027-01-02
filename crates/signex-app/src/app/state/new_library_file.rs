//! May a new symbol or footprint file be written (ADR-0006), as core
//! operations of [`DocumentState`]: first what its place says, then what the
//! extension that may hold its project says. That a file is there already is
//! found by the write itself. The shell words the refusals and writes; its
//! side is `dispatch/library/registration.rs`.

use std::path::{Path, PathBuf};

use signex_commands::admission::Subject;

use super::{DocumentState, MovedProjectDir, NotLetIn, StepLease, StoreAnswers};
use crate::app::core::ports::admission::Admitted;
use crate::app::core::unbound_save::UnboundSave;
use crate::persist::SaveClaim;

/// What the disk and the store say about the place of a new file.
pub(crate) struct NewFileAnswers<'a> {
    /// The folder a rename moved away from the file, while it is gone from
    /// the disk ([`super::SaveStart::moved_away`]).
    pub(crate) moved_away: Option<&'a MovedProjectDir>,
    pub(crate) store: StoreAnswers<'a>,
}

/// A new file whose place takes it; the lease of its project is asked next
/// ([`DocumentState::claim_new_library_file`]).
#[derive(Debug)]
pub(crate) struct NewLibraryFile {
    path: PathBuf,
    /// `None` where nothing is admitted: no store, or a file of no project.
    stamp: Option<Admitted>,
}

/// Why a new file is not created.
#[derive(Debug)]
pub(crate) enum NotCreated {
    /// Its project's folder is not bound for writing; the card offers a way
    /// out.
    Unbound(UnboundSave),
    Said(String),
}

impl DocumentState {
    /// Whether the place of the new file at `path` takes it, asked in this
    /// order: a rename of its project's folder, a rename or delete of the
    /// file, a branch switch, and whether `asked_by` may write there.
    pub(crate) fn plan_new_library_file(
        &self,
        path: &Path,
        asked_by: &Subject,
        answers: &NewFileAnswers<'_>,
    ) -> Result<NewLibraryFile, NotCreated> {
        if let Some(moves) = self.folder_moves(path, answers.moved_away) {
            return Err(NotCreated::Said(moves.line(path, "create")));
        }
        self.refuse_while_path_op(path, "created")
            .and_then(|()| self.refuse_during_branch_switch(path))
            .map_err(|why| NotCreated::Said(format!("{why:#}")))?;
        let stamp = if answers.store.has_store {
            self.let_into_project_folder(path, asked_by, answers.store.is_binding)
                .map_err(|refused| match refused {
                    NotLetIn::Unbound(unbound) => NotCreated::Unbound(unbound),
                    other => NotCreated::Said(format!("{:#}", other.of_save(path))),
                })?
        } else {
            None
        };
        Ok(NewLibraryFile {
            path: path.to_path_buf(),
            stamp,
        })
    }

    /// The claim under which `file` is written; `None` when its project,
    /// which will list it, is held (#3076).
    pub(crate) fn claim_new_library_file(
        &self,
        file: NewLibraryFile,
        lease: StepLease,
    ) -> Option<SaveClaim> {
        (!lease.is_held()).then(|| self.document_saves.claim(&file.path, file.stamp))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::agent::journal::tests_support::bound_project;
    use crate::app::handlers::menu::export::tests::app_workspace;
    use crate::app::path_ops::PathOpKind;
    use crate::app::state::{CaseFold, ProjectId};

    const FREE: fn(ProjectId) -> bool = |_| false;
    const BINDING: fn(ProjectId) -> bool = |_| true;
    const FILE: &str = "/w/foo/Mine.snxsym";

    fn answers<'a>(has_store: bool, is_binding: &'a fn(ProjectId) -> bool) -> NewFileAnswers<'a> {
        NewFileAnswers {
            moved_away: None,
            store: StoreAnswers {
                has_store,
                is_binding,
            },
        }
    }

    fn said(result: Result<NewLibraryFile, NotCreated>) -> String {
        match result {
            Err(NotCreated::Said(line)) => line,
            other => panic!("expected a line, got {other:?}"),
        }
    }

    /// With every refusal true at once, each is named once the one before it
    /// has passed.
    #[test]
    fn the_first_reason_of_the_order_is_named() {
        let app = app_workspace("/w/foo", &[]);
        let asked_by = app.window_subject();
        let mut docs = app.document_state;
        let file = Path::new(FILE);
        let project = docs.projects[0].id;
        docs.project_folder_renames.insert(project);
        let op = (docs.pending_path_ops).begin(
            PathOpKind::Rename,
            vec![FILE.into()],
            CaseFold::PRESERVE,
        );
        docs.branch_switch = Some("/w/foo".into());
        let plan = |docs: &DocumentState, is_binding| {
            docs.plan_new_library_file(file, &asked_by, &answers(true, is_binding))
        };

        let why = said(plan(&docs, &BINDING));
        assert!(why.starts_with(&format!("Cannot create {FILE} ")), "{why}");
        docs.project_folder_renames.clear();
        let why = said(plan(&docs, &BINDING));
        assert!(why.contains("was not created"), "{why}");
        assert!(docs.pending_path_ops.finish(op));
        let why = said(plan(&docs, &BINDING));
        assert!(why.contains("A branch switch of"), "{why}");
        docs.branch_switch = None;
        let why = said(plan(&docs, &BINDING));
        assert!(why.contains("is still being bound"), "{why}");
        let unbound = plan(&docs, &FREE);
        assert!(
            matches!(unbound, Err(NotCreated::Unbound(_))),
            "{unbound:?}"
        );
    }

    #[test]
    fn a_folder_that_moved_away_is_not_made_again() {
        let app = app_workspace("/w/foo", &[]);
        let asked_by = app.window_subject();
        let moved = MovedProjectDir {
            old: "/w/old".into(),
            new: "/w/foo".into(),
            fold: CaseFold::PRESERVE,
        };
        let answers = NewFileAnswers {
            moved_away: Some(&moved),
            ..answers(false, &FREE)
        };
        let file = Path::new("/w/old/Mine.snxsym");
        let plan = (app.document_state).plan_new_library_file(file, &asked_by, &answers);
        let why = said(plan);
        assert!(why.contains("was renamed to /w/foo"), "{why}");
    }

    /// The lease is asked about a file whose place takes it, and a held
    /// project leaves no claim behind.
    #[test]
    fn a_file_is_claimed_only_when_its_project_is_not_held() {
        let dir = tempfile::tempdir().expect("dir");
        let mut app = app_workspace(&dir.path().to_string_lossy(), &[]);
        bound_project(&mut app, dir.path());
        let asked_by = app.window_subject();
        let docs = &app.document_state;
        let file = dir.path().join("Mine.snxsym");
        let plan = || {
            docs.plan_new_library_file(&file, &asked_by, &answers(true, &FREE))
                .expect("its place takes it")
        };
        assert!(plan().stamp.is_some(), "admitted");

        let held = docs.claim_new_library_file(plan(), StepLease::Held);
        assert!(held.is_none());
        let claim = docs.claim_new_library_file(plan(), StepLease::Granted);
        assert!(claim.is_some());
    }

    #[test]
    fn nothing_is_admitted_without_a_store() {
        let app = app_workspace("/w/foo", &[]);
        let asked_by = app.window_subject();
        let docs = &app.document_state;
        let plan =
            docs.plan_new_library_file(Path::new(FILE), &asked_by, &answers(false, &BINDING));
        assert!(plan.expect("goes").stamp.is_none());
    }
}
