//! Library subsystem message tree.
//!
//! Mirrors the existing `Message` → dispatcher → handler split used across
//! the rest of `signex-app`. The top-level `LibraryMessage` is folded into
//! [`crate::app::contracts::Message::Library`]; each sub-enum routes to a
//! purpose-built handler.
//!
//! Keep variants small and copy-cheap where possible — these messages
//! ride through the entire iced update tree, including for the multi-
//! window editor surface (one editor window per `ComponentId`).

use std::path::PathBuf;

use signex_library::{
    AlternateStatus, BodyShape, ComponentClass, DistributorSource, LifecycleState,
    ManufacturerLifecycle, PrimitiveRef, SimKind, SimModel,
};
use uuid::Uuid;

use super::state::PreviewTab;

// WS-5 (DBLib): kept as type aliases until WS-6 retargets the editor
// at `ComponentPreviewState`. The original `ComponentId` was a
// `uuid::Uuid` newtype; `Version` was a `u32` revision counter. Both
// fold away once the row tier ships everywhere.
pub type ComponentId = Uuid;
pub type Version = u32;

mod components_table;
mod datasheet;
mod import;
mod library_message;
mod placed_part;
mod range_filter;
pub use crate::app::core::resolved_placement::ResolvedPlacement;
pub use components_table::{ComponentsTableMsg, HeaderAction};
pub use datasheet::{DatasheetMsg, PickedFile, PickedPdf};
pub use import::LibraryImportMsg;
pub use library_message::{
    BoardPartError, LibraryMessage, ResolvedBoardPart, ResolvedSymbolChoice,
};
pub use placed_part::{PlacedPartAction, PlacedPartMsg, PlacedPartTarget};
pub use range_filter::{RangeBound, RangeFilterMsg};

/// User choice from the close-library confirmation modal.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CloseLibraryChoice {
    SaveAll,
    DiscardAll,
    Cancel,
}

/// Component Preview inner messages. The surface is preview-only
/// for Symbol/Footprint; the canvas messages stay defined here so
/// the standalone `.snxsym` / `.snxfpt` document tabs can reuse
/// them, but they no longer dispatch through the Component Preview
/// tab.
#[derive(Debug, Clone)]
pub enum EditorMsg {
    /// User clicked a Preview tab pill (Preview / Parameters / Supply /
    /// Datasheet / Simulation).
    SelectTab(PreviewTab),
    /// Save the current row to the table — calls
    /// `adapter.update_row(&table, &row, "edit message")`.
    SaveDraft,
    /// Same as [`Self::SaveDraft`] for the Component Preview surface — kept
    /// distinct so future Commit semantics (lifecycle promotion etc.)
    /// can layer in without renaming the SaveDraft message.
    Commit,
    /// Open the review-request UI.
    SubmitForReview,
    SubmitForReviewNotesChanged(String),
    SubmitForReviewConfirm,
    SubmitForReviewCancel,
    SubmitForReviewResult(Result<(), String>),
    /// Footer "Where Used" — switches the active preview tab to
    /// Preview (the where-used footer line lives there).
    OpenWhereUsedTab,
    /// User dismissed the preview tab (Close X or Ctrl+W).
    CloseEditor,
    /// User pressed "Reload saved version": asks to replace the working copy
    /// with the stored row (confirms first when there are unsaved edits).
    ReloadRequested,
    /// User confirmed discarding the working copy for the stored row.
    ReloadConfirmed,
    /// User kept their working copy instead of reloading.
    ReloadCancelled,

    // ── Datasheet tab ────────────────────────────────────────
    /// An edit of the row's document list (#1231).
    Datasheet(DatasheetMsg),

    // ── Component-level setters ─────────────────────────────
    /// Set the row's lifecycle state from the Preview tab header.
    SetLifecycle(LifecycleState),

