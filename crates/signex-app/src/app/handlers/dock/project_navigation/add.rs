//! Add Existing / Add New flows for the project-navigation dock.
//!
//! File work runs off the update thread (see `add_io`); every completion
//! carries the project by id and looks it up again when it lands.

use super::*;
use crate::app::handlers::document_files::store_create::{CreatePlace, Creation};
use crate::app::project_entry_disk::EntryPatch;
use crate::app::state::ProjectId;
use signex_i18n::ids;

impl Signex {
    /// `Add Existing to Project…` — open a multi-select file picker
    /// scoped to schematic / PCB / library extensions. Picked paths
    /// land in [`ProjectMsg::AddExistingFilePicked`]; the handler copies
    /// any outside the project directory in turn and opens each.
    pub(crate) fn add_existing_to_project(&mut self, tree_path: Vec<usize>) -> iced::Task<Message> {
        add_existing_to_project(self, tree_path)
    }

    /// `Add New ▸ Schematic` — the New Schematic setup dialog (#2232) for
    /// the project; its Create opens the file dialog
    /// ([`Self::pick_new_schematic_path`]).
    pub(crate) fn add_new_schematic(&mut self, tree_path: Vec<usize>) -> iced::Task<Message> {
        add_new_schematic(self, tree_path)
    }

    /// `Add New ▸ Schematic from template...` — the New Schematic dialog
    /// with the sheet template cards (mockup row 216).
    pub(crate) fn add_new_schematic_from_template(
        &mut self,
        tree_path: Vec<usize>,
    ) -> iced::Task<Message> {
        add_new_schematic_from_template(self, tree_path)
    }

    /// Save-As dialog scoped to the project directory; the result returns
    /// through [`ProjectMsg::AddNewSchematicPicked`] with `choice`. The
    /// handler writes a blank `.snxsch` and lists it in the saved `.snxprj`
    /// in one worker job (#1821); the project is dirtied only when the saved
    /// project could not take the entry.
    pub(crate) fn pick_new_schematic_path(
        &mut self,
        project_id: ProjectId,
        choice: crate::app::SheetChoice,
    ) -> iced::Task<Message> {
        pick_new_schematic_path(self, project_id, choice)
    }

    /// `Add New ▸ Symbol Library` — Save-As dialog scoped to the
    /// project dir. The picked path is forwarded to
    /// [`LibraryMessage::AddLibrarySymbolFilePicked`] which writes an
    /// empty `SymbolFile` and opens the file as a primitive editor tab.
    pub(crate) fn add_project_symbol_library(
        &mut self,
        tree_path: Vec<usize>,
    ) -> iced::Task<Message> {
        add_project_symbol_library(self, tree_path)
    }

    /// `Add New ▸ PCB Library` — counterpart to
    /// [`add_project_symbol_library`] for `.snxfpt` files.
    pub(crate) fn add_project_footprint_library(
        &mut self,
        tree_path: Vec<usize>,
    ) -> iced::Task<Message> {
        add_project_footprint_library(self, tree_path)
    }

