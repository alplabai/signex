//! Shared panel view-context (`PanelContext`) rendered by the panels.

use super::*;

/// Collapse key of the Pins section of a placed symbol's Properties.
pub const PINS_SECTION_KEY: &str = "sel_pins";

/// The kind of the tab in front, for a tab whose properties are not in the
/// Properties dock: the dock says where they are (#3186, mockup rows 171
/// and 60b).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum FrontTab {
    /// Any other tab, or none.
    #[default]
    Other,
    /// A `.snxblk` block diagram: its own Properties pane is in the tab.
    BlockDiagram,
    /// The Design Notebook: it has no object properties.
    Notebook,
}

/// The large views only one tab kind or selection fills are boxed, so the
/// app fits a debug boot's stack (#2325).
#[derive(Clone)]
pub struct PanelContext {
    /// Multi-project workspace — one entry per `LoadedProject`. Every
    /// project-aware panel reads from this Vec; the active project is
    /// the one with `is_active == true`.
    pub projects: Vec<ProjectPanelInfo>,
    pub sym_count: usize,
    pub wire_count: usize,
    pub label_count: usize,
    pub junction_count: usize,
    pub has_schematic: bool,
    pub has_pcb: bool,
    /// The kind of the tab in front, for the Properties dock's line.
    pub front_tab: FrontTab,
    pub paper_size: String,
    /// Sheet-wide default font family of the active schematic (`None` is the
    /// bundled default).
    pub document_font_family: Option<String>,
    pub lib_symbol_count: usize,
    /// Library symbol names for Components panel.
    pub lib_symbol_names: Vec<String>,
    /// Placed symbols: (reference, value, footprint, lib_id).
    pub placed_symbols: Vec<(String, String, String, String)>,
    /// `(engine instance, revision)` the two lists above were built from;
    /// `refresh_panel_ctx` reuses them while it still matches (#1383).
    pub symbol_lists_key: Option<(u64, u64)>,
    pub tokens: ThemeTokens,
    /// Schematic canvas colours of the same theme; the Components panel
    /// draws its Symbol preview with them.
    pub canvas_colors: signex_types::theme::CanvasColors,
    /// Device pixels per logical pixel of the main window; the Components
    /// panel sizes its Symbol preview strokes by it. Per-window scales do not
    /// fit a shared context, so a panel in another window uses this value.
    pub device_px_per_logical_px: f32,
    /// Active theme id. Feeds the icon registry so dock/panel SVGs tint
    /// to the theme's accent (see `crate::icons`).
    pub theme_id: signex_types::theme::ThemeId,
    /// The UI language's message catalog, for labels a panel renders itself.
    pub i18n: std::sync::Arc<signex_i18n::I18n>,
    // Live settings (synced from Signex on every update)
    pub unit: Unit,
    pub grid_visible: bool,
    pub snap_enabled: bool,
    pub grid_size_mm: f32,
    pub visible_grid_mm: f32,
    /// Glyph the Symbol Editor's visible grid draws. Effective value,
    /// not the saved one: while Preferences is open this carries the
    /// live-preview draft, and Discard pushes the committed
    /// `ui_state.symbol_grid_style` back. `SymbolCanvas` borrows it at
    /// construction — #630 replaced a process global the symbol `draw`
    /// path used to read directly.
    pub symbol_grid_style: crate::render_config::GridStyle,
    pub snap_hotspots: bool,
    /// The text scale threaded panels draw with (#4084), mirrored from
    /// `UiState::text_scale`: the Preferences draft while it previews.
    pub text_scale: crate::styles::TextScale,
    /// UI font family name (shown in settings; applies on restart).
    pub ui_font_name: String,
    /// User-editable component-class registry mirrored from
    /// `UiState.component_classes`. Read by the New Component modal's
    /// class dropdown so the picker reflects whatever the user has
    /// added / renamed / removed in Preferences ▸ Component Classes.
    pub component_classes: Vec<crate::fonts::ComponentClassEntry>,
    pub properties_tab: usize, // 0=General, 1=Parameters
    /// Document Options view state: Parameters filter, zone drafts and the
    /// illustration hover (#2531); kept across context rebuilds.
    pub document_options: super::DocumentOptionsUi,
    /// Projects panel filter text and collapsed groups; view-only.
    pub projects_view: super::ProjectsView,
    /// The recent projects the empty Projects panel lists, newest first,
    /// capped as on the Start screen; mirrored from `UiState::recent_projects`.
    pub recent_projects: Vec<std::path::PathBuf>,
    /// Net Classes section of the General tab (#1042).
    pub net_classes: NetClassPanel,
    /// Layers panel of the active board (#2223).
    pub pcb_layers: PcbLayersPanel,
    /// The Layers panel's tab, search, open colour chip and set name; kept
    /// across context rebuilds (#2363).
    pub pcb_layers_ui: super::LayersPanelUi,
    /// Persistent project tree — toggle state survives across renders.
    pub project_tree: Vec<TreeNode>,
    /// How many times `project_tree` has been rebuilt; `refresh_panel_ctx`
    /// rebuilds it only when `projects` changed (#1383).
    pub project_tree_builds: u32,
    /// Path of the currently single-clicked tree row, used to drive
    /// the row highlight independently of which document is active.
    /// Set on `TreeMsg::Select`, cleared when the tree resets.
    pub project_tree_selected: Option<signex_widgets::tree_view::TreeKey>,
    /// Navigator panel: the whole project sheet hierarchy plus its click state.
    pub navigator: NavigatorModel,
    /// F15 — detail for the row currently selected in the active
    /// Library Browser tab. `Some` when (a) the active tab is a
    /// `LibraryBrowser(path)` AND (b) `library_browsers[path]
    /// .selected_row` is `Some`. `view_properties` reads this and
    /// renders the row's metadata + Pick Symbol / Pick Footprint
    /// buttons; outside of a Library Browser tab the field stays
    /// `None` and the panel falls through to its existing branches.
    pub library_row_detail: Option<LibraryRowDetail>,
    /// Row data of the active Component editor tab; shown by the Graphite
    /// Properties dock.
    pub component_sheet: Option<super::ComponentSheet>,
    /// Nets of the active PCB tab, for the PCB panel.
    pub pcb_nets: Option<super::PcbNetsSummary>,
    /// The PCB panel's mode, filter, chip and selected net; kept across
    /// context rebuilds (mockup row 106).
    pub pcb_panel: super::PcbPanelUi,
    /// The active project's nets, for the Net Inspector panel; filled only
    /// while that panel is open.
    pub net_inspector: super::NetInspectorView,
    /// The Compiled Design panel, and the multi-channel rows of a sheet
    /// symbol and a channel tab in Properties (#1279, #1308).
    pub compiled_design: Box<super::compiled_design::CompiledDesignView>,
    /// The Unions panel's rows and foot; filled only while it is open (mockup row 158).
    pub unions: Box<crate::app::unions::UnionsPanelView>,
    /// The Modules panel; filled only while it is open (#3666, mockup row m234).
    pub modules: Box<crate::app::schematic_layout::ModulesPanelView>,
    /// The Variants panel (#3153); filled only while it is open.
    pub variants: Box<super::VariantsPanelView>,
    /// The Object List's rows and picks; filled only while that panel is open
    /// (#1259).
    pub object_list: super::ObjectListView,
    /// The Command Log as `UiState::command_log` held it at its last change
    /// (#2458); shared, so a context rebuild copies a pointer.
    pub command_log: std::sync::Arc<super::CommandLogState>,
    /// The Annotations panel's rows (mockup row 165); built in `update` whenever its
    /// scan or filters change.
    pub annotations: std::sync::Arc<super::AnnotationsView>,
    /// The Snippets panel's groups and cards (#3141); built in `update`
    /// whenever its listing, search or drag change.
    pub snippets: std::sync::Arc<crate::app::snippets_panel::SnippetsView>,
    /// The To-Do panel's tasks (#3505); built in `update` by
    /// `sync_todo_panel` while it is open.
    pub todo: std::sync::Arc<crate::app::todo_panel::TodoView>,
    /// The Notebook badges of the project in view, for Properties ▸ Design
    /// notes (mockup row 197); shared with the last notebook read.
    pub notebook_badges: std::sync::Arc<Vec<signex_notebook::Badge>>,
    /// The active PCB tab's board facts, for the Properties panel.
    pub pcb_board: Option<Box<super::PcbBoardSummary>>,
    /// The multi-line Text box of the text frames Properties shows (#2586):
    /// its content and cursor, synced to them by the app, moved (never
    /// copied) across context rebuilds.
    pub pcb_frame_text: Option<super::pcb_primitive_properties::FrameTextBox>,
    /// The active PCB tab's layer stack, for the Layer Stack manager (#2401).
    pub layer_stack: Option<super::LayerStackFacts>,
    /// The pours of the board in view, for the Polygon Manager tab and the
    /// PCB panel's Polygons mode (mockup row 178).
    pub polygons: Option<super::PolygonFacts>,
    /// The pours' copper is being worked out by the board job (#3971): the
    /// rows show "updating" where they would show copper.
    pub polygons_updating: bool,
    /// The length-matching groups of the board in view, for the Length
    /// Matching tab and its dock panel (#2797, mockup row 107).
    pub length_matching: Option<super::LengthMatchingFacts>,
    /// Their view state; kept across context rebuilds.
    pub length_matching_ui: super::LengthMatchingUi,
    // Selection info for Properties panel
    /// How many items are currently selected.
    pub selection_count: usize,
    /// UUID of the single selected item (for property editing).
    pub selected_uuid: Option<uuid::Uuid>,
    /// Kind of the single selected item.
    pub selected_kind: Option<signex_types::schematic::SelectedKind>,
    /// Description of the selected item (for single selection).
    pub selection_info: Vec<(String, String)>,
    /// The editable geometry, lock and draft of the single selected object
    /// (#2418).
    pub placed: super::PlacedPanel,
    /// The fields a multi-selection shares, per kind (#1258); empty unless
    /// more than one object is selected.
    pub multi_groups: signex_engine::SelectionGroups,
    /// The multi-selection text box being typed in, with its text.
    pub multi_draft: Option<(super::MultiField, String)>,
    /// The footprints every selected part's library row offers (mockup row
    /// 51); empty when they share none.
    pub multi_footprint_choices: Vec<FootprintChoiceItem>,
    /// Text typed in Document Options' Visible Grid, until Enter or a pick.
    pub visible_grid_draft: Option<String>,
    /// Text typed in Document Options' Snap Grid, until Enter or a pick.
    pub snap_grid_draft: Option<String>,
    /// The drawings the selected placed symbol's library row offers, when
    /// it has alternates; empty otherwise (#1230).
    pub symbol_choices: Vec<SymbolChoiceItem>,
    /// The footprints the selected placed symbol's library row offers, when
    /// it has alternates; empty otherwise (#1234).
    pub footprint_choices: Vec<FootprintChoiceItem>,
    /// The lifecycle and best cached stock of the selected placed part's
    /// library row; `None` unless one placed symbol is selected (#1297).
    pub part_supply: Option<crate::library::placed_part::PartSupply>,
    /// The FOOTPRINT card of the selected placed part; `None` when it has
    /// no footprint or the selection is not one placed part.
    pub footprint_card: Option<super::FootprintCardView>,
    /// Transient numeric-input buffers for the drawing properties
    /// panel — keyed on DrawingFieldId. Keeps half-typed strings
    /// ("", "-", "2.") alive between rerenders so fields can be
    /// fully erased and retyped. Reset when selection changes.
    pub drawing_edit_buf: std::collections::HashMap<DrawingFieldId, String>,
    /// UUID that owns the current drawing_edit_buf. When
    /// `selected_uuid` changes the handler clears the buffer.
    pub drawing_edit_buf_for: Option<uuid::Uuid>,
    /// Page origin and paper size the drawing buffer's text was typed
    /// under: a typed Y reads from both, so a change of either drops the
    /// buffer and the boxes show the stored value again (#2034).
    pub drawing_edit_buf_page: Option<(PageOrigin, String)>,
    /// The live SchDrawing matching `selected_uuid` when a single
    /// drawing is selected. Feeds the mini preview canvas in the
    /// Properties panel so the shape renders true-to-life.
    pub selected_drawing: Option<signex_types::schematic::SchDrawing>,
    /// Where that drawing sits against the circuit (#1583).
    pub selected_drawing_placement: signex_types::schematic::DrawingPlacement,
    /// The Properties state of a selected Bezier, dimension or table.
    pub annotation: super::AnnotationPanelState,
    /// The live ChildSheet matching `selected_uuid` when a single
    /// hierarchical sheet is selected. Powers the editable
    /// border/fill colour pickers and stroke-width input.
    pub selected_child_sheet: Option<signex_types::schematic::ChildSheet>,
    /// The file that sheet symbol resolves to from the sheet showing it.
    pub selected_child_sheet_file: Option<std::path::PathBuf>,
    /// That sheet symbol's library sheet, when it is a device sheet symbol.
    pub selected_device_sheet: Option<crate::app::device_sheet::DeviceSheetFacts>,
    /// The selected Net Parameters directive or Net Blanket, as its
    /// Properties read it (#1281, #1489).
    pub directive_panel: Option<Box<super::DirectivePanel>>,
    /// The selected net's Net Parameters section (#3482): a power port, a
    /// net label or a wire.
    pub port_net_params: Option<Box<super::PortNetParams>>,
    /// Net parameters kept for nets that are not on the sheet in view.
    pub orphan_net_parameters: Vec<super::OrphanNetParameters>,
    /// Whether the border-colour picker overlay is open for the
    /// currently-selected child sheet.
    pub child_sheet_border_picker_open: bool,
    /// State of the wire colour picker (Tab form or selected wire).
    pub wire_color_picker: super::WireColorPicker,
    /// What the harness Properties and the harness definitions view show
    /// (#1280).
    pub harness: Box<super::HarnessPanel>,
    /// Width preset and colour of the single selected wire, if one is.
    pub selected_wire_style: Option<(
        signex_types::schematic::WireWidthPreset,
        Option<signex_types::theme::Color>,
    )>,
    /// Whether the fill-colour picker overlay is open for the
    /// currently-selected child sheet.
    pub child_sheet_fill_picker_open: bool,
    /// Whether the user expanded the border picker into the full
    /// HSV / RGB ColorPicker (vs the default preset palette).
    pub child_sheet_border_advanced_open: bool,
    /// Whether the user expanded the fill picker into the full
    /// HSV / RGB ColorPicker (vs the default preset palette).
    pub child_sheet_fill_advanced_open: bool,
    /// Transient text-input buffer for the child sheet's stroke-width
    /// numeric field. `None` means "show the live value formatted";
    /// `Some(s)` keeps half-typed strings between rerenders.
    pub child_sheet_stroke_width_buf: Option<String>,
    /// Half-typed Name / File text for the selected sheet symbol, keyed by
    /// the sheet it belongs to so it never leaks onto another selection.
    /// Committed (or refused) on Enter; `None` shows the live value.
    pub child_sheet_name_buf: Option<(uuid::Uuid, String)>,
    pub child_sheet_file_buf: Option<(uuid::Uuid, String)>,
    /// The active sheet's title-block fields (#1080), keyed as stored in
    /// `SchematicSheet::title_block`.
    pub title_block: std::collections::BTreeMap<String, String>,
    /// The parameters of the project that owns the active sheet (#1080): the
    /// values a field falls back to while the sheet leaves it empty.
    pub project_parameters: std::collections::BTreeMap<String, String>,
    /// The active sheet's variables (#1987), as stored: name to source text.
    pub sheet_variables: std::collections::BTreeMap<String, String>,
    /// The active sheet's read-only Parameters rows with their values, as
    /// `signex_output::resolve` gives them; empty with no active sheet.
    pub builtin_parameters: Vec<(super::BuiltinParameter, String)>,
    /// The app's one store of half-typed title-block fields and custom
    /// paper edges (#2027): a handle the view reads, never a copy.
    pub drafts: super::PanelDrafts,
    /// Raw text of the plain numeric box being typed in.
    pub numeric_draft: Option<super::NumericDraft>,
    /// Text typed in a colour row's hex field, until Enter, leaving the
    /// field or Esc (mockup row 46).
    pub color_hex_draft: Option<super::ColorHexDraft>,
    /// The sheet `title_block` and the shown drafts belong to.
    pub title_block_sheet: Option<std::path::PathBuf>,
    /// Which sections are collapsed (by section name key).
    pub collapsed_sections: CollapsedSections,
    /// The placed part's open ⋯ menu and illustration hover (mockup row 42).
    pub part_panel: super::PartPanelState,
    /// Pre-placement configuration (shown when Tab pressed during placement tool).
    pub pre_placement: Option<PrePlacementData>,
    /// Flattened ERC diagnostics from the most recent Run-ERC pass.
    pub erc_diagnostics: Vec<ErcDiagnosticEntry>,
    /// Net waivers stored in the active project (#1581).
    pub erc_waivers: Vec<super::ErcWaiverEntry>,
    /// Per-finding waivers stored in the active project (#1285).
    pub erc_violation_waivers: Vec<super::ErcViolationWaiverEntry>,
    /// The waiver being written in the panel.
    pub erc_waive_draft: Option<super::ErcWaiveDraft>,
    /// Focused ERC diagnostic index used by prev/next navigation arrows.
    pub erc_focus_index: Option<usize>,
    /// An ERC run is in flight (the panel shows "Running…").
    pub erc_running: bool,
    /// The document changed after the last ERC run (#1768).
    pub erc_results_stale: bool,
    /// An ERC run has checked the project; with no findings it was clean.
    pub erc_ran: bool,
    /// What the ERC, DRC and Messages panels show, and the cached identity
    /// a waiver's Author starts as (#85-#88).
    pub validation: super::ValidationPanels,
    /// Current diagnostics level resolved from SIGNEX_LOG / RUST_LOG.
    pub diagnostics_level: String,
    /// Recent application diagnostics shown in the Messages panel.
    pub diagnostics: Vec<crate::diagnostics::DiagnosticEntry>,
    /// The active board's design-rule check; `None` with no PCB in view (#2222).
    pub pcb_drc: Option<super::DrcPanel>,
    /// Selection filter state, shared with the Active Bar.
    pub selection_filters: std::collections::HashSet<crate::active_bar::SelectionFilter>,
    /// User-defined custom filter presets (capped at
    /// `crate::active_bar::CUSTOM_FILTER_PRESET_LIMIT`). Edited from
    /// the Filter panel; surfaced as shortcut buttons in the Active
    /// Bar's filter dropdown.
    pub custom_filter_presets: Vec<crate::active_bar::CustomFilterPreset>,
    /// Index of the preset the Filter panel's Presets section edits
    /// (mirrored from `InteractionState`). Clamped on every sync.
    pub active_custom_filter_tab: usize,
    /// User-defined footprint-editor filter presets, mirrored from
    /// `InteractionState::footprint_filter_presets` (Task 6). Parallel
    /// to `custom_filter_presets` but keyed on `SelectionFilterKind`.
    pub footprint_filter_presets: Vec<crate::active_bar::FootprintFilterPreset>,
    /// Page formatting mode (Template / Standard / Custom).
    pub page_format_mode: PageFormatMode,
    /// Page Options ▸ Template: the frame templates and the sheet's id (#3510).
    pub page_templates: super::PageTemplateFacts,
    /// The active sheet's frame settings: border, title block, zone counts.
    pub sheet_frame: signex_types::schematic::SheetFrameSettings,
    /// The active sheet's coordinate origin.
    pub page_origin: PageOrigin,
    /// The active sheet's paper colour.
    pub sheet_color: super::SchematicSheetColor,
    /// When the active tab is a `.snxsym` standalone editor, this carries
    /// the symbol's display data so the right-dock Properties panel and
    /// the left-dock SCH-Library panel can render context-aware content
    /// without the in-tab editor having to embed its own properties pane.
    /// `None` for any other tab kind.
    pub symbol_editor: Option<SymbolEditorPanelContext>,
    /// v0.14.2 — context for the right-dock Properties panel when the
    /// active tab is a `.snxfpt` standalone footprint editor.
    /// Surfaces editor mode (Pads / Sketch / 3D View) + the current
    /// selection so the panel can switch its body between pad
    /// properties, sketch entity properties, or footprint defaults.
    /// `None` for any other tab kind.
    pub footprint_editor: Option<Box<FootprintEditorPanelContext>>,
    /// Per-file Git history snapshot for the right-dock History
    /// panel. Mirrored from [`crate::app::DocumentViewState::history`]
    /// each refresh; the panel reads it directly without holding a
    /// borrow into the document state.
    pub history: history::HistoryPanelState,
    /// The editor the Filter panel follows, its per-kind counts and SCH
    /// Filter's preset rename (Graphite mockup #55, Graphite mockup #56).
    pub selection_filter: super::SelectionFilterFacts,
    /// The field / callout hover of the Properties illustration (#2523).
    pub illustration_hover: super::PanelIllustrationHover,
    /// View state of the selection forms: kind chips, rule filter, hover (#1699).
    pub selection_form: super::SelectionForm,
}

/// One drawing a placed symbol can show: its row's default or an alternate.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SymbolChoiceItem {
    /// `"<library uuid>:<symbol uuid>"` of the drawing.
    pub lib_id: String,
    /// "Default" or the alternate's label.
    pub label: String,
    /// The placed symbol currently shows this drawing.
    pub selected: bool,
}

impl PanelContext {
    /// A stored Y as the active sheet shows it: from its page origin, on its
    /// paper (#2034). The one mapping every panel readout uses.
    pub fn shown_y(&self, y: f64) -> f64 {
        let paper_h = signex_types::schematic::paper_height_mm(&self.paper_size);
        self.page_origin.map_y(y, paper_h)
    }
}

/// One footprint a placed symbol can be built with: its row's default or an
/// alternate (#1234).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FootprintChoiceItem {
    /// `"<library uuid>:<footprint uuid>"` of the footprint.
    pub binding: String,
    /// The footprint's name.
    pub label: String,
    /// The placed symbol is built with this footprint.
    pub selected: bool,
}
