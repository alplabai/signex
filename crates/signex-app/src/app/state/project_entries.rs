//! What a project lists after a file it lists was saved under another name,
//! renamed or removed, and whether the project is then unsaved, as core
//! operations of [`DocumentState`]. Whether an extension holds the project
//! file is the caller's answer; what Messages says is the shell's. Files
//! added to a project are in `project_files.rs`.

use std::path::{Path, PathBuf};

use signex_types::project::LibraryEntryKind;

use super::library_entry::{entry_resolves_to, library_entry_location};
use super::sheet_prefixes::rekey_sheet_prefix;
use super::{CaseFold, DocumentState, LoadedProject, ProjectId};
use crate::app::core::project::paths::path_key_with;
use crate::app::project_entry_disk::{EntryPatch, remove_entries, repoint_entries};

/// What a Save As does to the project that holds the sheet.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum SaveAsListing {
    /// The new file lies outside the project or in another folder: a copy
    /// that is not part of the project.
    Outside,
    /// The project lists the new file already.
    AlreadyListed,
    /// The project does not list the sheet; open parents may follow.
    NotListed,
    /// The project file is held (#3076).
    Held,
    /// The project's entry moves to the new file.
    Lists,
}

impl SaveAsListing {
    /// What a Save As of `from` to `to` does to `project`, were its file not
    /// held.
    pub(crate) fn of(project: &LoadedProject, from: &Path, to: &Path) -> Self {
        let (dir, fold) = (project.dir(), project.case_fold);
        if !beside_in_project(dir, fold, from, to) {
            return Self::Outside;
        }
        let listed = |target: &Path| {
            (project.data.sheets.iter()).any(|s| entry_resolves_to(dir, &s.filename, target, fold))
        };
        if listed(to) {
            return Self::AlreadyListed;
        }
        if !listed(from) {
            return Self::NotListed;
        }
        Self::Lists
    }

    /// A held project file is not re-pointed (#3076): the new file is a copy
    /// outside the project.
    pub(crate) fn when_held(self, held: bool) -> Self {
        if held && self == Self::Lists {
            Self::Held
        } else {
            self
        }
    }
}

/// Whether `to` lies inside the project folder `dir` in the folder `from` is
/// in: only such a Save As re-points the project's entry.
fn beside_in_project(dir: &Path, fold: CaseFold, from: &Path, to: &Path) -> bool {
    let (_, location) = library_entry_location(dir, to, fold);
    let same_folder = from
        .parent()
        .zip(to.parent())
        .is_some_and(|(a, b)| path_key_with(a, fold) == path_key_with(b, fold));
    location == LibraryEntryKind::ProjectLocal && same_folder
}

impl DocumentState {
    /// Project `id` lists `to` wherever it listed `from`, in the same folder.
    /// It is then unsaved, unless its saved file took the change
    /// (`is_patched`). `true` when it listed `from`.
    pub(crate) fn repoint_listed_file(
        &mut self,
        id: ProjectId,
        from: &Path,
        to: &Path,
        is_patched: bool,
    ) -> bool {
        let Some(loaded) = self.project_by_id_mut(id) else {
            return false;
        };
        let new_name = to
            .file_name()
            .map_or_else(String::new, |n| n.to_string_lossy().into_owned());
        let (dir, fold) = (loaded.dir().to_path_buf(), loaded.case_fold);
        let changed = repoint_entries(&mut loaded.data, &dir, from, &new_name, fold);
        if changed && !is_patched {
            self.mark_project_unsaved(id);
        }
        changed
    }

    /// `from` was renamed to `to`, and `patch` says what became of the saved
    /// project file: project `id` lists the new name and a sheet's custom
    /// prefix (#3458) follows it. `None` when the project is not open.
    pub(crate) fn follow_renamed_file(
        &mut self,
        id: ProjectId,
        from: &Path,
        to: &Path,
        patch: &EntryPatch,
    ) -> Option<RenamedFile> {
        let project_file = self.project_by_id(id)?.path.clone();
        let is_patched = matches!(patch, EntryPatch::Patched(..));
        let is_listed = self.repoint_listed_file(id, from, to, is_patched);
        if let EntryPatch::Patched(bytes, read) = patch {
            self.note_project_patched(&project_file, bytes, *read);
        }
        let has_other_edits = self.is_document_dirty(&project_file);
        let moved_prefix = self.project_by_id_mut(id).is_some_and(|loaded| {
            let (dir, fold) = (loaded.dir().to_path_buf(), loaded.case_fold);
            rekey_sheet_prefix(&mut loaded.data, &dir, fold, from, to)
        });
        if moved_prefix {
            // The saved file was patched for the page list only.
            self.mark_project_unsaved(id);
        }
        Some(RenamedFile {
            project_file,
            is_listed,
            has_other_edits,
            moved_prefix,
        })
    }

    /// `target` was deleted, or is to leave project `id`: the project lists it
    /// no more, and its next save does not create it as a library either. It
    /// is then unsaved, unless its saved file took the change (`is_patched`).
    /// `true` when it had `target`.
    pub(crate) fn drop_listed_file(
        &mut self,
        id: ProjectId,
        target: &Path,
        is_patched: bool,
    ) -> bool {
        let Some(loaded) = self.project_by_id_mut(id) else {
            return false;
        };
        let (dir, fold) = (loaded.dir().to_path_buf(), loaded.case_fold);
        // By resolved path, not file name: a sheet registered from a
        // subdirectory is `sub/Power.snxsch` (#1367).
        let was_listed = remove_entries(&mut loaded.data, &dir, target, fold);
        // One added and removed before a save created it.
        let pending_before = loaded.pending_libraries.len();
        (loaded.pending_libraries).retain(|_, spec| spec.lib_path != target);
        let changed = was_listed || loaded.pending_libraries.len() != pending_before;
        if changed && !is_patched {
            self.mark_project_unsaved(id);
        }
        changed
    }