    pub(crate) fn handle_add_new_schematic_picked(
        &mut self,
        project_id: ProjectId,
        path: Option<std::path::PathBuf>,
        choice: Option<crate::app::SheetChoice>,
    ) -> iced::Task<Message> {
        let Some(path) = path else {
            return iced::Task::none();
        };
        if refuse_new_sheet_named_as_other_kind(self, &path) {
            return iced::Task::none();
        }
        // Force the .snxsch extension so users typing "Foo" don't end up
        // with a bare `Foo` file the directory probe / extension match
        // ignores.
        let path = if path
            .extension()
            .and_then(|e| e.to_str())
            .map(|e| e.eq_ignore_ascii_case("snxsch"))
            != Some(true)
        {
            let mut p = path.into_os_string();
            p.push(".snxsch");
            std::path::PathBuf::from(p)
        } else {
            path
        };
        let Some((project_dir, _)) = self.project_dir_and_path(project_id, "Add New", &[]) else {
            return iced::Task::none();
        };
        // A read-only project cannot list the sheet: write nothing (#2904).
        if self.refuse_add_in_read_only_project(project_id, &path) {
            return iced::Task::none();
        }
        let fold = self
            .document_state
            .project_by_id(project_id)
            .map_or_else(crate::app::CaseFold::host_default, |p| p.case_fold);
        if !crate::app::state::library_entry::is_inside_project(&project_dir, &path, fold) {
            crate::diagnostics::log_error(
                "Add New Schematic: destination outside project directory",
                &anyhow::anyhow!("{}", path.display()),
            );
            return iced::Task::none();
        }
        if self.refuse_with_notice_while_project_moves(
            &path,
            "create",
            crate::app::state::ErrorNotice::create,
        ) {
            return iced::Task::none();
        }
        let Some(project_path) = self
            .document_state
            .project_by_id(project_id)
            .map(|p| p.path.clone())
        else {
            return iced::Task::none();
        };
        let Ok(entry) = Self::project_entry_name(&project_dir, &path, fold) else {
            Self::log_outside_project_refusal(&path);
            return iced::Task::none();
        };
        // The worker re-reads and rewrites the saved `.snxprj` to list the
        // new sheet (#1821): a project save in flight would land afterwards
        // and drop the entry, so refuse before anything is created.
        if self.document_state.document_saves.is_saving(&project_path) {
            self.refuse_add_while_project_saving();
            return iced::Task::none();
        }
        if let Err(error) = self.refuse_start_while_path_op(&project_path, "changed") {
            crate::diagnostics::log_warning(format!("Add New Schematic refused: {error}"));
            return iced::Task::none();
        }
        // The job reads, patches and rewrites the saved `.snxprj`, so the
        // project file is registered for its whole run: a project save, a
        // sheet or library rename or a second Add New started meanwhile is
        // refused instead of racing the read-modify-write. Released by the
        // completion, whatever its result.
        self.document_state.pending_path_ops.begin_with_dependents(
            crate::app::path_ops::PathOpKind::AddSheet,
            vec![path.clone()],
            vec![project_path.clone()],
            fold,
        );
        self.begin_project_write(&path);
        // The blank sheet and its project entry are committed together off
        // the update thread; the project is looked up again by id when the
        // job lands. The setup dialog's sheet values win over the project's;
        // its designator standard is applied when the write lands (#2232).
        let designators = choice.as_ref().and_then(|c| c.designators);
        // A sheet template (#1283) is read by the write, off this thread; its
        // parts number on from the project's designators (#3456).
        let template = choice.as_ref().and_then(|c| c.template.clone());
        let numbers = template
            .as_ref()
            .and_then(|_| self.project_designators(project_id));
        let sheet_defaults = match choice {
            Some(choice) => Some(choice.sheet),
            None => self
                .document_state
                .project_by_id(project_id)
                .and_then(|p| p.data.project_defaults.sheet.clone()),
        };
        if self.effect_ports.is_some() {
            let sheet = NewListedSheet {
                project_id,
                project_dir,
                project_path,
                path,
                entry,
                fold,
                designators,
            };
            let text = move || {
                let mut counters = numbers.map(|n| n.counters()).unwrap_or_default();
                let template = template.as_deref().map(|file| (file, &mut counters));
                add_io::new_sheet_text(sheet_defaults.as_ref(), template)
            };
            return create_listed_through_store(self, sheet, text);
        }
        iced::Task::perform(
            {
                let path = path.clone();
                async move {
                    add_io::on_blocking_pool(move || {
                        let mut counters = numbers.map(|n| n.counters()).unwrap_or_default();
                        add_io::create_sheet_with_entry(
                            &path,
                            &project_path,
                            &entry,
                            fold,
                            sheet_defaults.as_ref(),
                            template.as_deref().map(|file| (file, &mut counters)),
                        )
                    })
                    .await
                }
            },
            move |result| {
                Message::Project(ProjectMsg::AddNewSchematicWritten {
                    project_id,
                    path,
                    result,
                    designators,
                })
            },
        )
    }

    /// Set the project's designator standard to `standard` when it differs,
    /// as a Project Options edit would (dirty, undoable).
    pub(crate) fn apply_sheet_designators(
        &mut self,
        project_id: ProjectId,
        standard: signex_types::designator::DesignatorStandard,
    ) {
        apply_sheet_designators(self, project_id, standard)
    }

    fn refuse_add_while_project_saving(&self) {
        refuse_add_while_project_saving(self)
    }

    /// Completion of the sheet job: register the sheet on the project the
    /// dialog was opened for, or report the failure. A sheet the saved
    /// project already lists (`Patched`) leaves the project's dirty state as
    /// it was, so other unsaved project edits are neither written nor lost.
    /// The setup dialog's designator standard (`designators`) is applied only
    /// once the sheet is written, so a refused or failed write changes
    /// nothing (#2232).
    pub(crate) fn handle_add_new_schematic_written(
        &mut self,
        project_id: ProjectId,
        path: std::path::PathBuf,
        result: Result<EntryPatch, String>,
        designators: Option<signex_types::designator::DesignatorStandard>,
    ) {
        handle_add_new_schematic_written(self, project_id, path, result, designators)
    }

