//! Which libraries a project lists after one was created, written, imported
//! or saved into, or a missing one was removed or found elsewhere, or its own
//! one renamed, as core operations of [`DocumentState`]; each leaves the
//! project unsaved, a rename only when the saved file lacks it. Whether
//! an extension holds the project file is the caller's answer (`held`). Files
//! added to a project are listed in `project_files.rs`.

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use signex_types::project::{
    LibraryEntryKind, LibraryRetarget, ProjectData, retarget_library_entries,
};
use uuid::Uuid;

use super::library_entry::{is_library_listed, library_entry_location};
use super::project_files::{FileListing, push_library};
use super::{CaseFold, DocumentState, LoadedProject, ProjectId};
use crate::app::core::pending_library::PendingLibrarySpec;
use crate::app::core::project::paths::path_key_with;
use crate::app::path_ops::{LibraryRenameRequest, RenameIoError};
use crate::app::project_entry_disk::EntryPatch;

impl DocumentState {
    /// Whether the project at `project` has a library to create at `library`
    /// with its next save.
    pub(crate) fn library_awaits_creation(&self, project: &Path, library: &Path) -> bool {
        let Some(loaded) = self.projects.iter().find(|p| p.path == project) else {
            return false;
        };
        let fold = loaded.case_fold;
        let key = path_key_with(library, fold);
        (loaded.pending_libraries.values()).any(|spec| path_key_with(&spec.lib_path, fold) == key)
    }

    /// The next save of project `id` creates the library `spec` describes.
    pub(crate) fn list_pending_library(
        &mut self,
        id: ProjectId,
        library_id: Uuid,
        spec: PendingLibrarySpec,
    ) {
        if let Some(loaded) = self.project_by_id_mut(id) {
            loaded.pending_libraries.insert(library_id, spec);
            self.mark_project_unsaved(id);
        }
    }

    /// The symbol or footprint file written at `file` is listed in project
    /// `id`, once.
    pub(crate) fn list_library_file(
        &mut self,
        id: ProjectId,
        file: &Path,
        held: bool,
    ) -> FileListing {
        self.list_library_unless(id, file, None, held, |project| {
            is_library_listed(&project.data, file, project.case_fold)
        })
    }

    /// The library imported to `file` is listed in the project at `project`;
    /// one that lists this id already keeps its entry, wherever that points.
    pub(crate) fn list_imported_library(
        &mut self,
        project: &Path,
        file: &Path,
        library_id: Uuid,
        held: bool,
    ) -> FileListing {
        let id = (self.projects.iter().find(|p| p.path == project)).map(|p| p.id);
        let Some(id) = id else {
            return if held {
                FileListing::Held
            } else {
                FileListing::ProjectClosed
            };
        };
        self.list_library_unless(id, file, Some(library_id), held, |project| {
            (project.data.libraries.iter()).any(|entry| entry.library_id == Some(library_id))
        })
    }

    /// Whether project `id` lists the library at `library`: by its id when
    /// both are known, which follows a rename, else by its path.
    pub(crate) fn project_lists_library(
        &self,
        id: ProjectId,
        library: &Path,
        library_id: Option<Uuid>,
    ) -> bool {
        self.project_by_id(id)
            .is_some_and(|project| lists(&project.data, library, library_id, project.case_fold))
    }

    /// The library at `library`, which a symbol or footprint was saved into,
    /// is listed in project `id`, once ([`Self::project_lists_library`]).
    pub(crate) fn list_saved_library(
        &mut self,
        id: ProjectId,
        library: &Path,
        library_id: Option<Uuid>,
        held: bool,
    ) -> FileListing {
        self.list_library_unless(id, library, library_id, held, |project| {
            lists(&project.data, library, library_id, project.case_fold)
        })
    }

    /// The files of the open projects that list the library at `library`.
    pub(crate) fn projects_listing_library(&self, library: &Path) -> Vec<PathBuf> {
        (self.projects.iter())
            .filter(|project| !entries_at(&project.data, library).is_empty())
            .map(|project| project.path.clone())
            .collect()
    }