    // ── Pin Map (Preview-tab inline subsection) ─────────────
    /// Toolbar — clear every override and revert to default 1:1 by
    /// pin/pad number equality.
    PinMapAutoMatchByNumber,
    /// Toolbar — match by pin name → pad number where unambiguous.
    /// Stub: emits a tracing warn until the name-based heuristic
    /// ships in a follow-up patch (see plan §12 task list).
    PinMapAutoMatchByName,
    /// Toolbar — drop every entry in `Revision::pin_map_overrides`.
    /// Equivalent to `PinMapAutoMatchByNumber` for the v0.9 algorithm.
    PinMapClearOverrides,
    /// Click "\[Override\]" on a row — expands the inline editor for
    /// that pin's row. Carries the symbol pin number.
    PinMapOpenOverrideEdit(String),
    /// Live edit of the override pad-number text input. The dispatcher
    /// keeps the buffer on `PinMapTabState.override_buf`.
    PinMapOverrideBufChanged {
        pin: String,
        value: String,
    },
    /// User clicked "Save" inside the inline editor — push a
    /// `PinPadOverride` onto the active draft.
    PinMapAddOverride {
        pin: String,
        pad: String,
    },
    /// User clicked "Cancel" inside the inline editor — discard the
    /// edit buffer + collapse the row.
    PinMapCancelOverrideEdit,
    /// User clicked "Remove" on an overridden row — drops that pin's
    /// entry from `Revision::pin_map_overrides`.
    PinMapRemoveOverride {
        pin: String,
    },
    /// The alternate symbol at `idx` was removed from the row (#1230).
    AlternateSymbolRemoved {
        idx: usize,
    },
    /// The alternate symbol at `idx` was relabelled.
    AlternateSymbolRelabeled {
        idx: usize,
        label: String,
    },
    /// The alternate symbol at `from` was moved to position `to`.
    AlternateSymbolMoved {
        from: usize,
        to: usize,
    },
    /// Fire-and-forget save of the active symbol primitive — typically
    /// chained off SaveDraft via the dispatcher. Boxed so the
    /// containing enum stays cheap to clone and propagate.
    SaveSymbol(uuid::Uuid, Box<signex_library::Symbol>),
    // ── Footprint canvas (used by the standalone .snxfpt tab) ──
    /// Namespaced footprint-canvas edit (ADR-0001 D3). The footprint
    /// canvas program emits this; `translate_footprint_canvas_msg`
    /// bridges it to `PrimitiveEdit::Footprint` for the standalone
    /// `.snxfpt` tab.
    Footprint(FootprintEditorMsg),
    /// Fire-and-forget save of the active footprint primitive. Boxed
    /// so the containing enum stays cheap to clone and propagate.
    SaveFootprint(uuid::Uuid, Box<signex_library::Footprint>),
    /// Body 3D editor pane — set extruded body height (mm).
    SetBodyHeight(f32),
    /// Body 3D editor pane — set body offset above PCB (mm).
    SetBodyOffsetZ(f32),
    /// Body 3D editor pane — set the body-top RGBA colour.
    SetBodyTopColor([f32; 4]),
    /// Body 3D editor pane — set the body-side RGBA colour.
    SetBodySideColor([f32; 4]),
    /// Body 3D editor pane — set the procedural shape variant.
    SetBodyShape(BodyShape),
    /// STEP attach — open the system file picker.
    StepAttachDialog,
    /// Async file picker returned. `Some((bytes, filename))` on pick,
    /// `None` on cancel.
    StepAttachResult(Option<(Vec<u8>, String)>),
    /// Drop the existing STEP attachment from the footprint primitive.
    StepAttachRemove,

    // ── Supply tab ────────────────────────────────────────────
    // Primary MPN
    /// Edit the primary MPN's manufacturer string.
    SupplyPrimarySetManufacturer(String),
    /// Edit the primary MPN's MPN string.
    SupplyPrimarySetMpn(String),
    /// Pick the primary MPN's approval status.
    SupplyPrimarySetStatus(AlternateStatus),
    /// Edit the primary MPN's free-form notes.
    SupplyPrimarySetNotes(String),