    fn register_written_schematic(
        &mut self,
        project_id: ProjectId,
        path: &std::path::Path,
        patch: EntryPatch,
    ) {
        let path = path.to_path_buf();
        let Some((_, project_path)) =
            self.project_dir_and_path(project_id, "Add New", std::slice::from_ref(&path))
        else {
            return;
        };
        let name = path
            .file_name()
            .map_or_else(String::new, |n| n.to_string_lossy().into_owned());
        // Held since the write started (#3076): the sheet stays unlisted,
        // unless the worker already patched the saved project file, which
        // memory then follows so the two agree.
        let edit = crate::extension::EditKind::Edit;
        let held = self.refuse_if_project_leased(project_id, edit).is_some();
        if held && !matches!(patch, EntryPatch::Patched(..)) {
            crate::diagnostics::log_warning(format!(
                "Add New: {name} was written in the project folder but not listed in the project"
            ));
            return;
        }
        if let EntryPatch::Patched(bytes, read) = patch {
            self.document_state
                .note_project_patched(&project_path, &bytes, read);
            self.register_project_file(project_id, &path);
            if held {
                // Nor is the held file committed to project git.
                crate::diagnostics::log_warning(format!(
                    "Added {name}: the saved project file was patched by a write that started \
                     before an extension held it"
                ));
            } else {
                crate::diagnostics::log_info(format!(
                    "Added {name}; the saved project file now lists it."
                ));
                self.commit_bytes_to_project_git(
                    &project_path,
                    &format!("Add sheet {name}"),
                    crate::app::state::CommitBytes {
                        bytes,
                        sequence: 0,
                        asked_by: None,
                    },
                );
            }
        } else if self.register_project_file(project_id, &path) {
            let why = match &patch {
                EntryPatch::NoProjectFile => "the project has not been saved yet",
                EntryPatch::Unreadable(_) => "the saved project file could not be read",
                // The saved project already lists it: nothing is left to save.
                _ => {
                    self.refresh_panel_ctx();
                    return;
                }
            };
            self.document_state.mark_document_dirty(&project_path);
            crate::diagnostics::log_warning(format!(
                "Save the project to list the new sheet {name}; {why}."
            ));
        }
        self.refresh_panel_ctx();
    }

    /// The entry string a file inside the project is listed under: its path
    /// below the project with forward slashes on every platform. `Err` is the
    /// refusal to log (outside the project, or not valid UTF-8).
    fn project_entry_name(
        project_dir: &std::path::Path,
        file_path: &std::path::Path,
        fold: crate::app::CaseFold,
    ) -> Result<String, fn(&std::path::Path)> {
        project_entry_name(project_dir, file_path, fold)
    }

    pub(crate) fn handle_add_existing_file_picked(
        &mut self,
        project_id: ProjectId,
        paths: Option<Vec<std::path::PathBuf>>,
    ) -> iced::Task<Message> {
        handle_add_existing_file_picked(self, project_id, paths)
    }

    /// Completion of the Add Existing copies: report each failure, register
    /// the files that made it onto the project the dialog was opened for.
    pub(crate) fn handle_add_existing_files_copied(
        &mut self,
        project_id: ProjectId,
        project_dir: &std::path::Path,
        results: Result<Vec<Result<std::path::PathBuf, String>>, String>,
    ) -> iced::Task<Message> {
        self.end_project_write(project_dir);
        let results = match results {
            Ok(r) => r,
            Err(e) => vec![Err(e)],
        };
        let mut landed = Vec::new();
        for result in results {
            match result {
                Ok(path) => landed.push(path),
                Err(e) => crate::diagnostics::log_error("Add Existing", &anyhow::anyhow!("{e}")),
            }
        }
        let Some((_, project_path)) =
            self.project_dir_and_path(project_id, "Add Existing", &landed)
        else {
            return iced::Task::none();
        };
        // Held since the copy started (#3076): the copies stay, unlisted.
        let edit = crate::extension::EditKind::Edit;
        if !landed.is_empty() && self.refuse_if_project_leased(project_id, edit).is_some() {
            crate::diagnostics::log_warning(format!(
                "Add Existing: {} file(s) copied into the project folder but not listed in \
                 the project",
                landed.len()
            ));
            return iced::Task::none();
        }
        let mut any_added = false;
        let mut new_libraries = Vec::new();
        for path in landed {
            if self.register_project_file(project_id, &path) {
                any_added = true;
                if add_io::is_snxlib(&path) {
                    new_libraries.push(path);
                }
            }
        }
        if any_added {
            // Mark the .snxprj dirty so the user knows to save. The
            // file copy already touched disk (irreversible) but the
            // project's *list* of children only persists once Save
            // writes the JSON .snxprj.
            self.document_state.mark_document_dirty(&project_path);
        }
        self.refresh_panel_ctx();
        self.mount_added_libraries(new_libraries)
    }

