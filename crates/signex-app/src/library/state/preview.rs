//! Component-preview, picker, and misc library-modal state types.

use super::*;

/// Picker modal state.
#[derive(Debug, Clone, Default)]
pub struct PickerState {
    pub filter: String,
    /// Range filters on parameter columns of the list (#1572).
    pub range_filters: crate::library::range_filter::RangeFilters,
    pub selected: Option<(PathBuf, ComponentSummary)>,
    /// The list the picker draws; kept current by `sync_view_caches_in`.
    pub rows: PickerRows,
    /// What the modal is for; see [`PickerMode`].
    pub mode: super::placed_part::PickerMode,
    /// The selected row's symbol and footprint, read off-thread for the
    /// preview column (mockup row 129).
    pub preview: crate::panels::components_panel::details::DetailsState,
}

impl PickerState {
    /// The selected row, only while the list shows it: Enter and Place act
    /// on nothing the filter has hidden.
    pub fn shown_selection(&self) -> Option<&(PathBuf, ComponentSummary)> {
        self.selected
            .as_ref()
            .filter(|(path, summary)| self.rows.shows(path, summary.row_id))
    }

    /// Clear the selection when the filter no longer shows it.
    pub(crate) fn drop_hidden_selection(&mut self) {
        if self.shown_selection().is_none() {
            self.selected = None;
        }
    }
}

/// Inline form state for "+ New Table…" on the Library Browser
/// tab strip — collects the name (and validation error if any) before the
/// dispatcher calls `create_empty_table` on the active library.
#[derive(Debug, Clone, Default)]
pub struct NewTableDraft {
    pub name: String,
    pub error: Option<String>,
    /// The table is being created (#893); a second confirm waits.
    pub saving: bool,
}

/// "Close Library — Unsaved Drafts" confirmation modal state.
#[derive(Debug, Clone)]
pub struct CloseLibraryConfirmState {
    pub library_path: PathBuf,
    pub library_name: String,
    pub dirty_editors: Vec<EditorAddress>,
    /// Symbol / footprint drafts of this library with unsaved edits.
    pub dirty_paths: Vec<PathBuf>,
    /// The listed drafts and rows as they were when the prompt was shown:
    /// Discard All asks again for one edited since (#4561). Left empty,
    /// every listed one counts as edited. Boxed: the size budget (#2412).
    pub shown_work: Box<crate::app::QuitWaitUnsaved>,
}

// ─────────────────────────────────────────────────────────────────────
// Component Preview
// ─────────────────────────────────────────────────────────────────────

/// Component Preview tabs in display order.
///
/// The Component view is preview-only: Symbol and Footprint are
/// read-only renders; editing happens via the standalone
/// `.snxsym` / `.snxfpt` document editors.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PreviewTab {
    Preview,
    Parameters,
    Supply,
    Datasheet,
    Simulation,
    /// Graphite only: the pin-to-pad table, which the legacy look keeps
    /// inline on `Preview`.
    PinMap,
    /// Graphite only: the alternate symbols, inline on `Preview` in the
    /// legacy look.
    Alternates,
}

impl PreviewTab {
    /// The Graphite tab strip, in display order (mockup row 128: General,
    /// Parameters, Supply, Datasheet, Simulation, Pin Map, Alternates).
    pub const GRAPHITE_ORDER: &'static [PreviewTab] = &[
        PreviewTab::Preview,
        PreviewTab::Parameters,
        PreviewTab::Supply,
        PreviewTab::Datasheet,
        PreviewTab::Simulation,
        PreviewTab::PinMap,
        PreviewTab::Alternates,
    ];

    /// The label the Graphite tab strip shows.
    pub fn graphite_label(self) -> signex_i18n::MessageId {
        use signex_i18n::ids;
        match self {
            PreviewTab::Preview => ids::EDITORS_COMPONENT_TAB_GENERAL,
            PreviewTab::Parameters => ids::EDITORS_COMPONENT_TAB_PARAMETERS,
            PreviewTab::Supply => ids::EDITORS_COMPONENT_TAB_SUPPLY,
            PreviewTab::Datasheet => ids::EDITORS_COMPONENT_TAB_DATASHEET,
            PreviewTab::Simulation => ids::EDITORS_COMPONENT_TAB_SIMULATION,
            PreviewTab::PinMap => ids::EDITORS_COMPONENT_TAB_PIN_MAP,
            PreviewTab::Alternates => ids::EDITORS_COMPONENT_TAB_ALTERNATES,
        }
    }

    pub const ORDER: &'static [PreviewTab] = &[
        PreviewTab::Preview,
        PreviewTab::Parameters,
        PreviewTab::Supply,
        PreviewTab::Datasheet,
        PreviewTab::Simulation,
    ];

    pub fn label(self) -> &'static str {
        match self {
            PreviewTab::Preview => "Preview",
            PreviewTab::Parameters => "Parameters",
            PreviewTab::Supply => "Supply",
            PreviewTab::Datasheet => "Datasheet",
            PreviewTab::Simulation => "Simulation",
            PreviewTab::PinMap => "Pin Map",
            PreviewTab::Alternates => "Alternates",
        }
    }
}