    // Alternates
    /// Append a fresh blank alternate row.
    SupplyAlternateAdd,
    /// Edit the manufacturer of the alternate at `idx`.
    SupplyAlternateSetManufacturer {
        idx: usize,
        value: String,
    },
    /// Edit the MPN of the alternate at `idx`.
    SupplyAlternateSetMpn {
        idx: usize,
        value: String,
    },
    /// Pick the approval status of the alternate at `idx`.
    SupplyAlternateSetStatus {
        idx: usize,
        value: AlternateStatus,
    },
    /// Edit the free-form notes of the alternate at `idx`.
    SupplyAlternateSetNotes {
        idx: usize,
        value: String,
    },
    /// Drop the alternate row at `idx`.
    SupplyAlternateRemove {
        idx: usize,
    },
    /// The hand-entered stock of the alternate at `idx` was typed (#3046);
    /// empty clears it, so a fetched value shows again.
    SupplyAlternateStockEdited {
        idx: usize,
        value: String,
    },
    /// A hand-entered lifecycle was picked for the alternate at `idx`;
    /// `None` uses the fetched one.
    SupplyAlternateLifecyclePicked {
        idx: usize,
        value: Option<ManufacturerLifecycle>,
    },

    // Distributor listings
    /// Append a fresh blank distributor listing row.
    SupplyListingAdd,
    /// Pick the distributor source for the listing at `idx`. The
    /// dispatcher converts `DistributorSource` to the canonical string
    /// stored on `DistributorListing.distributor`.
    SupplyListingSetDistributor {
        idx: usize,
        value: DistributorSource,
    },
    /// Edit the SKU of the distributor listing at `idx`.
    SupplyListingSetSku {
        idx: usize,
        value: String,
    },
    /// Edit the URL of the distributor listing at `idx`. Empty string
    /// clears the field back to `None`.
    SupplyListingSetUrl {
        idx: usize,
        value: String,
    },
    /// Drop the distributor listing row at `idx`.
    SupplyListingRemove {
        idx: usize,
    },
    // ── Parameters tab ────────────────────────────────────────
    /// Set a `ParamValue::Text` parameter's value directly. Text inputs
    /// can flush on every keystroke without a parse step.
    ParamSetText {
        name: String,
        value: String,
    },
    /// Live-update the per-row edit buffer for a `ParamValue::Number`
    /// row. The buffer lives on `ComponentPreviewState.params_edit_buf`;
    /// the value is committed via `ParamCommitNumber`.
    ParamSetNumberBuf {
        name: String,
        buf: String,
    },
    /// Commit the live buffer for a `ParamValue::Number` row.
    ParamCommitNumber {
        name: String,
    },
    /// Live-update the per-row edit buffer for a `ParamValue::Measurement`
    /// row's value field.
    ParamSetMeasurementBuf {
        name: String,
        buf: String,
        /// The class-template slot behind the row, if any.
        slot: Option<signex_library::ParamSlot>,
    },
    /// Commit the live buffer for a `ParamValue::Measurement` row.
    ParamCommitMeasurement {
        name: String,
        unit: String,
    },
    /// The user picked an SI prefix for a `ParamValue::Measurement` row.
    /// `unit` is the slot's unit token; the pick commits the buffered
    /// number (or the stored one) in that prefix.
    ParamPrefixPicked {
        name: String,
        unit: String,
        prefix: signex_types::quantity::SiPrefix,
        slot: Option<signex_library::ParamSlot>,
    },
    /// The user picked a unit for a custom measurement row (a template
    /// slot fixes its own unit). `unit` is the unit's canonical token.
    ParamUnitPicked {
        name: String,
        unit: String,
    },
    /// The unit menu of a measurement row was opened (mockup row 139).
    ParamUnitMenuOpened {
        name: String,
    },
    /// The open unit menu was dismissed without a pick.
    ParamUnitMenuDismissed,
    /// Toggle a `ParamValue::Bool` parameter.
    ParamSetBool {
        name: String,
        value: bool,
    },
    /// Drop a parameter from `draft.parameters`.
    ParamRemove {
        name: String,
    },
    /// Live edit of the "Add custom parameter" name input.
    ParamNewNameChanged(String),
    /// Add a custom parameter row, named by the "Add custom parameter"
    /// input, with an empty value of the chosen kind.
    ParamAddCustom {
        kind: ParamKindMsg,
    },
    // ── Simulation tab ────────────────────────────────────────
    /// Toggle the "Has SPICE Model" checkbox. `true` constructs a fresh
    /// `SimModel` and binds it via `Revision::sim_ref`; `false` clears
    /// both `editor.sim` and `editor.draft.sim_ref`.
    SimSetEnabled(bool),
    /// SPICE dialect picker — Spice3 / Ngspice / LtSpice / VerilogA.
    SimSetKind(SimKind),
    /// Live edit of the SimModel `name` field.
    SimSetName(String),
    /// Multi-line edit on the SPICE deck `text_editor`. Action is
    /// applied to `editor.sim_body`; the resulting text mirrors back
    /// onto `editor.sim?.body` so persistence picks it up on save.
    SimBodyAction(iced::widget::text_editor::Action),
    /// Set or clear the SPICE node binding for one symbol pin number.
    /// Empty `value` removes the key from `default_node_map`.
    SimSetPinNode {
        pin_number: String,
        value: String,
    },
    /// Fire-and-forget save of the active SimModel primitive.
    SaveSim(uuid::Uuid, Box<SimModel>),
    /// The header's "N fields do not parse" pill was pressed: show the tab
    /// holding the first field that does not parse and focus it.
    UnparsedFieldsPillPressed,
}