    /// Mount each freshly registered `.snxlib` off the update thread, as the
    /// project-open fan-out does, so it reaches the Components panel without
    /// a reopen (#1213). A failure lands in the Messages panel.
    pub(crate) fn mount_added_libraries(
        &mut self,
        paths: Vec<std::path::PathBuf>,
    ) -> iced::Task<Message> {
        mount_added_libraries(self, paths)
    }

    /// The project a project-tree path points into, as a stable id. The tree
    /// path's first segment is an index into the live list; that index is only
    /// good until the next await, so it is resolved to an id before any dialog
    /// opens and the completion looks the project up again (#833).
    fn project_id_for_tree_path(&self, tree_path: &[usize]) -> Option<ProjectId> {
        project_id_for_tree_path(self, tree_path)
    }

    /// Resolve a completion's project at completion time: its directory and
    /// `.snxprj` path, or `None` — logged to the Messages panel — when the
    /// project was closed while the dialog was open (#833).
    fn project_dir_and_path(
        &self,
        project_id: ProjectId,
        action: &str,
        on_disk: &[std::path::PathBuf],
    ) -> Option<(std::path::PathBuf, std::path::PathBuf)> {
        project_dir_and_path(self, project_id, action, on_disk)
    }

    fn log_already_listed(file_path: &std::path::Path, entry: &str) {
        log_already_listed(file_path, entry)
    }

    fn entry_or_refuse(
        filename: Result<String, fn(&std::path::Path)>,
        file_path: &std::path::Path,
    ) -> Option<String> {
        entry_or_refuse(filename, file_path)
    }

    fn log_outside_project_refusal(file_path: &std::path::Path) {
        log_outside_project_refusal(file_path)
    }

    fn log_non_utf8_refusal(file_path: &std::path::Path) {
        log_non_utf8_refusal(file_path)
    }

    /// Push a freshly added file into the project's in-memory model so
    /// the tree picks it up. Returns `true` when something was actually
    /// inserted (the caller flips the project dirty bit on `true`).
    /// Files already referenced are skipped — re-adding the same file
    /// is a no-op rather than a duplicate row.
    pub(crate) fn register_project_file(
        &mut self,
        project_id: ProjectId,
        file_path: &std::path::Path,
    ) -> bool {
        let Some(loaded) = self.document_state.project_by_id_mut(project_id) else {
            return false;
        };
        if file_path.file_name().and_then(|s| s.to_str()).is_none() {
            Self::log_non_utf8_refusal(file_path);
            return false;
        }
        // A file picked from a project subdirectory is registered by its path
        // below the project (forward slashes on every platform), because
        // `SheetEntry.filename` / `pcb_file` are joined onto the project
        // directory. A file at the project root, or one copied in (it lands
        // at the root), stays a bare name. A sheet or PCB outside the project
        // has no such entry and is refused; `Err` names the refusal to log.
        let filename = Self::project_entry_name(loaded.dir(), file_path, loaded.case_fold);
        let fold = loaded.case_fold;
        let project_dir = loaded.dir().to_path_buf();
        let is_listed = |entry: &str| {
            crate::app::state::library_entry::entry_resolves_to(
                &project_dir,
                entry,
                file_path,
                fold,
            )
        };
        let ext = file_path
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("")
            .to_ascii_lowercase();
        match ext.as_str() {
            "snxsch" => {
                let Some(filename) = Self::entry_or_refuse(filename, file_path) else {
                    return false;
                };
                if let Some(listed) = loaded.data.sheets.iter().find(|s| is_listed(&s.filename)) {
                    Self::log_already_listed(file_path, &listed.filename);
                    return false;
                }
                register_sheet_entry(loaded, &filename)
            }
            "snxpcb" => {
                let Some(filename) = Self::entry_or_refuse(filename, file_path) else {
                    return false;
                };
                if let Some(listed) = loaded.data.pcb_file.as_deref().filter(|e| is_listed(e)) {
                    Self::log_already_listed(file_path, listed);
                    return false;
                }
                if loaded.data.pcb_file.is_some() {
                    crate::diagnostics::log_error(
                        "Add Existing: project already has a PCB file",
                        &anyhow::anyhow!(
                            "kept existing {:?}, ignoring {}",
                            loaded.data.pcb_file,
                            filename,
                        ),
                    );
                    return false;
                }
                loaded.data.pcb_file = Some(filename);
                true
            }
            "snxlib" => {
                // Inside the project: stored relative to it. Outside: absolute
                // and Shared. Either way it resolves to the picked path
                // (#1215); duplicates are judged on the resolved path.
                use crate::app::state::library_entry::{is_library_listed, library_entry_location};
                let project_dir = std::path::PathBuf::from(&loaded.data.dir);
                let fold = loaded.case_fold;
                if is_library_listed(&loaded.data, file_path, fold) {
                    return false;
                }
                let (entry_path, kind) = library_entry_location(&project_dir, file_path, fold);
                loaded
                    .data
                    .libraries
                    .push(signex_types::project::LibraryEntry {
                        path: entry_path,
                        kind,
                        library_id: None,
                        unknown: Default::default(),
                    });
                true
            }
            _ => {
                // .snxsym / .snxfpt are owned by a library; adding them
                // direct to a project doesn't fit the data model. Log
                // and skip — the user should add the parent .snxlib.
                crate::diagnostics::log_error(
                    "Add Existing: unsupported file type for project tree",
                    &anyhow::anyhow!(
                        ".{} files belong inside a .snxlib library, not the project root",
                        ext,
                    ),
                );
                false
            }
        }
    }
}

