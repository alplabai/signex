use std::path::PathBuf;

use iced::Point;
use signex_library::{Footprint, Symbol};

// v0.9-refactor-2: DBLib model. Identity payload for a Component
// Preview tab — `(library_path, table, row_id)` triple from
// `EditorAddress`. The inline tab and any future undock case route
// through the same triple.
#[derive(Debug, Clone)]
pub struct ComponentEditorTab {
    pub library_path: PathBuf,
    pub table: String,
    pub row_id: signex_library::RowId,
}

// Per-tab role marker. Schematic / Pcb retain the path on `TabInfo`
// for the existing `engines` HashMap and dirty-paths machinery;
// `ComponentEditor` carries its own `(library_path, table, row_id)`
// payload that the dispatcher uses to look the editor state up out
// of `DocumentState.row_drafts` and `LibraryState.editors`. The synthetic `TabInfo.path` for
// ComponentEditor tabs is `<library_path>/<table>.tsv#<row_id>`
// (table-fragment notation, see
// `LibraryState::component_tab_path`) so undock / "is this tab
// already undocked?" / per-tab visibility continue to use a single
// PathBuf identity. No `.tsv#<row>` file is ever written to disk —
// the fragment is purely a tab-identity salt that points back at
// the row inside the table file. Per `v0.9-refactor-2-plan.md` §2.2
// the legacy `.snxprt`-per-component file format is fully retired.
#[derive(Debug, Clone)]
pub enum TabKind {
    Schematic,
    Pcb,
    /// The Gerber Viewer (mockup rows 193 and 193f), one tab at a time, on
    /// the main window only. State lives in
    /// [`crate::app::DocumentViewState::gerber_viewer`]; `TabInfo.path` is the
    /// package's first path, read only, never saved.
    GerberViewer,
    ComponentEditor(ComponentEditorTab),
    /// `.snxsym` opened as a main-window document tab. Editor state
    /// lives in [`crate::app::DocumentState::symbol_editors`] keyed by
    /// the same path that lives on `TabInfo.path`.
    SymbolEditor(PathBuf),
    /// `.snxfpt` opened as a main-window document tab. Editor state
    /// lives in [`crate::app::DocumentState::footprint_editors`] keyed
    /// by the same path that lives on `TabInfo.path`.
    FootprintEditor(PathBuf),
    /// `.snxlib` opened as a Library Browser tab. The browser is the
    /// primary surface for working with library rows: tables on the
    /// left, read-only Symbol+Footprint preview on the right. Per-tab
    /// state lives in
    /// [`crate::library::state::LibraryState::library_browsers`]
    /// keyed by the same path that lives on `TabInfo.path`.
    LibraryBrowser(PathBuf),
    /// The project's `.snxprj` opened as a Project tab (#1202). Tab state
    /// lives in [`crate::app::DocumentViewState::project_tabs`] keyed by this
    /// id; `TabInfo.path` is the `.snxprj` path.
    Project(super::state::ProjectId),
    /// The project's design rules as a Rules tab (#2398). Tab state lives
    /// in the project's [`crate::app::ProjectTabState::rules`];
    /// `TabInfo.path` is the `.snxprj` path, which Save writes.
    Rules(super::state::ProjectId),
    /// A board's Polygon Manager as a page tab (mockup row 178), kept like
    /// the Layer Stack tab: the board's path, after the board's tab.
    PolygonManager,
    /// A board's Length Matching as a page tab (#2797, mockup row 107),
    /// kept like the Polygon Manager: the board's path, after its tab.
    LengthMatching,
    /// A board's Layer Stack as a page tab (mockup row 105). `TabInfo.path`
    /// is the board's path, which Save writes; the board stays in its own
    /// PCB tab, and this tab always sits after it (`app/layer_stack_tab`).
    LayerStack,
    /// The project's Variant Manager as a page tab (mockup row 32). Tab
    /// state lives in the project's [`crate::app::ProjectTabState`];
    /// `TabInfo.path` is the `.snxprj` path, which Save writes.
    VariantManager(super::state::ProjectId),
    /// A symbol's Pin table as a page tab (mockup row 122b). `TabInfo.path`
    /// is the `.snxsym` path, which Save writes; it sits after the symbol's
    /// own tab (`app/pin_table_tab`).
    PinTable,
    /// An Export Job (`.snxout`, mockup row 114), main window only. Its
    /// draft lives in [`crate::app::DocumentState::output_jobs`] keyed by
    /// `TabInfo.path`, which Save writes (`app/output_job`).
    OutputJob,
    /// The project's Design Checklist as a page tab (mockup row 206);
    /// `TabInfo.path` is the `.snxprj` path, which Save writes.
    DesignChecklist(super::state::ProjectId),
    /// A `.snxblk` block diagram (mockup row 171). State lives in
    /// [`crate::app::DocumentState::block_diagrams`] keyed by this path,
    /// which `TabInfo.path` also holds; drawn in the main window only.
    BlockDiagram(PathBuf),
    /// The project's Design Notebook (mockup row 195), one tab per project.
    /// Tab state lives in [`crate::app::DocumentState::notebooks`] keyed by
    /// this id; `TabInfo.path` is the notebook file, which its Save writes
    /// (`app/notebook_tab`).
    Notebook(super::state::ProjectId),
}

impl TabKind {
    /// A block diagram tab.
    pub fn is_block_diagram(&self) -> bool {
        matches!(self, TabKind::BlockDiagram(_))
    }

    /// The Gerber Viewer tab: no document, never undocked, nothing to
    /// save or restore from History.
    pub fn is_gerber_viewer(&self) -> bool {
        matches!(self, TabKind::GerberViewer)
    }

    /// An Export Job tab: never undocked, not restored from History.
    pub fn is_output_job(&self) -> bool {
        matches!(self, TabKind::OutputJob)
    }

    pub fn is_component_editor(&self) -> bool {
        matches!(self, TabKind::ComponentEditor(_))
    }

    pub fn as_component_editor(&self) -> Option<&ComponentEditorTab> {
        match self {
            TabKind::ComponentEditor(c) => Some(c),
            _ => None,
        }
    }

    /// `Some(path)` if this tab is a standalone Symbol editor.
    pub fn as_symbol_editor(&self) -> Option<&PathBuf> {
        match self {
            TabKind::SymbolEditor(p) => Some(p),
            _ => None,
        }
    }

