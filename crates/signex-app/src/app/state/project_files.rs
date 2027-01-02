//! What a project lists after a sheet, a board or another file was added, and
//! whether the project is then unsaved, as core operations of
//! [`DocumentState`]. Whether an extension holds the project file is the
//! caller's answer (`held`); what Messages says is the shell's
//! (`handlers/dock/project_navigation/add.rs`). The libraries a project lists
//! for other reasons are in `project_libraries.rs`.

use std::path::{Path, PathBuf};

use signex_types::project::{LibraryEntry, LibraryEntryKind, ProjectData};
use uuid::Uuid;

use super::library_entry::{entry_resolves_to, is_library_listed, library_entry_location};
use super::{CaseFold, DocumentState, LoadedProject, ProjectId};
use crate::app::core::project::paths::relative_within;
use crate::app::project_entry_disk::{EntryPatch, register_entry};
use crate::app::read_only_project::ReadOnlyProjectSave;

/// What listing a file in a project came to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum FileListing {
    /// The project lists it now and did not before.
    Listed,
    /// The project lists it already; for a sheet or a board, as this entry.
    AlreadyListed(Option<String>),
    /// Left out: an extension holds the project file.
    Held,
    /// Left out: the project is not open any more.
    ProjectClosed,
    /// Left out: a sheet or board outside the project folder has no entry.
    Outside,
    /// Left out: its path is not valid UTF-8.
    NotUtf8,
    /// Left out: the project has the board `kept`.
    OtherBoard { kept: String, refused: String },
    /// Left out: a project does not list files of this extension.
    OtherKind(String),
}

/// Whether a sheet that was made off the update thread may still go in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum MadeSheetPlan {
    /// The project closed meanwhile.
    ProjectClosed,
    /// Another document was opened under its name meanwhile.
    NameTaken,
    GoesIn,
}

/// Why a project's file list may not change now.
#[derive(Debug)]
pub(crate) enum FileListHold {
    /// An extension holds the project file (#3076); its line says which.
    Leased(String),
    /// The project was read from a newer format (#2904).
    ReadOnly(ReadOnlyProjectSave),
}

impl DocumentState {
    /// What keeps the file list of project `id` as it is, asked before any
    /// file on disk changes. `leased`: the extension lease's refusal, said
    /// first.
    pub(crate) fn file_list_hold(
        &self,
        id: ProjectId,
        leased: Option<String>,
    ) -> Option<FileListHold> {
        leased
            .map(FileListHold::Leased)
            .or_else(|| self.read_only_project_save(id).map(FileListHold::ReadOnly))
    }

    /// The project of row `row` of the Projects tree.
    pub(crate) fn project_at_row(&self, row: usize) -> Option<ProjectId> {
        self.projects.get(row).map(|project| project.id)
    }

    /// List `file` in project `id` by its extension. Says nothing about the
    /// project being unsaved: the callers below decide that.
    pub(crate) fn list_file(&mut self, id: ProjectId, file: &Path) -> FileListing {
        let Some(loaded) = self.project_by_id_mut(id) else {
            return FileListing::ProjectClosed;
        };
        if file.file_name().and_then(|s| s.to_str()).is_none() {
            return FileListing::NotUtf8;
        }
        let ext = file
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("")
            .to_ascii_lowercase();
        match ext.as_str() {
            "snxsch" => list_sheet(loaded, file),
            "snxpcb" => list_board(loaded, file),
            "snxlib" => list_library(loaded, file),
            // A symbol or footprint belongs to a library, not to a project.
            _ => FileListing::OtherKind(ext),
        }
    }

    /// Files copied into, or picked in, project `id` are listed. The project
    /// is then unsaved, as one change however many were listed. `None`: it is
    /// `held`, so none was.
    pub(crate) fn list_added_files(
        &mut self,
        id: ProjectId,
        files: &[PathBuf],
        held: bool,
    ) -> Option<Vec<FileListing>> {
        if held {
            return None;
        }
        let listings: Vec<_> = (files.iter())
            .map(|file| self.list_file(id, file))
            .collect();
        if listings.contains(&FileListing::Listed) {
            self.mark_project_unsaved(id);
        }
        Some(listings)
    }