/// Whether the new sheet's `path` has another kind's extension: said in the
/// Messages panel and on a card, before anything is written.
fn refuse_new_sheet_named_as_other_kind(app: &mut Signex, path: &std::path::Path) -> bool {
    let Err(why) = crate::app::state::document_kinds::refuse_other_kinds_name(path) else {
        return false;
    };
    crate::diagnostics::log_warning(format!("Add New Schematic refused: {why}"));
    let detail = crate::app::state::untranslated(why);
    app.document_view.error_notice = Some(crate::app::state::ErrorNotice::create(detail));
    true
}

/// A new sheet of a project and its entry there.
struct NewListedSheet {
    project_id: ProjectId,
    project_dir: std::path::PathBuf,
    project_path: std::path::PathBuf,
    path: std::path::PathBuf,
    entry: String,
    fold: crate::app::CaseFold,
    designators: Option<signex_types::designator::DesignatorStandard>,
}

/// Create the sheet and list it in the saved project through the document
/// store; `text`, run on the worker, gives what the sheet's file holds.
fn create_listed_through_store(
    app: &mut Signex,
    sheet: NewListedSheet,
    text: impl FnOnce() -> Result<String, String> + Send + 'static,
) -> iced::Task<Message> {
    let NewListedSheet {
        project_id,
        project_dir,
        project_path,
        path,
        entry,
        fold,
        designators,
    } = sheet;
    let place = CreatePlace {
        project: Some(project_id),
        folder: project_dir,
        file: path.clone(),
        beside: project_path.clone(),
    };
    let target = path.clone();
    let asked_by = app.command_subject();
    Creation::new(
        place,
        asked_by,
        move |files| {
            let text = text()?;
            files.create_listed_sheet((&target, &text), &project_path, &entry, fold)
        },
        move |result| {
            Message::Project(ProjectMsg::AddNewSchematicWritten {
                project_id,
                path,
                result: result.map_err(|failed| failed.why),
                designators,
            })
        },
    )
    .begin(app)
}

fn add_existing_to_project(app: &mut Signex, tree_path: Vec<usize>) -> iced::Task<Message> {
    let Some(project_id) = app.project_id_for_tree_path(&tree_path) else {
        return iced::Task::none();
    };
    let i18n = &app.ui_state.i18n;
    let dialog = app
        .ui_state
        .io
        .picker
        .dialog()
        .title_in(i18n, ids::FILE_DIALOG_ADD_EXISTING)
        .filter_in(
            i18n,
            ids::FILE_FILTER_ALL_SUPPORTED,
            &["snxsch", "snxpcb", "snxlib", "snxsym", "snxfpt"],
        )
        .filter_in(i18n, ids::FILE_FILTER_SCHEMATIC, &["snxsch"])
        .filter_in(i18n, ids::FILE_FILTER_PCB, &["snxpcb"])
        .filter_in(i18n, ids::FILE_FILTER_LIBRARY, &["snxlib"])
        .filter_in(i18n, ids::FILE_FILTER_SYMBOL, &["snxsym"])
        .filter_in(i18n, ids::FILE_FILTER_FOOTPRINT, &["snxfpt"]);
    iced::Task::perform(async move { dialog.pick_files().await }, move |paths| {
        Message::Project(ProjectMsg::AddExistingFilePicked { project_id, paths })
    })
}

fn add_new_schematic(app: &mut Signex, tree_path: Vec<usize>) -> iced::Task<Message> {
    let Some(project_id) = app.project_id_for_tree_path(&tree_path) else {
        return iced::Task::none();
    };
    app.open_document_setup(crate::app::SetupKind::Sheet, Some(project_id))
}