    /// `Some(path)` if this tab is a standalone Footprint editor.
    pub fn as_footprint_editor(&self) -> Option<&PathBuf> {
        match self {
            TabKind::FootprintEditor(p) => Some(p),
            _ => None,
        }
    }

    /// `Some(path)` if this tab is a Library Browser. The path is the
    /// `.snxlib` directory the browser is bound to.
    pub fn as_library_browser(&self) -> Option<&PathBuf> {
        match self {
            TabKind::LibraryBrowser(p) => Some(p),
            _ => None,
        }
    }

    /// `Some(id)` if this tab is a project's Project tab.
    pub fn as_project(&self) -> Option<super::state::ProjectId> {
        match self {
            TabKind::Project(id) => Some(*id),
            _ => None,
        }
    }

    /// `Some(id)` if this tab is a project's Rules tab.
    pub fn as_rules(&self) -> Option<super::state::ProjectId> {
        match self {
            TabKind::Rules(id) => Some(*id),
            _ => None,
        }
    }

    /// A board's Polygon Manager tab.
    pub fn is_polygon_manager(&self) -> bool {
        matches!(self, TabKind::PolygonManager)
    }

    /// A board's Length Matching tab (#2797).
    pub fn is_length_matching(&self) -> bool {
        matches!(self, TabKind::LengthMatching)
    }

    /// A page of a board, which shares the board's path and holds no
    /// document: the Layer Stack, Polygon Manager and Length Matching tabs.
    pub fn is_board_page(&self) -> bool {
        matches!(
            self,
            TabKind::LayerStack | TabKind::PolygonManager | TabKind::LengthMatching
        )
    }

    /// A board's Layer Stack tab.
    pub fn is_layer_stack(&self) -> bool {
        matches!(self, TabKind::LayerStack)
    }

    /// `Some(id)` if this tab is a project's Variant Manager tab.
    pub fn as_variant_manager(&self) -> Option<super::state::ProjectId> {
        match self {
            TabKind::VariantManager(id) => Some(*id),
            _ => None,
        }
    }

    /// `Some(id)` if this tab is a project's Design Checklist tab.
    pub fn as_design_checklist(&self) -> Option<super::state::ProjectId> {
        match self {
            TabKind::DesignChecklist(id) => Some(*id),
            _ => None,
        }
    }

    /// A symbol's Pin table tab.
    pub fn is_pin_table(&self) -> bool {
        matches!(self, TabKind::PinTable)
    }

    /// `Some(id)` if this tab is a project's Design Notebook tab.
    pub fn as_notebook(&self) -> Option<super::state::ProjectId> {
        match self {
            TabKind::Notebook(id) => Some(*id),
            _ => None,
        }
    }

    /// A page of an open document that holds no document of its own and
    /// shares its owner's path: the board pages (Layer Stack, Polygon
    /// Manager) and the Pin table tab. It sits after its owner's tab and
    /// stays on the main strip.
    pub fn is_document_page(&self) -> bool {
        self.is_board_page() || self.is_pin_table()
    }

    /// A page tab, not a drawing: the Project, Rules, Layer Stack, Pin
    /// table, Variant Manager, Design Checklist and Design Notebook tabs.
    /// None is undocked or restored from History.
    pub fn is_project_page(&self) -> bool {
        // Mockup rows 178 and 107: the Polygon Manager and Length Matching
        // are pages of their board.
        if self.is_polygon_manager() || self.is_length_matching() {
            return true;
        }
        matches!(
            self,
            TabKind::Project(_)
                | TabKind::Rules(_)
                | TabKind::LayerStack
                | TabKind::PinTable
                | TabKind::VariantManager(_)
                | TabKind::DesignChecklist(_)
                | TabKind::Notebook(_)
        )
    }
}

/// An open document's tab. It holds no document: a schematic's engine and a
/// PCB's board engine live in `DocumentState` (`engines`, `boards`), keyed
/// by `path`.
#[derive(Debug)]
pub struct TabInfo {
    pub title: String,
    pub path: PathBuf,
    /// Which loaded project this tab belongs to, if any. Resolved at
    /// open time via `DocumentState::project_for_path`; a tab opened
    /// without a matching project (lone file open, project closed
    /// mid-session) carries `None`. Per-project actions (Close
    /// Project) filter tabs by this id.
    pub project_id: Option<super::state::ProjectId>,
    /// What kind of document this tab is hosting. Schematic / PCB
    /// tabs continue to use `path` for engine + dirty-paths bookkeeping;
    /// ComponentEditor tabs carry the `(library_path, table, row_id)`
    /// triple that resolves into `DocumentState.row_drafts` and `LibraryState.editors`.
    pub kind: TabKind,
}

impl TabInfo {
    /// The `.snxsym` this tab edits: a symbol editor's own, or the one a
    /// Pin table tab shows.
    pub fn symbol_document(&self) -> Option<&PathBuf> {
        match &self.kind {
            TabKind::SymbolEditor(path) => Some(path),
            TabKind::PinTable => Some(&self.path),
            _ => None,
        }
    }
}

/// Per-tab state for an open `.snxsym` document. Symbol editing
/// happens standalone (not embedded in the Component Preview tab),
/// keyed by file path so the same primitive can be edited without a
/// hosting `ComponentRow`.
///
/// The editor reuses the existing
/// [`crate::library::editor::symbol::canvas::SymbolCanvas`] program for
/// pin layout + the existing
/// [`crate::library::editor::symbol::state`] mutation helpers, so the
/// behaviour matches the in-Component Editor experience verbatim.
/// One of the three symbol-level local-colour slots. Each can carry an
/// independent RGBA override (or inherit from the sheet palette).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LocalColorSlot {
    Fill,
    Line,
    Pin,
}

/// Transient open-state for a placed graphic's fill colour-picker.
/// `idx` is the graphic's index in the active symbol; `advanced` is
/// `true` once the user expanded the inline palette into the HSV / RGB
/// overlay. UI-only — never serialized, never snapshotted for undo.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GraphicFillPicker {
    pub idx: usize,
    pub advanced: bool,
}

/// Transient open-state for a symbol-level local-colour picker.
/// `slot` selects Fills / Lines / Pins; `advanced` is `true` once the
/// user expanded into the HSV / RGB overlay. UI-only — never
/// serialized, never snapshotted for undo.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LocalColorPicker {
    pub slot: LocalColorSlot,
    pub advanced: bool,
}

