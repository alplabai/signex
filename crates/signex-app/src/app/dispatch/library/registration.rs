//! Library lifecycle handlers — creating a library for a project or
//! at a path, the open-library picker, adding standalone symbol /
//! footprint files, and registering a standalone library onto the
//! active project.

use super::*;
use crate::persist::SaveClaim;

impl Signex {
    /// Resolution of the "New Component Library" save-as dialog — pops
    /// the New Library dialog (Git / LFS opt-in) rather than
    /// creating immediately.
    pub(super) fn handle_prompt_library_create_options(
        &mut self,
        project_path: std::path::PathBuf,
        lib_path: std::path::PathBuf,
    ) -> Task<Message> {
        handle_prompt_library_create_options(self, project_path, lib_path)
    }

    /// New Library dialog — toggle the "Use Git LFS" switch.
    pub(super) fn handle_library_create_options_toggle_lfs(&mut self) -> Task<Message> {
        handle_library_create_options_toggle_lfs(self)
    }

    /// New Library dialog — toggle the "Enable version control" switch.
    /// Clears a version-control refusal, which only applies with it on; a
    /// refusal of the path itself stays either way.
    pub(super) fn handle_library_create_options_toggle_git(&mut self) -> Task<Message> {
        handle_library_create_options_toggle_git(self)
    }

    /// New Library dialog — Create Library button.
    pub(super) fn handle_library_create_options_confirm(&mut self) -> Task<Message> {
        handle_library_create_options_confirm(self)
    }

    /// Mark the open New Library dialog refused when its path is already
    /// taken (mockup row 133). Returns `true` when it was.
    fn refuse_existing_library(&mut self) -> bool {
        refuse_existing_library(self)
    }

    /// Mark the open New Library dialog refused when its path can never be
    /// registered: a file name that is not portable, or a library the
    /// project already waits to create. Returns `true` when it was.
    fn refuse_unusable_library_path(&mut self) -> bool {
        refuse_unusable_library_path(self)
    }

    /// Whether the project at `project_path` already holds a pending library
    /// at `lib_path`. Compared the way the project's volume does (probed on
    /// load, #694), so `Parts.snxlib` and `parts.snxlib` are one library
    /// where it ignores case; two entries would share a tree key (#855).
    fn library_waits_to_be_created(
        &self,
        project_path: &std::path::Path,
        lib_path: &std::path::Path,
    ) -> bool {
        library_waits_to_be_created(self, project_path, lib_path)
    }

    /// New Library dialog — "Open existing library" on the refusal banner:
    /// close the dialog and open the library at the path. Nothing is written.
    pub(super) fn handle_library_create_options_open_existing(&mut self) -> Task<Message> {
        handle_library_create_options_open_existing(self)
    }

    /// New Library dialog — "Choose another location…" on the refusal
    /// banner: close the dialog and reopen the save-as picker for the same
    /// project. Nothing is written; the reopened dialog starts with its
    /// options off again.
    pub(super) fn handle_library_create_options_relocate(&mut self) -> Task<Message> {
        handle_library_create_options_relocate(self)
    }

    /// Spawn the "New Component Library" Save-As dialog for the
    /// project rooted at `project_root`. The dialog defaults to
    /// `<project_dir>/<project>-lib/<project>-lib.snxlib` (a subfolder of
    /// its own, so a version-controlled library gets its own repository
    /// rather than reopening the project's), but the user can navigate
    /// to a global directory to create a shared library. On confirm,
    /// the dialog dispatches `CreateLibraryAtPath`, which registers the
    /// library as pending (`commands::register_pending_library`); the
    /// project save then creates it on disk with
    /// `commands::create_pending_library` and mounts it.
    ///
    /// We deliberately do NOT touch disk here — the previous "instant
    /// create on click" behaviour was confusing because users
    /// couldn't see where it was going to land or override the
    /// default name.
    pub(super) fn handle_create_library_for_project(
        &mut self,
        project_root: std::path::PathBuf,
    ) -> Task<Message> {
        handle_create_library_for_project(self, project_root)
    }