    /// The library at `missing` leaves the list of every open project whose
    /// file is not among `held`; each that listed it is then unsaved.
    pub(crate) fn drop_missing_library(&mut self, missing: &Path, held: &HashSet<PathBuf>) {
        self.change_library_entries(missing, held, |project, hits| {
            drop_entries(&mut project.data, hits);
        });
    }

    /// Every open project whose file is not among `held` lists the library
    /// at `new` where it listed `old`, and is then unsaved. One that lists
    /// `new` already only loses the entries of `old`.
    pub(crate) fn repoint_library(&mut self, old: &Path, new: &Path, held: &HashSet<PathBuf>) {
        self.change_library_entries(old, held, |project, hits| {
            if entries_at(&project.data, new).is_empty() {
                repoint_entries_to(project, hits, new);
            } else {
                drop_entries(&mut project.data, hits);
            }
        });
    }

    /// Whether project `id` lists the library at `library` as its own, not
    /// as a shared one; `None` when it is not open.
    pub(crate) fn project_owns_library(&self, id: ProjectId, library: &Path) -> Option<bool> {
        let data = &self.project_by_id(id)?.data;
        let own = (entries_at(data, library).into_iter())
            .any(|at| data.libraries[at].kind == LibraryEntryKind::ProjectLocal);
        Some(own)
    }

    /// Project `id`'s own library at `old` was renamed to `new`, in the same
    /// folder: its entries follow, by the rule the saved file is patched by.
    /// The project is then unsaved, unless that file took the change
    /// (`is_patched`).
    pub(crate) fn follow_renamed_library(
        &mut self,
        id: ProjectId,
        old: &Path,
        new: &Path,
        is_patched: bool,
    ) {
        let (Some(loaded), Some(name)) = (self.project_by_id_mut(id), new.file_name()) else {
            return;
        };
        let outcome = retarget_library_entries(&mut loaded.data, old, name);
        if outcome == LibraryRetarget::Patched && !is_patched {
            self.mark_project_unsaved(id);
        }
    }

    /// The worker that renames a project's library ended, with `result` for
    /// the saved project file. When the library moved, its files stay held
    /// until [`Self::finish_rename`]: the app follows first.
    pub(crate) fn library_rename_ended(
        &mut self,
        request: &LibraryRenameRequest,
        result: Result<EntryPatch, RenameIoError>,
    ) -> LibraryRenameEnd {
        // Handled again, it would fail the re-point and roll the file back
        // while memory already names the new path.
        if !self.pending_path_ops.is_registered(request.id) {
            return LibraryRenameEnd::Twice;
        }
        // The worker may have moved the library and rewritten the `.snxprj`.
        self.note_document_written_behind_engines();
        match result {
            Ok(patch) => {
                self.note_library_patch(&request.project_path, &patch);
                LibraryRenameEnd::Moved(patch)
            }
            Err(error) => {
                self.finish_rename(request.id);
                LibraryRenameEnd::NotMoved(error)
            }
        }
    }

    /// Can project `id` follow its own library from `old` to `new`, where the
    /// file is already?
    pub(crate) fn check_library_follows(
        &self,
        id: ProjectId,
        old: &Path,
        new: &Path,
    ) -> Result<(), String> {
        let why = match self.project_owns_library(id, old) {
            _ if new.file_name().is_none() => "the new library path has no file name",
            None => "the owning project was closed while the library moved",
            Some(false) => "the project no longer lists this library",
            Some(true) => return Ok(()),
        };
        Err(why.to_owned())
    }

    /// The worker that undoes a library rename ended, with `result`;
    /// `was_patched` when the rename had changed the saved project file.
    pub(crate) fn library_rename_undone(
        &mut self,
        request: &LibraryRenameRequest,
        was_patched: bool,
        result: Result<EntryPatch, RenameIoError>,
    ) -> LibraryUndone {
        if let Ok(patch) = &result {
            self.note_library_patch(&request.project_path, patch);
        }
        self.finish_rename(request.id);
        // It moved the library back and un-patched the project file.
        self.note_document_written_behind_engines();
        LibraryUndone::of(request, was_patched, result)
    }