    /// An undone rename or delete could not put an entry back in the saved
    /// file of the project at `project`: a save has to, so an open project
    /// is unsaved.
    pub(crate) fn note_entry_lost_on_disk(&mut self, project: &Path) {
        if self.projects.iter().any(|p| p.path == project) {
            self.mark_document_dirty(project);
        }
    }
}

/// What the rename of a file changed in its project.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct RenamedFile {
    pub(crate) project_file: PathBuf,
    /// The project listed the file.
    pub(crate) is_listed: bool,
    /// The project was unsaved before the sheet's prefix moved.
    pub(crate) has_other_edits: bool,
    /// The sheet's custom prefix is stored under its new name, unsaved.
    pub(crate) moved_prefix: bool,
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use super::*;
    use crate::app::handlers::menu::export::tests::app_workspace;
    use crate::persist::ContentHash;

    /// Project `/w/foo` listing `top.snxsch` and `sub/power.snxsch`, its id
    /// and its file.
    fn project() -> (DocumentState, ProjectId, PathBuf) {
        let sheets = ["top.snxsch", "sub/power.snxsch"];
        let docs = app_workspace("/w/foo", &sheets).document_state;
        let (id, file) = (docs.projects[0].id, docs.projects[0].path.clone());
        (docs, id, file)
    }

    fn sheets(docs: &DocumentState) -> Vec<&str> {
        let sheets = &docs.projects[0].data.sheets;
        sheets.iter().map(|s| s.filename.as_str()).collect()
    }

    #[test]
    fn a_copy_takes_the_sheets_place_only_beside_it_and_unlisted() {
        let (docs, ..) = project();
        let listing = |from: &str, to: &str| {
            let dir = Path::new("/w/foo");
            SaveAsListing::of(&docs.projects[0], &dir.join(from), &dir.join(to))
        };
        let top = "top.snxsch";
        assert_eq!(listing(top, "sub/new.snxsch"), SaveAsListing::Outside);
        assert_eq!(listing(top, "../new.snxsch"), SaveAsListing::Outside);
        let listed = listing("sub/new.snxsch", "sub/power.snxsch");
        assert_eq!(listed, SaveAsListing::AlreadyListed);
        let unlisted = listing("loose.snxsch", "new.snxsch");
        assert_eq!(unlisted, SaveAsListing::NotListed);
        assert_eq!(listing(top, "new.snxsch"), SaveAsListing::Lists);
    }

    #[test]
    fn a_held_project_changes_only_the_listing_that_would_move_its_entry() {
        assert_eq!(SaveAsListing::Lists.when_held(true), SaveAsListing::Held);
        assert_eq!(SaveAsListing::Lists.when_held(false), SaveAsListing::Lists);
        let copy = SaveAsListing::Outside.when_held(true);
        assert_eq!(copy, SaveAsListing::Outside);
    }

    #[test]
    fn a_repointed_file_leaves_the_project_unsaved_unless_its_file_was_patched() {
        for is_patched in [false, true] {
            let (mut docs, id, file) = project();
            let (from, to) = ("/w/foo/sub/power.snxsch", "/w/foo/sub/supply.snxsch");
            let changed = docs.repoint_listed_file(id, Path::new(from), Path::new(to), is_patched);
            assert!(changed);
            assert_eq!(sheets(&docs), ["top.snxsch", "sub/supply.snxsch"]);
            assert_eq!(docs.is_document_dirty(&file), !is_patched);
        }
    }

    #[test]
    fn a_dropped_file_leaves_the_project_unsaved_unless_its_file_was_patched() {
        for is_patched in [false, true] {
            let (mut docs, id, file) = project();
            let target = Path::new("/w/foo/sub/power.snxsch");
            assert!(!docs.drop_listed_file(id, Path::new("/w/foo/power.snxsch"), is_patched));
            assert!(!docs.is_document_dirty(&file));
            assert!(docs.drop_listed_file(id, target, is_patched));
            assert_eq!(sheets(&docs), ["top.snxsch"]);
            assert_eq!(docs.is_document_dirty(&file), !is_patched);
        }
    }

    #[test]
    fn an_entry_lost_on_disk_leaves_only_an_open_project_unsaved() {
        let (mut docs, _, file) = project();
        docs.note_entry_lost_on_disk(Path::new("/w/closed.snxprj"));
        assert!(!docs.has_dirty_documents());
        docs.note_entry_lost_on_disk(&file);
        assert!(docs.is_document_dirty(&file));
    }

    /// The prefix is not in the patched file, so it alone leaves the project
    /// unsaved, and is not one of its other edits.
    #[test]
    fn a_renamed_sheets_prefix_is_the_only_unsaved_change_of_a_patched_project() {
        let (mut docs, id, file) = project();
        let data = &mut docs.projects[0].data;
        data.set_sheet_prefix("top.snxsch", "TOP").unwrap();
        let (from, to) = ("/w/foo/top.snxsch", "/w/foo/main.snxsch");
        let patch = EntryPatch::Patched(Arc::new(Vec::new()), ContentHash::of(b""));

        let renamed = docs.follow_renamed_file(id, Path::new(from), Path::new(to), &patch);

        let expected = RenamedFile {
            project_file: file.clone(),
            is_listed: true,
            has_other_edits: false,
            moved_prefix: true,
        };
        assert_eq!(renamed, Some(expected));
        let prefix = docs.projects[0].data.sheet_prefix("main.snxsch");
        assert_eq!(prefix.as_deref(), Some("TOP"));
        assert!(docs.is_document_dirty(&file));
    }
}