/// Per-row inline pin-map editor state — which row is currently expanded
/// and the live buffer for the target pad-number input. The pin/pad
/// bindings themselves live on `ComponentRow::pin_map_overrides`; this
/// struct only holds the UI-only flags.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PinMapInlineState {
    /// `Some(pin_number)` while the override editor is expanded for
    /// that specific pin row. `None` when collapsed.
    pub expanded_row: Option<String>,
    /// Live buffer for the target pad-number text input. Cleared on
    /// open / save / cancel.
    pub override_buf: String,
    /// The last Match by name run (#3507): its report and the suggestions
    /// not accepted yet. Match by number, Clear overrides, an undo, a redo
    /// and a new symbol or footprint (bound or re-read) drop it.
    pub name_match: Option<signex_library::NameMatch>,
}

/// Component Preview tab state — one open row held whole, while it is
/// opened or reloaded; open rows live as two halves in
/// `DocumentState::row_drafts` and `LibraryState::editors` (`row_editor.rs`).
///
/// Per `v0.9-refactor-2-plan.md` §11: a row is the unit of storage
/// (DBLib model). The preview surface is read-only for Symbol/Footprint;
/// the form-shaped tabs (Parameters / Supply / Datasheet / Simulation)
/// edit `row` in-place and persist via `adapter.update_row(table, row, msg)`.
/// Its identity (library, table, row id) is the `EditorAddress` its halves
/// are keyed by in those maps, never a copy held here.
#[derive(Debug)]
pub struct ComponentPreviewState {
    /// The core-bound half: row, history, dirty and save bookkeeping.
    pub draft: RowDraft,
    /// The GUI half: resolved primitives, tab and typed input.
    pub gui: RowEditorView,
}

/// The GUI half of a Component Preview (ADR-0006, H7): what the editor
/// shows and the input typed into it.
#[derive(Debug)]
pub struct RowEditorView {
    // ── Primitive bindings (loaded lazily) ──────────────────────────
    /// Resolved Symbol — `None` until first switch into the Preview
    /// tab or when the primitive ref is missing.
    pub symbol: Option<Symbol>,
    /// Resolved Footprint — `None` when no footprint is bound or the
    /// ref is missing.
    pub footprint: Option<Footprint>,
    /// The editor's model of `footprint`, built when it is set so the
    /// preview does not rebuild pad models per draw. Set through
    /// [`Self::set_footprint`].
    footprint_preview: Option<crate::library::editor::footprint::canvas::PreviewFootprint>,

    /// Live `text_editor::Content` for the SPICE deck. Mirrors
    /// `state.sim?.body` and is RefCell-backed so it's neither
    /// `Clone` nor `PartialEq` — we keep it alongside the typed
    /// primitive rather than dragging interior mutability into it.
    pub sim_body: Option<iced::widget::text_editor::Content>,

    /// Active preview tab — defaults to Preview.
    pub active_tab: PreviewTab,

    /// Live edit buffers for numeric / measurement inputs on the
    /// Parameters tab. Keyed by parameter name; flushed to
    /// `row.parameters` on Enter / blur / valid-parse. Pattern from
    /// `reference_erasable_numeric_input` — a `text_input` bound
    /// directly to `f64` fights typing.
    pub params_edit_buf: HashMap<String, String>,

    /// The SI prefix picked next to a measurement's number buffer, by
    /// parameter name. Absent = the prefix the stored value displays.
    pub params_prefix: HashMap<String, signex_types::quantity::SiPrefix>,