    /// Resolution of the New Library dialog (Stage 11 of
    /// `v0.9-snxlib-as-file-plan.md`). Re-resolves the project (in
    /// case it was unloaded between modal spawn + confirm), then
    /// **registers** a pending library — no disk writes here. The
    /// actual `.snxlib/` directory + manifest + git scaffolding land
    /// at project-save time via
    /// `commands::create_pending_library`, called from
    /// `begin_project_save`. Closes
    /// `feedback_no_disk_writes_without_user_save.md`'s "wait for
    /// explicit user save" invariant. `use_lfs` carries the dialog's
    /// switch state — when on, the eventual adapter writes
    /// `.gitattributes` for `*.step` / `*.stp` / `*.wrl` / `*.iges`
    /// and stages it into the initial commit.
    pub(super) fn handle_create_library_at_path(
        &mut self,
        project_path: std::path::PathBuf,
        lib_path: std::path::PathBuf,
        enable_git: bool,
        use_lfs: bool,
    ) -> Task<Message> {
        // The dialog refuses this first; kept for a project state that moved
        // since its Create press.
        if self.library_waits_to_be_created(&project_path, &lib_path) {
            crate::diagnostics::log_warning(format!(
                "Library {} is already waiting to be created; save the project to create it.",
                lib_path.display()
            ));
            return Task::none();
        }
        // The project file lists the library: a held one refuses it (#3076).
        let edit = crate::extension::EditKind::Edit;
        if self.refuse_if_leased(&project_path, edit).is_some() {
            return Task::none();
        }
        let Some(loaded) = self
            .document_state
            .projects
            .iter_mut()
            .find(|p| p.path == project_path)
        else {
            tracing::warn!(
                target: "signex::library",
                path = %project_path.display(),
                "create library: project unloaded between dialog spawn and confirm"
            );
            return Task::none();
        };

        match crate::library::commands::register_pending_library(
            lib_path.clone(),
            enable_git,
            use_lfs,
        ) {
            Ok((library_id, spec)) => {
                loaded.pending_libraries.insert(library_id, spec);
                tracing::info!(
                    target: "signex::library",
                    project = %loaded.path.display(),
                    library = %lib_path.display(),
                    library_id = %library_id,
                    use_lfs,
                    "registered pending library — disk write deferred to project save"
                );
                // Mark the project file dirty so the user is prompted
                // to persist the new library entry in the `.snxprj`.
                let project_path = loaded.path.clone();
                self.document_state.mark_document_dirty(&project_path);
            }
            Err(e) => {
                tracing::warn!(
                    target: "signex::library",
                    project = %loaded.path.display(),
                    library = %lib_path.display(),
                    use_lfs,
                    error = %e,
                    "register_pending_library failed (path validation)"
                );
            }
        }

        self.refresh_panel_ctx();
        Task::none()
    }

    /// A component under an expanded Library panel row was clicked: the
    /// first click highlights it, a second click on it inside the window
    /// opens its Component Preview (single-click highlights, double-click
    /// opens, like the project tree).
    fn handle_panel_component_clicked(
        &mut self,
        key: crate::library::state::ComponentsPanelRowKey,
    ) -> Task<Message> {
        handle_panel_component_clicked(self, key)
    }

    pub(super) fn handle_picker_message(&mut self, msg: PickerMsg) -> Task<Message> {
        handle_picker_message(self, msg)
    }

    /// ↑ or ↓ over the picker's list (mockup row 129): select the listed row
    /// `step` rows on, read its preview and scroll it into view. Only the
    /// stages that show the list move.
    fn step_picker_selection(&mut self, step: isize) -> Task<Message> {
        step_picker_selection(self, step)
    }