fn add_new_schematic_from_template(app: &mut Signex, tree_path: Vec<usize>) -> iced::Task<Message> {
    let Some(project_id) = app.project_id_for_tree_path(&tree_path) else {
        return iced::Task::none();
    };
    app.open_sheet_template_setup(project_id)
}

fn pick_new_schematic_path(
    app: &mut Signex,
    project_id: ProjectId,
    choice: crate::app::SheetChoice,
) -> iced::Task<Message> {
    let project_dir = match app
        .document_state
        .project_by_id(project_id)
        .and_then(|p| p.path.parent().map(|d| d.to_path_buf()))
    {
        Some(d) => d,
        None => return iced::Task::none(),
    };
    let default_name = unique_name_in(&project_dir, "Sheet", "snxsch");
    let picker = app.ui_state.io.picker.clone();
    let i18n = app.ui_state.i18n.clone();
    iced::Task::perform(
        async move {
            picker
                .dialog()
                .title_in(&i18n, ids::FILE_DIALOG_ADD_NEW_SCHEMATIC)
                .set_directory(&project_dir)
                .set_file_name(&default_name)
                .filter_in(&i18n, ids::FILE_FILTER_SCHEMATIC, &["snxsch"])
                .save_file()
                .await
                .map(crate::io_ports::SavePick::into_path)
        },
        move |path| {
            Message::Project(ProjectMsg::AddNewSchematicPicked {
                project_id,
                path,
                choice: Some(choice.clone()),
            })
        },
    )
}

fn add_project_symbol_library(app: &mut Signex, tree_path: Vec<usize>) -> iced::Task<Message> {
    let Some(project_id) = app.project_id_for_tree_path(&tree_path) else {
        return iced::Task::none();
    };
    let project_dir = match app
        .document_state
        .project_by_id(project_id)
        .and_then(|p| p.path.parent().map(|d| d.to_path_buf()))
    {
        Some(d) => d,
        None => return iced::Task::none(),
    };
    let default_name = unique_name_in(&project_dir, "SymbolLibrary", "snxsym");
    let picker = app.ui_state.io.picker.clone();
    let i18n = app.ui_state.i18n.clone();
    iced::Task::perform(
        async move {
            picker
                .dialog()
                .title_in(&i18n, ids::FILE_DIALOG_NEW_SYMBOL_LIBRARY)
                .set_directory(&project_dir)
                .set_file_name(&default_name)
                .filter_in(&i18n, ids::FILE_FILTER_SYMBOL_LIBRARY, &["snxsym"])
                .save_file()
                .await
                .map(crate::io_ports::SavePick::into_path)
        },
        move |picked| match picked {
            Some(path) => {
                Message::Library(crate::library::LibraryMessage::AddLibrarySymbolFilePicked {
                    project_id,
                    path,
                })
            }
            None => Message::noop(),
        },
    )
}

fn add_project_footprint_library(app: &mut Signex, tree_path: Vec<usize>) -> iced::Task<Message> {
    let Some(project_id) = app.project_id_for_tree_path(&tree_path) else {
        return iced::Task::none();
    };
    let project_dir = match app
        .document_state
        .project_by_id(project_id)
        .and_then(|p| p.path.parent().map(|d| d.to_path_buf()))
    {
        Some(d) => d,
        None => return iced::Task::none(),
    };
    let default_name = unique_name_in(&project_dir, "FootprintLibrary", "snxfpt");
    let picker = app.ui_state.io.picker.clone();
    let i18n = app.ui_state.i18n.clone();
    iced::Task::perform(
        async move {
            picker
                .dialog()
                .title_in(&i18n, ids::FILE_DIALOG_NEW_PCB_LIBRARY)
                .set_directory(&project_dir)
                .set_file_name(&default_name)
                .filter_in(&i18n, ids::FILE_FILTER_FOOTPRINT_LIBRARY, &["snxfpt"])
                .save_file()
                .await
                .map(crate::io_ports::SavePick::into_path)
        },
        move |picked| match picked {
            Some(path) => Message::Library(
                crate::library::LibraryMessage::AddLibraryFootprintFilePicked { project_id, path },
            ),
            None => Message::noop(),
        },
    )
}

fn apply_sheet_designators(
    app: &mut Signex,
    project_id: ProjectId,
    standard: signex_types::designator::DesignatorStandard,
) {
    let Some(project) = app.document_state.project_by_id(project_id) else {
        return;
    };
    let current = project
        .data
        .designator_standard()
        .unwrap_or(signex_types::project::DEFAULT_DESIGNATORS);
    if current == standard {
        return;
    }
    let defaults = project.data.project_defaults.clone();
    app.apply_project_general(
        project_id,
        signex_engine::ProjectGeneralCommand::SetProjectDefaults {
            defaults,
            designators: Some(standard),
            typing: None,
        },
    );
}

