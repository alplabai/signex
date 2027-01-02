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
    use super::*;
    use crate::app::handlers::menu::export::tests::app_workspace;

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