    /// Read the picker's selected row's symbol and footprint on a worker
    /// for the preview column (mockup row 129); the result lands as
    /// `PickerMsg::PreviewLoaded`. A read that is still current is kept.
    pub(crate) fn start_picker_preview_load(&mut self) -> Task<Message> {
        start_picker_preview_load(self)
    }

    /// The preview key of the picker's selected row. A row whose table is
    /// no longer known keeps an empty table, so its read still lands (as
    /// failed) on the row the tiles show.
    fn picker_preview_key(&self) -> Option<crate::library::state::ComponentsPanelRowKey> {
        picker_preview_key(self)
    }

    /// F34 — Save-As dialog confirmed for a new symbol library file
    /// (`.snxsym`). The user picked the location + filename in the
    /// rfd `save_file()` dialog — that click IS the explicit save
    /// action, so the empty `SymbolFile` is written off the update thread;
    /// [`handle_add_library_file_written`] then registers the path on
    /// `project_id` (the project the dialog was opened for) and opens it as a
    /// clean primitive editor tab (dirty=false). Subsequent edits flow
    /// through the regular `Ctrl+S → save_primitive_tab_at` path.
    pub(crate) fn handle_add_library_symbol_file_picked(
        &mut self,
        project_id: crate::app::state::ProjectId,
        path: std::path::PathBuf,
    ) -> Task<Message> {
        handle_add_library_symbol_file_picked(self, project_id, path)
    }

    /// F34 — Footprint counterpart to
    /// [`handle_add_library_symbol_file_picked`]. Writes an empty
    /// `FootprintFile` (TOML+TSV envelope), then registers the file as a
    /// project library entry and opens it as a clean primitive editor tab.
    pub(crate) fn handle_add_library_footprint_file_picked(
        &mut self,
        project_id: crate::app::state::ProjectId,
        path: std::path::PathBuf,
    ) -> Task<Message> {
        handle_add_library_footprint_file_picked(self, project_id, path)
    }

    fn write_new_library_file(
        &mut self,
        project_id: crate::app::state::ProjectId,
        path: std::path::PathBuf,
        text: Result<String, String>,
        kind: &'static str,
    ) -> Task<Message> {
        let text = match text {
            Ok(t) => t,
            Err(e) => {
                crate::diagnostics::log_warning(format!(
                    "New {kind} library {}: serialize failed: {e}",
                    path.display()
                ));
                return Task::none();
            }
        };
        let Some(claim) = claim_new_library_file(self, &path) else {
            return Task::none();
        };
        // The project file will list it: a held one refuses it (#3076).
        let edit = crate::extension::EditKind::Edit;
        if self.refuse_if_project_leased(project_id, edit).is_some() {
            return Task::none();
        }
        self.begin_project_write(&path);
        Task::perform(
            {
                let path = path.clone();
                crate::app::handlers::dock::project_navigation::add_io::on_blocking_pool_holding(
                    claim,
                    move || write_library_file(&path, &text),
                )
            },
            move |result| {
                Message::Library(LibraryMessage::AddLibraryFileWritten {
                    project_id,
                    path,
                    result,
                })
            },
        )
    }

    /// Completion of the new-library-file write: a failure goes to the
    /// Messages panel; success registers the file on the project the dialog
    /// was opened for (even if it is no longer the active one) and opens it.
    pub(crate) fn handle_add_library_file_written(
        &mut self,
        project_id: crate::app::state::ProjectId,
        path: std::path::PathBuf,
        result: Result<(), String>,
    ) -> Task<Message> {
        handle_add_library_file_written(self, project_id, path, result)
    }