/// A camera placement the symbol editor cannot compute until the canvas
/// reports its real size (see `SymbolEditorMsg::ViewportMeasured`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SymbolViewRequest {
    /// Fit the symbol's bounding box into the viewport.
    Fit,
    /// Park world origin in the middle of the viewport (fresh tab).
    CenterOrigin,
}

/// An open `.snxsym` editor, split as ADR-0006 asks before slice 4a: the
/// core-bound [`SymbolDraft`] and the GUI [`SymbolEditorView`]. Undo and
/// redo run here, not on the draft, because a step also restores the
/// selection from the view's own record and, on a symbol switch, resets
/// the camera.
#[derive(Debug)]
pub struct SymbolDocument {
    pub path: PathBuf,
    pub draft: super::SymbolDraft,
    pub gui: SymbolEditorView,
}

/// The GUI half of a symbol editor: canvas, camera, tool, selection and
/// the transient pickers and menus. Never serialized, never in the draft's
/// undo steps.
#[derive(Debug)]
pub struct SymbolEditorView {
    pub tool: crate::library::editor::symbol::canvas::SymbolTool,
    pub selected: Option<crate::library::editor::symbol::state::SymbolSelection>,
    /// The selection current when each draft undo / redo step was recorded,
    /// which Undo and Redo bring back (#3207).
    pub selection_history: crate::library::editor::symbol::SymbolSelectionHistory,
    pub canvas_cache: iced::widget::canvas::Cache,
    /// Pan/zoom camera state — mirrors the schematic canvas so the
    /// user's viewport survives across tool / selection changes
    /// within the same `.snxsym` tab. New tabs and active-symbol
    /// switches reset this to a centered-origin home view so the
    /// symbol anchor opens in a predictable place.
    pub camera: crate::canvas::Camera,
    /// Per-wheel-notch zoom factor (Preferences "Zoom speed"). Synced from
    /// `UiState` on every update, like the PCB canvases' `zoom_step`.
    pub zoom_step: f32,
    /// "Two-finger scroll pans" preference, synced with `zoom_step`.
    pub trackpad_pan: bool,
    /// Preferences "Mouse wheel", synced with `trackpad_pan`.
    pub wheel_mode: crate::canvas::WheelMode,
    /// Last cursor world position over the canvas, in mm. Drives the
    /// status footer's X/Y readout. `None` when the cursor is
    /// outside the canvas. Per-tab — tracking the cursor is
    /// inherently a single-canvas concept.
    pub cursor_mm: Option<(f64, f64)>,
    /// Camera request waiting for the canvas to report its real size.
    /// Set by `Fit` and by a fresh tab / symbol switch; cleared when
    /// `ViewportMeasured` applies it. Mirrors the footprint editor's
    /// `fit_pending`, but carries which placement to apply.
    pub pending_view: Option<SymbolViewRequest>,
    /// Canvas size at the last `ViewportMeasured` (zero before it).
    pub viewport: iced::Size,
    /// The last fit and the camera it left; a resize refits while the
    /// camera is still that one (#2345).
    pub fitted: Option<crate::canvas::FittedView>,
    /// v0.13 — SchLib selection filter. Per-kind selectable flags
    /// gate which entities the canvas hit-tester considers. Mirrors
    /// the footprint editor's `selection_filter`.
    pub selection_filter: crate::library::editor::symbol::state::SymbolSelectionFilter,
    /// v0.13 — Open active-bar dropdown menu. `None` = no menu open.
    pub active_bar_menu: Option<crate::library::editor::symbol::state::SymActiveBarMenu>,
    /// v0.13 — Pause flag for placement (TAB during Place Pin / etc.).
    pub placement_paused: bool,
    /// The pin type picked in the Place Pin dropdown, stamped on every
    /// following placed pin; `None` places unclassified pins (mockup row 141).
    pub pin_type: Option<signex_types::schematic::PinDirection>,
    /// `(graphic, radius at drag start, radius last written)` while a grip
    /// drags a Round Rectangle, so its clamp depends only on the current
    /// size. A stored radius other than the last written one is a new start.
    pub drag_corner_radius: Option<(usize, f64, f64)>,
    /// Which placed graphic's fill colour-picker is open, plus whether
    /// it has been expanded to the HSV / RGB overlay. `None` = closed.
    /// Transient UI-only state: never serialized, never snapshotted for
    /// undo.
    pub graphic_fill_picker: Option<GraphicFillPicker>,
    /// Which symbol-level local colour slot's picker is open. `None` =
    /// closed. Transient UI-only state: never serialized, never
    /// snapshotted for undo.
    pub local_color_picker: Option<LocalColorPicker>,
    /// Click-collect vertex stash for the canvas's `PlacePolygon`
    /// tool (grid-snapped mm world positions). Lives here — on the
    /// per-document editor model — rather than on the canvas
    /// `Program::State`, which iced reuses across tab switches for
    /// whichever `.snxsym` tab is currently rendered; a stash kept
    /// there would survive a switch to a different document and could
    /// mis-commit into it. Mirrors the footprint editor's
    /// `FootprintEditorState::place_polygon_vertices`. Mutated only by
    /// `SymbolEditorMsg::PolygonClick` / `PolygonCommit` /
    /// `PolygonCancel`, plus the synchronous flush in the `SetTool`
    /// handler when the user switches away from `PlacePolygon`.
    pub polygon_vertices: Vec<(f64, f64)>,
    /// Counts tool changes. The canvas drops its half-placed gesture when
    /// this moves, even if the tool changed and came back between two
    /// canvas events.
    pub tool_epoch: u64,
    /// Transient, user-visible status line rendered in the symbol
    /// editor's status footer (see `standalone::symbol::view_symbol_
    /// status`). `None` most of the time; set to `Some(reason)` when
    /// an action fails in a way the user needs to see explained (e.g.
    /// `JoinSelectionIntoPolygon` on a non-connecting selection).
    /// Cleared centrally at the top of `apply_symbol_primitive_edit`
    /// (see `updates::clear_stale_status_message`) on the next message
    /// that represents an attempted mutation, so it never lingers past
    /// the action it described. Never serialized, never snapshotted
    /// for undo.
    pub status_message: Option<String>,
    /// Open right-click context menu, if any. `None` = closed. Mirrors
    /// `FootprintEditorState`'s `context_menu` field 1:1 in structure —
    /// see `crate::library::editor::symbol::state::SymbolContextMenuState`.
    pub context_menu: Option<crate::library::editor::symbol::state::SymbolContextMenuState>,
    /// The open Move Selection By dialog (#2602), if any; the footprint
    /// editor's `move_by_modal`.
    pub move_by: Option<crate::library::editor::move_by::MoveByModal>,
    /// Pin text the last edit was refused for (#3129); the Properties panel
    /// shows why under the pin's fields until the next edit.
    pub pin_text_refusal: Option<signex_library::UnstorablePinText>,
    /// The last edit was refused because the file opened repaired and is
    /// read-only until saved (#3129); the status line says so, in the
    /// language the app shows, until the next edit.
    pub read_only_refused: bool,
}

