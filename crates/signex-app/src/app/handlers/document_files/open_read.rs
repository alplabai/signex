//! Off-thread document opens (#859): start a read as a `Task`, then install
//! the result in `update` only while it is still the read that was asked for.

use std::path::PathBuf;

use iced::Task;

use super::super::super::*;
use crate::app::document_read::{LoadedDocument, OpenFailure, ReadJob, ReadRequest};

impl Signex {
    /// Run `job` on a worker for `path`. A read already in flight for the
    /// same path (a double click) spawns nothing: its completion opens the
    /// one tab.
    pub(crate) fn begin_document_read(&mut self, path: PathBuf, job: ReadJob) -> Task<Message> {
        if self.sheet_switch_refused_in_window("Opening a document") {
            return Task::none();
        }
        let Some(generation) = self.document_state.pending_opens.begin(path.clone()) else {
            return Task::none();
        };
        let request = ReadRequest {
            path: path.clone(),
            generation,
        };
        Task::perform(
            async move {
                tokio::task::spawn_blocking(move || job.run(&path))
                    .await
                    .unwrap_or_else(|e| Err(OpenFailure::Card(format!("spawn_blocking: {e}"))))
            },
            move |result| Message::File(FileMsg::DocumentReadFinished { request, result }),
        )
    }

    /// Install a finished read, unless it went stale while it ran: the
    /// project or all documents were closed (the claim was cancelled), the
    /// path was requested again, or another route already opened a tab.
    pub(crate) fn handle_document_read_finished(
        &mut self,
        request: ReadRequest,
        result: Result<Box<LoadedDocument>, OpenFailure>,
    ) -> Task<Message> {
        let path = request.path.clone();
        let generation = request.generation;
        // A stale completion (closed meanwhile, asked again) is not the read a
        // descent waits for and must not settle it.
        let current = self
            .document_state
            .pending_opens
            .is_current(&path, generation);
        // A back / forward step installs its tab without making a visit.
        let stepping = current && self.is_history_step_read(&path, generation);
        // A read overtaken by a newer request installs its tab but leaves the
        // view, and the history, where the user put them.
        let overtaken = current && self.is_superseded_sheet_open(&path, generation);
        let kept_view = overtaken.then(|| self.active_tab_path()).flatten();
        if stepping || overtaken {
            self.document_view.net_nav.history.hold(true);
        }
        let task = self.finish_document_read(request, result);
        if let Some(kept) = kept_view
            && self.active_tab_path().as_deref() != Some(kept.as_path())
        {
            self.activate_tab_for_path(&kept);
        }
        if stepping || overtaken {
            self.document_view.net_nav.history.hold(false);
        }
        // A Create Sheet request from the Projects tree was waiting on it.
        self.resume_create_sheet(&path, true);
        // So was a Show History from the Projects tree (mockup row 20).
        let task = Task::batch([task, self.resume_tree_history(&path)]);
        // So was a sheet open, which records its placement and runs what it
        // asked for now.
        if current {
            return Task::batch([task, self.finish_sheet_open(&path, generation)]);
        }
        task
    }

    fn finish_document_read(
        &mut self,
        request: ReadRequest,
        result: Result<Box<LoadedDocument>, OpenFailure>,
    ) -> Task<Message> {
        if !self
            .document_state
            .pending_opens
            .finish(&request.path, request.generation)
        {
            tracing::debug!(
                path = %request.path.display(),
                generation = request.generation,
                "dropped a stale document read"
            );
            return Task::none();
        }
        // A tab, or a dirty engine or board parked without one (a sheet-reference
        // rewrite loaded it while this read ran), already owns the file:
        // installing the read would replace its edits with disk content.
        if self.is_open_result_superseded(&request.path, &result) {
            if let Ok(document) = &result
                && let LoadedDocument::Schematic { title, .. } | LoadedDocument::Pcb { title, .. } =
                    document.as_ref()
            {
                self.attach_parked_tab_for_superseded_open(&request.path, title.clone());
                self.activate_tab_for_path(&request.path);
            }
            return Task::none();
        }
        match result {
            Ok(document) => {
                let task = self.install_loaded_document(request.path, *document);
                // A copied file that repeats an id is told and repaired as it
                // opens, not when an agent first asks (#2172).
                self.reconcile_document_ids();
                task
            }
            Err(failure) => {
                // No silent no-op: a descent into a missing child offers to
                // create the file (#1275).
                let missing = matches!(failure, OpenFailure::Missing(_));
                self.report_read_failure(failure);
                self.sheet_read_failed(&request.path, request.generation, missing)
            }
        }
    }

    pub(crate) fn has_tab_for(&self, path: &std::path::Path) -> bool {
        self.document_state.tabs.iter().any(|tab| tab.path == path)
    }

    /// A finished open whose tab already exists must not make a second one
    /// aliasing the same engine (#478).
    pub(crate) fn log_duplicate_open(path: &std::path::Path) {
        tracing::debug!(
            path = %path.display(),
            "dropped a finished document read: a tab for it is already open"
        );
    }