    /// The new sheet at `sheet` was written, and `patch` says what became of
    /// the saved project file. A patched file lists it already, so memory
    /// follows even when the project is `held` since; any other held project
    /// leaves the sheet out. Also answers whether the project has the entry
    /// to save: the saved file does not list it.
    pub(crate) fn list_written_sheet(
        &mut self,
        id: ProjectId,
        sheet: &Path,
        patch: &EntryPatch,
        held: bool,
    ) -> (FileListing, bool) {
        if let EntryPatch::Patched(bytes, read) = patch {
            if let Some(path) = self.project_by_id(id).map(|project| project.path.clone()) {
                self.note_project_patched(&path, bytes, *read);
            }
        } else if held {
            return (FileListing::Held, false);
        }
        let listing = self.list_file(id, sheet);
        let lacks_entry = matches!(patch, EntryPatch::NoProjectFile | EntryPatch::Unreadable(_));
        let is_unsaved = lacks_entry && listing == FileListing::Listed;
        if is_unsaved {
            self.mark_project_unsaved(id);
        }
        (listing, is_unsaved)
    }

    /// Whether the sheet made for project `id`, to be saved at `sheet`, may
    /// still go in. The caller asks the extensions after it, and lists the
    /// sheet with [`Self::list_made_sheet`].
    pub(crate) fn plan_made_sheet(&self, id: ProjectId, sheet: &Path) -> MadeSheetPlan {
        if self.project_by_id(id).is_none() {
            MadeSheetPlan::ProjectClosed
        } else if self.tab_holding(sheet).is_some() {
            MadeSheetPlan::NameTaken
        } else {
            MadeSheetPlan::GoesIn
        }
    }

    /// The sheet made for project `id` opens unsaved, to be saved at `sheet`.
    /// Nothing was written, so a project that lists it now is unsaved too.
    pub(crate) fn list_made_sheet(&mut self, id: ProjectId, sheet: &Path) -> FileListing {
        let listing = self.list_file(id, sheet);
        if listing == FileListing::Listed {
            self.mark_project_unsaved(id);
        }
        listing
    }

    /// The child sheet written at `sheet` is listed in project `id`, which is
    /// then unsaved.
    pub(crate) fn list_child_sheet(&mut self, id: ProjectId, sheet: &Path) -> FileListing {
        let Some(loaded) = self.project_by_id_mut(id) else {
            return FileListing::ProjectClosed;
        };
        let relative =
            (loaded.path.parent()).and_then(|dir| relative_within(dir, sheet, loaded.case_fold));
        let Some(relative) = relative else {
            return FileListing::Outside;
        };
        let entry = relative.to_string_lossy().replace('\\', "/");
        if !register_sheet_entry(loaded, &entry) {
            return FileListing::AlreadyListed(None);
        }
        self.mark_project_unsaved(id);
        FileListing::Listed
    }

    /// Project `id` names its new board `file_name` and is then unsaved; one
    /// that names a board keeps it.
    pub(crate) fn name_new_board(&mut self, id: ProjectId, file_name: String) {
        let Some(loaded) = self.project_by_id_mut(id) else {
            return;
        };
        if loaded.data.pcb_file.is_none() {
            loaded.data.pcb_file = Some(file_name);
            self.mark_project_unsaved(id);
        }
    }

    /// Project `id` has a change to save.
    pub(super) fn mark_project_unsaved(&mut self, id: ProjectId) {
        if let Some(path) = self.project_by_id(id).map(|project| project.path.clone()) {
            self.mark_document_dirty(&path);
        }
    }
}

/// The entry string a file inside the project is listed under: its path below
/// the project with forward slashes on every platform, because
/// `SheetEntry.filename` and `pcb_file` are joined onto the project folder.
/// `Err`: why it has none.
pub(crate) fn project_entry_name(
    project_dir: &Path,
    file: &Path,
    fold: CaseFold,
) -> Result<String, FileListing> {
    let (rel, kind) = library_entry_location(project_dir, file, fold);
    match kind {
        LibraryEntryKind::ProjectLocal => rel
            .components()
            .map(|c| c.as_os_str().to_str())
            .collect::<Option<Vec<&str>>>()
            .map(|parts| parts.join("/"))
            .ok_or(FileListing::NotUtf8),
        _ => Err(FileListing::Outside),
    }
}