fn refuse_add_while_project_saving(_app: &Signex) {
    crate::diagnostics::log_warning(
        "Add New Schematic refused: the project file is still being saved; try again in a \
             moment.",
    );
}

fn handle_add_new_schematic_written(
    app: &mut Signex,
    project_id: ProjectId,
    path: std::path::PathBuf,
    result: Result<EntryPatch, String>,
    designators: Option<signex_types::designator::DesignatorStandard>,
) {
    app.end_project_write(&path);
    app.document_state.pending_path_ops.finish_add_sheet(&path);
    let patch = match result {
        Ok(patch) => patch,
        Err(e) => {
            crate::diagnostics::log_error("Add New Schematic", &anyhow::anyhow!("{e}"));
            return;
        }
    };
    app.register_written_schematic(project_id, &path, patch);
    if let Some(standard) = designators {
        app.apply_sheet_designators(project_id, standard);
    }
}

fn project_entry_name(
    project_dir: &std::path::Path,
    file_path: &std::path::Path,
    fold: crate::app::CaseFold,
) -> Result<String, fn(&std::path::Path)> {
    use crate::app::state::library_entry::library_entry_location;
    let (rel, kind) = library_entry_location(project_dir, file_path, fold);
    match kind {
        signex_types::project::LibraryEntryKind::ProjectLocal => rel
            .components()
            .map(|c| c.as_os_str().to_str())
            .collect::<Option<Vec<&str>>>()
            .map(|parts| parts.join("/"))
            .ok_or(Signex::log_non_utf8_refusal),
        _ => Err(Signex::log_outside_project_refusal),
    }
}

fn handle_add_existing_file_picked(
    app: &mut Signex,
    project_id: ProjectId,
    paths: Option<Vec<std::path::PathBuf>>,
) -> iced::Task<Message> {
    let Some(paths) = paths else {
        return iced::Task::none();
    };
    let Some((project_dir, _)) = app.project_dir_and_path(project_id, "Add Existing", &[]) else {
        return iced::Task::none();
    };
    // A read-only project cannot list the files: copy nothing (#2904).
    if app.refuse_file_list_change(
        project_id,
        crate::app::read_only_project::FileListChange::AddExisting(&paths),
    ) {
        return iced::Task::none();
    }
    if app.refuse_with_notice_while_project_moves(
        &project_dir,
        "add files to",
        crate::app::state::ErrorNotice::create,
    ) {
        return iced::Task::none();
    }
    let fold =
        crate::app::state::project_case::fold_of(app.document_state.project_by_id(project_id));
    let plans: Vec<_> = paths
        .into_iter()
        .map(|p| add_io::plan_existing(&project_dir, p, fold))
        .collect();
    // Only the copies are written: with ports they go through the store, and
    // a file already in place needs no folder bound.
    let through_store = app.effect_ports.is_some();
    let mut copies = Vec::new();
    let plans: Vec<_> = (plans.into_iter())
        .filter_map(|plan| match plan {
            add_io::ExistingPlan::Copy { src, dest } if through_store => {
                copies.push((src, dest));
                None
            }
            plan => Some(plan),
        })
        .collect();
    let copied = if copies.is_empty() {
        iced::Task::none()
    } else {
        copy_existing_through_store(app, project_id, project_dir.clone(), copies)
    };
    if plans.is_empty() {
        return copied;
    }
    app.begin_project_write(&project_dir);
    let in_place = iced::Task::perform(
        async move {
            add_io::on_blocking_pool(move || {
                Ok(plans
                    .into_iter()
                    .map(add_io::run_existing)
                    .collect::<Vec<_>>())
            })
            .await
        },
        move |results| {
            Message::Project(ProjectMsg::AddExistingFilesCopied {
                project_id,
                project_dir: project_dir.clone(),
                results,
            })
        },
    );
    iced::Task::batch([in_place, copied])
}

/// Copy the picked files (from, to) into the project's folder through the
/// document store, each only where no file is.
fn copy_existing_through_store(
    app: &mut Signex,
    project_id: ProjectId,
    project_dir: std::path::PathBuf,
    copies: Vec<(std::path::PathBuf, std::path::PathBuf)>,
) -> iced::Task<Message> {
    let first = copies.first().map(|(_, dest)| dest.clone());
    let file = first.unwrap_or_else(|| project_dir.clone());
    let place = CreatePlace {
        project: Some(project_id),
        folder: project_dir.clone(),
        beside: file.clone(),
        file,
    };
    app.begin_project_write(&project_dir);
    let asked_by = app.command_subject();
    Creation::new(
        place,
        asked_by,
        move |files| {
            let copied = copies.into_iter();
            Ok(copied
                .map(|(src, dest)| add_io::copy_picked_in(files, &src, dest))
                .collect::<Vec<_>>())
        },
        move |results| {
            Message::Project(ProjectMsg::AddExistingFilesCopied {
                project_id,
                project_dir,
                results: results.map_err(|failed| failed.why),
            })
        },
    )
    .begin(app)
}