    /// Push a `LibraryEntry` for `path` onto `project_id`'s `data.libraries`
    /// (project-local relative path when `path` is inside the project dir,
    /// absolute otherwise). Marks the project dirty + refreshes the panel
    /// context so the new entry shows immediately. No-op when the path is
    /// already registered; a project closed since the dialog opened is
    /// reported to the Messages panel.
    fn register_standalone_library_on_project(
        &mut self,
        project_id: crate::app::state::ProjectId,
        path: &std::path::Path,
    ) {
        use signex_types::project::LibraryEntry;
        // Held since the write started (#3076): the file stays, unlisted.
        let edit = crate::extension::EditKind::Edit;
        if self.refuse_if_project_leased(project_id, edit).is_some() {
            crate::diagnostics::log_warning(format!(
                "New library file {} is on disk but not listed in the project",
                path.display()
            ));
            return;
        }
        let target_idx = self
            .document_state
            .projects
            .iter()
            .position(|p| p.id == project_id);
        let Some(idx) = target_idx else {
            crate::diagnostics::log_warning(format!(
                "New library file {}: its project ({project_id}) was closed before the write \
                 finished. The file is already on disk but is not in any project; use Add \
                 Existing from inside the project to add it.",
                path.display()
            ));
            return;
        };
        let Some(loaded) = self.document_state.projects.get_mut(idx) else {
            return;
        };
        let project_dir = std::path::PathBuf::from(&loaded.data.dir);
        use crate::app::state::library_entry::{is_library_listed, library_entry_location};
        let fold = loaded.case_fold;
        let (entry_path, entry_kind) = library_entry_location(&project_dir, path, fold);
        // Skip if the same path is already on the list.
        if is_library_listed(&loaded.data, path, fold) {
            return;
        }
        loaded.data.libraries.push(LibraryEntry {
            path: entry_path,
            kind: entry_kind,
            library_id: None,
            unknown: Default::default(),
        });
        let project_path = loaded.path.clone();
        self.document_state.mark_document_dirty(&project_path);
        self.refresh_panel_ctx();
    }
}

fn handle_prompt_library_create_options(
    app: &mut Signex,
    project_path: std::path::PathBuf,
    lib_path: std::path::PathBuf,
) -> Task<Message> {
    // Stage 11 of `v0.9-snxlib-as-file-plan.md`: pop the
    // New Library dialog here instead of creating
    // immediately. The dialog lets the user opt into Git
    // LFS for binary 3D models before any disk +
    // `git init` runs. Confirming dispatches
    // `LibraryCreateOptionsConfirm` which calls into
    // `handle_create_library_at_path`.
    app.library.create_options = Some(LibraryCreateOptionsState {
        project_path,
        lib_path,
        enable_git: false,
        use_lfs: false,
        refusal: None,
        existing_library: false,
        path_refused: false,
    });
    Task::none()
}

fn handle_library_create_options_toggle_lfs(app: &mut Signex) -> Task<Message> {
    if let Some(state) = app.library.create_options.as_mut() {
        state.use_lfs = !state.use_lfs;
    }
    Task::none()
}

fn handle_library_create_options_toggle_git(app: &mut Signex) -> Task<Message> {
    if let Some(state) = app.library.create_options.as_mut() {
        state.enable_git = !state.enable_git;
        if !state.existing_library && !state.path_refused {
            state.refusal = None;
        }
        // LFS is meaningless without git — keep the two
        // toggles consistent so the user doesn't end up
        // with LFS-on-no-git which the adapter would
        // silently drop anyway.
        if !state.enable_git {
            state.use_lfs = false;
        }
    }
    Task::none()
}

fn handle_library_create_options_confirm(app: &mut Signex) -> Task<Message> {
    // Refuse before anything is registered or written, and keep the modal
    // open with the reason so the user can pick another place.
    if app.refuse_existing_library() || app.refuse_unusable_library_path() {
        return Task::none();
    }
    if let Some(state) = app.library.create_options.as_mut()
        && state.enable_git
        && let Some(reason) =
            signex_library::vcs_target_guard::library_repo_refusal(&state.lib_path)
    {
        state.refusal = Some(reason);
        return Task::none();
    }
    if let Some(state) = app.library.create_options.take() {
        app.handle_create_library_at_path(
            state.project_path,
            state.lib_path,
            state.enable_git,
            state.use_lfs,
        )
    } else {
        Task::none()
    }
}