/// List the schematic `filename` (relative to the project folder) among the
/// project's sheets: the one place a sheet is registered. Compared under the
/// project's case rules, so `Sheet1.snxsch` and `sheet1.snxsch` are one sheet
/// on a case-insensitive volume. The first sheet listed becomes the root when
/// the project has none. `true` when something was added.
pub(crate) fn register_sheet_entry(loaded: &mut LoadedProject, filename: &str) -> bool {
    let fold = loaded.case_fold;
    register_entry(&mut loaded.data, filename, fold)
}

/// Put the library at `lib_path` on the project's list: inside the project
/// stored relative to it, outside absolute and Shared, so either way it
/// resolves to `lib_path` (#1215).
pub(super) fn push_library(
    data: &mut ProjectData,
    lib_path: &Path,
    library_id: Option<Uuid>,
    fold: CaseFold,
) {
    let (path, kind) = library_entry_location(Path::new(&data.dir), lib_path, fold);
    data.libraries.push(LibraryEntry {
        path,
        kind,
        library_id,
        unknown: Default::default(),
    });
}

fn list_sheet(loaded: &mut LoadedProject, file: &Path) -> FileListing {
    let fold = loaded.case_fold;
    let entry = match project_entry_name(loaded.dir(), file, fold) {
        Ok(entry) => entry,
        Err(why) => return why,
    };
    let listed = (loaded.data.sheets.iter())
        .find(|sheet| entry_resolves_to(loaded.dir(), &sheet.filename, file, fold));
    if let Some(listed) = listed {
        return FileListing::AlreadyListed(Some(listed.filename.clone()));
    }
    if register_sheet_entry(loaded, &entry) {
        FileListing::Listed
    } else {
        FileListing::AlreadyListed(None)
    }
}

fn list_board(loaded: &mut LoadedProject, file: &Path) -> FileListing {
    let fold = loaded.case_fold;
    let entry = match project_entry_name(loaded.dir(), file, fold) {
        Ok(entry) => entry,
        Err(why) => return why,
    };
    match loaded.data.pcb_file.clone() {
        Some(kept) if entry_resolves_to(loaded.dir(), &kept, file, fold) => {
            FileListing::AlreadyListed(Some(kept))
        }
        Some(kept) => FileListing::OtherBoard {
            kept,
            refused: entry,
        },
        None => {
            loaded.data.pcb_file = Some(entry);
            FileListing::Listed
        }
    }
}

