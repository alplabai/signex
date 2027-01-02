//! Which held documents a rename, a delete or an exclusion of files covers,
//! what goes with the files that are gone, and which project-wide rewrite
//! waits for one, as core operations of [`DocumentState`]. The tabs, windows
//! and typed values that show them are the shell's
//! (`handlers/dock/project_navigation`).

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use anyhow::{Result, anyhow};

use super::document_kinds::{PathTest, document_kinds, draft_kinds};
use super::{CaseFold, DocumentState, LoadedProject, ProjectId};
use crate::app::core::project::paths::{path_is_under, path_key_with, project_pages};
use crate::app::core::undo_groups::UndoGroupSheets;
use crate::app::path_ops::refusal;

impl DocumentState {
    /// Refuse a project-wide rewrite (Annotate, project Replace) while a
    /// rename or delete touches one of `sheets`, a declared page of
    /// `project`, or anything under its folder: a sheet the worker has
    /// already moved is in neither the scanned set nor its unreadable list.
    pub(crate) fn refuse_project_wide_while_path_op<'a>(
        &self,
        project: Option<&LoadedProject>,
        sheets: impl IntoIterator<Item = &'a Path>,
        outcome: &str,
    ) -> Result<()> {
        for path in sheets {
            self.refuse_while_path_op(path, outcome)?;
        }
        for path in project_pages(project) {
            self.refuse_while_path_op(&path, outcome)?;
        }
        let Some(dir) = project.map(LoadedProject::dir) else {
            return Ok(());
        };
        match self.pending_path_ops.blocking_start(dir) {
            Some(conflict) => Err(anyhow!(refusal(&conflict, dir, outcome))),
            None => Ok(()),
        }
    }

    /// The symbol and footprint drafts open at or under `root`.
    pub(crate) fn draft_paths_under(&self, root: &Path, fold: CaseFold) -> Vec<PathBuf> {
        draft_kinds()
            .flat_map(|drafts| drafts.held(self))
            .filter(|p| path_is_under(p, root, fold))
            .collect()
    }

    /// Every path that a path-keyed record names at or under `root`, each
    /// once: tabs, what each kind holds, the active sheet, dirty marks, save
    /// records, undo groups and the autosave keys (an open row's recovery
    /// copy included), and of `shown` those the shell shows by a path of its
    /// own, in an undocked window or a board's mode.
    pub(crate) fn keyed_paths_under(
        &self,
        root: &Path,
        fold: CaseFold,
        shown: &[PathBuf],
    ) -> Vec<PathBuf> {
        let held: Vec<PathBuf> = (document_kinds().into_iter())
            .flat_map(|kind| kind.keyed_paths(self))
            .collect();
        let dirty: Vec<PathBuf> = self.dirty_document_paths().into_iter().collect();
        let mut under: Vec<PathBuf> = (self.tabs.iter().map(|t| &t.path))
            .chain(&held)
            .chain(self.active_path.iter())
            .chain(self.undo_groups.values().flat_map(UndoGroupSheets::paths))
            .chain(shown)
            .chain(&dirty)
            .map(PathBuf::as_path)
            .chain(self.document_saves.record_paths())
            .chain(self.autosave.document_keys())
            .filter(|p| path_is_under(p, root, fold))
            .map(Path::to_path_buf)
            .collect();
        under.sort();
        under.dedup();
        under
    }

    /// The files `is_gone` names were deleted and their tabs closed: what is
    /// held for them goes, with its unsaved marks and save records. Returns
    /// the projects whose notebook went.
    pub(crate) fn drop_deleted(&mut self, is_gone: PathTest<'_>) -> Vec<ProjectId> {
        // The file is gone: a replace that read it earlier must not bring it
        // back.
        self.note_document_written_behind_engines();
        let notebooks = self.drop_held(is_gone);
        self.document_saves.forget_where(is_gone);
        notebooks
    }

    /// The files `is_gone` names were deleted, or left the project with their
    /// edits discarded ([`names_one_of`]), and their tabs are closed: what
    /// every kind holds for them goes with its unsaved marks, so a later
    /// Save All writes nothing for them. Returns the projects whose notebook
    /// went.
    pub(crate) fn drop_held(&mut self, is_gone: PathTest<'_>) -> Vec<ProjectId> {
        let mut notebooks: Vec<_> = self.notebooks.keys().copied().collect();
        for kind in document_kinds() {
            kind.drop_gone(self, is_gone);
        }
        self.discard_documents_where(is_gone);
        notebooks.retain(|id| !self.notebooks.contains_key(id));
        notebooks
    }
}