fn refuse_existing_library(app: &mut Signex) -> bool {
    let i18n = &app.ui_state.i18n;
    let Some(state) = app.library.create_options.as_mut() else {
        return false;
    };
    if !state.lib_path.exists() {
        return false;
    }
    state.refusal = Some(i18n.message_plain(
        signex_i18n::ids::LIBRARY_CREATE_OPTIONS_EXISTS,
        &[(
            "file",
            signex_i18n::Arg::from(shown_file_name(&state.lib_path)),
        )],
    ));
    state.existing_library = true;
    true
}

fn refuse_unusable_library_path(app: &mut Signex) -> bool {
    let Some(state) = app.library.create_options.as_ref() else {
        return false;
    };
    let id = if crate::library::commands::validate_new_library_name(&state.lib_path).is_err() {
        signex_i18n::ids::LIBRARY_CREATE_OPTIONS_BAD_NAME
    } else if app.library_waits_to_be_created(&state.project_path, &state.lib_path) {
        signex_i18n::ids::LIBRARY_CREATE_OPTIONS_PENDING
    } else {
        return false;
    };
    let i18n = &app.ui_state.i18n;
    let Some(state) = app.library.create_options.as_mut() else {
        return false;
    };
    state.refusal = Some(i18n.message_plain(
        id,
        &[(
            "file",
            signex_i18n::Arg::from(shown_file_name(&state.lib_path)),
        )],
    ));
    state.path_refused = true;
    true
}

fn library_waits_to_be_created(
    app: &Signex,
    project_path: &std::path::Path,
    lib_path: &std::path::Path,
) -> bool {
    use crate::app::state::scope::path_key_with;
    let Some(loaded) = app
        .document_state
        .projects
        .iter()
        .find(|p| p.path == project_path)
    else {
        return false;
    };
    let fold = loaded.case_fold;
    let key = path_key_with(lib_path, fold);
    loaded
        .pending_libraries
        .values()
        .any(|spec| path_key_with(&spec.lib_path, fold) == key)
}

fn handle_library_create_options_open_existing(app: &mut Signex) -> Task<Message> {
    match app.library.create_options.take() {
        Some(state) => app.handle_open_library_at(state.lib_path),
        None => Task::none(),
    }
}

fn handle_library_create_options_relocate(app: &mut Signex) -> Task<Message> {
    match app.library.create_options.take() {
        Some(state) => app.handle_create_library_for_project(state.project_path),
        None => Task::none(),
    }
}

fn handle_create_library_for_project(
    app: &mut Signex,
    project_root: std::path::PathBuf,
) -> Task<Message> {
    // Locate the LoadedProject so we can derive the suggested
    // path. The dispatch handler that consumes the dialog result
    // re-resolves the project at apply time so a project unload
    // between dialog spawn + confirm is recoverable.
    let Some(loaded) = app
        .document_state
        .projects
        .iter()
        .find(|p| p.path == project_root || p.path.parent() == Some(project_root.as_path()))
    else {
        tracing::warn!(
            target: "signex::library",
            path = %project_root.display(),
            "create library: no loaded project matches root"
        );
        return Task::none();
    };

    let stem = loaded
        .path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("project");
    let project_dir = std::path::PathBuf::from(&loaded.data.dir);
    let pending: Vec<std::path::PathBuf> = loaded
        .pending_libraries
        .values()
        .map(|spec| spec.lib_path.clone())
        .collect();
    let suggested =
        crate::library::commands::default_new_library_path(&project_dir, stem, &pending);
    let suggested_filename = suggested
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    // The subfolder does not exist yet (it is made when the library is
    // created), so the dialog opens at its nearest existing ancestor.
    let dialog_dir = suggested
        .ancestors()
        .skip(1)
        .find(|p| p.is_dir())
        .unwrap_or(&project_dir)
        .to_path_buf();
    let project_path = loaded.path.clone();

    let i18n = &app.ui_state.i18n;
    let dialog = app
        .ui_state
        .io
        .picker
        .dialog()
        .title_in(i18n, signex_i18n::ids::FILE_DIALOG_NEW_COMPONENT_LIBRARY)
        .filter_in(
            i18n,
            signex_i18n::ids::FILE_FILTER_COMPONENT_LIBRARY,
            &["snxlib"],
        );
    Task::perform(
        async move {
            dialog
                .set_directory(&dialog_dir)
                .set_file_name(&suggested_filename)
                .save_file()
                .await
                .map(crate::io_ports::SavePick::into_path)
        },
        move |picked| match picked {
            Some(lib_path) => Message::Library(LibraryMessage::CreateLibraryAtPath {
                project_path: project_path.clone(),
                lib_path,
            }),
            None => Message::noop(),
        },
    )
}

