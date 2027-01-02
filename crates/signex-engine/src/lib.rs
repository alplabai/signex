mod command;
mod error;
mod patch;

mod annotation;
mod annotation_placements;
mod clipboard_harness;
mod clipboard_text;
mod curve_info;
mod derived_ids;
mod device_sheet;
#[cfg(test)]
mod device_sheet_tests;
#[cfg(test)]
mod directive_clipboard_tests;
pub mod font_uses;
mod notice;
pub use notice::{BarePin, EngineNotice, NoticeMark, RefusedPinDot};
mod history;
mod history_revert;
pub use history_revert::{BlockingStep, StepRevertRefusal};
mod history_snapshot;
mod id_collision;
mod lock;
mod move_range;
mod multi_edit;
mod net_class_table;
pub mod part_swap;
#[cfg(test)]
mod pass_count_tests;
#[cfg(test)]
mod pass_counts;
mod paste_edit;
mod pin_label;
pub use pin_label::pin_label;
mod placed_edit;
mod placement;
mod placement_repeat;
mod placement_sources;
mod power_port;
mod project_general;
mod provenance;
pub use provenance::{
    AppliedStep, ObjectChanges, ObjectRef, RevisionDropped, RevisionPoint, Stamped, StampedStep,
    StepMark, StepOrigin, StepProvenance, StepStamp, applied_steps, applied_steps_in, diff_by_key,
    field_changes, latest_revision, revision_point, revision_point_of, stamp_history_after,
    step_mark,
};
mod selection;
mod selection_payload;
mod sheet;
/// The edits of one `apply_edits` call as sub-steps of its undo step (#4132).
pub mod sub_steps;
pub use sub_steps::{SubStep, SubStepSheet};
mod sheet_entry;
mod sheet_file_rules;
#[cfg(test)]
mod sheet_file_rules_tests;
pub use sheet_file_rules::{
    SheetFilePlacement, SheetFileRefusal, SheetGraph, SheetGraphNode, SubtreeFacts,
    carries_reaching_name, check_sheet_file, subtree_facts,
};
mod sheet_identity;
pub use sheet_identity::other_sheet_symbol_using_file;
pub mod pcb;
mod sheet_placement;
mod sheet_sync;
mod sheet_sync_entries;
#[cfg(test)]
mod sheet_sync_repeat_tests;
#[cfg(test)]
mod sheet_sync_tests;
mod timing_frames;
mod transform;

mod dxf_plane;
mod dxf_units;
mod exec;
mod find;
mod find_similar;
mod graphics_import;
pub mod unions;

#[cfg(test)]
pub(crate) mod test_support;

#[cfg(test)]
mod annotation_blocks_tests;
#[cfg(test)]
mod annotation_drawing_tests;
#[cfg(test)]
mod annotation_placements_tests;
#[cfg(test)]
mod annotation_sheet_prefix_tests;
#[cfg(test)]
mod annotation_tests;
#[cfg(test)]
mod curve_drawing_tests;
#[cfg(test)]
mod document_id_tests;
#[cfg(test)]
mod timing_diagram_tests;

#[cfg(test)]
mod carry_guard_tests;
#[cfg(test)]
mod commit_local_tests;
#[cfg(test)]
mod drag_wiring_tests;
#[cfg(test)]
mod field_follow_tests;
#[cfg(test)]
mod junction_drag_tests;
#[cfg(test)]
mod lock_tests;
#[cfg(test)]
mod move_fold_local_tests;
#[cfg(test)]
mod object_lock_tests;
#[cfg(test)]
mod wire_merge_tests;

#[cfg(test)]
mod class_pick_marker_tests;
#[cfg(test)]
mod history_tests;
#[cfg(test)]
mod incremental_nets_tests;
#[cfg(test)]
mod net_colors_tests;
#[cfg(test)]
mod rubber_band_pad_list_tests;
#[cfg(test)]
mod rubber_band_power_tests;
#[cfg(test)]
mod rubber_band_tests;
#[cfg(test)]
mod rubber_band_turn_tests;
#[cfg(test)]
mod save_point_tests;
#[cfg(test)]
mod symbol_drag_local_tests;

#[cfg(test)]
mod corner_dot_tests;
#[cfg(test)]
mod derived_id_tests;
#[cfg(test)]
mod id_source_tests;
#[cfg(test)]
mod pin_junction_tests;
#[cfg(test)]
mod sheet_identity_tests;
#[cfg(test)]
mod stem_dot_tests;
#[cfg(test)]
mod undo_depth_tests;
#[cfg(test)]
mod wire_drag_tests;

use std::path::{Path, PathBuf};

pub use annotation::{AnnotatePlacement, AnnotateScope};
pub use clipboard_text::{CLIPBOARD_MARKER, MAX_CLIPBOARD_TEXT_BYTES};
pub use command::{
    AnnotateMode, Command, CommandKind, DrawingArrange, MirrorAxis, ReorderDirection,
    SelectionTransform, SheetEntryRename, SheetPort, SymbolEntryRenames, SymbolFlag,
    SymbolTextField, TextNoteProps, TextTarget,
};
pub use device_sheet::{
    DevicePortChanges, device_port_changes, device_sheet_symbol, update_from_library_command,
};
pub use error::EngineError;
pub use exec::change_component::{
    ComponentChangePreview, ComponentReplacement, DataChange, change_component_preview,
    placed_unit_ids, swapped_sheet,
};
pub use exec::change_component_pins::{PinChoice, PinMapRow, net_dropped, pin_choices, pin_table};
pub use exec::net_parameters::TextMark;
pub use exec::pin_changes::{SwitchBlockers, switch_blockers};
pub use exec::sheet_text::stored_sheet_font;
pub use exec::text_style::stored_text_style;
pub use find::{
    DesignatorScope, FindHit, FindKind, FindQuery, MatchOptions, PatternError, designator_commands,
    replace_all_ci, replace_commands, scan_sheet, stored_text, value_part_name,
};
pub use find_similar::{
    SimilarProperty, SimilarValue, criteria_for_fields, describe, find_similar, item_by_id,
    kind_label, properties_of,
};
pub use graphics_import::{
    GraphicsImportError, ImportedGraphics, MAX_IMPORTED_DRAWINGS, drawings_from_dxf,
};
use history::HistoryStep;
pub use history::{ClassPickMarker, UndoGroupId};
pub use multi_edit::{
    LabelGroup, MultiEdit, SelectionGroups, Shared, SymbolGroup, WireGroup,
    edit_commands as multi_edit_commands, selected_symbols, selection_groups,
};
pub use net_class_table::{
    HISTORY_LIMIT as NET_CLASS_HISTORY_LIMIT, NetClassCommand, NetClassError, NetClassHistory,
    SchematicClass, StepId as NetClassStepId, apply_net_class_command, schematic_class_edit,
    schematic_classes,
};
pub use patch::{CommandResult, DocumentPatch, PatchPair, SemanticPatch};
pub use placed_edit::{
    OBJECT_KINDS, PlacedGeometry, move_to_command, placed_geometry, placed_item, rotate_to_command,
    run_end_command, run_ends, text_note_props_command,
};
pub use placement::{PlacedCopy, PlacementPayload};
pub use placement_sources::DesignBlock;
pub use power_port::{place_power_port, restyle_power_port};
pub use project_general::{
    HISTORY_LIMIT as PROJECT_GENERAL_HISTORY_LIMIT, ProjectBomCommand, ProjectChecklistCommand,
    ProjectExtensionCommand, ProjectFontCommand, ProjectGeneralCommand, ProjectGeneralHistory,
    ProjectModulesCommand, ProjectRailCommand, ProjectRequirementCommand, ProjectSectionCommand,
    ProjectTaskCommand,
};
pub use selection::{
    ClipboardSelection, LeftOut, SelectionAnchor, SelectionDetails, info_keys, partition_cuttable,
};
pub use selection_payload::CopiedSelection;
pub use sheet::{
    blank_port_label_count, exposed_sheet_ports, ports_for_pin_sync, unplaced_sheet_ports,
};
pub use sheet_entry::{
    SHEET_SYMBOL_REACH_MM, child_document_for_symbol, new_sheet_entry, sheet_symbol_at,
    unused_entry_name,
};
pub use sheet_placement::{
    DEFAULT_CHILD_SHEET_STROKE_MM, MIN_CHILD_SHEET_EDGE_MM, child_sheet_from_corners,
    unused_sheet_stem,
};
pub use sheet_sync::{
    SheetSyncDirection, SheetSyncPreview, entry_changes_from_sheet, free_sheet_symbol_name,
    port_changes_from_symbol, port_sync_commands, sheet_symbol_from_sheet, sheet_symbol_spot,
    sync_from_sheet_command, unused_sheet_symbol_name,
};
pub use sheet_sync_entries::{
    SheetEntryChange, SheetSyncEntry, sheet_ports_after_sync, symbol_entries_after_sync,
};
use signex_history::{DEFAULT_UNDO_DEPTH, History};
use signex_types::corner::DragWiringMode;
use signex_types::schematic::{SchematicSheet, SelectedItem};
pub use transform::bare_pin_taps;
pub use transform::pin_junction_repairs;
pub use transform::place_fields_at_library_spots;
pub use transform::place_fields_for_new_symbol;
pub use transform::rubber_band::{
    BeforeNets, Follow, Guard, PinIdent, PinTip, Policy, WireContact, before_nets,
    follow_moved_pins, follow_wire_grip, moved_pin_tips, moved_wire_contacts, wire_contact_points,
};
pub(crate) use transform::rubber_band::{
    WirePoint, bailing_points, carried_points, carry_points, held_at, pin_dots_to_keep,
    plain_pin_dots_left_out,
};
pub use unions::UnionRefusal;

pub(crate) use transform::{PreWires, TouchingPairs};

/// Whether `key` names one of the symbol's built-in fields (`reference`,
/// `value`, `footprint`, any case). Those have their own commands, so
/// [`Command::SetSymbolField`] and [`Command::RemoveSymbolField`] refuse
/// them as custom parameters.
pub fn is_reserved_symbol_key(key: &str) -> bool {
    matches!(
        key.to_lowercase().as_str(),
        "reference" | "value" | "footprint"
    )
}

/// Whether `cmd` can make a pin end touch a wire, so its reconcile needs the
/// bare contacts the sheet held before it (`transform::pin_junctions`).
fn makes_pin_contacts(cmd: &Command) -> bool {
    matches!(
        cmd,
        Command::MoveSelection { .. }
            | Command::MoveEach { .. }
            | Command::RotateSelection { .. }
            | Command::MirrorSelection { .. }
            | Command::TransformSelection { .. }
            | Command::PlaceWireSegment { .. }
            | Command::PlaceWireSegmentAsIs { .. }
            | Command::BreakWire { .. }
            | Command::PlaceSymbol { .. }
            | Command::MoveWireEnd { .. }
            | Command::SetRunEnd { .. }
    )
}

const JUNCTION_TOLERANCE_MM: f64 = 0.01;

/// Each pin point (the netlist's 1 um key space) with the parts whose pin ends sit there.
type PinOwners = signex_net::PointMap<signex_net::uf::Key, Vec<uuid::Uuid>>;