    /// The project's next save compares with the file as the worker left it.
    fn note_library_patch(&mut self, project_file: &Path, patch: &EntryPatch) {
        if let EntryPatch::Patched(bytes, read) = patch {
            self.note_project_patched(project_file, bytes, *read);
        }
    }

    /// Run `change` with the entries of `library` in every open project that
    /// lists it and is not among `held`, then count each as unsaved.
    fn change_library_entries(
        &mut self,
        library: &Path,
        held: &HashSet<PathBuf>,
        change: impl Fn(&mut LoadedProject, &[usize]),
    ) {
        let mut changed = Vec::new();
        for project in self.projects.iter_mut() {
            let hits = entries_at(&project.data, library);
            if hits.is_empty() || held.contains(&project.path) {
                continue;
            }
            change(project, &hits);
            changed.push(project.path.clone());
        }
        for path in &changed {
            self.mark_document_dirty(path);
        }
    }

    /// List `library` in project `id` unless the project is `held`, closed or
    /// `is_listed` finds it there. The project is then unsaved.
    fn list_library_unless(
        &mut self,
        id: ProjectId,
        library: &Path,
        library_id: Option<Uuid>,
        held: bool,
        is_listed: impl FnOnce(&LoadedProject) -> bool,
    ) -> FileListing {
        if held {
            return FileListing::Held;
        }
        let Some(loaded) = self.project_by_id_mut(id) else {
            return FileListing::ProjectClosed;
        };
        if is_listed(loaded) {
            return FileListing::AlreadyListed(None);
        }
        let fold = loaded.case_fold;
        push_library(&mut loaded.data, library, library_id, fold);
        self.mark_project_unsaved(id);
        FileListing::Listed
    }
}

/// How the worker of a library rename ended.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum LibraryRenameEnd {
    /// This end was handled before; nothing changed now.
    Twice,
    /// The library keeps its old name.
    NotMoved(RenameIoError),
    /// The file is at the new name, and this became of the saved project.
    Moved(EntryPatch),
}

/// How the undo of a library rename ended.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct LibraryUndone {
    /// The library is back at its old name, or why it is not.
    pub(crate) moved_back: Result<(), String>,
    /// The saved project that still lists the new name although the library
    /// is back, with the text that says so.
    pub(crate) stale: Option<(PathBuf, String)>,
}

impl LibraryUndone {
    fn of(
        request: &LibraryRenameRequest,
        was_patched: bool,
        result: Result<EntryPatch, RenameIoError>,
    ) -> Self {
        let stale = |why: &str| {
            let text = format!(
                "; the project file {} still lists {}: {why}. Save the project to fix it",
                request.project_path.display(),
                request.new.display()
            );
            Some((request.project_path.clone(), text))
        };
        let (moved_back, stale) = match result {
            Ok(EntryPatch::Unreadable(why)) if was_patched => (Ok(()), stale(&why)),
            Ok(_) => (Ok(()), None),
            // The store put the library where the project file names it: at
            // the new name. When it could not, the library is at the old one.
            Err(RenameIoError::ProjectNotPatched {
                reason,
                moved_back: Err(_),
            }) => (Ok(()), stale(&reason)),
            Err(why) => (Err(why.to_string()), None),
        };
        Self { moved_back, stale }
    }
}

fn lists(data: &ProjectData, library: &Path, library_id: Option<Uuid>, fold: CaseFold) -> bool {
    let wanted = path_key_with(library, fold);
    (data.libraries.iter()).any(|entry| match (entry.library_id, library_id) {
        (Some(listed), Some(asked)) => listed == asked,
        _ => path_key_with(&data.resolve_library_path(entry), fold) == wanted,
    })
}

/// Which entries of `data` point at exactly `library`.
fn entries_at(data: &ProjectData, library: &Path) -> Vec<usize> {
    (data.libraries.iter().enumerate())
        .filter(|(_, entry)| data.resolve_library_path(entry) == library)
        .map(|(at, _)| at)
        .collect()
}