fn handle_panel_component_clicked(
    app: &mut Signex,
    key: crate::library::state::ComponentsPanelRowKey,
) -> Task<Message> {
    let library = &mut app.library;
    library.panel_selected = Some(key.clone());
    let is_double = library
        .panel_last_click
        .register(key.clone(), std::time::Instant::now());
    if !is_double {
        return Task::none();
    }
    app.handle_open_component_row(key.library_path, key.table, key.row_id)
}

fn handle_picker_message(app: &mut Signex, msg: PickerMsg) -> Task<Message> {
    match msg {
        PickerMsg::PanelSearchChanged(s) => {
            app.library.panel_search = s;
            return Task::none();
        }
        PickerMsg::PanelLibraryToggled(path) => {
            let expanded = &mut app.library.panel_expanded;
            if !expanded.remove(&path) {
                expanded.insert(path);
            }
            return Task::none();
        }
        PickerMsg::PanelComponentClicked(key) => {
            return app.handle_panel_component_clicked(key);
        }
        PickerMsg::PanelKindPicked(kind) => {
            app.pick_library_panel_kind(kind);
            return Task::none();
        }
        PickerMsg::PanelRowStylePicked(style) => {
            if app.library.library_panel.row_style != style {
                app.library.library_panel.row_style = style;
                // The editor contexts carry the symbol and footprint
                // drawings only while thumbnail rows are on.
                app.refresh_panel_ctx();
            }
            return Task::none();
        }
        _ => {}
    }
    let Some(picker) = app.library.picker.as_mut() else {
        return Task::none();
    };
    match msg {
        PickerMsg::PanelSearchChanged(_)
        | PickerMsg::PanelLibraryToggled(_)
        | PickerMsg::PanelComponentClicked(_)
        | PickerMsg::PanelKindPicked(_)
        | PickerMsg::PanelRowStylePicked(_) => {}
        // A filter that hides the selected row drops the selection, so
        // Enter and Place never act on a row the list does not show.
        PickerMsg::FilterChanged(s) => {
            picker.filter = s;
            app.library.sync_view_caches_in(&app.ui_state.i18n);
            if let Some(picker) = app.library.picker.as_mut() {
                picker.drop_hidden_selection();
            }
        }
        PickerMsg::RangeFilter(msg) => {
            picker.range_filters.apply(msg);
            app.library.sync_view_caches_in(&app.ui_state.i18n);
            if let Some(picker) = app.library.picker.as_mut() {
                picker.drop_hidden_selection();
            }
        }
        PickerMsg::SelectComponent(row_id) => {
            // `ComponentSummary` carries `row_id` directly in the
            // DBLib model; match against that.
            picker.selected = app.library.open_libraries.iter().find_map(|lib| {
                lib.cached_components
                    .iter()
                    .find(|c| c.row_id == row_id)
                    .map(|summary| (lib.root.clone(), summary.clone()))
            });
            return app.start_picker_preview_load();
        }
        PickerMsg::SelectionStepped(step) => return app.step_picker_selection(step),
        PickerMsg::PreviewLoaded {
            key,
            generation,
            result,
        } => {
            // A stale read (older generation or another row) is dropped
            // unlogged.
            let why = result.as_ref().err().cloned();
            if picker.preview.finish(&key, generation, result)
                && let Some(why) = why
            {
                crate::diagnostics::log_warning(format!("Picker preview not read: {why}"));
            }
        }
        // The Place button exists in the Place stage only.
        PickerMsg::PlaceSelected
            if !matches!(picker.mode, crate::library::state::PickerMode::Place) => {}
        PickerMsg::PlaceSelected => {
            let Some((path, summary)) = picker.shown_selection().cloned() else {
                return Task::none();
            };
            let Some(table) = app.library.table_of_row(&path, summary.row_id) else {
                app.library.picker = None;
                app.report_place_failure(
                    signex_i18n::Translatable::new(signex_i18n::ids::NOTICE_PLACE_PART_GONE)
                        .arg("part", summary.internal_pn.as_str()),
                );
                return Task::none();
            };
            return app.handle_place_library_component(
                path,
                table,
                signex_library::RowId::from_uuid(summary.row_id),
            );
        }
    }
    Task::none()
}