    /// The class-template slot behind a measurement's pending edit, by
    /// parameter name, so a commit (Enter, a prefix pick, Save) enforces
    /// the slot's unit and sign rules.
    pub params_slot: HashMap<String, signex_library::ParamSlot>,

    /// The measurement row whose unit menu is open, by parameter name
    /// (mockup row 139). One at a time.
    pub params_unit_menu: Option<String>,

    /// Why a measurement's pending edit was refused, by parameter name.
    /// Shown next to the field; Save is blocked while one is pending.
    pub params_error: HashMap<String, String>,

    /// A neutral one-line notice beside a measurement (not a refusal), by
    /// parameter name: a unit change reinterprets the number.
    pub params_note: HashMap<String, String>,

    /// Name typed into the "Add custom parameter" input, consumed by the
    /// kind pills.
    pub new_param_name: String,

    /// Inline pin-map editor state for the Preview tab's pin-map
    /// subsection. Holds expanded_row + override_buf only; the
    /// canonical pin/pad bindings live on `row.pin_map_overrides`.
    pub pin_map_state: PinMapInlineState,

    /// Why the last alternate symbol was refused (pin mismatch, repeat,
    /// unresolved symbol); shown under the alternate list, cleared by the
    /// next successful add or remove.
    pub alternate_error: Option<String>,

    /// "Reload saved version" was pressed and waits for the user to confirm
    /// discarding the working copy.
    pub reload_confirming: bool,
    /// Why the last pick for a document (by its index) was refused.
    /// Cleared when the pick is cancelled, the mode changes, a pick
    /// succeeds, or the document list is reshaped.
    pub datasheet_errors: HashMap<usize, String>,
}

impl RowEditorView {
    /// The view of a freshly-opened row: nothing resolved, nothing typed.
    pub(super) fn new() -> Self {
        Self {
            symbol: None,
            footprint: None,
            footprint_preview: None,
            sim_body: None,
            active_tab: PreviewTab::Preview,
            params_edit_buf: HashMap::new(),
            params_prefix: HashMap::new(),
            params_slot: HashMap::new(),
            params_unit_menu: None,
            params_error: HashMap::new(),
            params_note: HashMap::new(),
            new_param_name: String::new(),
            pin_map_state: PinMapInlineState::default(),
            alternate_error: None,
            reload_confirming: false,
            datasheet_errors: HashMap::new(),
        }
    }

    /// Whether a number field holds text that has not parsed yet.
    pub(crate) fn has_typed_text(&self) -> bool {
        !self.params_edit_buf.is_empty()
    }

    /// Drop what was typed or picked against the row before it was replaced.
    pub(crate) fn clear_edit_buffers(&mut self) {
        self.params_edit_buf.clear();
        self.params_prefix.clear();
        self.params_slot.clear();
        self.params_error.clear();
        self.params_note.clear();
        self.pin_map_state = PinMapInlineState::default();
    }

    /// Replace the resolved footprint and rebuild its preview model. The
    /// last Match by name report named the old pads, so it goes (#3550).
    pub fn set_footprint(&mut self, footprint: Option<Footprint>) {
        self.footprint_preview = footprint
            .as_ref()
            .map(crate::library::editor::footprint::canvas::PreviewFootprint::build);
        self.footprint = footprint;
        self.pin_map_state.name_match = None;
    }

    /// Replace the resolved symbol. The last Match by name report named the
    /// old pins, so it goes (#3550).
    pub fn set_symbol(&mut self, symbol: Option<Symbol>) {
        self.symbol = symbol;
        self.pin_map_state.name_match = None;
    }

    /// The editor's model of the resolved footprint, if any.
    pub fn footprint_preview(
        &self,
    ) -> Option<&crate::library::editor::footprint::canvas::PreviewFootprint> {
        self.footprint_preview.as_ref()
    }
}

impl ComponentPreviewState {
    /// Build a preview state from a freshly-loaded row.
    pub fn from_row(row: ComponentRow) -> Self {
        Self {
            draft: RowDraft::from_row(row),
            gui: RowEditorView::new(),
        }
    }
}