fn drop_entries(data: &mut ProjectData, hits: &[usize]) {
    let mut at = 0usize;
    data.libraries.retain(|_| {
        let keep = !hits.contains(&at);
        at += 1;
        keep
    });
}

/// Point the entries `hits` of `project` at `library`. A Global entry stays
/// Global when the new place is outside the project.
fn repoint_entries_to(project: &mut LoadedProject, hits: &[usize], library: &Path) {
    let fold = project.case_fold;
    let (path, kind) = library_entry_location(Path::new(&project.data.dir), library, fold);
    for &at in hits {
        let entry = &mut project.data.libraries[at];
        entry.kind = match (entry.kind, kind) {
            (LibraryEntryKind::Global, LibraryEntryKind::Shared) => LibraryEntryKind::Global,
            (_, kind) => kind,
        };
        entry.path = path.clone();
    }
}

#[cfg(test)]
mod tests {
    use signex_commands::admission::Subject;

    use super::*;
    use crate::app::handlers::menu::export::tests::app_workspace;
    use crate::app::path_ops::PathOpKind;

    /// Project `/w/foo` with no library, its id and its file.
    fn project() -> (DocumentState, ProjectId, PathBuf) {
        let docs = app_workspace("/w/foo", &[]).document_state;
        let (id, file) = (docs.projects[0].id, docs.projects[0].path.clone());
        (docs, id, file)
    }

    #[test]
    fn a_held_project_lists_no_library() {
        let (mut docs, id, file) = project();
        let library = Path::new("/w/foo/a.snxlib");
        let library_id = Uuid::now_v7();
        let listings = [
            docs.list_library_file(id, library, true),
            docs.list_imported_library(&file, library, library_id, true),
            docs.list_saved_library(id, library, Some(library_id), true),
        ];
        assert_eq!(listings, [const { FileListing::Held }; 3]);
        assert!(docs.projects[0].data.libraries.is_empty());
        assert!(!docs.is_document_dirty(&file));
    }

    #[test]
    fn a_library_imported_again_to_another_place_is_listed_once() {
        let (mut docs, _, file) = project();
        let (library_id, inside) = (Uuid::now_v7(), Path::new("/w/foo/a.snxlib"));
        let first = docs.list_imported_library(&file, inside, library_id, false);
        assert_eq!(first, FileListing::Listed);
        assert!(docs.is_document_dirty(&file));
        docs.mark_document_clean(&file);

        let elsewhere = Path::new("/w/b.snxlib");
        let again = docs.list_imported_library(&file, elsewhere, library_id, false);
        assert_eq!(again, FileListing::AlreadyListed(None));
        assert_eq!(docs.projects[0].data.libraries.len(), 1);
        assert!(!docs.is_document_dirty(&file));
    }

    #[test]
    fn a_listed_library_is_known_by_its_path_while_one_id_is_unknown() {
        let (mut docs, id, _) = project();
        let library = Path::new("/w/foo/a.snxlib");
        docs.list_saved_library(id, library, None, false);
        let (known, elsewhere) = (Some(Uuid::now_v7()), Path::new("/w/foo/b.snxlib"));
        assert!(docs.project_lists_library(id, library, known));
        assert!(!docs.project_lists_library(id, elsewhere, known));
    }

    #[test]
    fn a_library_to_create_leaves_the_project_unsaved_until_it_is() {
        let (mut docs, id, file) = project();
        let library = PathBuf::from("/w/foo/new.snxlib");
        assert!(!docs.library_awaits_creation(&file, &library));
        let spec = PendingLibrarySpec {
            lib_path: library.clone(),
            enable_git: false,
            use_lfs: false,
            display_name: "new".into(),
        };
        docs.list_pending_library(id, Uuid::now_v7(), spec);
        assert!(docs.library_awaits_creation(&file, &library));
        assert!(docs.is_document_dirty(&file));
        assert!(docs.projects[0].data.libraries.is_empty());
    }