fn step_picker_selection(app: &mut Signex, step: isize) -> Task<Message> {
    use crate::library::state::PickerMode;
    let Some(picker) = app.library.picker.as_mut() else {
        return Task::none();
    };
    if !matches!(
        picker.mode,
        PickerMode::Place | PickerMode::ChangeComponent(_)
    ) {
        return Task::none();
    }
    let from = picker
        .shown_selection()
        .map(|(path, summary)| (path.as_path(), summary.row_id));
    let Some((index, entry)) = picker.rows.stepped(from, step) else {
        return Task::none();
    };
    let selected = (entry.path.to_path_buf(), entry.summary.clone());
    let count = picker.rows.visible().len();
    picker.selected = Some(selected);
    let reveal = iced::widget::operation::scrollable::snap_to(
        crate::library::picker::LIST_ID,
        crate::library::picker::list_offset_showing(index, count),
        iced::widget::operation::Animation::Instant,
    );
    Task::batch([app.start_picker_preview_load(), reveal])
}

fn start_picker_preview_load(app: &mut Signex) -> Task<Message> {
    let Some(key) = app.picker_preview_key() else {
        return Task::none();
    };
    let stamp = app.components_row_stamp(&key);
    let asker = asker_of(app);
    let libraries = app.library.accesses(&asker);
    let own = app.library.access_to(&key.library_path, &asker).ok();
    let Some(picker) = app.library.picker.as_mut() else {
        return Task::none();
    };
    if picker.preview.is_fresh(&key, stamp) {
        return Task::none();
    }
    let generation = picker.preview.begin(key.clone(), stamp);
    // A read that cannot start is recorded as failed, so the tiles do
    // not wait on it.
    let Some(own) = own.filter(|_| !key.table.is_empty()) else {
        let why = if key.table.is_empty() {
            "the part is no longer listed in its library".to_string()
        } else {
            format!("its library {} is not open", key.library_path.display())
        };
        crate::diagnostics::log_warning(format!("Picker preview not read: {why}"));
        picker.preview.finish(&key, generation, Err(why));
        return Task::none();
    };
    super::components_panel::details_read_task(
        key,
        own,
        libraries,
        "preview worker",
        move |key, result| {
            Message::Library(LibraryMessage::Picker(PickerMsg::PreviewLoaded {
                key,
                generation,
                result,
            }))
        },
    )
}

fn picker_preview_key(app: &Signex) -> Option<crate::library::state::ComponentsPanelRowKey> {
    let (path, summary) = app.library.picker.as_ref()?.selected.clone()?;
    let table = app
        .library
        .table_of_row(&path, summary.row_id)
        .unwrap_or_default();
    Some(crate::library::state::ComponentsPanelRowKey {
        library_path: path,
        table,
        row_id: signex_library::RowId::from_uuid(summary.row_id),
    })
}

