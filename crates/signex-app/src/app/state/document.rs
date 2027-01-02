//! `DocumentState` lookups: projects, engines and the windows showing them.

use std::path::PathBuf;

use super::ui::UiState;
use super::{DocumentState, LoadedProject, WindowKind, scope};
use crate::app::core::project_id::ProjectId;

/// What makes an open sheet read-only ([`DocumentState::sheet_read_only_at`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum SheetReadOnly<'a> {
    /// A library device sheet, edited in its library (#3511).
    LibraryDevice(&'a str),
    /// Written by a newer format, with its token; an empty token for a
    /// sheet whose symbol bodies wait for its project (#1402, #2212).
    Format(&'a str),
}

impl DocumentState {
    /// Mint a fresh `ProjectId` and bump the counter. Never reuses ids.
    pub fn mint_project_id(&mut self) -> ProjectId {
        ProjectId::mint(&mut self.next_project_id)
    }

    /// Close the context menu of the footprint editor open at `path`.
    pub fn close_footprint_context_menu(&mut self, path: &std::path::Path) {
        if let Some(editor) = self.footprint_editors.get_mut(path) {
            editor.gui.state.context_menu = None;
        }
    }

    pub fn project_by_id(&self, id: ProjectId) -> Option<&LoadedProject> {
        self.projects.iter().find(|p| p.id == id)
    }

    pub fn project_by_id_mut(&mut self, id: ProjectId) -> Option<&mut LoadedProject> {
        self.projects.iter_mut().find(|p| p.id == id)
    }

    /// Resolve the project that contains a file at this path. Used for
    /// per-tab project scoping (tabs store a path, we resolve to the
    /// project that parented them at load time).
    pub fn project_for_path(&self, path: &std::path::Path) -> Option<&LoadedProject> {
        let dir = path.parent()?;
        self.projects.iter().find(|p| p.path.parent() == Some(dir))
    }

    /// Convenience: currently-active project. Returns `None` when the
    /// workspace is empty or no project has been made active yet.
    pub fn active_loaded_project(&self) -> Option<&LoadedProject> {
        self.active_project.and_then(|id| self.project_by_id(id))
    }

    /// Project that owns the *active document* — the scope for export, ERC,
    /// annotate and hierarchical child-sheet resolution.
    ///
    /// Deliberately not `active_loaded_project()`: `active_project` is a
    /// sticky workspace-wide pointer that survives focusing a tab with no
    /// project of its own, so scoping off it makes an export of a loose
    /// schematic emit another project's sheets (#406). Resolution rules and
    /// the hierarchy walk live in [`scope::project_owning_sheet`].
    ///
    /// - active schematic owned by a project → that project;
    /// - active schematic owned by none (loose) → `None`, i.e. operate on
    ///   this one document;
    /// - no active schematic at all (a PCB / symbol / footprint tab is
    ///   focused, or nothing is open) → the sticky pointer, which is what
    ///   "the workspace at large" means when there is no document to scope by.
    pub fn active_document_project(&self) -> Option<&LoadedProject> {
        let Some(path) = self.active_path.as_ref() else {
            return self.active_loaded_project();
        };
        self.document_project(path)
    }

    /// The open project `tab` belongs to: the one it was opened in, or the
    /// one that lists its document from another folder (#4387).
    pub(crate) fn project_of_tab(&self, tab: &crate::app::TabInfo) -> Option<&LoadedProject> {
        (tab.project_id.and_then(|id| self.project_by_id(id)))
            .or_else(|| self.project_of(&tab.path))
    }

    /// The designator standard of the project that owns `sheet` (#1416).
    pub fn designator_standard_for(
        &self,
        sheet: &std::path::Path,
    ) -> Option<signex_types::designator::DesignatorStandard> {
        self.document_project(sheet)
            .and_then(|p| p.data.designator_standard())
    }

    /// The resolved schematic defaults (#2026) of the project that owns
    /// `sheet`; the built-in table for a loose sheet.
    pub fn schematic_defaults_for(
        &self,
        sheet: &std::path::Path,
    ) -> signex_types::schematic::SchematicDefaults {
        self.document_project(sheet)
            .map_or(signex_types::schematic::SchematicDefaults::BUILT_IN, |p| {
                p.data.schematic_defaults.resolve()
            })
    }

    /// The board drawing defaults (#2876) of the project that owns `board`;
    /// the built-in ones for a loose board or a project without PCB defaults.
    pub(crate) fn board_drawing_defaults_for(
        &self,
        board: &std::path::Path,
    ) -> signex_types::project::BoardDrawingDefaults {
        self.document_project(board)
            .and_then(|p| p.data.project_defaults.pcb.as_ref())
            .map(|pcb| pcb.drawing)
            .unwrap_or_default()
    }

    /// What a dimension a command adds to `board` starts from: its project's
    /// dimension defaults, else the built-in ones; never Preferences.
    pub(crate) fn board_dimension_defaults_for(
        &self,
        board: &std::path::Path,
    ) -> signex_types::pcb_dimension_style::DimensionDefaults {
        self.document_project(board)
            .and_then(|p| p.data.project_defaults.dimension.clone())
            .unwrap_or_default()
    }

    /// [`Self::schematic_defaults_for`] the active document, or the sheet an
    /// agent's edit list runs on.
    pub fn active_schematic_defaults(&self) -> signex_types::schematic::SchematicDefaults {
        self.edit_path()
            .map(|path| self.schematic_defaults_for(path))
            .unwrap_or_default()
    }

    /// A pre-placement form for the active document, starting from its
    /// project's text defaults (#2026).
    pub fn new_pre_placement(
        &self,
        tool_name: String,
        kind: crate::panels::PrePlacementKind,
        label_text: String,
        cursor_mm: (f64, f64),
    ) -> crate::panels::PrePlacementData {
        let mut data = crate::panels::PrePlacementData::new(
            tool_name,
            kind,
            label_text,
            cursor_mm.0,
            cursor_mm.1,
        );
        let defaults = self.active_schematic_defaults();
        data.font_size_pt = defaults.placed_text_pt();
        data.shape_fill = defaults.shape_fill;
        if let Some(path) = self.active_path.as_deref() {
            data.font = self.schematic_default_font_for(path);
        }
        data
    }

    /// The font a label or note placed on the active document stores: the
    /// project's default font when it names one, else `None` (#2026).
    pub fn placed_font_family(&self) -> Option<String> {
        self.edit_path()
            .and_then(|path| self.document_project(path))
            .and_then(|p| p.data.schematic_defaults.placed_font_family())
    }

    /// The font a label or note placed from a form naming `font` stores: the
    /// form's family when it is not the sheet's default font, else what a
    /// placement with no form stores, so an untouched form keeps inheriting
    /// the default (#3482).
    pub fn placed_font_family_from_form(&self, font: &str) -> Option<String> {
        let default = self.edit_path().map_or_else(
            || signex_types::schematic::SCHEMATIC_DEFAULT_FONT.to_string(),
            |path| self.schematic_default_font_for(path),
        );
        if font.is_empty() || font == default {
            self.placed_font_family()
        } else {
            Some(font.to_string())
        }
    }

    /// The font new text on `sheet` is placed in (#2026).
    pub fn schematic_default_font_for(&self, sheet: &std::path::Path) -> String {
        self.document_project(sheet).map_or_else(
            || signex_types::schematic::SCHEMATIC_DEFAULT_FONT.to_string(),
            |p| p.data.schematic_defaults.font_family().to_string(),
        )
    }
    /// Every open engine that belongs to the same project as the active
    /// document, the active one included. A loose active document yields only
    /// itself. Used where a name must be unique across the whole hierarchy
    /// (a project-wide default such as a new child sheet's `sheetN`).
    pub fn engines_in_active_document_project(&self) -> Vec<&signex_engine::Engine> {
        let Some(project) = self.active_document_project() else {
            return self.active_engine().into_iter().collect();
        };
        scope::engines_in_project(
            &self.projects,
            &self.ownership_index(),
            &self.engines,
            project.id,
        )
    }

    /// Every open engine of the project that owns `sheet`, that sheet
    /// included, or only its own for a loose sheet. Each comes with its
    /// path, so a reference can be resolved against the folder of the sheet
    /// that carries it.
    pub(crate) fn engine_entries_in_project_of(
        &self,
        sheet: &std::path::Path,
    ) -> Vec<(&PathBuf, &signex_engine::Engine)> {
        let Some(project) = self.document_project(sheet) else {
            return self.engines.get_key_value(sheet).into_iter().collect();
        };
        scope::engine_entries_in_project(
            &self.projects,
            &self.ownership_index(),
            &self.engines,
            project.id,
        )
    }

    /// Record that the set of open documents, or what they hold on disk,
    /// changed. See [`DocumentState::documents_epoch`].
    pub fn note_documents_changed(&mut self) {
        self.documents_epoch += 1;
    }

    /// Install `engine` for `path` and move the epoch. Use this for any engine
    /// a background read could otherwise miss. The active-session swap in
    /// `load_gateway` and the bulk `engines.retain` calls bypass it; they act
    /// only on engines that already existed, which a background read never
    /// replaces from disk.
    pub fn insert_engine(
        &mut self,
        path: PathBuf,
        engine: signex_engine::Engine,
    ) -> Option<signex_engine::Engine> {
        self.note_documents_changed();
        self.engines.insert(path, engine)
    }

    /// A sheet was renamed or moved: its waiting and running power rail
    /// renames follow it (#3320).
    pub(crate) fn rekey_rail_renames(&mut self, old: &std::path::Path, new: &std::path::Path) {
        self.rail_rename.rekey_sheet(old, new);
    }

    /// Drop the engine for `path`; see [`DocumentState::insert_engine`].
    pub fn remove_engine(&mut self, path: &std::path::Path) -> Option<signex_engine::Engine> {
        self.note_documents_changed();
        // The head read before it was open may be older than what it saved.
        self.document_ids.forget_header(path);
        self.clear_preview_at(path);
        self.engines.remove(path)
    }

    /// The run that parked `path` changed nothing there or was rolled back:
    /// forget the engine and what `Signex::settle_parked_sheet` recorded.
    pub(crate) fn abandon_parked_sheet(&mut self, path: &std::path::Path) {
        self.remove_engine(path);
        self.document_saves.forget_disk_records(path);
        let due = self.recovery_check_due.len();
        self.recovery_check_due.retain(|queued| queued != path);
        if self.recovery_check_due.len() != due {
            self.autosave.finish_check(path);
        }
    }

    /// A `.snxsch` was written or deleted on disk with no engine behind it
    /// (a History restore, a deleted project file). The writers reach it through
    /// `autosave_after_disk_write` or `drop_deleted_documents`; a new
    /// engine-less writer must call one of those or this, so a background read
    /// of that file can tell it is out of date.
    pub fn note_document_written_behind_engines(&mut self) {
        self.note_documents_changed();
        self.note_sheet_edit();
    }

    /// The block diagram at `path` is held now: it gets its first-seen
    /// order, so a copy opened later yields the id to it (#3053).
    pub(crate) fn note_block_diagram_seen(&mut self, path: &std::path::Path) {
        let key = crate::app::core::document_key::DocumentKey::BlockDiagram(path.to_path_buf());
        self.document_ids.seen_order(&key);
    }

    /// Give the held block diagram at `path` the new id `id` (the id
    /// repair, #3053).
    pub(crate) fn reassign_block_diagram_id(
        &mut self,
        path: &std::path::Path,
        id: signex_types::document_id::DocumentId,
    ) {
        if let Some(editor) = self.block_diagrams.editors.get_mut(path) {
            editor.reassign_id(id);
        }
    }

    /// Hold `editor` as the diagram at `path`, in place of the one held (a
    /// History restore). The diagram then reads clean when `editor` does.
    pub(crate) fn replace_block_diagram(
        &mut self,
        path: &std::path::Path,
        editor: crate::app::core::block_diagram_editor::BlockDiagramEditor,
    ) {
        self.block_diagrams
            .editors
            .insert(path.to_path_buf(), editor);
        self.note_block_diagram_seen(path);
        self.sync_block_diagram_dirty(path);
    }

    /// A recovery copy takes the place of the diagram held at `path`, as one
    /// unsaved undo step (#4512).
    pub(crate) fn take_block_diagram_copy(
        &mut self,
        path: &std::path::Path,
        copy: signex_types::block_diagram::ReadBlockDiagram,
    ) {
        let depth = self.settings.undo_depth;
        let Some(editor) = self.block_diagrams.editors.get_mut(path) else {
            return;
        };
        editor.take_copy(copy, depth);
        self.sync_block_diagram_dirty(path);
    }

    /// The file of the diagram at `path` may hold another version than the
    /// one it was read from or saved as: it reads unsaved until a save lands
    /// or its file is read again. Nothing when no diagram is held there.
    pub(crate) fn forget_block_diagram_save_point(&mut self, path: &std::path::Path) {
        let Some(editor) = self.block_diagrams.editors.get_mut(path) else {
            return;
        };
        editor.is_file_unknown = true;
        self.sync_block_diagram_dirty(path);
    }

    /// Would renaming the file at `from` to `to` meet a diagram held there,
    /// its tab open or not? Such a rename is refused before the file moves,
    /// so the held diagram keeps its edits and its name (#4307). Paths
    /// compare under the project's case rule (#4372).
    pub(crate) fn block_diagram_path_clash(
        &self,
        from: &std::path::Path,
        to: &std::path::Path,
    ) -> bool {
        let held = (self.block_diagrams.editors.keys()).map(PathBuf::as_path);
        self.rename_meets_held(held, from, to)
    }

    /// Move the diagram held at `from` to `to`, its history with it (#4307).
    /// `opening` and `saving` stay: the running read or write answers with
    /// the path it began with.
    pub(crate) fn rekey_block_diagram(&mut self, from: &std::path::Path, to: &std::path::Path) {
        let editors = &mut self.block_diagrams.editors;
        if let Some(editor) = editors.remove(from) {
            editors.insert(to.to_path_buf(), editor);
        }
    }

    /// Let go of the diagram at `path` (a restore that could not be read
    /// back): nothing is left for a save to write over the restored file.
    pub(crate) fn drop_block_diagram(&mut self, path: &std::path::Path) {
        self.block_diagrams.editors.remove(path);
        self.clear_document_dirty(path);
    }

    /// The open in flight at `path`, started behind the person's tab, is
    /// theirs now: it comes to the front when its read lands (#3044).
    pub(crate) fn bring_pending_open_forward(&mut self, path: &std::path::Path) {
        self.pending_opens.clear_behind(path);
    }

    /// Make `project` the active project again after an open behind the
    /// person's tab took it (#3044). Whether it changed.
    pub(crate) fn restore_active_project(&mut self, project: Option<ProjectId>) -> bool {
        if project.is_none() || self.active_project == project {
            return false;
        }
        self.active_project = project;
        true
    }

    /// Why every edit of the open sheet at `path` is refused for its own
    /// state (#1402, #3511), the one decision the edit refusal and
    /// `query_document_holders` (#4147) read. `None` when it is editable or
    /// not open. Changes nothing.
    pub(crate) fn sheet_read_only_at(&self, path: &std::path::Path) -> Option<SheetReadOnly<'_>> {
        let document = self.engines.get(path)?.document();
        if !document.is_read_only() {
            return None;
        }
        Some(match document.unknown.library_device.as_deref() {
            Some(library) => SheetReadOnly::LibraryDevice(library),
            None => {
                let token = document.unknown.newer_minor_source.as_deref();
                SheetReadOnly::Format(token.unwrap_or_default())
            }
        })
    }

    /// Push a schematic tab for `path` behind the person's tab (#4147): the
    /// active tab stays. Its engine is the caller's to install. Kept out of
    /// `document_load`, whose tab reads may not grow (#2326 D11,
    /// `scripts/check_seam_tab_reads.sh`).
    pub(crate) fn register_schematic_tab_behind(&mut self, path: PathBuf, title: String) {
        let project_id = self.project_for_path(&path).map(|p| p.id);
        self.tabs.push(crate::app::TabInfo {
            title,
            path,
            project_id,
            kind: crate::app::TabKind::Schematic,
        });
    }

    pub fn active_engine(&self) -> Option<&signex_engine::Engine> {
        self.engines.get(self.active_path.as_ref()?)
    }

    pub fn active_engine_mut(&mut self) -> Option<&mut signex_engine::Engine> {
        let path = self.active_path.as_ref()?.clone();
        self.engines.get_mut(&path)
    }

    /// Keep `copy`, which a Save As to `target` landed, until that save's
    /// write lands (#3275).
    pub(crate) fn keep_save_as_landed_copy(
        &mut self,
        target: PathBuf,
        copy: signex_types::image_asset::PendingImageCopy,
    ) {
        self.save_as_landed_copies.push((target, copy));
    }

    /// The copies a Save As to `target` landed, taken off the list.
    pub(crate) fn take_save_as_landed_copies(
        &mut self,
        target: &std::path::Path,
    ) -> Vec<signex_types::image_asset::PendingImageCopy> {
        let held = std::mem::take(&mut self.save_as_landed_copies);
        let (mine, others): (Vec<_>, Vec<_>) = held.into_iter().partition(|(t, _)| t == target);
        self.save_as_landed_copies = others;
        mine.into_iter().map(|(_, copy)| copy).collect()
    }

    /// Set the stored frame of every timing diagram on the sheet open at
    /// `path` (#3623), outside its history and revision. The stamp the
    /// canvases take, `None` when no frame moved or no sheet is open there.
    pub(crate) fn refresh_timing_frames(
        &mut self,
        path: &std::path::Path,
        frame: impl FnMut(&signex_types::schematic::SchTimingDiagram) -> [f64; 2],
    ) -> Option<u64> {
        self.engines.get_mut(path)?.refresh_timing_frames(frame)
    }

    /// Drop the engine for the active path. Used when closing the
    /// active tab — the tab's engine is gone, and `active_path` follows
    /// to whichever tab becomes active next.
    pub fn clear_active_engine(&mut self) {
        self.note_documents_changed();
        if let Some(path) = self.active_path.as_ref().cloned() {
            self.clear_preview_at(&path);
            self.engines.remove(&path);
        }
        self.active_path = None;
    }

    /// The engine at `path` holds what was just read from disk: its history
    /// position is the clean point. Only when `installed`: a failed install
    /// leaves the older engine at `path`, which is not known to equal the file.
    pub(crate) fn mark_installed_engine_saved(&mut self, path: &std::path::Path, installed: bool) {
        if installed && let Some(engine) = self.engines.get_mut(path) {
            engine.mark_saved();
        }
    }

    pub fn has_active_engine(&self) -> bool {
        self.active_engine().is_some()
    }

    /// Per-window engine lookup. Main window → the active tab's engine
    /// (same as `active_engine`). Undocked tab windows → the engine for
    /// the path the window was opened on. All schematic engines live in
    /// `self.engines`, so every window resolves with a single HashMap
    /// lookup.
    pub fn engine_for_window(
        &self,
        window_id: iced::window::Id,
        ui: &UiState,
    ) -> Option<&signex_engine::Engine> {
        self.engines.get(self.sheet_path_for_window(window_id, ui)?)
    }

    /// The sheet a window shows: the active one for the main window, the tab's
    /// own for an undocked one.
    pub fn sheet_path_for_window<'a>(
        &'a self,
        window_id: iced::window::Id,
        ui: &'a UiState,
    ) -> Option<&'a std::path::PathBuf> {
        if ui.main_window_id == Some(window_id) {
            return self.active_path.as_ref();
        }
        match ui.windows.get(&window_id)? {
            WindowKind::UndockedTab { path, .. } => Some(path),
            _ => None,
        }
    }
}