/// Pure-data alias for `ParamKind` so messages don't depend on
/// `signex_library::ParamKind` at the message layer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ParamKindMsg {
    Text,
    Number,
    Bool,
    /// Carries the unit string ("ohm", "F", "V", …).
    Measurement(String),
}

/// Tool selection on the Symbol canvas — pure-data alias for the
/// canvas's own `SymbolTool` so messages don't depend on the canvas
/// module type tree.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SymbolToolMsg {
    Select,
    AddPin,
    PlaceRectangle,
    PlaceLine,
    PlaceCircle,
    PlaceArc,
    PlaceText,
    PlacePolygon,
    PlaceBezier,
    PlacePie,
    PlaceEllipticalArc,
    PlaceRoundRectangle,
}

/// v0.13.3 — selection-aware constraint kind tag. The dispatcher
/// resolves these against the editor's primary + secondary
/// selection slots into the matching `ConstraintKind` and emits the
/// SketchEdit. A tag that doesn't apply to the current selection, or
/// whose dimension field cannot be read as a number, adds no constraint
/// and is reported to the Messages panel and the sketch warning list
/// (#599) — it is never a silent no-op.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SketchConstraintTag {
    /// 1 Point selected → fix it in place.
    Fixed,
    /// 2 Points selected → make them coincident.
    Coincident,
    /// 2 Points selected + dimension input → DistancePtPt(target_mm).
    DistancePtPt,
    /// 1 Line selected → horizontal.
    Horizontal,
    /// 1 Line selected → vertical.
    Vertical,
    /// 2 Lines selected → parallel.
    Parallel,
    /// 2 Lines selected → perpendicular.
    Perpendicular,
    /// 2 Lines selected → equal length.
    EqualLength,
    /// 1 Point + 1 Line selected → point on line.
    PointOnLine,
    /// 1 Point + 1 Line selected → midpoint.
    Midpoint,
    /// 1 Line + 1 Arc selected → line tangent to arc.
    TangentLineArc,
    /// 2 Arcs selected → arcs tangent to each other (external).
    TangentArcArc,
    /// 2 Lines selected + dimension input → Angle(target_deg).
    Angle,
    /// 2 Circles/Arcs selected → equal radius.
    EqualRadius,
    /// 1 Point + 1 Arc selected → point on arc.
    PointOnArc,
    /// 1 Point + 1 Line selected + dimension input →
    /// DistancePtLine(target_mm).
    DistancePtLine,
    /// 1 Point + 1 Circle/Arc selected + dimension input →
    /// DistancePtCircle(target_mm).
    DistancePtCircle,
    /// 2 Points + 1 Line (in the extra slot) → symmetric about line.
    SymmetricAboutLine,
    /// 3 Points (third in the extra slot) → symmetric about the
    /// third (centre) point.
    SymmetricAboutPoint,
}