/// Whether a path names one of `docs`, letter case as `fold` says.
pub(crate) fn names_one_of(docs: &[PathBuf], fold: CaseFold) -> impl Fn(&Path) -> bool + use<> {
    let keys: HashSet<String> = docs.iter().map(|p| path_key_with(p, fold)).collect();
    move |path| keys.contains(&path_key_with(path, fold))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::Signex;
    use crate::app::handlers::menu::export::tests::app_workspace;
    use crate::app::path_ops::PathOpKind;

    /// The sheets asked for, then the pages the project lists, then the rest
    /// of its folder; each is named as it was met.
    #[test]
    fn a_project_wide_rewrite_waits_for_an_operation_in_its_project() {
        let mut docs = app_workspace("/w/foo", &["top.snxsch"]).document_state;
        let asked = Path::new("/w/other/a.snxsch");
        let refused = |docs: &DocumentState, project: Option<&LoadedProject>| {
            docs.refuse_project_wide_while_path_op(project, [asked], "rewritten")
                .err()
                .map(|why| why.to_string())
        };
        assert_eq!(refused(&docs, docs.projects.first()), None);
        for (moving, start) in [
            ("/w/other/a.snxsch", "A delete of a.snxsch"),
            ("/w/foo/top.snxsch", "A delete of top.snxsch"),
            (
                "/w/foo/sub/c.snxsch",
                "A delete of c.snxsch is still running, so foo ",
            ),
        ] {
            let paths = vec![PathBuf::from(moving)];
            let fold = CaseFold::PRESERVE;
            let op = (docs.pending_path_ops).begin(PathOpKind::Delete, paths, fold);
            let why = refused(&docs, docs.projects.first()).expect(moving);
            assert!(why.starts_with(start), "{moving}: {why}");
            // With no project only the sheets asked for are looked at.
            let is_asked = Path::new(moving) == asked;
            assert_eq!(refused(&docs, None).is_some(), is_asked, "{moving}");
            docs.pending_path_ops.finish(op);
        }
    }

    fn docs_with_jobs(paths: &[&str]) -> DocumentState {
        let mut docs = Signex::new().0.document_state;
        for path in paths {
            let path = PathBuf::from(path);
            docs.output_jobs.insert(path.clone(), Default::default());
            docs.mark_document_dirty(&path);
        }
        docs
    }

    fn held(docs: &DocumentState) -> Vec<PathBuf> {
        let mut held: Vec<_> = docs.output_jobs.keys().cloned().collect();
        held.sort();
        held
    }

    #[test]
    fn a_cover_names_a_path_the_shell_shows_once_and_only_under_the_root() {
        let docs = docs_with_jobs(&["/w/lib/a.snxout", "/w/b.snxout"]);
        let shown = ["/w/lib/a.snxout", "/w/lib/c.snxpcb", "/w/d.snxsch"].map(PathBuf::from);
        let covered = docs.keyed_paths_under(Path::new("/w/lib"), CaseFold::PRESERVE, &shown);
        assert_eq!(
            covered,
            ["/w/lib/a.snxout", "/w/lib/c.snxpcb"].map(PathBuf::from)
        );
    }

    #[test]
    fn a_deleted_document_goes_with_its_unsaved_mark_and_no_other_does() {
        let mut docs = docs_with_jobs(&["/w/a.snxout", "/w/b.snxout"]);
        let notebooks = docs.drop_deleted(&|path| path == Path::new("/w/a.snxout"));
        assert!(notebooks.is_empty());
        let left = PathBuf::from("/w/b.snxout");
        assert_eq!(held(&docs), std::slice::from_ref(&left));
        assert!(!docs.is_document_dirty(Path::new("/w/a.snxout")));
        assert!(docs.is_document_dirty(&left));
    }

    #[test]
    fn an_exclusion_matches_the_letter_case_only_where_the_volume_keeps_it() {
        let named = ["/w/A.SNXOUT".into()];
        let mut docs = docs_with_jobs(&["/w/a.snxout"]);
        docs.drop_held(&names_one_of(&named, CaseFold::PRESERVE));
        assert_eq!(held(&docs).len(), 1, "another file where case counts");
        docs.drop_held(&names_one_of(&named, CaseFold::FOLD));
        assert!(held(&docs).is_empty());
    }
}