/// Duplicates are judged on the path each entry resolves to (#1215).
fn list_library(loaded: &mut LoadedProject, file: &Path) -> FileListing {
    let fold = loaded.case_fold;
    if is_library_listed(&loaded.data, file, fold) {
        return FileListing::AlreadyListed(None);
    }
    push_library(&mut loaded.data, file, None, fold);
    FileListing::Listed
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use super::*;
    use crate::app::handlers::menu::export::tests::app_workspace;
    use crate::persist::ContentHash;

    /// Project `/w/foo` listing `top.snxsch`, its id and its file.
    fn project() -> (DocumentState, ProjectId, PathBuf) {
        let docs = app_workspace("/w/foo", &["top.snxsch"]).document_state;
        let (id, file) = (docs.projects[0].id, docs.projects[0].path.clone());
        (docs, id, file)
    }

    fn sheets(docs: &DocumentState) -> Vec<&str> {
        let sheets = &docs.projects[0].data.sheets;
        sheets.iter().map(|s| s.filename.as_str()).collect()
    }

    /// The lease is said before the format, and a closed project holds none.
    #[test]
    fn a_leased_or_newer_project_keeps_its_file_list() {
        let (mut docs, id, file) = project();
        assert!(docs.file_list_hold(id, None).is_none());
        docs.projects[0].data.unknown.newer_minor_source = Some("snxprj/1.99".into());
        assert!(matches!(
            docs.file_list_hold(id, None),
            Some(FileListHold::ReadOnly(refusal)) if refusal.path == file
        ));
        assert!(matches!(
            docs.file_list_hold(id, Some("held by x".into())),
            Some(FileListHold::Leased(line)) if line == "held by x"
        ));
        assert_eq!(docs.project_at_row(0), Some(id));
        docs.projects.clear();
        assert!(docs.file_list_hold(id, None).is_none());
        assert_eq!(docs.project_at_row(0), None);
    }

    #[test]
    fn a_held_project_lists_none_of_the_added_files() {
        let (mut docs, id, file) = project();
        let added = [PathBuf::from("/w/foo/a.snxsch")];
        assert_eq!(docs.list_added_files(id, &added, true), None);
        assert_eq!(sheets(&docs), ["top.snxsch"]);
        assert!(!docs.is_document_dirty(&file));
    }

    #[test]
    fn a_held_project_lists_a_written_sheet_only_when_its_file_does() {
        let (mut docs, id, file) = project();
        let sheet = Path::new("/w/foo/new.snxsch");
        let left_out = docs.list_written_sheet(id, sheet, &EntryPatch::NoProjectFile, true);
        assert_eq!(left_out, (FileListing::Held, false));
        assert_eq!(sheets(&docs), ["top.snxsch"]);

        let patched = EntryPatch::Patched(Arc::new(Vec::new()), ContentHash::of(b""));
        let listed = docs.list_written_sheet(id, sheet, &patched, true);
        assert_eq!(listed, (FileListing::Listed, false));
        assert_eq!(sheets(&docs), ["top.snxsch", "new.snxsch"]);
        assert!(!docs.is_document_dirty(&file));
    }

    #[test]
    fn a_made_sheet_goes_in_once_and_leaves_its_project_unsaved() {
        let (mut docs, id, file) = project();
        let sheet = Path::new("/w/foo/Sheet1.snxsch");
        assert!(!docs.is_document_dirty(&file));
        assert_eq!(docs.plan_made_sheet(id, sheet), MadeSheetPlan::GoesIn);
        assert_eq!(docs.list_made_sheet(id, sheet), FileListing::Listed);
        assert_eq!(sheets(&docs), ["top.snxsch", "Sheet1.snxsch"]);
        assert!(docs.is_document_dirty(&file));

        docs.mark_document_clean(&file);
        let again = docs.list_made_sheet(id, sheet);
        assert_eq!(
            again,
            FileListing::AlreadyListed(Some("Sheet1.snxsch".into()))
        );
        assert!(!docs.is_document_dirty(&file));
    }

    #[test]
    fn a_made_sheet_is_refused_by_a_tab_of_its_name_or_a_closed_project() {
        let (mut docs, id, _file) = project();
        let sheet = Path::new("/w/foo/Sheet1.snxsch");
        docs.register_schematic_tab_behind(sheet.to_path_buf(), "Sheet1.snxsch".into());
        assert_eq!(docs.plan_made_sheet(id, sheet), MadeSheetPlan::NameTaken);
        docs.projects.clear();
        assert_eq!(
            docs.plan_made_sheet(id, sheet),
            MadeSheetPlan::ProjectClosed
        );
        assert_eq!(docs.list_made_sheet(id, sheet), FileListing::ProjectClosed);
    }

    #[test]
    fn a_child_sheet_is_listed_below_the_project_folder_only() {
        let (mut docs, id, file) = project();
        let outside = docs.list_child_sheet(id, Path::new("/w/other/a.snxsch"));
        assert_eq!(outside, FileListing::Outside);
        let listed = docs.list_child_sheet(id, Path::new("/w/foo/top.snxsch"));
        assert_eq!(listed, FileListing::AlreadyListed(None));
        assert!(!docs.is_document_dirty(&file));

        let child = docs.list_child_sheet(id, Path::new("/w/foo/power/reg.snxsch"));
        assert_eq!(child, FileListing::Listed);
        assert_eq!(sheets(&docs), ["top.snxsch", "power/reg.snxsch"]);
        assert!(docs.is_document_dirty(&file));
    }

    #[test]
    fn a_new_board_is_named_only_in_a_project_without_one() {
        let (mut docs, id, file) = project();
        docs.name_new_board(id, "first.snxpcb".into());
        assert!(docs.is_document_dirty(&file));
        docs.mark_document_clean(&file);
        docs.name_new_board(id, "second.snxpcb".into());
        let board = docs.projects[0].data.pcb_file.as_deref();
        assert_eq!(board, Some("first.snxpcb"));
        assert!(!docs.is_document_dirty(&file));
    }
}