/// The role picked for a sketch entity: what it bakes into. The domain
/// type, so the host-aware lists (`SketchHost::roles`) and the editor
/// speak one vocabulary (#2518). The Properties panel emits it through
/// [`FootprintEditorMsg::SketchSetRole`].
pub use signex_types::sketch::SketchRole as RoleTag;

/// Selection target on the Symbol canvas — pure-data version of
/// `editor::symbol::state::SymbolSelection`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SymbolSelectionMsg {
    Pin(usize),
    FieldReference,
    FieldValue,
    /// A placed `SymbolGraphic` at the given index in the active
    /// symbol's `graphics` vector. Drives the right-dock Properties
    /// panel's Graphic branch.
    Graphic(usize),
    /// All pins and graphics — emitted by Ctrl+A on the symbol canvas.
    All,
    /// A subset of pins and graphics from a rubber-band box selection.
    Multiple {
        pin_indices: Vec<usize>,
        graphic_indices: Vec<usize>,
    },
}

/// Symbol field key — pure-data alias of
/// `editor::symbol::state::FieldKey`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FieldKeyMsg {
    Reference,
    Value,
}

/// Resize-handle identity for a Symbol graphic — pure-data alias of
/// `editor::symbol::state::GraphicHandle`. Carried by
/// `SymbolEditorMsg::MoveGraphicHandle` so the dispatcher
/// knows which handle of which graphic the canvas is dragging.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum GraphicHandleMsg {
    /// Rectangle corner — `0=TL, 1=TR, 2=BR, 3=BL` (Standard y-up).
    RectCorner(u8),
    /// Rectangle edge midpoint — `0=Top, 1=Right, 2=Bottom, 3=Left`.
    RectEdge(u8),
    /// Line endpoint — `0=from, 1=to`.
    LineEndpoint(u8),
    /// Circle radius handle.
    CircleRadius,
    /// Arc start point on the circumference.
    ArcStart,
    /// Arc end point on the circumference.
    ArcEnd,
    /// Text anchor / `position` field.
    TextAnchor,
    /// Polygon vertex at the given index — pure-data alias of
    /// `editor::symbol::state::GraphicHandle::PolygonVertex`.
    PolygonVertex(u32),
    /// Bezier point — `0=start, 1=C1, 2=C2, 3=end`.
    BezierPoint(u8),
    /// Elliptical arc radius grip — `0=X, 1=Y`.
    EllipseRadius(u8),
}

/// Pivot mode for Symbol-graphic rotate operations.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SymbolRotatePivotMsg {
    /// Legacy orbit around world origin `(0, 0)`.
    WorldOrigin,
    /// Rotate around each selected graphic's geometry center.
    GeometryCenter,
}

/// What the cursor was over at right-click time — pure-data alias of
/// `editor::symbol::state::SymbolContextTarget`. Carried by
/// `SymbolEditorMsg::ShowContextMenu`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SymbolContextTargetMsg {
    Empty,
    Pin(usize),
    Graphic(usize),
    Field(crate::library::editor::symbol::state::FieldKey),
}

/// Which context-menu submenu is accordion-expanded — pure-data alias
/// of `editor::symbol::state::SymbolContextSubmenu`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SymbolContextSubmenuMsg {
    Place,
    Align,
}

mod footprint;
mod symbol;
pub use footprint::FootprintEditorMsg;
pub use symbol::SymbolEditorMsg;

/// A canvas-editor mutation, namespaced by surface. The former flat
/// `PrimitiveEditorMsg` (134 variants) is split into per-surface enums
/// ([`FootprintEditorMsg`] / [`SymbolEditorMsg`], ADR-0001 D3); `Save` is
/// shared. Carried by [`LibraryMessage::PrimitiveEditorEvent`]; path-keyed
/// dispatch (`handle_primitive_editor_event`) routes each surface to the
/// matching editor state per the active tab's [`crate::app::TabKind`].
#[derive(Debug, Clone)]
pub enum PrimitiveEdit {
    /// Footprint canvas editing.
    Footprint(FootprintEditorMsg),
    /// Symbol canvas editing.
    Symbol(SymbolEditorMsg),
    /// Explicit "Save this primitive tab to disk" — fires from the editor's
    /// Save button; Ctrl+S also routes here for primitive tabs.
    Save,
}