impl SymbolDocument {
    /// See [`SymbolDraft::is_dirty`](super::SymbolDraft::is_dirty).
    pub fn is_dirty(&self) -> bool {
        self.draft.is_dirty()
    }

    /// See [`SymbolDraft::mark_dirty`](super::SymbolDraft::mark_dirty).
    pub fn mark_dirty(&mut self) {
        self.draft.mark_dirty();
    }

    /// See [`SymbolDraft::set_dirty`](super::SymbolDraft::set_dirty).
    pub fn set_dirty(&mut self, dirty: bool) {
        self.draft.set_dirty(dirty);
    }

    /// See [`SymbolDraft::mark_saved`](super::SymbolDraft::mark_saved).
    pub fn mark_saved(&mut self) {
        self.draft.mark_saved();
    }

    /// The unit and body the editor currently shows.
    pub fn view(&self) -> crate::library::editor::symbol::state::PartView {
        crate::library::editor::symbol::state::PartView::new(
            self.draft.active_part,
            self.draft.active_body,
        )
    }

    pub(crate) const DEFAULT_SYMBOL_VIEWPORT_WIDTH: f32 = 800.0;
    pub(crate) const DEFAULT_SYMBOL_VIEWPORT_HEIGHT: f32 = 500.0;

    /// Build a fresh standalone editor state from a `SymbolFile`
    /// container loaded off disk. `path` is the `.snxsym` file the
    /// user opened. The editor opens on the first symbol in the file.
    pub fn new(path: PathBuf, file: signex_library::SymbolFile) -> Self {
        let mut state = Self {
            path,
            draft: super::SymbolDraft::new(file, Self::HISTORY_DEPTH),
            gui: SymbolEditorView::new(),
        };
        state.reset_camera_origin_center();
        state
    }

    /// Reset pan/zoom and place world origin in the center of the
    /// default symbol-canvas viewport.
    pub(crate) fn reset_camera_origin_center(&mut self) {
        self.gui.camera = crate::canvas::Camera::default();
        self.gui.fitted = None;
        self.gui.camera.offset = Point::new(
            Self::DEFAULT_SYMBOL_VIEWPORT_WIDTH * 0.5,
            Self::DEFAULT_SYMBOL_VIEWPORT_HEIGHT * 0.5,
        );
        // The default size above is only a placeholder until the
        // canvas reports its real one.
        self.gui.pending_view = Some(SymbolViewRequest::CenterOrigin);
        // Fit against the placeholder too, so the first frame is not a
        // speck at 100% while the real size is still unknown.
        crate::library::editor::symbol::fit_to_viewport(
            self,
            Self::DEFAULT_SYMBOL_VIEWPORT_WIDTH,
            Self::DEFAULT_SYMBOL_VIEWPORT_HEIGHT,
        );
    }

    /// See [`SymbolDraft::primitive`](super::SymbolDraft::primitive).
    pub fn primitive(&self) -> &Symbol {
        self.draft.primitive()
    }

    /// See [`SymbolDraft::primitive_mut`](super::SymbolDraft::primitive_mut).
    pub fn primitive_mut(&mut self) -> &mut Symbol {
        self.draft.primitive_mut()
    }
}

impl SymbolEditorView {
    fn new() -> Self {
        Self {
            tool: crate::library::editor::symbol::canvas::SymbolTool::Select,
            selected: None,
            selection_history: Default::default(),
            canvas_cache: iced::widget::canvas::Cache::default(),
            camera: crate::canvas::Camera::default(),
            zoom_step: default_zoom_step(),
            trackpad_pan: false,
            wheel_mode: Default::default(),
            cursor_mm: None,
            pending_view: None,
            viewport: iced::Size::ZERO,
            fitted: None,
            selection_filter: Default::default(),
            active_bar_menu: None,
            placement_paused: false,
            pin_type: None,
            drag_corner_radius: None,
            graphic_fill_picker: None,
            local_color_picker: None,
            polygon_vertices: Vec::new(),
            tool_epoch: 0,
            status_message: None,
            context_menu: None,
            move_by: None,
            pin_text_refusal: None,
            read_only_refused: false,
        }
    }
}