    #[test]
    fn a_missing_library_stays_listed_in_a_held_project_only() {
        let (mut docs, id, file) = project();
        let missing = Path::new("/w/foo/a.snxlib");
        docs.list_library_file(id, missing, false);
        docs.mark_document_clean(&file);
        assert_eq!(
            docs.projects_listing_library(missing),
            std::slice::from_ref(&file)
        );

        let held = HashSet::from([file.clone()]);
        docs.drop_missing_library(missing, &held);
        docs.repoint_library(missing, Path::new("/w/b.snxlib"), &held);
        assert_eq!(docs.projects_listing_library(missing).len(), 1);
        assert!(!docs.is_document_dirty(&file));

        docs.drop_missing_library(missing, &HashSet::new());
        assert!(docs.projects[0].data.libraries.is_empty());
        assert!(docs.is_document_dirty(&file));
    }

    #[test]
    fn a_renamed_library_keeps_its_folder_and_only_the_own_entry_follows() {
        let (old, new) = ("/w/foo/libs/a.snxlib", "/w/foo/libs/b.snxlib");
        let (old, new) = (Path::new(old), Path::new(new));
        for is_patched in [false, true] {
            let (mut docs, id, file) = project();
            assert_eq!(docs.project_owns_library(id, old), Some(false));
            docs.list_library_file(id, old, false);
            assert_eq!(docs.project_owns_library(id, old), Some(true));
            let mut shared = docs.projects[0].data.libraries[0].clone();
            shared.path = old.to_path_buf();
            shared.kind = LibraryEntryKind::Shared;
            docs.projects[0].data.libraries.push(shared);
            docs.mark_document_clean(&file);

            docs.follow_renamed_library(id, old, new, is_patched);

            let libraries = &docs.projects[0].data.libraries;
            assert_eq!(libraries[0].path, Path::new("libs/b.snxlib"));
            assert_eq!(libraries[1].path, old);
            assert_eq!(docs.project_owns_library(id, old), Some(false));
            assert_eq!(docs.is_document_dirty(&file), !is_patched);
        }
    }

    /// The registered rename of `/w/foo/a.snxlib`, which project `id` lists,
    /// to `b.snxlib`.
    fn rename(docs: &mut DocumentState, id: ProjectId, file: &Path) -> LibraryRenameRequest {
        let (old, new) = ("/w/foo/a.snxlib", "/w/foo/b.snxlib");
        let (old, new) = (PathBuf::from(old), PathBuf::from(new));
        docs.list_library_file(id, &old, false);
        let moved = [old.clone(), new.clone()];
        let kind = PathOpKind::RenameLibrary;
        let started = docs.register_rename(kind, id, moved, vec![file.to_path_buf()]);
        LibraryRenameRequest {
            id: started.id,
            old,
            new,
            project: id,
            project_path: file.to_path_buf(),
            asked_by: Subject::person(signex_io::ActorId::opaque("person").expect("an id")),
        }
    }

    #[test]
    fn a_moved_library_holds_its_files_until_the_app_followed() {
        let (mut docs, id, file) = project();
        let request = rename(&mut docs, id, &file);
        let end = docs.library_rename_ended(&request, Ok(EntryPatch::NotListed));
        assert_eq!(end, LibraryRenameEnd::Moved(EntryPatch::NotListed));
        assert!(docs.pending_path_ops.is_registered(request.id));

        docs.finish_rename(request.id);
        let again = docs.library_rename_ended(&request, Ok(EntryPatch::NotListed));
        assert_eq!(again, LibraryRenameEnd::Twice);
    }

    #[test]
    fn a_library_that_did_not_move_frees_its_files() {
        let (mut docs, id, file) = project();
        let request = rename(&mut docs, id, &file);
        let end = docs.library_rename_ended(&request, Err(RenameIoError::TargetExists));
        assert_eq!(end, LibraryRenameEnd::NotMoved(RenameIoError::TargetExists));
        assert!(!docs.pending_path_ops.is_registered(request.id));
    }