/// Picker modal interaction sub-message tree.
#[derive(Debug, Clone)]
pub enum PickerMsg {
    /// Left-dock library panel search box edited.
    PanelSearchChanged(String),
    /// A Library panel library row's ▸ / ▾ was clicked (#1895).
    PanelLibraryToggled(std::path::PathBuf),
    /// A component listed under an expanded Library panel row was
    /// clicked: one click highlights it, a double click opens it.
    PanelComponentClicked(super::state::ComponentsPanelRowKey),
    FilterChanged(String),
    SelectComponent(uuid::Uuid),
    /// ↑ (-1) or ↓ (+1) was pressed over the picker's list (mockup row
    /// 129): the selection moves that many listed rows.
    SelectionStepped(isize),
    PlaceSelected,
    /// A range filter on a parameter column of the picker's list.
    RangeFilter(RangeFilterMsg),
    /// A kind chip of the Library panel was pressed (mockup row 119).
    PanelKindPicked(super::state::LibraryPanelKind),
    /// The selected row's symbol and footprint read for the preview
    /// column finished (mockup row 129); an older read is dropped.
    PreviewLoaded {
        key: super::state::ComponentsPanelRowKey,
        generation: u64,
        result: Result<Box<crate::panels::components_panel::details::ComponentDetails>, String>,
    },
    /// A button of the Library panel's row-style switch was pressed
    /// (mockup row 119).
    PanelRowStylePicked(super::state::LibraryRowStyle),
}

/// Edit Component Details modal sub-message tree — keeps
/// `LibraryMessage` digestible by grouping all the per-field setters
/// under a single sub-enum.
#[derive(Debug, Clone)]
pub enum BrowserEditMsg {
    SetInternalPn(String),
    SetClass(ComponentClass),
    SetState(LifecycleState),
    SetDatasheetUrl(String),
    SetManufacturer(String),
    SetMpn(String),
    SetDescription(String),
    /// Live edit of a parameter row's value or unit. The dispatcher
    /// keeps the buffer keyed by `key`; commit happens on
    /// `BrowserEditMsg::CommitParam`.
    SetParamValue {
        key: String,
        value: String,
    },
    /// The user picked a unit for a parameter row: its canonical token,
    /// or an empty string for no unit. Applied to the draft at once.
    SetParamUnit {
        key: String,
        unit: String,
    },
    /// The closed face of a parameter's unit menu was pressed.
    UnitMenuOpened {
        key: String,
    },
    /// A press landed outside the open unit menu.
    UnitMenuDismissed,
    /// The user picked an SI prefix for a measurement row's number.
    ParamPrefixPicked {
        key: String,
        prefix: signex_types::quantity::SiPrefix,
    },
    /// Commit the live param buffer for `key` to the draft.
    CommitParam {
        key: String,
    },
    /// Append a fresh blank parameter row.
    AddParam,
    /// Add a row for the class template's slot `name`, in the slot's kind
    /// and unit.
    AddSlotParam {
        name: String,
    },
    /// Drop the parameter row at `key`.
    DeleteParam {
        key: String,
    },
    /// Live edit of the comma-separated tags string (Stage 18). Stored
    /// as `parameters["tags"]` on save — a free-form `ParamValue::Text`
    /// preserves the raw user-typed list.
    SetTags(String),
    /// Open the Symbol primitive picker scoped to this edit modal.
    OpenSymbolPicker,
    /// Open the Footprint primitive picker scoped to this edit modal.
    OpenFootprintPicker,
    /// Submit the modal — calls `adapter.update_row` and refreshes the
    /// browser cache. On success the modal closes; on failure the
    /// error surfaces inline.
    Save,
    /// Dismiss the modal without saving.
    Cancel,
    /// User pressed "Reload saved version" after a stale-row refusal.
    ReloadRequested,
    /// User confirmed replacing the draft with the stored row.
    ReloadConfirmed,
    /// User kept the draft.
    ReloadCancelled,
}