#[derive(Debug)]
pub struct Engine {
    document: SchematicSheet,
    path: Option<PathBuf>,
    /// The undo and redo stacks and the save point: the position the
    /// document held when it last matched its file (set by [`Engine::open`]
    /// and [`Engine::mark_saved`]), unknown when no step can reproduce the
    /// file, which reads as dirty. An engine built from content that is not
    /// known to be on disk (`new`, a recovery copy) starts unknown. See
    /// [`Engine::is_at_save_point`].
    history: History<HistoryStep>,
    /// Set for the duration of an `execute_batch` loop so the commands in
    /// the batch do not each land their own history entry — the batch
    /// records one coalesced entry when the loop finishes. Always `false`
    /// outside that loop, so every other path behaves exactly as before.
    /// See `exec/batch.rs`.
    history_suppressed: bool,
    /// The open transaction, if any (`exec/transaction.rs`, #2178): history
    /// stays suppressed while it is open.
    transaction: Option<exec::transaction::Transaction>,
    /// Object ids of the sheet while a batch runs (`id_collision.rs`).
    batch_ids: id_collision::BatchIds,
    /// The parameter cell the last recorded edit wrote, while typing in it
    /// goes on; see [`Engine::end_field_edit_run`].
    field_edit_run: Option<history::FieldEditRun>,
    /// How the next `UpdateText` edits a label in a field, set by
    /// [`Engine::mark_text_edit`] for that one command.
    text_mark: Option<TextMark>,
    /// The nets when a label's typing began, until its rename is committed
    /// (`exec/net_parameters.rs`).
    typing_start: Option<Box<exec::net_parameters::TypingStart>>,
    /// The drawing field being typed, shown but not yet in the history
    /// (`exec/live_edit.rs`, #2768).
    live_edit: Option<exec::live_edit::LiveEdit>,
    /// Full-sheet pre-image clones taken by `execute` (test hook for the
    /// one-snapshot-per-batch guarantee).
    #[cfg(test)]
    pre_image_clones: usize,
    /// Re-drawn from a process-wide counter whenever an entry point changes
    /// `document` or fails part-way (and at construction), so an off-thread
    /// save can tell whether the document moved on while it ran, even if the
    /// engine was replaced by a fresh one meanwhile.
    revision: u64,
    /// The value `revision` held before the most recent edit that changed
    /// the document (a batch counts as one). A render cache stamped with this
    /// value was in step with the document just before that edit, so it may
    /// copy only the collections the edit's patch reports.
    base_revision: u64,
    /// Re-drawn only by an edit that can change which wires, junctions and
    /// pins make up a net or what a net is called (see
    /// [`DocumentPatch::ELECTRICAL`]); a cache of anything derived from
    /// connectivity may keep its answer while this holds.
    connectivity_revision: u64,
    /// Fixed for this engine's lifetime and unique across engines: tells a
    /// reopened sheet from the one an off-thread job started on.
    instance: u64,
    /// The pin notices of the last commands ([`EngineNotice::PinsNotKept`]),
    /// drained apart from `notices` so they keep coming first.
    warnings: Vec<EngineNotice>,
    /// Notices raised by the last commands as data (see [`EngineNotice`]);
    /// the app words them through its catalog.
    notices: Vec<EngineNotice>,
    /// The pins behind the last notice, one "R1 pin 2" each.
    unkept_pins: Vec<String>,
    /// Pre-move nets computed ahead of time (drag previews).
    preset_before: Option<BeforeNets>,
    /// The pre-move sheet's connectivity, to derive moved sheets from
    /// (drag previews).
    preset_base: Option<std::sync::Arc<signex_net::NetBase>>,
    /// The pre-move sheet's minted dots and their verdicts, to revalidate only
    /// the dots near changed wires (drag previews).
    preset_dots: Option<std::sync::Arc<transform::DotVerdicts>>,
    /// The pre-move sheet's wires, to fold only where a move changed them
    /// (drag previews).
    preset_wires: Option<std::sync::Arc<PreWires>>,
    /// The pre-move sheet itself, which a drag preview's move reads in place
    /// of a copy of the engine's document (drag previews).
    preset_sheet: Option<std::sync::Arc<SchematicSheet>>,
    /// Where pin ends touched a wire bare before the command in flight, with
    /// the parts that touched there: the reconcile leaves those contacts be
    /// (`transform::pin_junctions`).
    taps_before: Option<std::sync::Arc<PinOwners>>,
    /// Pin ends the command in flight left without a dot because
    /// a dot there would merge two nets; named in a notice once it commits.
    crossed_taps: Vec<transform::CrossedTap>,
    /// The guarded pass of the command in flight refused the move and put
    /// the sheet back (#3198); the command then changes nothing.
    move_refused: bool,
    /// The host's id source for the pin dots the engine derives (#2429).
    derived_ids: derived_ids::DerivedIds,
    /// The bare pin contacts and the pin ends of the pre-move sheet, so a drag
    /// preview does not scan the whole sheet for them on every frame.
    preset_taps: Option<std::sync::Arc<PinOwners>>,
    preset_pin_owners: Option<std::sync::Arc<PinOwners>>,
    /// Test switch: a move folds by weighing every wire, as it did before the
    /// fold looked only where wires changed.
    #[cfg(test)]
    full_scan_moves: bool,
    /// Test switch: the net guard compares over every net, as it did before it
    /// compared only the nets a move reaches.
    #[cfg(test)]
    full_scan_guard: bool,
    /// Test switch: the rubber-band pass asks every question of the whole
    /// sheet, as it did before it asked only of what is near.
    #[cfg(test)]
    full_scan_follow: bool,
}

/// The next value of the revision source.
static NEXT_REVISION: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);

/// Process-wide revision source: values are never reused across engines,
/// nor across the app's other documents that take their revisions from it
/// (a consent ticket hashes them, ADR-0008 D7).
pub fn next_revision() -> u64 {
    NEXT_REVISION.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
}

/// The newest value [`next_revision`] handed out (`0` before the first).
pub(crate) fn newest_revision() -> u64 {
    NEXT_REVISION.load(std::sync::atomic::Ordering::Relaxed) - 1
}

/// A sheet prepared for repeated drag previews: the pre-move nets,
/// connectivity and junction-dot verdicts are found once, not for every
/// cursor step, and each step redoes only what the move changed
/// (`docs/INCREMENTAL_NETS.md`).
#[derive(Debug)]
pub struct MovePreview {
    sheet: std::sync::Arc<SchematicSheet>,
    before: BeforeNets,
    base: Option<std::sync::Arc<signex_net::NetBase>>,
    dots: Option<std::sync::Arc<transform::DotVerdicts>>,
    wires: std::sync::Arc<PreWires>,
    /// The pre-move sheet's bare pin contacts and pin ends, read once.
    taps: std::sync::Arc<PinOwners>,
    pin_owners: std::sync::Arc<PinOwners>,
    /// Test switch: fold the moved sheet by weighing every wire.
    #[cfg(test)]
    full_scan_moves: bool,
    /// Test switch: the net guard compares over every net.
    #[cfg(test)]
    full_scan_guard: bool,
    /// Test switch: the rubber-band pass scans the whole sheet.
    #[cfg(test)]
    full_scan_follow: bool,
}

impl MovePreview {
    #[must_use]
    pub fn new(sheet: &SchematicSheet) -> Self {
        let base = signex_net::NetBase::new(sheet);
        Self {
            // The base derives the unchanged sheet from its own clusters.
            before: std::sync::Arc::new(base.derive(sheet)),
            base: Some(std::sync::Arc::new(base)),
            dots: transform::DotVerdicts::new(sheet).map(std::sync::Arc::new),
            wires: std::sync::Arc::new(PreWires::new(&sheet.wires)),
            taps: std::sync::Arc::new(transform::bare_tap_owners(sheet)),
            pin_owners: std::sync::Arc::new(transform::pin_owners(sheet)),
            #[cfg(test)]
            full_scan_moves: false,
            #[cfg(test)]
            full_scan_guard: false,
            #[cfg(test)]
            full_scan_follow: false,
            sheet: std::sync::Arc::new(sheet.clone()),
        }
    }

    /// A preview that derives every net and judges every dot from scratch, as
    /// the commit does: the reference for the timing bench and the tests.
    #[cfg(test)]
    pub(crate) fn new_full_derive(sheet: &SchematicSheet) -> Self {
        Self {
            base: None,
            dots: None,
            ..Self::new(sheet)
        }
    }

    /// The sheet as `MoveEach` would leave it: the same pass the commit runs
    /// (rubber-banding, junction reconcile, the net guard, the collinear fold
    /// and the lock skip included), on a throwaway engine. Warnings are
    /// dropped.
    #[must_use]
    pub fn moved(&self, moves: &[(SelectedItem, f64, f64)], keep_wires: bool) -> SchematicSheet {
        self.moved_with(moves, keep_wires).0
    }

    /// [`Self::moved`] with the references of the items the lock holds back,
    /// sorted: the reason a held item does not move. The sheet's own net
    /// colours keep wires of different colours from being folded, as in the
    /// commit.
    #[must_use]
    pub fn moved_with(
        &self,
        moves: &[(SelectedItem, f64, f64)],
        keep_wires: bool,
    ) -> (SchematicSheet, Vec<String>) {
        self.moved_with_wiring(moves, keep_wires, DragWiringMode::Auto)
    }

    /// [`Self::moved_with`] with the drag's wiring mode, as the commit's
    /// [`Command::MoveSelection`] carries it.
    #[must_use]
    pub fn moved_with_wiring(
        &self,
        moves: &[(SelectedItem, f64, f64)],
        keep_wires: bool,
        wiring: DragWiringMode,
    ) -> (SchematicSheet, Vec<String>) {
        let Some((mut engine, held, result)) = self.moved_engine(moves, keep_wires, wiring) else {
            return (SchematicSheet::clone(&self.sheet), Vec::new());
        };
        if !matches!(result, Some(Ok(_))) {
            return (SchematicSheet::clone(&self.sheet), held);
        }
        // The engine is spent: hand its sheet over instead of copying it.
        (std::mem::take(&mut engine.document), held)
    }

    /// The throwaway engine of [`Self::moved_with`] after the move, the
    /// references the lock held back, and the move's result (`None` when the
    /// lock held every item back).
    fn moved_engine(
        &self,
        moves: &[(SelectedItem, f64, f64)],
        keep_wires: bool,
        wiring: DragWiringMode,
    ) -> Option<MovedEngine> {
        let mut engine = Engine::new(SchematicSheet::clone(&self.sheet)).ok()?;
        engine.preset_before = Some(self.before.clone());
        engine.preset_base.clone_from(&self.base);
        engine.preset_dots.clone_from(&self.dots);
        engine.preset_wires = Some(self.wires.clone());
        engine.preset_sheet = Some(self.sheet.clone());
        engine.preset_taps = Some(self.taps.clone());
        engine.preset_pin_owners = Some(self.pin_owners.clone());
        #[cfg(test)]
        {
            engine.full_scan_moves = self.full_scan_moves;
            engine.full_scan_guard = self.full_scan_guard;
            engine.full_scan_follow = self.full_scan_follow;
        }
        // The commit skips locked symbols; the ghost must too, or it shows
        // nothing moving while the free items jump on release.
        let (command, held) = engine.without_locked_naming(
            Command::MoveEach {
                moves: moves.to_vec(),
                keep_wires,
                wiring,
            },
            &|symbol| format!("a wire on {symbol}'s pin ({symbol} is locked)"),
        );
        let result = command.map(|command| engine.execute(command));
        Some((engine, held, result))
    }