    #[test]
    fn a_library_follows_only_in_the_open_project_that_lists_it() {
        let (mut docs, id, _) = project();
        let (old, new) = (Path::new("/w/foo/a.snxlib"), Path::new("/w/foo/b.snxlib"));
        let unlisted = docs.check_library_follows(id, old, new);
        let why = "the project no longer lists this library";
        assert_eq!(unlisted, Err(why.to_owned()));

        docs.list_library_file(id, old, false);
        assert_eq!(docs.check_library_follows(id, old, new), Ok(()));
        let nameless = docs.check_library_follows(id, old, Path::new("/"));
        let why = "the new library path has no file name";
        assert_eq!(nameless, Err(why.to_owned()));

        docs.projects.clear();
        let closed = docs.check_library_follows(id, old, new);
        let why = "the owning project was closed while the library moved";
        assert_eq!(closed, Err(why.to_owned()));
    }

    #[test]
    fn an_undone_library_names_the_saved_project_that_still_lists_the_new_name() {
        let unreadable = || Ok(EntryPatch::Unreadable("damaged".into()));
        let stuck = || {
            Err(RenameIoError::ProjectNotPatched {
                reason: "locked".into(),
                moved_back: Err("gone".into()),
            })
        };
        let cases = [
            (true, unreadable(), true, true),
            (false, unreadable(), true, false),
            (true, Ok(EntryPatch::NotListed), true, false),
            (true, stuck(), true, true),
            (true, Err(RenameIoError::TargetExists), false, false),
        ];
        for (was_patched, result, is_back, is_stale) in cases {
            let (mut docs, id, file) = project();
            let request = rename(&mut docs, id, &file);
            let undone = docs.library_rename_undone(&request, was_patched, result);
            assert_eq!(undone.moved_back.is_ok(), is_back, "{undone:?}");
            let stale = undone.stale.as_ref().map(|(project, _)| project);
            assert_eq!(stale, is_stale.then_some(&file), "{undone:?}");
            assert!(!docs.pending_path_ops.is_registered(request.id));
        }
    }

    #[test]
    fn a_held_project_keeps_a_missing_library_another_one_drops_or_repoints() {
        let (missing, found) = (Path::new("/w/a.snxlib"), Path::new("/w/b.snxlib"));
        for repoints in [false, true] {
            let (mut docs, id, free) = project();
            let mut other = app_workspace("/w/bar", &[])
                .document_state
                .projects
                .remove(0);
            other.id = docs.mint_project_id();
            let (held_id, held) = (other.id, other.path.clone());
            docs.projects.push(other);
            for id in [id, held_id] {
                docs.list_library_file(id, missing, false);
            }
            docs.mark_document_clean(&free);
            docs.mark_document_clean(&held);

            let holds = HashSet::from([held.clone()]);
            if repoints {
                docs.repoint_library(missing, found, &holds);
            } else {
                docs.drop_missing_library(missing, &holds);
            }

            assert!(docs.project_lists_library(held_id, missing, None));
            assert!(!docs.project_lists_library(id, missing, None));
            assert_eq!(docs.project_lists_library(id, found, None), repoints);
            assert!(docs.is_document_dirty(&free));
            assert!(!docs.is_document_dirty(&held));
        }
    }

    #[test]
    fn a_global_library_found_elsewhere_stays_global_outside_the_project() {
        let (mut docs, id, _) = project();
        let (old, outside) = (Path::new("/w/old.snxlib"), Path::new("/w/new.snxlib"));
        docs.list_library_file(id, old, false);
        docs.projects[0].data.libraries[0].kind = LibraryEntryKind::Global;

        docs.repoint_library(old, outside, &HashSet::new());
        let entry = &docs.projects[0].data.libraries[0];
        assert_eq!(entry.kind, LibraryEntryKind::Global);
        assert_eq!(entry.path, outside);

        docs.repoint_library(outside, Path::new("/w/foo/new.snxlib"), &HashSet::new());
        let entry = &docs.projects[0].data.libraries[0];
        assert_eq!(entry.kind, LibraryEntryKind::ProjectLocal);
        assert_eq!(entry.path, Path::new("new.snxlib"));
    }
}