/// Primitive picker modal sub-messages.
#[derive(Debug, Clone)]
pub enum PrimitivePickerMsg {
    /// Live update of the filter text input.
    SetFilter(String),
    /// The list scrolled to this offset (pixels from the top).
    Scrolled(f32),
    /// Commit a picked `PrimitiveRef` — applies to the picker's
    /// configured target.
    Pick(PrimitiveRef),
    /// User clicked "Browse filesystem…" — fires `AsyncFileDialog`.
    Browse,
    /// Result of the filesystem browse. `Some(path)` when the user
    /// picked a `.snxsym` / `.snxfpt` file; `None` when cancelled.
    BrowseResult(Option<PathBuf>),
    /// Dismiss the picker without picking.
    Cancel,
    /// Symbols read from `.snxsym` files outside every library (#1841).
    /// `from_browse` is set for a file the user picked: when it holds one
    /// symbol, the copy question is asked at once.
    LooseListed {
        read: std::sync::Arc<crate::library::loose_symbols::LooseRead>,
        from_browse: bool,
    },
    /// A row was clicked: highlight it and preview it (mockup row 131).
    RowHighlighted(crate::library::state::PrimitiveChoice),
    /// The highlighted row's drawing was read; `Ok(None)` for a kind with
    /// no drawing. `generation` drops a read of an earlier highlight.
    PreviewLoaded {
        generation: u64,
        result: Result<Option<std::sync::Arc<crate::library::state::PrimitiveDrawing>>, String>,
    },
    /// A loose symbol was chosen: ask whether to copy (or link) it.
    PickLoose(crate::library::loose_symbols::LooseSymbol),
    /// "Copy into <library>" was chosen.
    CopyConfirmed,
    /// "Link without copying" was chosen for a symbol of an unmounted
    /// `.snxlib`: open it, then bind the row to its symbol.
    OpenLibraryConfirmed,
    /// Cancel (or ✕) on the copy question: back to the list, nothing changes.
    CopyDeclined,
    /// The copy finished on its worker: the reference to bind, or why not,
    /// with the pick it was made for. The bind happens only if that same
    /// pick is still open.
    CopyFinished {
        pick: crate::library::state::CopyTarget,
        result: Result<PrimitiveRef, String>,
    },
    /// The picked symbol's current version was read on a worker (#2572):
    /// bind it to the rows of `target`, pinned at it, or say why not.
    SymbolVersionRead {
        target: crate::library::state::PrimitivePickerTarget,
        symbol: PrimitiveRef,
        version: Result<String, String>,
    },
}

/// Settings → Library → Distributor APIs panel messages.
#[derive(Debug, Clone)]
pub enum SettingsMsg {
    DigiKeyConnect,
    DigiKeyCancel,
    DigiKeyOAuthResult {
        /// Generation tag stamped at the time `DigiKeyConnect` spawned
        /// the worker. The handler ignores results whose generation
        /// no longer matches `digikey_flow_generation` — the user has
        /// since cancelled and started a fresh flow, and applying the
        /// stale outcome would clobber the new flow's state.
        generation: u64,
        connected_label: Option<String>,
        error: Option<String>,
    },
    /// Outcome of the background keyring delete of a token that a
    /// cancelled DigiKey flow stored before the cancel landed.
    DigiKeyStaleTokenRemoved(Result<(), String>),
    /// Disconnect was pressed on the connected DigiKey card.
    DigiKeyDisconnectRequested,
    /// The keyring delete Disconnect started has finished.
    DigiKeyDisconnected(Result<(), String>),
    MouserApiKeyChanged(String),
    MouserTest,
    MouserTestResult(Result<(), String>),
    PreferenceUp(DistributorSource),
    PreferenceDown(DistributorSource),
    /// The grip of a row in the order list was pressed: a drag began.
    PreferenceDragStarted(DistributorSource),
    /// The pointer entered a row of the order list while a drag is on.
    PreferenceDragHovered(DistributorSource),
    /// The drag was released over a row: the dragged distributor takes
    /// that row's place, and the order is saved like Up / Down.
    PreferenceDropped(DistributorSource),
    /// The mouse button was released anywhere on the page: the drag ends.
    PreferenceDragEnded,
    /// The background save of the order `generation` finished.
    PreferenceOrderSaved {
        generation: u64,
        result: Result<(), String>,
    },
}