    /// [`Self::moved_with`] with everything the move left on the engine.
    #[cfg(test)]
    pub(crate) fn moved_report(
        &self,
        moves: &[(SelectedItem, f64, f64)],
        keep_wires: bool,
    ) -> Option<MovedEngine> {
        self.moved_engine(moves, keep_wires, DragWiringMode::Auto)
    }
}

/// A preview's throwaway engine, the references the lock held back and the
/// move's result.
type MovedEngine = (
    Engine,
    Vec<String>,
    Option<Result<CommandResult, EngineError>>,
);

impl Engine {
    pub fn new(document: SchematicSheet) -> Result<Self, EngineError> {
        Self::new_with_path(document, None)
    }

    pub fn new_with_path(
        document: SchematicSheet,
        path: Option<PathBuf>,
    ) -> Result<Self, EngineError> {
        Ok(Self {
            document,
            path,
            history: History::unknown(DEFAULT_UNDO_DEPTH),
            history_suppressed: false,
            transaction: None,
            batch_ids: Default::default(),
            field_edit_run: None,
            text_mark: None,
            typing_start: None,
            live_edit: None,
            #[cfg(test)]
            pre_image_clones: 0,
            revision: crate::next_revision(),
            base_revision: 0,
            connectivity_revision: crate::next_revision(),
            instance: crate::next_revision(),
            warnings: Vec::new(),
            unkept_pins: Vec::new(),
            preset_before: None,
            preset_base: None,
            preset_dots: None,
            preset_wires: None,
            preset_sheet: None,
            taps_before: None,
            crossed_taps: Vec::new(),
            move_refused: false,
            derived_ids: derived_ids::DerivedIds::v7_stand_in(),
            notices: Vec::new(),
            preset_taps: None,
            preset_pin_owners: None,
            #[cfg(test)]
            full_scan_moves: false,
            #[cfg(test)]
            full_scan_guard: false,
            #[cfg(test)]
            full_scan_follow: false,
        })
    }

    /// Open a `.snxsch` file from disk.
    ///
    /// Foreign-format files (any extension other than `.snxsch`) are not
    /// readable here; an optional GPL-3.0 import companion handles
    /// conversion to `.snxsch` and is shipped separately from this
    /// FSL-1.1-ALv2 crate.
    pub fn open(path: &Path) -> Result<Self, EngineError> {
        let text = std::fs::read_to_string(path)
            .map_err(|error| EngineError::OpenFailed(anyhow::Error::msg(error.to_string())))?;
        let snx = signex_types::format::SnxSchematic::parse(&text)
            .map_err(|error| EngineError::OpenFailed(anyhow::Error::msg(error.to_string())))?;

        let mut engine = Self::new_with_path(snx.sheet, Some(path.to_path_buf()))?;
        engine.history = History::at_start(DEFAULT_UNDO_DEPTH);
        Ok(engine)
    }

    /// Where the ids of the objects this engine derives come from (pin and
    /// wire junction dots, rubber-band wires, automatic sheet entries, pin
    /// uuids a part swap splits off): the host's source; a v7 source until
    /// it is set.
    pub fn set_id_source(&mut self, ids: Box<dyn signex_types::object_id::IdSource + Send + Sync>) {
        self.derived_ids = derived_ids::DerivedIds::new(ids);
    }

    /// Whether the host set the id source ([`Self::set_id_source`]).
    pub fn has_host_id_source(&self) -> bool {
        self.derived_ids.is_from_host()
    }

    /// The pins the last commands could not keep connected (drained).
    pub fn take_unkept_pins(&mut self) -> Vec<String> {
        if self.transaction.is_some() {
            return Vec::new();
        }
        std::mem::take(&mut self.unkept_pins)
    }

    /// Drain the pin notices raised since the last call. While a transaction
    /// is open they are held: they are shown after its commit, and dropped by
    /// its rollback.
    pub fn take_warnings(&mut self) -> Vec<EngineNotice> {
        if self.transaction.is_some() {
            return Vec::new();
        }
        std::mem::take(&mut self.warnings)
    }

    /// Drain the typed notices raised since the last call, held and dropped
    /// with a transaction as [`Self::take_warnings`]'s are.
    pub fn take_notices(&mut self) -> Vec<EngineNotice> {
        if self.transaction.is_some() {
            return Vec::new();
        }
        std::mem::take(&mut self.notices)
    }

    pub fn save(&mut self) -> Result<(), EngineError> {
        let Some(path) = self.path.clone() else {
            return Err(EngineError::MissingPath);
        };

        self.save_as(&path)
    }

    /// The current document encoded as `.snxsch` text: the consistent
    /// snapshot an off-thread save writes. Pair it with [`Self::revision`].
    pub fn serialize(&self) -> Result<String, EngineError> {
        Self::encode(self.document.clone())
    }

    fn encode(sheet: SchematicSheet) -> Result<String, EngineError> {
        Self::encode_as(sheet, None)
    }

    /// `bodies`: where the library symbol bodies go (#2212); `None` embeds
    /// them, or keeps a sheet that never got its project's bodies as read.
    fn encode_as(
        mut sheet: SchematicSheet,
        bodies: Option<signex_types::format::BodyStorage<'_>>,
    ) -> Result<String, EngineError> {
        // The colour of a wire or junction the sheet no longer holds is not
        // written; the engine keeps it so an undo can bring the element back.
        let live: std::collections::HashSet<uuid::Uuid> = sheet
            .wires
            .iter()
            .map(|w| w.uuid)
            .chain(sheet.junctions.iter().map(|j| j.uuid))
            .collect();
        sheet.net_colors.retain(|id, _| live.contains(id));
        let file = signex_types::format::SnxSchematic::new(sheet);
        let written = match bodies {
            Some(bodies) => file.write_string_as(bodies),
            None => file.write_string(),
        };
        // The typed `FormatError` stays reachable through the io error's
        // `get_ref()`, so the app can list the objects a refusal names.
        written.map_err(|error| EngineError::SaveFailed(std::io::Error::other(error)))
    }

    /// Changes whenever the document changed (a command, undo, redo,
    /// annotate or replace that did something, or one that failed part-way).
    /// One that changed nothing keeps it. Equal revisions mean an unchanged
    /// document; revisions are unique across engine instances.
    pub fn revision(&self) -> u64 {
        self.revision
    }

    /// The revision the document had before the most recent edit that
    /// changed it; `0` before any edit.
    pub fn base_revision(&self) -> u64 {
        self.base_revision
    }

    /// Changes whenever the document's connectivity may have changed: the
    /// same entry points as [`Self::revision`], minus the edits whose patch
    /// touches nothing a net is derived from (a text note, a drawing, the
    /// paper). Unique across engine instances.
    pub fn connectivity_revision(&self) -> u64 {
        self.connectivity_revision
    }

    pub(crate) fn bump_connectivity_revision(&mut self) {
        self.connectivity_revision = crate::next_revision();
    }

    /// Move [`Self::connectivity_revision`] after a command, unless its patch
    /// proves it left connectivity alone. An error counts as a change: the
    /// command may have run part-way before it failed.
    pub(crate) fn note_command_result(&mut self, result: &Result<CommandResult, EngineError>) {
        let touches = match result {
            Ok(done) => {
                done.changed
                    && done
                        .patch_pair
                        .is_none_or(|pair| pair.document.intersects(DocumentPatch::ELECTRICAL))
            }
            // A turn refused on its result put the sheet back whole (#4028).
            Err(EngineError::TransformOutOfRange) => false,
            Err(_) => true,
        };
        if touches {
            self.bump_connectivity_revision();
        }
    }

    pub(crate) fn bump_revision(&mut self) {
        self.base_revision = self.revision;
        self.revision = crate::next_revision();
    }

    /// The revisions as they stood before an entry point bumped them.
    pub(crate) fn revision_mark(&self) -> RevisionMark {
        RevisionMark {
            revision: self.revision,
            base_revision: self.base_revision,
        }
    }

    /// An entry point that bumped up front and then changed nothing puts the
    /// revisions back: a no-op must not read as an edit (#1755 step 0).
    pub(crate) fn restore_revision(&mut self, mark: RevisionMark) {
        self.revision = mark.revision;
        self.base_revision = mark.base_revision;
    }

    /// Identity of this engine instance; unlike [`Self::revision`] it does
    /// not move on edits.
    pub fn instance_id(&self) -> u64 {
        self.instance
    }