fn mount_added_libraries(app: &mut Signex, paths: Vec<std::path::PathBuf>) -> iced::Task<Message> {
    use crate::library::mount::{MountIntent, MountRequest, spawn_pending_mounts};
    let mut cold = Vec::new();
    let mut tasks = Vec::new();
    for path in paths {
        match app.library.request_mount(&path, MountIntent::Silent) {
            MountRequest::Spawn => cold.push(path),
            // Already mounted: rescan it the way project open does, so
            // primitive files written by another process show up.
            MountRequest::AlreadyMounted => tasks.push(
                app.refresh_library_task(&path, crate::library::refresh::RefreshFollowUp::Nothing),
            ),
            MountRequest::InFlight => {}
        }
    }
    tasks.push(spawn_pending_mounts(app, cold));
    iced::Task::batch(tasks)
}

fn project_id_for_tree_path(app: &Signex, tree_path: &[usize]) -> Option<ProjectId> {
    let &project_idx = tree_path.first()?;
    app.document_state.projects.get(project_idx).map(|p| p.id)
}

fn project_dir_and_path(
    app: &Signex,
    project_id: ProjectId,
    action: &str,
    on_disk: &[std::path::PathBuf],
) -> Option<(std::path::PathBuf, std::path::PathBuf)> {
    let resolved = app.document_state.project_by_id(project_id).and_then(|p| {
        p.path
            .parent()
            .map(|dir| (dir.to_path_buf(), p.path.clone()))
    });
    if resolved.is_none() {
        if on_disk.is_empty() {
            crate::diagnostics::log_warning(format!(
                "{action}: the target project ({project_id}) was closed before the dialog \
                     finished; nothing was added"
            ));
        } else {
            let files = on_disk
                .iter()
                .map(|p| p.display().to_string())
                .collect::<Vec<_>>()
                .join(", ");
            crate::diagnostics::log_warning(format!(
                "{action}: the target project ({project_id}) was closed before the write \
                     finished. The file(s) are already on disk but are not in any project: \
                     {files}. Use Add Existing from inside the project to add them."
            ));
        }
    }
    resolved
}

fn log_already_listed(file_path: &std::path::Path, entry: &str) {
    crate::diagnostics::log_warning(format!(
        "Add Existing: {} is already in the project as {entry}; not added again",
        file_path.display()
    ));
}

fn entry_or_refuse(
    filename: Result<String, fn(&std::path::Path)>,
    file_path: &std::path::Path,
) -> Option<String> {
    filename.map_err(|refuse| refuse(file_path)).ok()
}

fn log_outside_project_refusal(file_path: &std::path::Path) {
    crate::diagnostics::log_warning(format!(
        "Add Existing: not added, {} is not inside the project directory",
        file_path.display()
    ));
}

fn log_non_utf8_refusal(file_path: &std::path::Path) {
    crate::diagnostics::log_warning(format!(
        "Add Existing: not added, the path is not valid UTF-8: {}",
        file_path.display()
    ));
}

/// Pick a filename under `dir` that doesn't collide with anything on
/// disk. Tries `<base>.<ext>`, then `<base>2.<ext>`, `<base>3.<ext>`,
/// etc. Used to seed the Add-New-Schematic Save-As dialog so the user
/// doesn't have to dodge an existing file by hand.
fn unique_name_in(dir: &std::path::Path, base: &str, ext: &str) -> String {
    let primary = format!("{base}.{ext}");
    if !dir.join(&primary).exists() {
        return primary;
    }
    for n in 2..=999 {
        let name = format!("{base}{n}.{ext}");
        if !dir.join(&name).exists() {
            return name;
        }
    }
    primary
}

/// List the schematic `filename` (relative to the project folder) among the
/// project's sheets: the one place a sheet is registered. Compared under the
/// project's case rules, so `Sheet1.snxsch` and `sheet1.snxsch` are one sheet
/// on a case-insensitive volume. The first sheet listed becomes the root when
/// the project has none. `true` when something was added.
pub(crate) fn register_sheet_entry(loaded: &mut crate::app::LoadedProject, filename: &str) -> bool {
    let fold = crate::app::state::project_case::fold_of(Some(&*loaded));
    crate::app::project_entry_disk::register_entry(&mut loaded.data, filename, fold)
}