/// Distributor APIs Settings panel state.
#[derive(Debug, Clone)]
pub struct DistributorSettings {
    pub digikey_account_email: Option<String>,
    pub digikey_status: Option<String>,
    pub digikey_in_flight: bool,
    /// A DigiKey worker (or the keyring delete of a token a cancelled one
    /// stored) is still outstanding. Unlike `digikey_in_flight` it survives
    /// Cancel: the keyring has one slot, so a new Connect is refused until
    /// the previous worker's result - and any stale-token delete it
    /// triggered - has been processed. That keeps at most one writer
    /// alive, which is what makes the stale cleanup race-free.
    pub digikey_worker_busy: bool,
    pub digikey_cancel: Option<std::sync::Arc<std::sync::atomic::AtomicBool>>,
    /// Monotonic counter bumped on every `DigiKeyConnect`. The OAuth
    /// worker carries its generation through the `DigiKeyOAuthResult`
    /// message so a stale result from a cancelled flow can't clobber
    /// the state of a freshly-started one. Without this, Cancel +
    /// reconnect could let the first worker's eventual outcome
    /// overwrite the second flow's credentials.
    pub digikey_flow_generation: u64,
    /// Whether a DigiKey client id was present at start, built in or from
    /// `SIGNEX_DIGIKEY_CLIENT_ID` (mockup row 149). Bootstrap reads
    /// it once ([`Self::set_start_environment`]), never `Default` or the
    /// view; `false` draws the DigiKey card's error state.
    pub digikey_client_configured: bool,
    /// Why the last Disconnect could not remove the stored token; `None`
    /// once a Disconnect succeeded or a new one started.
    pub digikey_disconnect_error: Option<String>,
    pub mouser_api_key_buf: String,
    pub mouser_status: Option<String>,
    pub mouser_in_flight: bool,
    /// Outcome of the last Mouser key test: `None` until one finished or
    /// after the key was edited, `Some(true)` when it passed.
    pub mouser_key_verified: Option<bool>,
    pub preferred_order: Vec<DistributorSource>,
    /// Inline error from the last preferred-order save, `None` when the
    /// last save succeeded. Without this a failed write was invisible
    /// until the user found the order reverted on next launch.
    pub preferred_order_error: Option<String>,
    /// Where the order is saved (`distributors.toml`), resolved at start by
    /// bootstrap so the view shows the real path; `None` without a config
    /// directory.
    pub preferred_order_path: Option<String>,
    /// The distributor whose grip is being dragged in the order list.
    pub preferred_order_drag: Option<DistributorSource>,
    /// The row under the pointer while that drag is on.
    pub preferred_order_drop_target: Option<DistributorSource>,
    /// Bumped by every order save; a save result from an older generation
    /// is ignored, so the caption reflects the newest order (#2626).
    pub preferred_order_save_generation: u64,
    /// The newest save generation a worker has written. Workers take this
    /// lock around the write, and one older than the value skips, so the
    /// last order saved is the one left on disk.
    pub preferred_order_written: std::sync::Arc<std::sync::Mutex<u64>>,
}

impl Default for DistributorSettings {
    fn default() -> Self {
        Self {
            digikey_account_email: None,
            digikey_status: None,
            digikey_in_flight: false,
            digikey_worker_busy: false,
            digikey_cancel: None,
            digikey_flow_generation: 0,
            digikey_client_configured: false,
            digikey_disconnect_error: None,
            mouser_api_key_buf: String::new(),
            mouser_status: None,
            mouser_in_flight: false,
            mouser_key_verified: None,
            preferred_order: vec![
                DistributorSource::DigiKey,
                DistributorSource::Mouser,
                DistributorSource::Lcsc,
                DistributorSource::Jlcpcb,
            ],
            preferred_order_error: None,
            preferred_order_path: None,
            preferred_order_drag: None,
            preferred_order_drop_target: None,
            preferred_order_save_generation: 0,
            preferred_order_written: std::sync::Arc::default(),
        }
    }
}

impl DistributorSettings {
    /// What the settings learn from the process, passed in once by
    /// bootstrap so `Default` stays free of environment and file-system
    /// reads: whether a DigiKey client id is set, and where
    /// `distributors.toml` lives.
    pub fn set_start_environment(
        &mut self,
        client_configured: bool,
        order_path: Option<&std::path::Path>,
    ) {
        self.digikey_client_configured = client_configured;
        self.preferred_order_path = order_path.map(|path| path.display().to_string());
    }
}