/// Per-tab state for an open `.snxfpt` document. Mirrors the
/// footprint-editing fields on `ComponentPreviewState` but keyed by
/// file path. Reuses the existing
/// [`crate::library::editor::footprint::canvas::FootprintCanvas`] +
/// [`crate::library::editor::footprint::state::FootprintEditorState`]
/// so the behaviour matches the in-Component Editor experience verbatim.
///
/// v0.18.6 — mirrors [`SymbolDocument`]: the editor backs a multi-
/// footprint container and dispatches every mutation through
/// `file.footprints[active_idx]`. Saves preserve `file_uuid` and any
/// future siblings instead of minting a fresh single-footprint
/// envelope.
#[derive(Debug)]
pub struct FootprintDocument {
    pub path: PathBuf,
    /// Multi-footprint container backing this `.snxfpt` tab. The
    /// editor works against `file.footprints[active_idx]`; access
    /// via [`primitive`](Self::primitive) /
    /// [`primitive_mut`](Self::primitive_mut).
    pub file: signex_library::FootprintFile,
    /// The container as this editor last loaded or saved it; see
    /// [`SymbolDraft::baseline`](super::SymbolDraft::baseline) (#902). Taken before the load
    /// repairs are cleared, so a repaired footprint counts as changed.
    pub baseline: signex_library::FootprintFile,
    /// Which footprint within the file is currently being edited.
    /// The Footprint Library left-dock panel + canvas tab strip
    /// drive this; defaults to the first footprint.
    pub active_idx: usize,
    /// v0.18.8 — Footprint Library panel single-click selection.
    /// Independent of `active_idx`: a single click highlights the
    /// row, double-click (or the panel's Edit button) promotes the
    /// selection to `active_idx`. `None` until the user clicks a
    /// row.
    pub panel_selected_idx: Option<usize>,
    pub state: crate::library::editor::footprint::state::FootprintEditorState,
    pub canvas_cache: iced::widget::canvas::Cache,
    /// Per-wheel-notch zoom factor (Preferences "Zoom speed"); see
    /// [`SymbolEditorView::zoom_step`].
    pub zoom_step: f32,
    /// "Two-finger scroll pans" preference, synced with `zoom_step`.
    pub trackpad_pan: bool,
    /// Preferences "Mouse wheel", synced with `trackpad_pan`.
    pub wheel_mode: crate::canvas::WheelMode,
    /// Unsaved edits in this draft. Private: edits call [`Self::mark_dirty`];
    /// the workspace reads and clears it through `DocumentState`.
    dirty: bool,
    /// The stamp of the last container save started from this editor
    /// (`DocumentSaves::mint_generation`); `0` until one starts.
    pub save_generation: u64,
    /// Primitives of this container whose component rows a failed cascade
    /// left behind and a retry can still move; the next Save cascades them
    /// even with no new edit.
    pub cascade_owed: Vec<uuid::Uuid>,
    /// Undo / redo snapshots, capped at [`Self::HISTORY_DEPTH`], and the
    /// depth at which this draft last equalled its file, so Undo back to it
    /// reads clean (#1854). Pre-mutation snapshots are recorded ahead of
    /// each dispatcher mutation; a new one clears redo.
    pub history: super::History<FootprintHistorySnapshot>,
    /// The field the last [`Self::record_edit`] changed, tagged with the
    /// footprint it belonged to: a field key names a pad index or a
    /// sketch id, which only identify something within one footprint of
    /// a multi-footprint file. A text input
    /// fires one message per keystroke; while the same field keeps
    /// being edited, those edits share the one snapshot taken before
    /// the first of them, so typing a description is one undo step and
    /// does not push earlier edits out of the depth-capped history.
    /// Cleared by every other history push, undo and redo, and by a
    /// sibling switch, add or delete (anything that rewrites `active_idx`).
    last_edit_key: Option<(FieldEditKey, usize)>,
    /// The id the last history step was given; see
    /// [`FootprintHistorySnapshot::step_id`].
    last_step_id: u64,
}