    /// Closing every document also abandons the opens and restores still
    /// running, so none of them reopens a tab afterwards.
    pub(crate) fn cancel_in_flight_reads(&mut self) {
        self.document_state.pending_opens.cancel_all();
        self.ui_state.pending_create_sheet = None;
        self.ui_state.pending_tree_history = None;
        self.ui_state.rooms.tree_select = None;
        self.ui_state.pending_sheet_opens.clear();
        self.document_state.pending_restores.cancel_all_retaining();
    }

    fn install_loaded_document(
        &mut self,
        path: PathBuf,
        document: LoadedDocument,
    ) -> Task<Message> {
        match document {
            LoadedDocument::Schematic { title, sheet, disk } => {
                if self.focus_alias_if_open(&path, &disk) {
                    return Task::none();
                }
                self.open_schematic_tab(path.clone(), title, *sheet);
                self.record_disk_read(&path, disk);
                // A recovery copy from an earlier run is reconciled with the
                // file before any prompt can offer it.
                return self.autosave_check_recovery(&path);
            }
            LoadedDocument::Pcb { title, board, disk } => {
                if self.focus_alias_if_open(&path, &disk) {
                    return Task::none();
                }
                self.open_pcb_tab(path.clone(), title, *board);
                self.record_disk_read(&path, disk);
            }
            LoadedDocument::Symbol { file, repairs } => {
                self.open_symbol_editor_tab(path.clone(), *file);
                self.open_repaired_symbol(&path, &repairs);
                // An earlier run's recovery copy of this symbol (#1185).
                return self.autosave_check_recovery(&path);
            }
            LoadedDocument::Footprint(file) => {
                self.open_footprint_editor_tab(path.clone(), *file);
                // An earlier run's recovery copy of this footprint (#1185).
                return self.autosave_check_recovery(&path);
            }
        }
        Task::none()
    }

    fn report_read_failure(&mut self, failure: OpenFailure) {
        match failure {
            OpenFailure::LogOnly(message) => crate::diagnostics::log_error(
                "Failed to open project tree document",
                &anyhow::anyhow!(message),
            ),
            OpenFailure::Missing(message) => {
                crate::diagnostics::log_info(message);
            }
            OpenFailure::Card(message) => {
                crate::diagnostics::log_error(
                    "Failed to open primitive",
                    &anyhow::anyhow!(message.clone()),
                );
                self.document_view.error_notice = Some(crate::app::state::ErrorNotice::open(
                    crate::app::state::untranslated(message),
                ));
            }
        }
    }

    pub(crate) fn open_symbol_editor_tab(
        &mut self,
        path: PathBuf,
        file: signex_library::SymbolFile,
    ) {
        let title = path
            .file_stem()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_else(|| {
                if !file.display_name.is_empty() {
                    file.display_name.clone()
                } else {
                    file.symbols[0].name.clone()
                }
            });
        let project_id = self.document_state.project_for_path(&path).map(|p| p.id);
        let mut state = crate::app::SymbolDocument::new(path.clone(), file);
        state.draft.history_generation = self.document_state.next_symbol_history_base();
        let opened = !self.document_state.holds_document(&path);
        self.document_state
            .symbol_editors
            .insert(path.clone(), state);
        if opened {
            self.document_state.note_document_opened(&path);
        }
        self.push_primitive_tab(
            path.clone(),
            title,
            project_id,
            crate::app::TabKind::SymbolEditor(path.clone()),
        );
        self.seed_owed_cascade(&path);
    }

    fn open_footprint_editor_tab(&mut self, path: PathBuf, file: signex_library::FootprintFile) {
        // v0.18.6 — the `FootprintFile` envelope stays with the editor so
        // saves keep `file_uuid` and any multi-footprint siblings.
        let display_name = file.footprints[0].name.clone();
        // A library names a footprint file by the footprint's uuid, which says
        // nothing to the user: the tab shows the footprint's name then.
        let title = path
            .file_stem()
            .map(|s| s.to_string_lossy().into_owned())
            .filter(|stem| uuid::Uuid::parse_str(stem).is_err())
            .unwrap_or(display_name);
        let project_id = self.document_state.project_for_path(&path).map(|p| p.id);
        // HI-23: seed snap-disabled from the user's persisted global toggle
        // so opening a .snxfpt while snap is off doesn't reset the editor.
        let state = crate::app::FootprintDocument::new(path.clone(), file)
            .with_global_snap_disabled(!self.ui_state.snap_enabled);
        let opened = !self.document_state.holds_document(&path);
        self.document_state
            .footprint_editors
            .insert(path.clone(), state);
        if opened {
            self.document_state.note_document_opened(&path);
        }
        self.push_primitive_tab(
            path.clone(),
            title,
            project_id,
            crate::app::TabKind::FootprintEditor(path.clone()),
        );
        self.seed_owed_cascade(&path);
    }

    fn push_primitive_tab(
        &mut self,
        path: PathBuf,
        title: String,
        project_id: Option<crate::app::ProjectId>,
        kind: crate::app::TabKind,
    ) {
        self.park_active_schematic_session();
        self.document_state.tabs.push(crate::app::TabInfo {
            title,
            path,
            project_id,
            kind,
        });
        self.document_state.active_tab = self.document_state.tabs.len() - 1;
        // Standalone primitive tabs don't drive `active_path` — clear so the
        // canvas doesn't render a stale schematic.
        self.document_state.active_path = None;
        self.refresh_panel_ctx();
    }
}