    /// [`Self::serialize`] with the stored text widths refreshed on the copy
    /// being encoded: `measure` answers for texts whose face is installed,
    /// the others keep their loaded record (#2029). The document itself is
    /// untouched.
    pub fn serialize_with_extents(
        &self,
        measure: impl FnMut(&signex_types::schematic::TextProbe<'_>) -> Option<f64>,
    ) -> Result<String, EngineError> {
        self.serialize_with_extents_as(None, measure)
    }

    /// [`Self::serialize_with_extents`] with the library symbol bodies stored
    /// as `bodies` says (#2212): a sheet of a project leaves them in the
    /// project's table.
    pub fn serialize_with_extents_as(
        &self,
        bodies: Option<signex_types::format::BodyStorage<'_>>,
        measure: impl FnMut(&signex_types::schematic::TextProbe<'_>) -> Option<f64>,
    ) -> Result<String, EngineError> {
        let mut sheet = self.document.clone();
        sheet.text_extents = sheet.text_extents.refreshed(&sheet, measure);
        Self::encode_as(sheet, bodies)
    }

    /// [`Self::serialize_with_extents`] for a Save As (#2172): the copy being
    /// encoded carries `id` as its own document id, a new document's, while
    /// this document keeps the id it has until the copy is written. The copy
    /// embeds its bodies (DECISIONS 2026-11-27, #2212): a sheet still waiting
    /// for its project's bodies is refused with `BodiesNotLoaded`, since its
    /// `body_table` would not lead to them from the copy's folder (#3301).
    pub fn serialize_as_copy_with_extents(
        &self,
        id: uuid::Uuid,
        measure: impl FnMut(&signex_types::schematic::TextProbe<'_>) -> Option<f64>,
    ) -> Result<String, EngineError> {
        let mut sheet = self.document.clone();
        sheet.uuid = id;
        sheet.text_extents = sheet.text_extents.refreshed(&sheet, measure);
        Self::encode_as(sheet, Some(signex_types::format::BodyStorage::Embedded))
    }

    /// [`Self::save`] refreshing the stored text widths with `measure`; see
    /// [`Self::serialize_with_extents`]. Returns the bytes written, so a
    /// caller fingerprints what it wrote instead of re-reading the file.
    pub fn save_with_extents(
        &mut self,
        measure: impl FnMut(&signex_types::schematic::TextProbe<'_>) -> Option<f64>,
    ) -> Result<Vec<u8>, EngineError> {
        let Some(path) = self.path.clone() else {
            return Err(EngineError::MissingPath);
        };
        let bytes = self.serialize_with_extents(measure)?.into_bytes();
        signex_types::atomic_io::atomic_write_existing_dir(&path, &bytes)
            .map_err(EngineError::SaveFailed)?;
        Ok(bytes)
    }

    pub fn save_as(&mut self, path: &Path) -> Result<(), EngineError> {
        let content = self.serialize()?;
        // HI-6: atomic write — a crash mid-save no longer truncates the
        // destination. The user's prior file stays intact until the
        // rename succeeds.
        signex_types::atomic_io::atomic_write_existing_dir(path, content.as_bytes())
            .map_err(EngineError::SaveFailed)?;
        self.path = Some(path.to_path_buf());
        Ok(())
    }

    /// Refuse before any state moves when the sheet, or the document a
    /// `ReplaceDocument` would install, came from a newer Signex (#1402).
    /// Derived from the document on every call; undo/redo stay open.
    fn refuse_if_read_only(&self, incoming: Option<&SchematicSheet>) -> Result<(), EngineError> {
        if self.document.is_read_only() || incoming.is_some_and(SchematicSheet::is_read_only) {
            return Err(EngineError::ReadOnly);
        }
        Ok(())
    }

    pub fn execute(&mut self, cmd: Command) -> Result<CommandResult, EngineError> {
        // The text mark lasts this one command, refused or not.
        let text_mark = self.text_mark.take();
        let incoming = match &cmd {
            Command::ReplaceDocument { document } => Some(&**document),
            _ => None,
        };
        self.refuse_if_read_only(incoming)?;
        // A sheet its save would refuse is never installed (#3755).
        if let Some(document) = incoming {
            signex_types::format::refuse_repeated_extras_keys(document)
                .map_err(EngineError::RepeatedObjectUuid)?;
        }
        // A refusal touches nothing, so it moves no revision.
        let refusal = self.locked_item_refusal(&cmd);
        if let Some(refusal) = refusal
            .or_else(|| self.id_in_use_refusal(&cmd))
            .or_else(|| self.unstorable_move_refusal(&cmd))
        {
            return Err(refusal);
        }
        self.text_mark = text_mark;
        let mark = self.revision_mark();
        self.bump_revision();
        let before = self.pre_image(&cmd);
        // The bare pin contacts the sheet holds now: an edit that can make a
        // pin end touch a wire dots only the contacts it makes.
        self.taps_before = if makes_pin_contacts(&cmd) {
            let taps = self
                .preset_taps
                .clone()
                .unwrap_or_else(|| std::sync::Arc::new(transform::bare_tap_owners(&self.document)));
            Some(taps)
        } else {
            None
        };
        self.crossed_taps.clear();
        let members_before = self.net_members_before(&cmd);

        let mut result = match cmd {
            Command::ReplaceDocument { .. }
            | Command::UpdateText { .. }
            | Command::UpdateLabelProps { .. }
            | Command::SetSymbolRotation { .. }
            | Command::SetSymbolLocked { .. }
            | Command::SetItemLocked { .. }
            | Command::SetSymbolDnp { .. }
            | Command::SetSymbolFlag { .. }
            | Command::SetWireWidth { .. }
            | Command::SetWireColor { .. }
            | Command::SetBusWidth { .. }
            | Command::SetBusColor { .. }
            | Command::SetSymbolBodyStyle { .. }
            | Command::UpdateSymbolTextSize { .. }
            | Command::UpdateSymbolLibId { .. }
            | Command::UpdateSymbolFootprint { .. }
            | Command::SetSymbolFootprintBinding { .. }
            | Command::SetSymbolField { .. }
            | Command::RemoveSymbolField { .. }
            | Command::SetSymbolFieldText { .. }
            | Command::UpdateSymbolFields { .. }
            | Command::SetTextFontFamily { .. }
            | Command::SetTextStyle { .. }
            | Command::SetSheetTextSize { .. }
            | Command::SetSymbolDesignatorIn { .. }
            | Command::SetSymbolTextProp { .. }
            | Command::RenameSymbolField { .. } => self.exec_edits(before, cmd),
            Command::DeleteSelection { .. }
            | Command::MoveSelection { .. }
            | Command::MoveEach { .. }
            | Command::RotateSelection { .. }
            | Command::MirrorSelection { .. }
            | Command::TransformSelection { .. }
            | Command::PlaceBus { .. }
            | Command::PlaceLabel { .. }
            | Command::PlaceSymbol { .. }
            | Command::RegisterLibSymbol { .. }
            | Command::ReplaceLibSymbol { .. }
            | Command::ChangeComponent { .. }
            | Command::PlaceChildSheet { .. }
            | Command::PlaceSheetPin { .. }
            | Command::PlaceWireSegment { .. }
            | Command::BreakWire { .. }
            | Command::MoveWireEnd { .. }
            | Command::PlaceWireSegmentAsIs { .. }
            | Command::PlaceJunction { .. }
            | Command::PlaceNoConnect { .. }
            | Command::PlaceNoErcDirective { .. }
            | Command::PlaceBusEntry { .. }
            | Command::PlaceTextNote { .. }
            | Command::PlaceSchDrawing { .. } => self.exec_place(before, cmd),
            Command::UpdateSchDrawing { .. }
            | Command::UpdateChildSheetStyle { .. }
            | Command::AnnotateAll { .. }
            | Command::MoveSymbolAbsolute { .. }
            | Command::ReorderObjects { .. }
            | Command::ReconcileChildSheetPins { .. }
            | Command::ApplyLibrarySheetPorts { .. }
            | Command::RenameChildSheetFile { .. }
            | Command::ModifyChildSheet { .. }
            | Command::SetChildSheetInstances { .. }
            | Command::SetPaperSize { .. }
            | Command::SetSheetFrame { .. }
            | Command::SetSheetColor { .. }
            | Command::SetPageOrigin { .. }
            | Command::SetPageFormat { .. }
            | Command::ApplyPageTemplate { .. }
            | Command::SetTitleBlockField { .. }
            | Command::SetSheetVariable { .. }
            | Command::SetDocumentFontFamily { .. }
            | Command::SetNetColors { .. } => self.exec_structure(before, cmd),
            Command::AddNetParameter { .. }
            | Command::UpdateNetParameter { .. }
            | Command::RemoveNetParameter { .. } => self.exec_net_parameters(before, cmd),
            Command::ArrangeDrawings { .. } | Command::SetDrawingPlacement { .. } => {
                self.exec_drawings(before, cmd)
            }
            Command::ResizeChildSheet { .. } | Command::SetChildSheetBounds { .. } => {
                self.exec_resize_child_sheet(before, cmd)
            }
            Command::PlaceDirective { .. }
            | Command::UpdateDirective { .. }
            | Command::SetNoErcRules { .. } => self.exec_directives(before, cmd),
            Command::AutoplaceFields { symbol_ids } => {
                Ok(self.exec_autoplace_fields(before, &symbol_ids))
            }
            Command::PlaceHarnessConnector { .. }
            | Command::UpdateHarnessConnector { .. }
            | Command::PlaceHarnessEntry { .. }
            | Command::PlaceHarnessWire { .. }
            | Command::SetHarnessEntryType { .. } => self.exec_harness(before, cmd),
            Command::CreateUnion { .. }
            | Command::UpdateUnion { .. }
            | Command::SetUnionMembers { .. }
            | Command::BreakUnion { .. } => self.exec_unions(before, cmd),
            Command::SetRunEnd { run, start, to } => self.set_run_end(before, run, start, to),
            Command::UpdateTextNoteProps { note_id, props } => {
                Ok(self.update_text_note_props(before, note_id, *props))
            }
        };
        self.prune_union_members(&mut result);
        self.carry_net_parameters(members_before, &mut result);
        self.text_mark = None;
        self.taps_before = None;
        // A pin end the edit left bare where wires of two nets overlap: no dot
        // merges two nets (2026-11-19), and the user is told which. A drag
        // preview's throwaway engine shows no notice, so it names nothing.
        let crossed = std::mem::take(&mut self.crossed_taps);
        if self.preset_sheet.is_none()
            && result.as_ref().is_ok_and(|done| done.changed)
            && let Some(notice) = transform::crossed_taps_notice(&self.document, &crossed)
        {
            self.notices.push(notice);
        }
        self.note_command_result(&result);
        // A turn refused on its result put the sheet back (#4028).
        if result.as_ref().is_ok_and(|done| !done.changed)
            || matches!(result, Err(EngineError::TransformOutOfRange))
        {
            self.restore_revision(mark);
        }
        result
    }

    /// The sheet as it stood before `cmd`, for the history entry. While
    /// history is suppressed (inside a batch, or `execute_unrecorded`) the
    /// entry is never written, so only a command whose rubber-band guard
    /// reads the pre-image pays for a clone; the rest get an empty
    /// placeholder that nothing reads.
    fn pre_image(&mut self, cmd: &Command) -> SchematicSheet {
        if self.history_suppressed && !cmd.reads_pre_image() {
            return SchematicSheet::default();
        }
        // A preview's move reads the preview's sheet, and records nothing.
        if self.preset_sheet.is_some() && matches!(cmd, Command::MoveEach { .. }) {
            return SchematicSheet::default();
        }
        #[cfg(test)]
        {
            self.pre_image_clones += 1;
        }
        self.document.clone()
    }

    pub fn document(&self) -> &SchematicSheet {
        &self.document
    }

    pub fn path(&self) -> Option<&Path> {
        self.path.as_deref()
    }

    pub fn set_path(&mut self, path: Option<PathBuf>) {
        self.path = path;
    }

    /// Give the sheet a new id of its own (#2172): the repair of a missing or
    /// repeated one, and Save As, which makes a new document. Not an edit: no
    /// history entry and no revision, so it is never dirty by itself and the
    /// next save writes it.
    pub fn reassign_document_id(&mut self, id: uuid::Uuid) {
        self.document.uuid = id;
    }

    /// Unguarded: installs `document` even over a read-only sheet. Test-only by convention.
    pub fn set_document(&mut self, document: SchematicSheet) {
        self.live_edit = None;
        self.field_edit_run = None;
        self.history.forget();
        self.bump_revision();
        self.bump_connectivity_revision();
        self.document = document;
    }
}

/// See [`Engine::revision_mark`].
#[derive(Debug, Clone, Copy)]
pub(crate) struct RevisionMark {
    revision: u64,
    base_revision: u64,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::test_sheet;
    use signex_types::schematic::{
        BusEntry, ChildSheet, FillType, GRID_MM, Label, LabelType, Point, SelectedItem,
        SelectedKind, SheetPin,
    };

    #[test]
    fn every_mutating_entry_point_moves_the_revision() {
        use crate::command::AnnotateMode;
        use signex_types::schematic::AnnotateOrder;
        let mut sheet = test_sheet();
        // Something for annotate to number: an entry point that changes
        // nothing keeps the revision.
        sheet.symbols.push(signex_types::schematic::Symbol {
            uuid: uuid::Uuid::now_v7(),
            lib_id: "Device:R".to_string(),
            reference: "R?".to_string(),
            ..Default::default()
        });
        let mut engine = Engine::new(sheet).unwrap();
        let mut last = engine.revision();
        let mut moved = |engine: &Engine, what: &str| {
            assert_ne!(engine.revision(), last, "{what} must move the revision");
            last = engine.revision();
        };
        engine
            .execute(Command::SetPaperSize {
                paper_size: "A3".into(),
            })
            .unwrap();
        moved(&engine, "execute");
        engine
            .execute_batch([Command::SetPaperSize {
                paper_size: "A2".into(),
            }])
            .unwrap();
        moved(&engine, "execute_batch");
        engine.undo().unwrap();
        moved(&engine, "undo");
        engine.redo().unwrap();
        moved(&engine, "redo");
        let numbered = engine
            .annotate_with_seed(
                AnnotateMode::Incremental,
                &mut Default::default(),
                AnnotateOrder::UpThenAcross,
            )
            .unwrap();
        assert!(numbered, "annotate numbered R?");
        moved(&engine, "annotate");
        engine.set_document(test_sheet());
        moved(&engine, "set_document");
    }

    fn read_only_sheet() -> SchematicSheet {
        let mut sheet = test_sheet();
        sheet.unknown.newer_minor_source = Some("snxsch/1.99".into());
        sheet
    }

    #[test]
    fn read_only_sheet_refuses_every_mutating_entry_point_and_keeps_its_revision() {
        use crate::command::AnnotateMode;
        use signex_types::schematic::AnnotateOrder;
        let mut engine = Engine::new(read_only_sheet()).unwrap();
        let revision = engine.revision();
        let connectivity = engine.connectivity_revision();
        let set_paper = || Command::SetPaperSize {
            paper_size: "A3".into(),
        };
        assert!(matches!(
            engine.execute(set_paper()),
            Err(EngineError::ReadOnly)
        ));
        assert!(matches!(
            engine.execute_unrecorded(set_paper()),
            Err(EngineError::ReadOnly)
        ));
        assert!(matches!(
            engine.execute_batch([set_paper()]),
            Err(EngineError::ReadOnly)
        ));
        assert!(matches!(
            engine.annotate_with_seed(
                AnnotateMode::Incremental,
                &mut Default::default(),
                AnnotateOrder::UpThenAcross,
            ),
            Err(EngineError::ReadOnly)
        ));
        assert_eq!(engine.revision(), revision, "a refusal moves no revision");
        assert_eq!(engine.connectivity_revision(), connectivity);
        assert_eq!(engine.document().paper_size, test_sheet().paper_size);
        assert!(!engine.can_undo(), "a refusal writes no history");
    }

    #[test]
    fn replace_document_cannot_install_a_read_only_sheet() {
        let mut engine = Engine::new(test_sheet()).unwrap();
        let revision = engine.revision();
        let refused = engine.execute(Command::ReplaceDocument {
            document: Box::new(read_only_sheet()),
        });
        assert!(matches!(refused, Err(EngineError::ReadOnly)));
        assert_eq!(engine.revision(), revision);
        assert!(engine.document().unknown.newer_minor_source.is_none());
    }

    #[test]
    fn only_electrical_edits_move_the_connectivity_revision() {
        use signex_types::schematic::Wire;
        let mut sheet = test_sheet();
        let wire = Wire {
            uuid: uuid::Uuid::from_u128(7),
            start: Point::new(0.0, 0.0),
            end: Point::new(10.0, 0.0),
            ..Default::default()
        };
        sheet.wires.push(wire.clone());
        let mut engine = Engine::new(sheet).unwrap();
        let start = engine.connectivity_revision();

        engine
            .execute(Command::SetPaperSize {
                paper_size: "A3".into(),
            })
            .unwrap();
        assert_ne!(engine.revision(), 0);
        assert_eq!(
            engine.connectivity_revision(),
            start,
            "paper size is not electrical"
        );
        engine.undo().unwrap();
        assert_eq!(engine.connectivity_revision(), start, "nor is its undo");

        engine
            .execute(Command::DeleteSelection {
                items: vec![SelectedItem::new(wire.uuid, SelectedKind::Wire)],
            })
            .unwrap();
        let after_delete = engine.connectivity_revision();
        assert_ne!(after_delete, start, "deleting a wire changes connectivity");
        engine.undo().unwrap();
        assert_ne!(
            engine.connectivity_revision(),
            after_delete,
            "undoing it changes connectivity back"
        );
        let before_set = engine.connectivity_revision();
        engine.set_document(test_sheet());
        assert_ne!(engine.connectivity_revision(), before_set);
    }

    #[test]
    fn revisions_are_unique_across_engine_instances() {
        let a = Engine::new(test_sheet()).unwrap();
        let b = Engine::new(test_sheet()).unwrap();
        assert_ne!(a.revision(), b.revision());
    }

    #[test]
    fn collect_exposed_sheet_ports_prefers_hierarchical_over_global() {
        let mut document = test_sheet();
        document.labels.push(Label {
            shape: "output".to_string(),
            justify: signex_types::schematic::HAlign::Left,
            justify_v: signex_types::schematic::VAlign::Bottom,
            ..Label::new("ALERT", Point::new(0.0, 0.0), LabelType::Global)
        });
        document.labels.push(Label {
            shape: "input".to_string(),
            justify: signex_types::schematic::HAlign::Left,
            justify_v: signex_types::schematic::VAlign::Bottom,
            ..Label::new("ALERT", Point::new(1.0, 1.0), LabelType::Hierarchical)
        });

        let engine = Engine::new(document).unwrap();
        let ports = engine.collect_exposed_sheet_ports();

        assert_eq!(ports.len(), 1);
        assert_eq!(ports[0].name, "ALERT");
        assert_eq!(ports[0].direction, "input");
    }

    #[test]
    fn reconcile_child_sheet_pins_adds_new_and_removes_stale_auto_generated() {
        let mut document = test_sheet();
        document.child_sheets.push(ChildSheet {
            uuid: uuid::Uuid::now_v7(),
            name: "Child".to_string(),
            filename: "child.snxsch".to_string(),
            position: Point::new(10.0, 20.0),
            size: (30.0, 30.0),
            stroke_width: 0.12,
            fill: FillType::None,
            stroke_color: None,
            fill_color: None,
            fields_autoplaced: false,
            pins: vec![
                SheetPin {
                    uuid: uuid::Uuid::now_v7(),
                    name: "OLD_AUTO".to_string(),
                    direction: "input".to_string(),
                    position: Point::new(10.0, 22.0),
                    rotation: 0.0,
                    auto_generated: true,
                    user_moved: false,
                    font: Default::default(),
                },
                SheetPin {
                    uuid: uuid::Uuid::now_v7(),
                    name: "MANUAL".to_string(),
                    direction: "input".to_string(),
                    position: Point::new(10.0, 24.0),
                    rotation: 0.0,
                    auto_generated: false,
                    user_moved: false,
                    font: Default::default(),
                },
            ],
            instances: Vec::new(),
            library_sheet: None,
            name_font: Default::default(),
            filename_font: Default::default(),
        });

        let mut engine = Engine::new(document).unwrap();
        let result = engine
            .execute(Command::ReconcileChildSheetPins {
                child_filename: "child.snxsch".to_string(),
                ports: vec![
                    SheetPort {
                        name: "SDA".to_string(),
                        direction: "input".to_string(),
                    },
                    SheetPort {
                        name: "SCL".to_string(),
                        direction: "output".to_string(),
                    },
                ],
                renames: None,
            })
            .unwrap();

        assert!(result.changed);
        let pins = &engine.document().child_sheets[0].pins;
        assert!(
            pins.iter()
                .any(|pin| pin.name == "MANUAL" && !pin.auto_generated)
        );
        assert!(
            pins.iter()
                .any(|pin| pin.name == "SDA" && pin.auto_generated)
        );
        assert!(
            pins.iter()
                .any(|pin| pin.name == "SCL" && pin.auto_generated)
        );
        assert!(!pins.iter().any(|pin| pin.name == "OLD_AUTO"));
    }

    #[test]
    fn reconcile_preserves_position_for_user_moved_pin() {
        let mut document = test_sheet();
        let moved_uuid = uuid::Uuid::now_v7();
        document.child_sheets.push(ChildSheet {
            uuid: uuid::Uuid::now_v7(),
            name: "Child".to_string(),
            filename: "child.snxsch".to_string(),
            position: Point::new(10.0, 20.0),
            size: (30.0, 30.0),
            stroke_width: 0.12,
            fill: FillType::None,
            stroke_color: None,
            fill_color: None,
            fields_autoplaced: false,
            pins: vec![SheetPin {
                uuid: moved_uuid,
                name: "SDA".to_string(),
                direction: "input".to_string(),
                position: Point::new(25.0, 33.0),
                rotation: 90.0,
                auto_generated: true,
                user_moved: true,
                font: Default::default(),
            }],
            instances: Vec::new(),
            library_sheet: None,
            name_font: Default::default(),
            filename_font: Default::default(),
        });

        let mut engine = Engine::new(document).unwrap();
        let _ = engine
            .execute(Command::ReconcileChildSheetPins {
                child_filename: "child.snxsch".to_string(),
                ports: vec![SheetPort {
                    name: "SDA".to_string(),
                    direction: "output".to_string(),
                }],
                renames: None,
            })
            .unwrap();

        let pin = engine.document().child_sheets[0]
            .pins
            .iter()
            .find(|pin| pin.uuid == moved_uuid)
            .unwrap();
        assert_eq!(pin.position, Point::new(25.0, 33.0));
        assert_eq!(pin.rotation, 90.0);
        assert_eq!(pin.direction, "input", "reconcile never rewrites a pin");
    }

    #[test]
    fn moving_sheet_pin_locks_to_nearest_sheet_edge() {
        let mut document = test_sheet();
        let pin_uuid = uuid::Uuid::now_v7();
        let sheet_uuid = uuid::Uuid::now_v7();

        document.child_sheets.push(ChildSheet {
            uuid: sheet_uuid,
            name: "Child".to_string(),
            filename: "child.snxsch".to_string(),
            position: Point::new(10.0, 20.0),
            size: (30.0, 30.0),
            stroke_width: 0.12,
            fill: FillType::None,
            stroke_color: None,
            fill_color: None,
            fields_autoplaced: false,
            pins: vec![SheetPin {
                uuid: pin_uuid,
                name: "SDA".to_string(),
                direction: "input".to_string(),
                position: Point::new(10.0, 25.0),
                rotation: 0.0,
                auto_generated: true,
                user_moved: false,
                font: Default::default(),
            }],
            instances: Vec::new(),
            library_sheet: None,
            name_font: Default::default(),
            filename_font: Default::default(),
        });

        let mut engine = Engine::new(document).unwrap();

        let _ = engine
            .execute(Command::MoveSelection {
                items: vec![SelectedItem::new(pin_uuid, SelectedKind::SheetPin)],
                dx: 35.0,
                dy: -100.0,
                keep_wires: false,
                wiring: signex_types::corner::DragWiringMode::Auto,
            })
            .unwrap();

        let moved = engine.document().child_sheets[0]
            .pins
            .iter()
            .find(|pin| pin.uuid == pin_uuid)
            .unwrap();

        assert_eq!(moved.position.x, 40.0);
        assert_eq!(moved.rotation, 180.0);
        assert_eq!(moved.position.y, 20.0 + GRID_MM);
        assert!(moved.user_moved);
    }

    fn test_sheet_pin(name: &str) -> SheetPin {
        SheetPin {
            uuid: uuid::Uuid::now_v7(),
            name: name.to_string(),
            direction: "input".to_string(),
            position: Point::new(10.0, 22.0),
            rotation: 0.0,
            auto_generated: false,
            user_moved: false,
            font: Default::default(),
        }
    }

    fn test_child_sheet(pins: Vec<SheetPin>) -> ChildSheet {
        ChildSheet {
            uuid: uuid::Uuid::now_v7(),
            name: "Child".to_string(),
            filename: "child.snxsch".to_string(),
            position: Point::new(10.0, 20.0),
            size: (30.0, 30.0),
            stroke_width: 0.12,
            fill: FillType::None,
            stroke_color: None,
            fill_color: None,
            fields_autoplaced: false,
            pins,
            instances: Vec::new(),
            library_sheet: None,
            name_font: Default::default(),
            filename_font: Default::default(),
        }
    }

    #[test]
    fn delete_selection_removes_child_sheet_and_its_pins() {
        let mut document = test_sheet();
        let sheet = test_child_sheet(vec![test_sheet_pin("SDA"), test_sheet_pin("SCL")]);
        let sheet_uuid = sheet.uuid;
        document.child_sheets.push(sheet);

        let mut engine = Engine::new(document).unwrap();
        let result = engine
            .execute(Command::DeleteSelection {
                items: vec![SelectedItem::new(sheet_uuid, SelectedKind::ChildSheet)],
            })
            .unwrap();

        assert!(result.changed);
        assert!(engine.document().child_sheets.is_empty());
    }

    #[test]
    fn delete_selection_removes_only_the_targeted_sheet_pin() {
        let mut document = test_sheet();
        let keep_pin = test_sheet_pin("SDA");
        let keep_uuid = keep_pin.uuid;
        let doomed_pin = test_sheet_pin("SCL");
        let doomed_uuid = doomed_pin.uuid;
        let sheet = test_child_sheet(vec![keep_pin, doomed_pin]);
        let sheet_uuid = sheet.uuid;
        document.child_sheets.push(sheet);

        let mut engine = Engine::new(document).unwrap();
        let result = engine
            .execute(Command::DeleteSelection {
                items: vec![SelectedItem::new(doomed_uuid, SelectedKind::SheetPin)],
            })
            .unwrap();

        assert!(result.changed);
        assert_eq!(engine.document().child_sheets.len(), 1);
        assert_eq!(engine.document().child_sheets[0].uuid, sheet_uuid);
        let pins = &engine.document().child_sheets[0].pins;
        assert_eq!(pins.len(), 1);
        assert_eq!(pins[0].uuid, keep_uuid);
    }

    #[test]
    fn delete_selection_of_child_sheet_and_sheet_pin_are_undoable() {
        let mut document = test_sheet();
        let sheet = test_child_sheet(vec![test_sheet_pin("SDA"), test_sheet_pin("SCL")]);
        let sheet_uuid = sheet.uuid;
        let pin_uuid = sheet.pins[0].uuid;
        document.child_sheets.push(sheet);

        let mut engine = Engine::new(document).unwrap();

        // Deleting the pin lands a history entry that undo() reverts.
        engine
            .execute(Command::DeleteSelection {
                items: vec![SelectedItem::new(pin_uuid, SelectedKind::SheetPin)],
            })
            .unwrap();
        assert_eq!(engine.document().child_sheets[0].pins.len(), 1);
        assert!(engine.can_undo());
        engine.undo().unwrap();
        assert_eq!(engine.document().child_sheets[0].pins.len(), 2);

        // Deleting the sheet itself is likewise undoable.
        engine
            .execute(Command::DeleteSelection {
                items: vec![SelectedItem::new(sheet_uuid, SelectedKind::ChildSheet)],
            })
            .unwrap();
        assert!(engine.document().child_sheets.is_empty());
        engine.undo().unwrap();
        assert_eq!(engine.document().child_sheets.len(), 1);
        assert_eq!(engine.document().child_sheets[0].uuid, sheet_uuid);
        assert_eq!(engine.document().child_sheets[0].pins.len(), 2);
    }

    #[test]
    fn has_selected_items_recognizes_child_sheet_and_pin() {
        // Regression for review finding #3 on PR fixing #341:
        // `contains_selected_item` gates `has_selected_items`, which the
        // app uses to decide whether Delete is even armed
        // (handlers/editing_commands.rs). None of the DeleteSelection
        // tests above route through it — `Command::execute` deletes
        // unconditionally — so a refactor could drop the ChildSheet /
        // SheetPin arms with every other test still green. This asserts
        // the gate itself.
        let mut document = test_sheet();
        let pin = test_sheet_pin("SDA");
        let pin_uuid = pin.uuid;
        let sheet = test_child_sheet(vec![pin]);
        let sheet_uuid = sheet.uuid;
        document.child_sheets.push(sheet);

        let engine = Engine::new(document).unwrap();

        assert!(
            engine.has_selected_items(&[SelectedItem::new(sheet_uuid, SelectedKind::ChildSheet)])
        );
        assert!(engine.has_selected_items(&[SelectedItem::new(pin_uuid, SelectedKind::SheetPin)]));
    }

    #[test]
    fn delete_selection_removes_bus_entry() {
        // Review finding #2: BusEntry was selectable, hit-testable and
        // movable but fell through both `contains_selected_item` and
        // `remove_selected_item`'s `_ => false` — the same silent-no-op
        // bug #341 reports for sheets, just for a different kind.
        let mut document = test_sheet();
        let bus_entry = BusEntry {
            uuid: uuid::Uuid::now_v7(),
            position: Point::new(5.0, 5.0),
            size: (2.54, 2.54),
        };
        let bus_entry_uuid = bus_entry.uuid;
        document.bus_entries.push(bus_entry);

        let mut engine = Engine::new(document).unwrap();
        assert!(
            engine.has_selected_items(&[SelectedItem::new(bus_entry_uuid, SelectedKind::BusEntry)])
        );

        let result = engine
            .execute(Command::DeleteSelection {
                items: vec![SelectedItem::new(bus_entry_uuid, SelectedKind::BusEntry)],
            })
            .unwrap();

        assert!(result.changed);
        assert!(engine.document().bus_entries.is_empty());
    }

    #[test]
    fn partition_cuttable_keeps_child_sheet_and_pin_out_of_cut() {
        // Review finding #1: Cut (copy + delete) must not destroy a kind
        // `collect_selection_clipboard` silently drops. `partition_cuttable`
        // is what `handle_selection_cut_requested` (signex-app) uses to
        // keep the two in sync.
        let symbol_item = SelectedItem::new(uuid::Uuid::now_v7(), SelectedKind::Symbol);
        let sheet_item = SelectedItem::new(uuid::Uuid::now_v7(), SelectedKind::ChildSheet);
        let pin_item = SelectedItem::new(uuid::Uuid::now_v7(), SelectedKind::SheetPin);

        let (cuttable, kept) =
            crate::selection::partition_cuttable(&[symbol_item, sheet_item, pin_item]);

        assert_eq!(cuttable, vec![symbol_item]);
        assert_eq!(kept, vec![sheet_item, pin_item]);
    }

    #[test]
    fn deleting_a_port_backed_sheet_pin_does_not_survive_reconcile() {
        // Review finding #4 (comment correction): documents the actual
        // interaction between SheetPin delete and
        // `reconcile_child_sheet_pins` (sheet.rs; not yet wired into the
        // app — #359). Reconcile derives pins from currently-exposed
        // ports by name, so deleting a pin whose port is still exposed
        // does not stick — the next reconcile recreates it with a fresh
        // uuid.
        let pin = test_sheet_pin("SDA");
        let original_uuid = pin.uuid;
        let sheet = test_child_sheet(vec![pin]);
        let sheet_uuid = sheet.uuid;
        let mut document = test_sheet();
        document.child_sheets.push(sheet);

        let mut engine = Engine::new(document).unwrap();
        engine
            .execute(Command::DeleteSelection {
                items: vec![SelectedItem::new(original_uuid, SelectedKind::SheetPin)],
            })
            .unwrap();
        assert!(engine.document().child_sheets[0].pins.is_empty());

        // "SDA" is still an exposed port (that comes from the child
        // sheet's own hierarchical labels, unrelated to the pin delete),
        // so reconcile regenerates it.
        let mut child = engine.document().child_sheets[0].clone();
        assert_eq!(child.uuid, sheet_uuid);
        let ports = [SheetPort {
            name: "SDA".to_string(),
            direction: "input".to_string(),
        }];
        let changed = crate::sheet::reconcile_child_sheet_pins(
            &mut child,
            &ports,
            &signex_net::SheetPinContacts::default(),
            &mut signex_types::object_id::SequentialIds::default(),
        );

        assert!(changed);
        assert_eq!(child.pins.len(), 1);
        assert_ne!(
            child.pins[0].uuid, original_uuid,
            "delete does not survive reconcile once #359 wires it in"
        );
    }

    #[test]
    fn an_edit_that_changes_nothing_keeps_the_revision() {
        let mut engine = Engine::new(test_sheet()).expect("engine");
        let paper = |size: &str| Command::SetPaperSize {
            paper_size: size.to_string(),
        };
        engine.execute(paper("A3")).expect("set");
        let (revision, base) = (engine.revision(), engine.base_revision());

        assert!(!engine.execute(paper("A3")).expect("no-op").changed);
        assert!(!engine.execute_batch([paper("A3")]).expect("batch").changed);
        assert_eq!(
            (engine.revision(), engine.base_revision()),
            (revision, base),
            "a command or batch that changed nothing is not an edit"
        );

        assert!(engine.execute(paper("A2")).expect("set").changed);
        assert_ne!(engine.revision(), revision);
        assert_eq!(engine.base_revision(), revision);
    }

    #[test]
    fn an_annotate_that_changes_nothing_keeps_every_revision() {
        use crate::command::AnnotateMode;
        use signex_types::schematic::AnnotateOrder;
        let mut sheet = test_sheet();
        sheet.symbols.push(signex_types::schematic::Symbol {
            uuid: uuid::Uuid::now_v7(),
            lib_id: "Device:R".to_string(),
            reference: "R1".to_string(),
            ..Default::default()
        });
        let mut engine = Engine::new(sheet).expect("engine");
        let before = (
            engine.revision(),
            engine.base_revision(),
            engine.connectivity_revision(),
        );
        let numbered = engine
            .annotate_with_seed(
                AnnotateMode::Incremental,
                &mut Default::default(),
                AnnotateOrder::UpThenAcross,
            )
            .expect("annotate");
        assert!(!numbered, "R1 is already numbered");
        assert_eq!(
            (
                engine.revision(),
                engine.base_revision(),
                engine.connectivity_revision()
            ),
            before
        );
    }

    #[test]
    fn undo_and_redo_on_an_empty_stack_keep_the_revision() {
        let mut engine = Engine::new(test_sheet()).expect("engine");
        let revision = engine.revision();
        assert_eq!(engine.undo().expect("undo"), None);
        assert_eq!(engine.redo().expect("redo"), None);
        assert_eq!(engine.revision(), revision);

        engine
            .execute(Command::SetPaperSize {
                paper_size: "A3".to_string(),
            })
            .expect("set");
        let edited = engine.revision();
        engine.undo().expect("undo");
        assert_ne!(engine.revision(), edited, "a real undo still moves it");
    }

    #[test]
    fn set_paper_size_persists_no_ops_and_undoes() {
        let mut engine = Engine::new(test_sheet()).expect("engine");
        assert_eq!(engine.document().paper_size, "A4");

        // Change is applied, patched as PAPER, and recorded in history.
        let result = engine
            .execute(Command::SetPaperSize {
                paper_size: "A3".to_string(),
            })
            .expect("set paper size");
        assert!(result.changed);
        assert_eq!(
            result.patch_pair.expect("patch").document,
            DocumentPatch::PAPER
        );
        assert_eq!(engine.document().paper_size, "A3");

        // Same value again is a no-op (no history garbage).
        let result = engine
            .execute(Command::SetPaperSize {
                paper_size: "A3".to_string(),
            })
            .expect("no-op set");
        assert!(!result.changed);

        // Undo restores the previous format.
        engine.undo().expect("undo");
        assert_eq!(engine.document().paper_size, "A4");
    }

    #[test]
    fn set_sheet_frame_clamps_no_ops_and_undoes() {
        use signex_types::schematic::{MAX_ZONES, SheetFrameSettings};
        let mut engine = Engine::new(test_sheet()).expect("engine");
        let wanted = SheetFrameSettings {
            show_border: false,
            horizontal_zones: u8::MAX,
            ..SheetFrameSettings::default()
        };

        let result = engine
            .execute(Command::SetSheetFrame { settings: wanted })
            .expect("set frame");
        assert!(result.changed);
        assert_eq!(
            result.patch_pair.expect("patch").document,
            DocumentPatch::PAPER
        );
        assert!(!engine.document().frame.show_border);
        assert_eq!(engine.document().frame.horizontal_zones, MAX_ZONES);

        // The same settings again, clamped or not, change nothing.
        let result = engine
            .execute(Command::SetSheetFrame { settings: wanted })
            .expect("no-op set");
        assert!(!result.changed);

        engine.undo().expect("undo");
        assert_eq!(engine.document().frame, SheetFrameSettings::default());
    }

    #[test]
    fn set_title_block_field_persists_no_ops_clears_and_undoes() {
        let mut engine = Engine::new(test_sheet()).expect("engine");
        let set = |engine: &mut Engine, value: &str| {
            engine
                .execute(Command::SetTitleBlockField {
                    key: "drawn_by".to_string(),
                    value: value.to_string(),
                })
                .expect("set title block field")
        };
        let field = |engine: &Engine| engine.document().title_block.get("drawn_by").cloned();

        let result = set(&mut engine, "A. Engineer");
        assert!(result.changed);
        assert_eq!(
            result.patch_pair.expect("patch").document,
            DocumentPatch::PAPER
        );
        assert_eq!(field(&engine).as_deref(), Some("A. Engineer"));

        // Same value again is a no-op, and so is clearing an absent key.
        assert!(!set(&mut engine, "A. Engineer").changed);

        // An empty value removes the key, so the file stays clean.
        assert!(set(&mut engine, "").changed);
        assert_eq!(field(&engine), None);
        assert!(!set(&mut engine, "").changed);

        // Undo walks back through both edits.
        engine.undo().expect("undo");
        assert_eq!(field(&engine).as_deref(), Some("A. Engineer"));
        engine.undo().expect("undo");
        assert_eq!(field(&engine), None);
    }

    fn wire(a: Point, b: Point) -> signex_types::schematic::Wire {
        signex_types::schematic::Wire {
            uuid: uuid::Uuid::now_v7(),
            start: a,
            end: b,
            ..Default::default()
        }
    }

    /// Drawing a stub and then a trunk through the stub's endpoint is the
    /// ordinary way a T gets drawn, and it used to leave no junction dot:
    /// `needed_junction` only ever inspected the *new* wire's own two
    /// endpoints. The netlist treats an undotted T as disconnected (issue
    /// #107), so the connection was silently lost (issue #402).
    #[test]
    fn a_trunk_drawn_through_an_existing_wires_endpoint_gets_a_junction() {
        let mut document = test_sheet();
        document
            .wires
            .push(wire(Point::new(5.0, 0.0), Point::new(5.0, 10.0)));
        let mut engine = Engine::new(document).expect("engine");

        engine
            .execute(Command::PlaceWireSegment {
                wire: wire(Point::new(0.0, 0.0), Point::new(10.0, 0.0)),
            })
            .expect("place trunk");

        let junctions = &engine.document().junctions;
        assert_eq!(junctions.len(), 1, "{junctions:?}");
        assert_eq!(junctions[0].position, Point::new(5.0, 0.0));
    }

    /// The negative twin: a trunk merely *crossing* another wire's interior is
    /// not a connection, so it must not mint a dot.
    #[test]
    fn a_trunk_crossing_another_wires_interior_gets_no_junction() {
        let mut document = test_sheet();
        document
            .wires
            .push(wire(Point::new(5.0, -5.0), Point::new(5.0, 5.0)));
        let mut engine = Engine::new(document).expect("engine");

        engine
            .execute(Command::PlaceWireSegment {
                wire: wire(Point::new(0.0, 0.0), Point::new(10.0, 0.0)),
            })
            .expect("place trunk");

        assert!(
            engine.document().junctions.is_empty(),
            "{:?}",
            engine.document().junctions
        );
    }

    /// Dragging a stub onto a trunk is at least as ordinary as drawing through
    /// one, and it produced the identical defect: `MoveSelection` mutates wire
    /// coordinates but reconciled no junctions, so the drag landed a real
    /// junction-less T the netlist reads as disconnected (issues #107, #402).
    /// Fixing only `PlaceWireSegment` left this sibling caller broken.
    #[test]
    fn dragging_a_stub_onto_a_trunks_interior_gets_a_junction() {
        let mut document = test_sheet();
        document
            .wires
            .push(wire(Point::new(0.0, 0.0), Point::new(10.0, 0.0)));
        let stub = wire(Point::new(5.0, 3.0), Point::new(5.0, 10.0));
        let stub_uuid = stub.uuid;
        document.wires.push(stub);
        let mut engine = Engine::new(document).expect("engine");

        let result = engine
            .execute(Command::MoveSelection {
                items: vec![SelectedItem {
                    kind: SelectedKind::Wire,
                    uuid: stub_uuid,
                }],
                dx: 0.0,
                dy: -3.0,
                keep_wires: false,
                wiring: signex_types::corner::DragWiringMode::Auto,
            })
            .expect("drag stub");

        let junctions = &engine.document().junctions;
        assert_eq!(junctions.len(), 1, "{junctions:?}");
        assert_eq!(junctions[0].position, Point::new(5.0, 0.0));
        assert!(
            result
                .patch_pair
                .expect("changed command carries a patch")
                .document
                .contains(DocumentPatch::JUNCTIONS),
            "a minted dot must be in the patch or the canvas never redraws it"
        );
    }

    /// The negative twin of the drag: sliding a stub so it merely *crosses* the
    /// trunk is not a connection either.
    #[test]
    fn dragging_a_stub_across_a_trunk_gets_no_junction() {
        let mut document = test_sheet();
        document
            .wires
            .push(wire(Point::new(0.0, 0.0), Point::new(10.0, 0.0)));
        let stub = wire(Point::new(5.0, 3.0), Point::new(5.0, 13.0));
        let stub_uuid = stub.uuid;
        document.wires.push(stub);
        let mut engine = Engine::new(document).expect("engine");

        engine
            .execute(Command::MoveSelection {
                items: vec![SelectedItem {
                    kind: SelectedKind::Wire,
                    uuid: stub_uuid,
                }],
                dx: 0.0,
                dy: -8.0,
                keep_wires: false,
                wiring: signex_types::corner::DragWiringMode::Auto,
            })
            .expect("drag stub");

        assert!(
            engine.document().junctions.is_empty(),
            "{:?}",
            engine.document().junctions
        );
    }

    /// A dot the netlist will not honour is worse than no dot: it asserts a
    /// connection the derivation refuses to make, with a reassuring visual.
    ///
    /// The stub's endpoint sits 5 µm off the trunk — inside the 0.01 mm float
    /// tolerance the geometry helpers use, but *not* exactly collinear in the
    /// netlist's 1 µm key space, so `SheetConnectivity` would drop the dot and
    /// leave the two wires on separate nets. Mint nothing rather than lie.
    #[test]
    fn an_endpoint_off_the_trunk_in_key_space_gets_no_lying_junction() {
        let mut document = test_sheet();
        document
            .wires
            .push(wire(Point::new(0.0, 0.0), Point::new(10.0, 0.0)));
        let mut engine = Engine::new(document).expect("engine");

        engine
            .execute(Command::PlaceWireSegment {
                wire: wire(Point::new(5.0, 0.005), Point::new(5.0, 10.0)),
            })
            .expect("place off-grid stub");

        assert!(
            engine.document().junctions.is_empty(),
            "dot minted where the netlist would not honour it: {:?}",
            engine.document().junctions
        );
    }

    /// Issue #422: the old add-only reconcile left a minted dot in place once
    /// the T that justified it lost its stub — the dot then sat electrically
    /// inert on the trunk alone until some unrelated wire was later dragged
    /// to merely cross the same point, at which point the stale dot silently
    /// merged two nets the user never connected. Dragging the stub away must
    /// remove the dot immediately, not wait for a crossing wire to expose it.
    #[test]
    fn dragging_a_minted_stub_off_the_trunk_removes_the_stale_dot() {
        let mut document = test_sheet();
        document
            .wires
            .push(wire(Point::new(0.0, 0.0), Point::new(10.0, 0.0)));
        let stub = wire(Point::new(5.0, 3.0), Point::new(5.0, 10.0));
        let stub_uuid = stub.uuid;
        document.wires.push(stub);
        let mut engine = Engine::new(document).expect("engine");

        // Drag the stub onto the trunk — mints a dot at (5, 0), same as
        // `dragging_a_stub_onto_a_trunks_interior_gets_a_junction` above.
        engine
            .execute(Command::MoveSelection {
                items: vec![SelectedItem {
                    kind: SelectedKind::Wire,
                    uuid: stub_uuid,
                }],
                dx: 0.0,
                dy: -3.0,
                keep_wires: false,
                wiring: signex_types::corner::DragWiringMode::Auto,
            })
            .expect("drag stub onto trunk");
        assert_eq!(engine.document().junctions.len(), 1);
        assert!(engine.document().junctions[0].minted);

        // Drag the same stub away again: the T it justified is gone, so the
        // now-stale dot must be removed rather than left to assert a
        // connection the wires no longer make.
        let result = engine
            .execute(Command::MoveSelection {
                items: vec![SelectedItem {
                    kind: SelectedKind::Wire,
                    uuid: stub_uuid,
                }],
                dx: 0.0,
                dy: 20.0,
                keep_wires: false,
                wiring: signex_types::corner::DragWiringMode::Auto,
            })
            .expect("drag stub away");

        assert!(
            engine.document().junctions.is_empty(),
            "{:?}",
            engine.document().junctions
        );
        assert!(
            result
                .patch_pair
                .expect("changed command carries a patch")
                .document
                .contains(DocumentPatch::JUNCTIONS),
            "a removed dot must be in the patch or the canvas keeps drawing it"
        );
    }

    /// The other half of #422: a user-placed dot is user data. It must never
    /// be swept up by the same removal pass just because it doesn't happen to
    /// sit on a wire meeting.
    #[test]
    fn a_user_placed_junction_survives_reconcile_even_when_unjustified() {
        let mut document = test_sheet();
        document
            .wires
            .push(wire(Point::new(0.0, 0.0), Point::new(10.0, 0.0)));
        let mut engine = Engine::new(document).expect("engine");

        let user_junction_uuid = uuid::Uuid::now_v7();
        engine
            .execute(Command::PlaceJunction {
                junction: signex_types::schematic::Junction {
                    uuid: user_junction_uuid,
                    position: Point::new(50.0, 50.0),
                    ..Default::default()
                },
            })
            .expect("place user junction");

        // Any wire-geometry command runs reconcile. The user's dot sits
        // nowhere near a wire meeting and would fail the mint test outright,
        // but `minted == false` must keep it out of the removal pass.
        let trunk_uuid = engine.document().wires[0].uuid;
        engine
            .execute(Command::MoveSelection {
                items: vec![SelectedItem {
                    kind: SelectedKind::Wire,
                    uuid: trunk_uuid,
                }],
                dx: 1.0,
                dy: 1.0,
                keep_wires: false,
                wiring: signex_types::corner::DragWiringMode::Auto,
            })
            .expect("move trunk");

        assert!(
            engine
                .document()
                .junctions
                .iter()
                .any(|j| j.uuid == user_junction_uuid),
            "user-placed dot must never be auto-removed"
        );
    }

    /// Issue #422's root-cause gap: the stale-dot removal pass ran only via
    /// `reconciled_patch()` for move/rotate/mirror. `DeleteSelection` and
    /// `PlaceWireSegment` never reconciled, so a dot minted for a genuine T
    /// could outlive the wire that justified it, then get silently
    /// "reactivated" by an unrelated wire merely crossing the same point —
    /// merging two nets the user never connected (a FAB short).
    #[test]
    fn deleting_a_stub_removes_the_stale_dot_so_a_later_crossing_wire_cannot_merge_nets() {
        let mut engine = Engine::new(test_sheet()).expect("engine");

        engine
            .execute(Command::PlaceWireSegment {
                wire: wire(Point::new(0.0, 0.0), Point::new(10.0, 0.0)),
            })
            .expect("place trunk");

        let stub = wire(Point::new(5.0, 0.0), Point::new(5.0, 10.0));
        let stub_uuid = stub.uuid;
        engine
            .execute(Command::PlaceWireSegment { wire: stub })
            .expect("place stub");
        assert_eq!(
            engine.document().junctions.len(),
            1,
            "{:?}",
            engine.document().junctions
        );
        assert_eq!(
            engine.document().junctions[0].position,
            Point::new(5.0, 0.0)
        );

        engine
            .execute(Command::DeleteSelection {
                items: vec![SelectedItem::new(stub_uuid, SelectedKind::Wire)],
            })
            .expect("delete stub");
        assert!(
            engine.document().junctions.is_empty(),
            "delete must reconcile the now-orphaned dot: {:?}",
            engine.document().junctions
        );

        engine
            .execute(Command::PlaceWireSegment {
                wire: wire(Point::new(5.0, -5.0), Point::new(5.0, 5.0)),
            })
            .expect("place crossing wire");

        assert!(
            engine.document().junctions.is_empty(),
            "a wire merely crossing the old dot's location must not silently \
             merge the trunk and crossing-wire nets: {:?}",
            engine.document().junctions
        );
    }

    #[test]
    fn delete_child_sheet_and_undo() {
        let mut document = test_sheet();
        let child_sheet_uuid = uuid::Uuid::now_v7();
        document.child_sheets.push(ChildSheet {
            uuid: child_sheet_uuid,
            name: "ChildSheet".to_string(),
            filename: "child.snxsch".to_string(),
            position: Point::new(10.0, 20.0),
            size: (30.0, 30.0),
            stroke_width: 0.12,
            fill: FillType::None,
            stroke_color: None,
            fill_color: None,
            fields_autoplaced: false,
            pins: Vec::new(),
            instances: Vec::new(),
            library_sheet: None,
            name_font: Default::default(),
            filename_font: Default::default(),
        });

        let mut engine = Engine::new(document).unwrap();
        assert_eq!(engine.document().child_sheets.len(), 1);
        assert_eq!(engine.document().child_sheets[0].uuid, child_sheet_uuid);

        // Delete the child sheet
        let result = engine.execute(Command::DeleteSelection {
            items: vec![SelectedItem::new(
                child_sheet_uuid,
                SelectedKind::ChildSheet,
            )],
        });
        assert!(result.unwrap().changed);
        assert_eq!(engine.document().child_sheets.len(), 0);

        // Undo the deletion
        engine.undo().expect("undo");
        assert_eq!(engine.document().child_sheets.len(), 1);
        assert_eq!(engine.document().child_sheets[0].uuid, child_sheet_uuid);
        // Ensure the restored sheet matches the original
        assert_eq!(engine.document().child_sheets[0].name, "ChildSheet");
        assert_eq!(engine.document().child_sheets[0].filename, "child.snxsch");
    }

    #[test]
    fn delete_sheet_pin_and_undo() {
        let mut document = test_sheet();
        let child_sheet_uuid = uuid::Uuid::now_v7();
        let pin_uuid = uuid::Uuid::now_v7();
        document.child_sheets.push(ChildSheet {
            uuid: child_sheet_uuid,
            name: "ChildSheet".to_string(),
            filename: "child.snxsch".to_string(),
            position: Point::new(10.0, 20.0),
            size: (30.0, 30.0),
            stroke_width: 0.12,
            fill: FillType::None,
            stroke_color: None,
            fill_color: None,
            fields_autoplaced: false,
            pins: vec![SheetPin {
                uuid: pin_uuid,
                name: "Pin1".to_string(),
                direction: "input".to_string(),
                position: Point::new(15.0, 25.0),
                rotation: 0.0,
                auto_generated: false,
                user_moved: false,
                font: Default::default(),
            }],
            instances: Vec::new(),
            library_sheet: None,
            name_font: Default::default(),
            filename_font: Default::default(),
        });

        let mut engine = Engine::new(document).unwrap();
        assert_eq!(engine.document().child_sheets.len(), 1);
        assert_eq!(engine.document().child_sheets[0].pins.len(), 1);
        assert_eq!(engine.document().child_sheets[0].pins[0].uuid, pin_uuid);

        // Delete the sheet pin
        let result = engine.execute(Command::DeleteSelection {
            items: vec![SelectedItem::new(pin_uuid, SelectedKind::SheetPin)],
        });
        assert!(result.unwrap().changed);
        assert_eq!(engine.document().child_sheets.len(), 1);
        assert_eq!(engine.document().child_sheets[0].pins.len(), 0);

        // Undo the deletion
        engine.undo().expect("undo");
        assert_eq!(engine.document().child_sheets.len(), 1);
        assert_eq!(engine.document().child_sheets[0].pins.len(), 1);
        assert_eq!(engine.document().child_sheets[0].pins[0].uuid, pin_uuid);
        // Ensure the restored pin matches the original
        assert_eq!(engine.document().child_sheets[0].pins[0].name, "Pin1");
        assert_eq!(engine.document().child_sheets[0].pins[0].direction, "input");
        assert_eq!(
            engine.document().child_sheets[0].pins[0].position,
            Point::new(15.0, 25.0)
        );
    }

    fn new_child_sheet(filename: &str, name: &str) -> ChildSheet {
        ChildSheet {
            uuid: uuid::Uuid::now_v7(),
            name: name.to_string(),
            filename: filename.to_string(),
            position: Point::new(10.0, 20.0),
            size: (30.0, 20.0),
            stroke_width: 0.12,
            fill: FillType::None,
            stroke_color: None,
            fill_color: None,
            fields_autoplaced: false,
            pins: vec![SheetPin {
                uuid: uuid::Uuid::now_v7(),
                name: "SDA".to_string(),
                direction: "input".to_string(),
                position: Point::new(10.0, 25.0),
                rotation: 0.0,
                auto_generated: false,
                user_moved: false,
                font: Default::default(),
            }],
            instances: Vec::new(),
            library_sheet: None,
            name_font: Default::default(),
            filename_font: Default::default(),
        }
    }

    #[test]
    fn place_child_sheet_appends_marks_child_sheets_and_round_trips_undo_redo() {
        let mut engine = Engine::new(test_sheet()).unwrap();
        let sheet = new_child_sheet("child.snxsch", "Child");
        let uuid = sheet.uuid;

        let result = engine
            .execute(Command::PlaceChildSheet { child_sheet: sheet })
            .unwrap();

        assert!(result.changed);
        assert!(
            result
                .patch_pair
                .expect("patch")
                .document
                .contains(DocumentPatch::CHILD_SHEETS)
        );
        let placed = &engine.document().child_sheets;
        assert_eq!(placed.len(), 1);
        assert_eq!(placed[0].uuid, uuid);
        assert_eq!(placed[0].filename, "child.snxsch");
        assert_eq!(placed[0].pins.len(), 1);
        assert_eq!(placed[0].pins[0].name, "SDA");

        engine.undo().unwrap();
        assert!(engine.document().child_sheets.is_empty());
        engine.redo().unwrap();
        assert_eq!(engine.document().child_sheets.len(), 1);
        assert_eq!(engine.document().child_sheets[0].uuid, uuid);
    }

    #[test]
    fn place_child_sheet_rejects_blank_filename_without_mutating() {
        let mut engine = Engine::new(test_sheet()).unwrap();
        for filename in ["", "   "] {
            let err = engine
                .execute(Command::PlaceChildSheet {
                    child_sheet: new_child_sheet(filename, "Child"),
                })
                .unwrap_err();
            assert!(matches!(err, EngineError::EmptyChildSheetFilename));
        }
        assert!(engine.document().child_sheets.is_empty());
        // Nothing was recorded, so there is nothing to undo.
        assert!(engine.undo().unwrap().is_none());
    }

    #[test]
    fn place_child_sheet_allows_an_empty_name() {
        let mut engine = Engine::new(test_sheet()).unwrap();
        engine
            .execute(Command::PlaceChildSheet {
                child_sheet: new_child_sheet("child.snxsch", ""),
            })
            .unwrap();
        assert_eq!(engine.document().child_sheets.len(), 1);
    }
}