/// Identifies one field of one target (a pad index, a sketch entity or
/// array id as `u128`) for [`FootprintDocument::record_edit`]
/// coalescing.
pub type FieldEditKey = (&'static str, u128);

/// v0.24 Phase 1 (Track B) — coarse-grained undo snapshot. Captures
/// the canonical state needed to roll back any footprint edit:
/// - the full multi-footprint `FootprintFile` (typically <50 KB of
///   in-memory representation),
/// - the active footprint index,
/// - the canvas-side `EditorPad` cache,
/// - the step's id, under which the editor's view state keeps the
///   selection the step gives back and the centres a kind switch had
///   minted (`state::selection_memo`).
///
/// Stored by-value (not by-Arc) so undo/redo never aliases the live
/// state. Memory cost: ~5 KB × `HISTORY_DEPTH` = ~500 KB per editor.
/// Acceptable for v0.24; fine-grained inverse ops can replace this
/// later if memory becomes load-bearing.
#[derive(Debug, Clone)]
pub struct FootprintHistorySnapshot {
    pub file: signex_library::FootprintFile,
    pub active_idx: usize,
    pub pads: Vec<crate::library::editor::footprint::state::EditorPad>,
    /// This step's identity, shared by its clones; the selection memo keeps
    /// its entry while any of them is held.
    pub(in crate::app) step_id: std::sync::Arc<u64>,
    /// The save point when the step was captured, i.e. before the edit it
    /// precedes: [`FootprintDocument::commit_history`] gives it back, so an
    /// edit's own `mark_dirty` cannot cost the point.
    pub(in crate::app) point: super::SavePoint,
}

impl FootprintDocument {
    /// Does this draft hold edits that are not on disk?
    pub fn is_dirty(&self) -> bool {
        self.dirty
    }

    /// An edit changed the draft. A change at the saved depth that no
    /// undo step records leaves no step that reproduces the file, so the
    /// save point is forgotten; a recorded edit has already moved the depth
    /// (or restores the point from its snapshot, see [`Self::commit_history`]).
    pub fn mark_dirty(&mut self) {
        self.dirty = true;
        self.history.forget_if_current();
    }

    /// Set the flag outright: a save or discard clears it.
    pub fn set_dirty(&mut self, dirty: bool) {
        self.dirty = dirty;
    }

    /// A save is writing the current content: it is the state Undo and Redo
    /// return to as clean, and the flag clears until the next edit.
    pub fn mark_saved(&mut self) {
        self.history.mark_saved();
        self.dirty = false;
    }

    /// An edit was rejected and the document is as `snap` captured it: give
    /// back the save point and the flag the edit's `mark_dirty` disturbed.
    pub(crate) fn give_back_rejected_edit(&mut self, point: super::SavePoint, dirty_before: bool) {
        self.history.set_point(point);
        self.dirty = dirty_before || !self.cascade_owed.is_empty();
    }

    /// Dirty exactly when the history is away from the saved depth (or rows
    /// are still owed): the flag after an Undo or Redo.
    fn sync_dirty_to_history(&mut self) {
        self.dirty = self.history.is_dirty() || !self.cascade_owed.is_empty();
    }

    /// Build a fresh standalone editor state from a `FootprintFile`
    /// container loaded off disk. `path` is the `.snxfpt` file the
    /// user opened. The editor opens on the first footprint in the
    /// file. The caller is responsible for confirming the file is
    /// non-empty before this call.
    pub fn new(path: PathBuf, file: signex_library::FootprintFile) -> Self {
        Self::build(path, file, true)
    }

    /// Rebuild the editor from a file re-read off disk (a History restore).
    /// Behaves like [`Self::new`] except the load repairs are not logged
    /// again: the user was already told when the file was opened.
    /// The editor is still dirty when
    /// something was repaired.
    pub fn reloaded(path: PathBuf, file: signex_library::FootprintFile) -> Self {
        Self::build(path, file, false)
    }

    fn build(path: PathBuf, mut file: signex_library::FootprintFile, log_repairs: bool) -> Self {
        let active_idx = 0;
        let mut baseline = file.clone();
        let repaired = Self::take_load_repairs(&path, &mut file, log_repairs);
        crate::library::editor::footprint::legacy_silk::recover_legacy_silk(
            &path,
            &mut file,
            &mut baseline,
            log_repairs,
        );
        if log_repairs {
            crate::library::editor::footprint::pad_shape_warnings::warn_trapezoid_faults(
                &path, &file,
            );
        }
        let mut state =
            crate::library::editor::footprint::state::FootprintEditorState::from_footprint(
                &file.footprints[active_idx],
            );
        state.use_stored_grids(&file.grids);
        // The sketch is solved for display off the UI thread (#2468):
        // `finish_update` starts it.
        if file.footprints[active_idx].sketch.is_some() {
            state.sketch_solve.owe_open_solve();
        }
        if log_repairs && state.legacy_pad_stack_offered {
            crate::diagnostics::log_warning(format!(
                "{}: every sketch pad has paste disabled and direct connect (the stack builds before #1052 wrote), so none gets a paste stencil opening; the Properties panel offers to restore it",
                path.display()
            ));
        }
        Self {
            path,
            file,
            baseline,
            active_idx,
            panel_selected_idx: None,
            state,
            canvas_cache: iced::widget::canvas::Cache::default(),
            zoom_step: default_zoom_step(),
            trackpad_pan: false,
            wheel_mode: Default::default(),
            // An arc repaired on load differs from what is on disk, so the
            // document opens dirty and a save persists the repair.
            dirty: repaired,
            save_generation: 0,
            cascade_owed: Vec::new(),
            history: if repaired {
                super::History::unknown(Self::HISTORY_DEPTH)
            } else {
                super::History::at_start(Self::HISTORY_DEPTH)
            },
            last_edit_key: None,
            last_step_id: 0,
        }
    }

    /// Report, once, what the loader repaired (the Messages panel names it)
    /// and clear the transient record so history snapshots never carry it.
    /// Returns whether anything was repaired. Opening a footprint into an
    /// editor ([`Self::new`]) is the only place this logs; previews, mounts,
    /// history reads and [`Self::reloaded`] pass `log_repairs = false`.
    fn take_load_repairs(
        path: &std::path::Path,
        file: &mut signex_library::FootprintFile,
        log_repairs: bool,
    ) -> bool {
        use signex_library::LoadRepair;
        let mut moved: Vec<String> = Vec::new();
        let mut removed = 0usize;
        for footprint in &mut file.footprints {
            for repair in footprint.load_repairs.drain(..) {
                match repair {
                    LoadRepair::ArcEndMoved(id) => moved.push(id.to_string()),
                    LoadRepair::DanglingRemoved(n) => removed += n,
                }
            }
        }
        if log_repairs && !moved.is_empty() {
            crate::diagnostics::log_warning(format!(
                "{}: moved the end point of {} arc(s) onto its circle (centre and start \
                 unchanged); save the file to keep the repair: {}",
                path.display(),
                moved.len(),
                moved.join(", ")
            ));
        }
        if log_repairs && removed > 0 {
            crate::diagnostics::log_warning(format!(
                "{}: removed {removed} dangling sketch reference(s) (entities/constraints/arrays); \
                 save the file to keep the repair",
                path.display(),
            ));
        }
        !moved.is_empty() || removed > 0
    }

    /// v0.24 Phase 1 (Track B) — depth cap for `history` / `redo`
    /// stacks. 100 entries × ~5 KB = ~500 KB per editor; raise if
    /// users start losing far-back undos and we've moved to
    /// fine-grained inverse ops.
    pub const HISTORY_DEPTH: usize = signex_history::DEFAULT_UNDO_DEPTH;

    /// v0.24 Phase 1 (Track B) — capture a snapshot of the
    /// canonical state ahead of a mutation. Caller invokes this
    /// BEFORE the mutation runs; on `undo()` we swap the snapshot
    /// back in. New mutations clear the redo stack so the history
    /// stays a single timeline.
    ///
    /// Phase 2 wiring: every `dispatch::library` arm that mutates
    /// state should `push_history()` first, then run the mutation.
    /// The dispatcher's existing `with_parts` closure is the
    /// natural integration site.
    pub fn push_history(&mut self) {
        self.settle_pending_solve();
        let snap = self.snapshot();
        self.commit_history(snap);
    }

    /// Snapshot taken before an edit whose outcome is not known yet; hand it
    /// to [`Self::commit_history`] only if the edit is kept.
    pub(crate) fn begin_edit(&mut self) -> FootprintHistorySnapshot {
        self.settle_pending_solve();
        self.snapshot()
    }

    /// [`Self::begin_edit`] for a sketch drag tick, which owes its own
    /// solve and so must not settle the previous tick's.
    pub(crate) fn begin_tick_edit(&mut self) -> FootprintHistorySnapshot {
        self.snapshot()
    }

    /// Solve any drag solve still owed, now. Called before anything that
    /// records its own undo step or reads the sketch, so a drag's solve can
    /// neither be lost nor be applied on top of an unrelated edit.
    pub(crate) fn settle_pending_solve(&mut self) {
        crate::library::editor::footprint::updates::settle_pending_inline(self);
    }

    /// Record `snap` as an undo step: clears redo and evicts the oldest step
    /// at [`Self::HISTORY_DEPTH`]. Not called for a rejected edit, so a
    /// rejection leaves history and redo exactly as they were.
    pub(crate) fn commit_history(
        &mut self,
        snap: FootprintHistorySnapshot,
    ) -> Option<FootprintHistorySnapshot> {
        self.history.set_point(snap.point);
        let evicted = self.history.record(snap);
        self.last_edit_key = None;
        evicted
    }

    /// Forget which field was last edited, so the next edit opens a new
    /// undo step. Call when the edit target changes without an edit
    /// (switching the active footprint): the key is `(field, active_idx)`,
    /// so leaving footprint A and coming back would otherwise match it
    /// and merge two separate edits of A.
    pub(crate) fn clear_edit_coalescing(&mut self) {
        self.last_edit_key = None;
    }

    /// True when the footprint and pad list equal `snap`, i.e. the edit
    /// since `snap` was taken changed nothing that history restores.
    pub(crate) fn is_unchanged_since(&self, snap: &FootprintHistorySnapshot) -> bool {
        self.file == snap.file && self.state.pads == snap.pads
    }

    /// Run a Properties-panel edit as one undo step. `edit` returns
    /// whether it changed anything; the snapshot is only recorded then,
    /// so a rejected input (unparsable, missing target) leaves the
    /// history and the redo stack untouched. With a `key`, repeated
    /// edits of the same field coalesce into the first one's snapshot
    /// (see [`Self::last_edit_key`]).
    pub fn record_edit(
        &mut self,
        key: Option<FieldEditKey>,
        edit: impl FnOnce(&mut Self) -> bool,
    ) -> bool {
        self.settle_pending_solve();
        let key = key.map(|field| (field, self.active_idx));
        let coalesce = key.is_some() && self.last_edit_key == key;
        let snap = (!coalesce).then(|| self.snapshot());
        if !edit(self) {
            return false;
        }
        if let Some(snap) = snap {
            self.commit_history(snap);
        }
        self.last_edit_key = key;
        true
    }

    /// v0.24 Phase 1 — undo the most recent edit. Returns `true` if
    /// a snapshot was popped + applied, `false` if the history was
    /// empty (i.e. nothing to undo). The current state is pushed
    /// onto the redo stack so `redo()` can walk forward again.
    pub fn undo(&mut self) -> bool {
        // A drag still owed its solve has unsolved steps in the history;
        // settling collapses them into one solved step before undo reads it.
        self.settle_pending_solve();
        let Some(snap) = self.history.begin_step(true) else {
            return false;
        };
        self.last_edit_key = None;
        let current = self.snapshot();
        self.history.finish_step(current, true);
        self.restore(snap);
        self.sync_dirty_to_history();
        crate::library::editor::footprint::sketch_mode::exit::settle_outcome(self);
        true
    }

    /// v0.24 Phase 1 — redo the most recently undone edit. Returns
    /// `true` if a redo snapshot was popped + applied, `false` when
    /// the redo stack is empty.
    pub fn redo(&mut self) -> bool {
        self.settle_pending_solve();
        let Some(snap) = self.history.begin_step(false) else {
            return false;
        };
        self.last_edit_key = None;
        let current = self.snapshot();
        self.history.finish_step(current, false);
        self.restore(snap);
        self.sync_dirty_to_history();
        crate::library::editor::footprint::sketch_mode::exit::settle_outcome(self);
        true
    }

    /// v0.24 Phase 1 — capture the current state into a snapshot
    /// without altering the history stack. Used by `push_history`
    /// + `undo`/`redo` to read the canonical state by-value.
    fn snapshot(&mut self) -> FootprintHistorySnapshot {
        self.last_step_id += 1;
        let step_id = std::sync::Arc::new(self.last_step_id);
        self.state.remember_selection(&step_id);
        FootprintHistorySnapshot {
            file: self.file.clone(),
            active_idx: self.active_idx,
            pads: self.state.pads.clone(),
            step_id,
            point: self.history.point(),
        }
    }

    /// Writes a snapshot back into the live editor state and redraws.
    fn restore(&mut self, snap: FootprintHistorySnapshot) {
        // Refused field text belongs to the state that is gone.
        self.state.numeric_buffers.clear();
        // The snapshot does not keep it, and its indices may point elsewhere.
        self.state.selected_layer_graphics.clear();
        // The file's id is the live one, not the snapshot's (#2172).
        let live_id = self.file.file_uuid;
        let live_models = std::mem::take(&mut self.file.models);
        self.file = snap.file;
        self.file.file_uuid = live_id;
        // Embedded models are content-addressed: keep the ones a save merged
        // in after the snapshot (#3107); unused ones drop on save.
        self.file.models.absorb(&live_models);
        self.active_idx = snap.active_idx;
        self.state.pads = snap.pads;
        let selection = self.state.selection_memo.recall(&snap.step_id);
        self.state.selected_pad = selection.pad;
        self.state.selected_sketch = selection.sketch;
        self.state.selected_sketch_secondary = selection.sketch_secondary;
        self.state.switch_minted_centres = self.state.selection_memo.minted_centres(&snap.step_id);
        // An armed centre pick names a pattern of the state that is gone
        // (#3232).
        if matches!(
            self.state.tool_pending,
            crate::library::editor::footprint::ToolPending::RepickPolarCenter { .. }
        ) {
            self.state.tool_pending = crate::library::editor::footprint::ToolPending::Idle;
        }
        // Bakes shift hand-entry indices and the snapshot keeps no silk
        // selection, so a stale index would point at another entry.
        self.state.clear_silk_selection();
        self.state.use_stored_grids(&self.file.grids);
        self.canvas_cache.clear();
        // The sketch was just replaced: a drag solve still in flight ran on
        // the one that is gone. History holds only solved states: a drag's
        // steps are collapsed to one solved step when its result lands.
        self.state.sketch_solve.supersede();
        // A redundancy pass owed to the sketch that was replaced would pair
        // the restored sketch with the old solved state. Restoring does not
        // re-solve; the next edit's solve owes its own.
        self.state.sketch_solve.clear_redundancy_owed();
    }

    /// HI-23: builder that seeds `global_snap_disabled` from
    /// `ui_state.snap_enabled` so opening a `.snxfpt` while the user
    /// has the global snap toggle off doesn't surprise them with snap
    /// suddenly back on. Call sites pass `!ui_state.snap_enabled`.
    pub fn with_global_snap_disabled(mut self, disabled: bool) -> Self {
        self.state.global_snap_disabled = disabled;
        self
    }

    /// Borrow the footprint currently being edited. Falls back to
    /// the first footprint when `active_idx` is out of range
    /// (defensive — should never happen in practice). Panics only
    /// when the file has zero footprints, which the loader rejects.
    pub fn primitive(&self) -> &Footprint {
        let idx = self
            .active_idx
            .min(self.file.footprints.len().saturating_sub(1));
        &self.file.footprints[idx]
    }

    /// Mutable borrow of the active footprint — used by canvas
    /// mutations (add/move/delete pad etc.). Same out-of-range
    /// fallback as [`primitive`](Self::primitive).
    pub fn primitive_mut(&mut self) -> &mut Footprint {
        let idx = self
            .active_idx
            .min(self.file.footprints.len().saturating_sub(1));
        &mut self.file.footprints[idx]
    }

    /// Split-borrow accessor returning mutable references to
    /// `state` and the active primitive simultaneously. The two
    /// fields are disjoint (`state` lives next to `file`), but
    /// `&mut self`-shaped methods can't express that — calling
    /// `editor.primitive_mut()` after `&mut editor.state` trips the
    /// borrow checker. Destructuring `Self` makes disjointness
    /// explicit. Callers passing both halves into a helper like
    /// `apply_sketch_edit_with_warnings` reach for this.
    pub fn parts_mut(
        &mut self,
    ) -> (
        &mut crate::library::editor::footprint::state::FootprintEditorState,
        &mut Footprint,
    ) {
        let Self {
            state,
            file,
            active_idx,
            ..
        } = self;
        let idx = (*active_idx).min(file.footprints.len().saturating_sub(1));
        (state, &mut file.footprints[idx])
    }

    /// Closure-shaped split-borrow. The closure runs with both halves
    /// in scope; the borrows are scoped to its body. Equivalent to
    /// [`parts_mut`](Self::parts_mut) but plays nicer when the call
    /// site needs to touch other `editor` fields after the split-
    /// borrowed work returns — the closure boundary forces NLL to
    /// release the borrows promptly.
    pub fn with_parts<R, F>(&mut self, f: F) -> R
    where
        F: FnOnce(
            &mut crate::library::editor::footprint::state::FootprintEditorState,
            &mut Footprint,
        ) -> R,
    {
        let (state, primitive) = self.parts_mut();
        f(state, primitive)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tool {
    Select,
    Wire,
    Bus,
    Label,
    Component,
    Text,
    NoConnect,
    /// One click drops a junction dot at the snapped point.
    Junction,
    /// Generic No-ERC directive (Altium's "Place No ERC").
    NoErcDirective,
    BusEntry,
    Line,
    Rectangle,
    Circle,
    /// 3-click arc: first click = start, second = mid, third = end.
    Arc,
    /// Click-by-click polyline; Enter / double-click commits.
    Polyline,
    /// Two-click corner-to-corner hierarchical sheet symbol.
    Sheet,
    /// One click on a sheet symbol's border places an entry (pin) there.
    SheetEntry,
    /// Two clicks measure the offset between two points (#1256). Read-only.
    Measure,
    /// One click on a wire splits it in two at that point (#1254).
    BreakWire,
    /// Two clicks draw a Blanket region (#2420).
    Blanket,
    /// Two clicks draw a Compile Mask region (#2420).
    CompileMask,
    /// One click on a `_P` or `_N` net marks the differential pair (#2420).
    DiffPair,
    /// Four clicks draw a cubic Bezier: start, C1, C2, end (#1267).
    Bezier,
    /// Two points, then the line: a horizontal or vertical dimension, by
    /// the drag direction (#1267).
    LinearDimension,
    /// Two points, then the line: a dimension along the two points (#1267).
    AlignedDimension,
    /// One click places a typed table (#1300).
    Table,
    /// Click by click draws harness wire segments, like the wire tool (#1280).
    HarnessWire,
    /// Two clicks place a harness connector body (#1280).
    HarnessConnector,
    /// One click on a connector's flat side adds an entry there (#1280).
    HarnessEntry,
    /// One click on a wire places a Net Parameters flag there (#1489).
    NetParameters,
    /// The centre, then a corner of its box (#1267).
    Ellipse,
    /// Five clicks: centre, X radius, Y radius, start, end (#1267).
    EllipticalArc,
    /// Two opposite corners, as the Rectangle (#1267).
    RoundRectangle,
}

impl std::fmt::Display for Tool {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Tool::Select => write!(f, "Select"),
            Tool::Wire => write!(f, "Draw Wire"),
            Tool::Bus => write!(f, "Draw Bus"),
            Tool::Label => write!(f, "Place Label"),
            Tool::Component => write!(f, "Place Component"),
            Tool::Text => write!(f, "Place Text"),
            Tool::NoConnect => write!(f, "Place No Connect"),
            Tool::Junction => write!(f, "Place Junction"),
            Tool::NoErcDirective => write!(f, "Place No ERC"),
            Tool::BusEntry => write!(f, "Place Bus Entry"),
            Tool::Line => write!(f, "Draw Line"),
            Tool::Rectangle => write!(f, "Draw Rectangle"),
            Tool::Circle => write!(f, "Draw Circle"),
            Tool::Arc => write!(f, "Draw Arc"),
            Tool::Polyline => write!(f, "Draw Polygon"),
            Tool::Sheet => write!(f, "Place Sheet"),
            Tool::SheetEntry => write!(f, "Place Sheet Entry"),
            Tool::Measure => write!(f, "Measure Distance"),
            Tool::BreakWire => write!(f, "Break Wire"),
            Tool::Blanket => write!(f, "Place Net Blanket"),
            Tool::CompileMask => write!(f, "Place Compile Mask"),
            Tool::DiffPair => write!(f, "Place Differential Pair"),
            Tool::Bezier => write!(f, "Draw Bezier"),
            Tool::LinearDimension => write!(f, "Place Linear Dimension"),
            Tool::AlignedDimension => write!(f, "Place Aligned Dimension"),
            Tool::Table => write!(f, "Place Table"),
            Tool::HarnessWire => write!(f, "Draw Signal Harness"),
            Tool::HarnessConnector => write!(f, "Place Harness Connector"),
            Tool::HarnessEntry => write!(f, "Place Harness Entry"),
            Tool::NetParameters => write!(f, "Place Net Parameters"),
            Tool::Ellipse => write!(f, "Draw Ellipse"),
            Tool::EllipticalArc => write!(f, "Draw Elliptical Arc"),
            Tool::RoundRectangle => write!(f, "Draw Round Rectangle"),
        }
    }
}

/// Zoom factor a fresh editor tab starts with, before the first update
/// syncs the saved Preferences "Zoom speed" into it.
fn default_zoom_step() -> f32 {
    crate::canvas::Camera::zoom_step_factor(crate::canvas::Camera::ZOOM_STEP_PERCENT_DEFAULT)
}