fn handle_add_library_symbol_file_picked(
    app: &mut Signex,
    project_id: crate::app::state::ProjectId,
    path: std::path::PathBuf,
) -> Task<Message> {
    let stem = path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("NewSymbol")
        .to_string();
    let symbol = signex_library::Symbol::empty(stem);
    let file = signex_library::SymbolFile::from_symbol(symbol);
    // v0.18.4 — emit TOML envelope (mirror of v0.18.2 .snxfpt).
    let text = file.to_toml_string().map_err(|e| e.to_string());
    app.write_new_library_file(project_id, path, text, "symbol")
}

fn handle_add_library_footprint_file_picked(
    app: &mut Signex,
    project_id: crate::app::state::ProjectId,
    path: std::path::PathBuf,
) -> Task<Message> {
    let stem = path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("NewFootprint")
        .to_string();
    let footprint = signex_library::Footprint::empty(stem);
    // v0.18.4 — emit TOML+TSV envelope.
    let file = signex_library::FootprintFile::from_footprint(footprint);
    let text = file.to_toml_string().map_err(|e| e.to_string());
    app.write_new_library_file(project_id, path, text, "footprint")
}

fn handle_add_library_file_written(
    app: &mut Signex,
    project_id: crate::app::state::ProjectId,
    path: std::path::PathBuf,
    result: Result<(), String>,
) -> Task<Message> {
    app.end_project_write(&path);
    if let Err(e) = result {
        crate::diagnostics::log_warning(format!("New library file: {e}"));
        return Task::none();
    }
    app.register_standalone_library_on_project(project_id, &path);
    app.handle_open_primitive(path)
}

/// The save-ledger claim for a new library file at `path`; `None` when it is
/// refused, for the reasons a save into its folder is, and then says why.
fn claim_new_library_file(app: &mut Signex, path: &std::path::Path) -> Option<SaveClaim> {
    use crate::app::state::ErrorNotice;
    if app.refuse_with_notice_while_project_moves(path, "create", ErrorNotice::create) {
        return None;
    }
    let admitted = app
        .refuse_while_path_op(path, "created")
        .and_then(|()| app.refuse_during_branch_switch(path))
        .and_then(|()| app.admit_into_project_folder(path, &app.command_subject()));
    let error = match admitted {
        Ok(stamp) => return Some(app.document_state.document_saves.claim(path, stamp)),
        Err(error) => error,
    };
    if crate::app::handlers::document_files::UnboundSave::find(&error).is_some() {
        app.report_save_failure("Failed to create the library", &error);
        return None;
    }
    let why = format!("{error:#}");
    crate::diagnostics::log_warning(why.clone());
    app.document_view.error_notice =
        Some(ErrorNotice::create(crate::app::state::untranslated(why)));
    None
}

/// `path`'s file name as a refusal shows it.
fn shown_file_name(path: &std::path::Path) -> String {
    path.file_name().map_or_else(
        || path.display().to_string(),
        |name| name.to_string_lossy().into_owned(),
    )
}

/// Create `path`'s parent directory and write `text` atomically, refusing an existing `path`. Runs on a
/// blocking worker, never in `update`.
fn write_library_file(path: &std::path::Path, text: &str) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|e| format!("create {} failed: {e}", parent.display()))?;
    }
    // No-clobber: a new library must never replace an existing file.
    crate::app::handlers::dock::project_navigation::add_io::create_noclobber(path, |f| {
        std::io::Write::write_all(f, text.as_bytes())
    })
    .map_err(|e| format!("write {} failed: {e}", path.display()))
}

#[cfg(test)]
mod write_library_file_tests {
    use super::write_library_file;

    #[test]
    fn creating_over_an_existing_library_is_refused_and_leaves_it_untouched() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("new").join("lib.snxsym");
        write_library_file(&p, "first").unwrap();
        let err = write_library_file(&p, "second").unwrap_err();
        assert!(err.contains("already exists"), "{err}");
        assert_eq!(std::fs::read_to_string(&p).unwrap(), "first");
    }
}
