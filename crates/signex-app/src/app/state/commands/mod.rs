//! The commands that moved into the core. A handler plans: it reads the core
//! and answers what to run on one document, or why not. The router runs each
//! kind of plan through that kind's one commit (`command/core_route.rs`;
//! ADR-0006 command inventory, question 14).
//!
//! Missing on purpose: a plan for effects, and the project edits no plan
//! below holds. The area that needs one first adds it.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use serde_json::Value;
use signex_engine::Command;
use signex_i18n_ids::{Translatable, ids};
use signex_library::{Symbol, SymbolGraphic};
use signex_types::image_asset::PickedImage;
use signex_types::project::ProjectRules;
use uuid::Uuid;

use super::{DocumentState, ProjectId};
use crate::app::SymbolDraft;
use crate::app::core::block_diagram_edit::DiagramEdit;
use crate::app::core::call_context::CallContext;
use crate::app::core::event::Notice;
use crate::app::core::operand_value::{OperandValue, OperandValues};
use crate::app::document_ids::DocumentEntry;
use crate::app::pad_align::AlignOp;
use crate::app::project_sheets::ChildReferenceRefusal;

mod added_objects;
mod align;
pub(crate) mod arrange;
mod auto_place;
pub(crate) mod autoplace_fields;
pub(crate) mod block_diagram;
pub(crate) mod board;
pub(crate) mod board_areas;
mod board_component;
pub(crate) mod board_dimensions;
pub(crate) mod board_free;
pub(crate) mod board_graphics;
pub(crate) mod board_items;
pub(crate) mod board_layer_colors;
pub(crate) mod board_layers;
mod board_layout_plan;
mod board_operands;
pub(crate) mod board_origin;
mod board_outline;
pub(crate) mod board_panel;
pub(crate) mod board_part_swap;
mod board_pours;
pub(crate) mod board_rooms;
pub(crate) mod board_route;
mod board_rules;
mod board_strings;
pub(crate) mod board_then_check;
mod board_tools;
pub(crate) mod board_waivers;
pub(crate) mod bus_entries;
pub(crate) mod checklist;
pub(crate) mod curves;
pub(crate) mod dimensions;
pub(crate) mod directives;
pub(crate) mod drawing;
pub(crate) mod drc_rules;
mod dxf_import;
mod edit_sheet;
pub(crate) mod file_blocks;
mod footprint_moves;
mod footprint_pads;
mod footprint_sketch;
pub(crate) mod footprints;
mod free_texts;
pub(crate) mod graphics_import;
mod handler;
pub(crate) mod harness;
pub(crate) mod hierarchy;
pub(crate) mod image_files;
pub(crate) mod images;
pub(crate) mod job_edits;
pub(crate) mod job_form;
mod job_gerber;
mod job_profiles;
pub(crate) mod jobs;
pub(crate) mod known_names;
pub(crate) mod layout_rules;
pub(crate) mod length_groups;
mod length_tuning;
mod mechanical_pairs;
pub(crate) mod modules;
mod net_class;
pub(crate) mod net_classes;
pub(crate) mod net_colors;
mod note_source;
pub(crate) mod object_texts;
mod pad_shapes;
pub(crate) mod pair_width;
pub(crate) mod part_members;
pub(crate) mod part_texts;
pub(crate) mod pin_junctions;
pub(crate) mod pin_sync;
pub(crate) mod place_room;
pub(crate) mod placed_moves;
pub(crate) mod placements;
mod pour_slice;
mod preview;
mod project_board_limit;
pub(crate) mod project_data;
pub(crate) mod project_lists;
pub(crate) mod project_requirements;
pub(crate) mod project_version_control;
pub(crate) mod properties;
pub(crate) mod reannotate;
pub(crate) mod rename_nets;
pub(crate) mod replace_text;
mod reuse_blocks;
pub(crate) mod room_answer;
pub(crate) mod rooms_from_sheets;
pub(crate) mod rule_presets;
pub(crate) mod rule_sets;
mod run_shown;
pub(crate) mod selection;
mod sheet_answer;
pub(crate) mod sheet_drawings;
pub(crate) mod sheet_entries;
mod sheet_swap;
pub(crate) mod sheet_symbols;
mod sheet_sync;
pub(crate) mod sheet_table;
pub(crate) mod sheet_targets;
mod sheet_text_fonts;
pub(crate) mod sheet_variables;
pub(crate) mod split_wire;
mod string_face;
mod symbol_draw;
mod symbol_pins;
mod timing_diagrams;
mod timing_lanes;
mod transform;
pub(crate) mod variant_edits;
pub(crate) mod wires;

pub(crate) use board::{BoardAnswer, BoardPlan};
pub(crate) use board_part_swap::PartSwapPlan;
pub(crate) use board_then_check::BoardThenCheckPlan;
pub(crate) use checklist::ChecklistPlan;
pub(crate) use drc_rules::{DrcRulesPlan, RuleRefusal, RulesAnswer};
pub(crate) use dxf_import::DxfImportPlan;
pub(crate) use footprint_pads::{pad_centres, pads_answer};
pub(crate) use footprint_sketch::{Dragged, SketchMovePlan};
#[cfg(test)]
pub(crate) use handler::planned_in_test;
pub(crate) use handler::{CoreHandler, PlanFn, core_commands};
pub(crate) use image_files::RelinkPlan;
pub(crate) use jobs::JobPlan;
pub(crate) use net_class::ClassPickPlan;
pub(crate) use net_classes::NetClassPlan;
use object_texts::DesignatorRefusal;
pub(crate) use project_data::{ProjectAnswer, ProjectEdit};
pub(crate) use reuse_blocks::{BlockNotPlaced, ReuseBlockPlan};
pub(crate) use run_shown::RunShown;
pub(crate) use sheet_answer::{ReadObject, ReadSheet, SheetAnswer};
pub(crate) use sheet_sync::ChildPortsPlan;
pub(crate) use variant_edits::VariantRefusal;

/// The call a handler plans for. Its target is the document the `document`
/// operand names, of any kind, or why it names none: each command refuses in
/// its own words.
pub(crate) type CommandCall = CallContext<Result<DocumentEntry, String>>;

/// What a handler wants run, by the kind of document it changes.
#[derive(Debug)]
pub(crate) enum CommandPlan {
    Sheet(SheetPlan),
    /// A sheet edit whose run, refused, is said as [`PlanRefusal::SaidAs`].
    SheetSaidAs {
        plan: SheetPlan,
        refused_as: Translatable,
    },
    /// The ports of a child sheet, which the call does not name.
    ChildPorts(ChildPortsPlan),
    /// A rich note's text. Once it has run, the editor open on `note` closes.
    NoteSource {
        plan: SheetPlan,
        note: Uuid,
    },
    /// A sheet edit that places an image, whose file is copied into the
    /// project when a sheet that names it is saved.
    SheetWithImage {
        plan: SheetPlan,
        picked: Arc<PickedImage>,
    },
    /// Images pointed at another file, over the sheets of a project.
    RelinkImages(RelinkPlan),
    /// The edit preview of this sheet taken away: no edit of the sheet.
    ClearPreview(PathBuf),
    Board(BoardPlan),
    /// A board edit whose answer waits for a DRC check of its copper.
    BoardThenCheck(BoardThenCheckPlan),
    /// Pins or gates swapped on a board and on the sheet of their part, as
    /// one step.
    PartSwap(PartSwapPlan),
    /// A design reuse block placed on a board.
    ReuseBlock(ReuseBlockPlan),
    /// A DXF file to read, then to import onto a board.
    ImportDxf(DxfImportPlan),
    Project(ProjectPlan),
    LayoutRules(LayoutRulesPlan),
    Diagram(DiagramPlan),
    /// A project's class table and a sheet's timeline, as one step.
    ClassPick(ClassPickPlan),
    /// The net-class table of a board's project.
    NetClasses(NetClassPlan),
    /// The DRC rules of a project.
    DrcRules(DrcRulesPlan),
    /// An open symbol file, edited in its draft.
    Symbol(SymbolPlan),
    /// An open footprint, edited in its draft.
    Footprint(FootprintPlan),
    /// A drag tick on an open footprint's sketch, whose solve is owed.
    SketchMove(SketchMovePlan),
    /// An Export Job, edited in its draft or in its file.
    Job(JobPlan),
    /// A command on a project's design checklist that is not an edit alone.
    Checklist(ChecklistPlan),
}

/// Engine commands for one sheet, run as one undo step.
#[derive(Debug)]
pub(crate) struct SheetPlan {
    pub(crate) sheet: PathBuf,
    /// None when the edit would change nothing.
    pub(crate) commands: Vec<Command>,
    pub(crate) answer: SheetAnswer,
    pub(crate) shown: RunShown,
    pub(crate) asked: AskedAs,
    /// Said once the run has landed; not when it changed nothing.
    pub(crate) notices: Vec<Notice>,
}

/// How a sheet is asked whether it takes the edit, when several things bar it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum AskedAs {
    /// Read-only first, then the lease, then the channel view.
    Operands,
    /// The channel view first, then the lease, then read-only, as a click
    /// and a Properties row ask.
    Click,
}

/// An edit of a project file, one step of its history.
#[derive(Debug)]
pub(crate) struct ProjectPlan {
    pub(crate) project: ProjectId,
    /// `None` when the edit would change nothing, or on a dry run.
    pub(crate) edit: Option<ProjectEdit>,
    pub(crate) answer: ProjectAnswer,
}

/// An edit of the layout rules in a project's rule set, one step of its rule
/// history.
#[derive(Debug)]
pub(crate) struct LayoutRulesPlan {
    pub(crate) project: ProjectId,
    /// The whole rule set to store. `None` when the edit would change
    /// nothing, or on a dry run.
    pub(crate) rules: Option<Box<ProjectRules>>,
    pub(crate) answer: Value,
}

/// An edit of a block diagram. The run answers what it changed.
#[derive(Debug)]
pub(crate) struct DiagramPlan {
    pub(crate) diagram: PathBuf,
    pub(crate) edit: Box<DiagramEdit>,
}

/// An edit of an open symbol file, one undo step of it.
#[derive(Debug)]
pub(crate) struct SymbolPlan {
    pub(crate) symbol: PathBuf,
    pub(crate) edit: SymbolEdit,
    pub(crate) answer: Value,
}

#[derive(Debug)]
pub(crate) enum SymbolEdit {
    /// A new graphic of the active symbol.
    Graphic(Box<SymbolGraphic>),
    /// `None` when the edit would change nothing, or on a dry run.
    Pins(Option<Box<PinsEdit>>),
}

/// One symbol of a file with its pins edited.
#[derive(Debug)]
pub(crate) struct PinsEdit {
    /// The symbol's place in the file.
    pub(crate) index: usize,
    pub(crate) symbol: Symbol,
    /// The pins were pasted, so no pin index holds any more.
    pub(crate) pasted: bool,
    /// The removed pins, by their index before the edit.
    pub(crate) removed: BTreeSet<usize>,
}

/// An edit of pads of an open footprint, one undo step of it. The run
/// answers where the pads are after it.
#[derive(Debug)]
pub(crate) struct FootprintPlan {
    pub(crate) footprint: PathBuf,
    /// The pads by index, in the order the caller named them.
    pub(crate) pads: Vec<usize>,
    pub(crate) edit: FootprintEdit,
}

#[derive(Debug)]
pub(crate) enum FootprintEdit {
    /// By this offset in mm.
    Move { dx: f64, dy: f64 },
    Align {
        horizontal: Option<AlignOp>,
        vertical: Option<AlignOp>,
        /// The axes asked for that the pads are too few for.
        skipped: Vec<&'static str>,
    },
}

/// Why a handler plans nothing.
#[derive(Debug)]
pub(crate) enum PlanRefusal {
    /// English without a catalog id yet (#2644).
    Text(String),
    Named(Translatable),
    /// Said as `refused_as` with the reason as its `$why`, in Messages too
    /// unless a view runs the command: that one says it itself.
    SaidAs {
        refused_as: Translatable,
        reason: Box<PlanRefusal>,
    },
    /// Answered as `reason` alone, and said in Messages as `warned_as` with
    /// the reason as its `$why`, unless a view runs the command: that one
    /// says it itself.
    Warned {
        warned_as: Translatable,
        reason: String,
    },
    /// A design reuse block is not placed.
    ReuseBlock(BlockNotPlaced),
    /// Said only when `sheet` takes an edit; else what bars it is said.
    OnSheet {
        sheet: PathBuf,
        reason: Box<PlanRefusal>,
    },
    /// Said only when the symbol file or footprint at `path` takes an edit;
    /// else what bars it is said.
    OnEditor {
        path: PathBuf,
        reason: Box<PlanRefusal>,
    },
    /// Said only when the file of `project` is not held; else who holds it is
    /// said.
    OnProject {
        project: ProjectId,
        reason: Box<PlanRefusal>,
    },
    /// The block diagram named is not open. The router reads it first where
    /// it can, and the command is planned again.
    DiagramNotOpen(Translatable),
    /// A sheet symbol's file is refused. The router says `refusal` in
    /// Messages and answers `reason`.
    ChildReference {
        refusal: ChildReferenceRefusal,
        reason: String,
    },
    /// A part's designator is not written. The router says in Messages when
    /// the placement is not known.
    Designator(DesignatorRefusal),
    /// An edit of the DRC rules is refused; the Rules tab says it as the
    /// router does.
    Rules(RuleRefusal),
    /// An edit of a variant's parts is refused over the sheets they are on.
    Variants(VariantRefusal),
}

impl From<String> for PlanRefusal {
    fn from(reason: String) -> Self {
        Self::Text(reason)
    }
}

/// The commands of the core, by id. Out of here they come as
/// [`core_commands`], which plans none without a right.
/// `scripts/check_sheet_change_seam.sh` reads the handlers' names here.
const CORE_COMMANDS: &[(&str, PlanFn)] = &[
    ("align_bottom", DocumentState::plan_align_bottom),
    (
        "align_horizontal_centers",
        DocumentState::plan_align_horizontal_centers,
    ),
    ("align_left", DocumentState::plan_align_left),
    ("align_right", DocumentState::plan_align_right),
    ("align_to_grid", DocumentState::plan_align_to_grid),
    ("align_top", DocumentState::plan_align_top),
    (
        "align_vertical_centers",
        DocumentState::plan_align_vertical_centers,
    ),
    (
        "distribute_horizontally",
        DocumentState::plan_distribute_horizontally,
    ),
    (
        "distribute_vertically",
        DocumentState::plan_distribute_vertically,
    ),
    ("arrange_in_room", DocumentState::plan_arrange_in_room),
    ("auto_place", DocumentState::plan_auto_place),
    ("bind_timing_lane", DocumentState::plan_bind_timing_lane),
    ("block_remove", DocumentState::plan_block_remove),
    (
        "bring_drawings_forward",
        DocumentState::plan_bring_drawings_forward,
    ),
    (
        "bring_drawings_to_front",
        DocumentState::plan_bring_drawings_to_front,
    ),
    ("bring_to_front", DocumentState::plan_bring_to_front),
    ("move_to_front", DocumentState::plan_bring_to_front),
    ("send_to_back", DocumentState::plan_send_to_back),
    // One turn under two ids each; the catalog keeps both.
    ("rotate_clockwise", DocumentState::plan_rotate_clockwise),
    ("rotate_selection_cw", DocumentState::plan_rotate_clockwise),
    (
        "rotate_counterclockwise",
        DocumentState::plan_rotate_counterclockwise,
    ),
    (
        "rotate_selection",
        DocumentState::plan_rotate_counterclockwise,
    ),
    ("mirror_x", DocumentState::plan_mirror_x),
    ("flip_selected_x", DocumentState::plan_mirror_x),
    ("mirror_y", DocumentState::plan_mirror_y),
    ("flip_selected_y", DocumentState::plan_mirror_y),
    ("flip_selection", DocumentState::plan_flip_selection),
    ("delete_module", DocumentState::plan_delete_module),
    ("delete_selection", DocumentState::plan_delete_selection),
    ("edit_no_erc_rules", DocumentState::plan_edit_no_erc_rules),
    (
        "send_drawings_backward",
        DocumentState::plan_send_drawings_backward,
    ),
    (
        "send_drawings_to_back",
        DocumentState::plan_send_drawings_to_back,
    ),
    ("set_image", DocumentState::plan_set_image),
    ("set_net_tie", DocumentState::plan_set_net_tie),
    (
        "set_object_position",
        DocumentState::plan_set_object_position,
    ),
    (
        "set_object_rotation",
        DocumentState::plan_set_object_rotation,
    ),
    ("set_object_text", DocumentState::plan_set_object_text),
    (
        "apply_rich_note_edit",
        DocumentState::plan_apply_rich_note_edit,
    ),
    ("set_part_text", DocumentState::plan_set_part_text),
    ("set_sheet_variable", DocumentState::plan_set_sheet_variable),
    (
        "set_symbol_parameter",
        DocumentState::plan_set_symbol_parameter,
    ),
    (
        "set_sheet_symbol_size",
        DocumentState::plan_set_sheet_symbol_size,
    ),
    (
        "set_text_note_format",
        DocumentState::plan_set_text_note_format,
    ),
    (
        "set_text_note_frame",
        DocumentState::plan_set_text_note_frame,
    ),
    ("set_text_note_size", DocumentState::plan_set_text_note_size),
    ("lock_board_items", DocumentState::plan_lock_board_items),
    ("remove_board_panel", DocumentState::plan_remove_board_panel),
    ("set_board_outline", DocumentState::plan_set_board_outline),
    ("set_board_panel", DocumentState::plan_set_board_panel),
    ("set_board_room", DocumentState::plan_set_board_room),
    (
        "set_footprint_position",
        DocumentState::plan_set_footprint_position,
    ),
    (
        "set_footprint_rotation",
        DocumentState::plan_set_footprint_rotation,
    ),
    ("set_footprint_side", DocumentState::plan_set_footprint_side),
    ("set_footprint_text", DocumentState::plan_set_footprint_text),
    ("set_layer_sizes", DocumentState::plan_set_layer_sizes),
    ("set_layer_stack", DocumentState::plan_set_layer_stack),
    ("set_pad_shape", DocumentState::plan_set_pad_shape),
    ("set_pad_teardrop", DocumentState::plan_set_pad_teardrop),
    (
        "set_pad_thermal_relief",
        DocumentState::plan_set_pad_thermal_relief,
    ),
    (
        "set_pour_thermal_relief",
        DocumentState::plan_set_pour_thermal_relief,
    ),
    ("set_teardrop_rule", DocumentState::plan_set_teardrop_rule),
    ("set_via_span", DocumentState::plan_set_via_span),
    ("unlock_board_items", DocumentState::plan_unlock_board_items),
    ("autoplace_fields", DocumentState::plan_autoplace_fields),
    (
        "clear_all_net_colors",
        DocumentState::plan_clear_all_net_colors,
    ),
    ("color_net", DocumentState::plan_color_net),
    ("draw_bus", DocumentState::plan_place_bus),
    ("draw_ellipse", DocumentState::plan_draw_ellipse),
    (
        "draw_elliptical_arc",
        DocumentState::plan_draw_elliptical_arc,
    ),
    ("draw_graphic_line", DocumentState::plan_draw_line),
    ("draw_line", DocumentState::plan_draw_line),
    ("draw_rectangle", DocumentState::plan_draw_rectangle),
    (
        "draw_round_rectangle",
        DocumentState::plan_draw_round_rectangle,
    ),
    ("draw_wire", DocumentState::plan_place_wire),
    ("edit_blanket", DocumentState::plan_edit_blanket),
    ("panelize_board", DocumentState::plan_panelize_board),
    (
        "place_aligned_dimension",
        DocumentState::plan_place_aligned_dimension,
    ),
    ("place_blanket", DocumentState::plan_place_blanket),
    (
        "place_board_diff_pair",
        DocumentState::plan_place_board_diff_pair,
    ),
    (
        "place_board_multi_route",
        DocumentState::plan_place_board_multi_route,
    ),
    (
        "place_board_quick_route",
        DocumentState::plan_place_board_quick_route,
    ),
    ("place_board_room", DocumentState::plan_place_board_room),
    ("place_board_route", DocumentState::plan_place_board_route),
    ("place_board_track", DocumentState::plan_place_board_track),
    ("place_board_via", DocumentState::plan_place_board_via),
    ("place_bus", DocumentState::plan_place_bus),
    ("place_compile_mask", DocumentState::plan_place_compile_mask),
    ("place_diff_pair", DocumentState::plan_place_diff_pair),
    ("place_global_label", DocumentState::plan_place_global_label),
    (
        "place_hierarchical_label",
        DocumentState::plan_place_hierarchical_label,
    ),
    ("place_junction", DocumentState::plan_place_junction),
    (
        "place_linear_dimension",
        DocumentState::plan_place_linear_dimension,
    ),
    ("place_local_net_label", DocumentState::plan_place_net_label),
    ("place_net_label", DocumentState::plan_place_net_label),
    ("place_no_connect", DocumentState::plan_place_no_connect),
    ("place_no_erc", DocumentState::plan_place_no_erc),
    (
        "place_parameter_set",
        DocumentState::plan_place_parameter_set,
    ),
    ("place_power_symbol", DocumentState::plan_place_power_symbol),
    ("place_sheet_entry", DocumentState::plan_place_sheet_entry),
    ("place_sheet_symbol", DocumentState::plan_place_sheet_symbol),
    (
        "create_sheet_symbol_from_sheet",
        DocumentState::plan_create_sheet_symbol_from_sheet,
    ),
    ("sync_sheet_entries", DocumentState::plan_sync_sheet_entries),
    ("import_graphics", DocumentState::plan_import_graphics),
    ("place_design_block", DocumentState::plan_place_design_block),
    ("place_graphic", DocumentState::plan_place_graphic),
    ("place_snippet", DocumentState::plan_place_snippet),
    ("relink_image", DocumentState::plan_relink_image),
    ("place_text", DocumentState::plan_place_text),
    ("place_text_string", DocumentState::plan_place_text),
    ("place_wire", DocumentState::plan_place_wire),
    (
        "repair_pin_junctions",
        DocumentState::plan_repair_pin_junctions,
    ),
    ("add_board_arc", DocumentState::plan_add_board_arc),
    (
        "add_board_dimension",
        DocumentState::plan_add_board_dimension,
    ),
    ("add_board_pad", DocumentState::plan_add_board_pad),
    ("add_board_string", DocumentState::plan_add_board_string),
    ("move_board_origin", DocumentState::plan_move_board_origin),
    ("reset_board_origin", DocumentState::plan_reset_board_origin),
    ("reset_layer_colors", DocumentState::plan_reset_layer_colors),
    ("set_layer_color", DocumentState::plan_set_layer_color),
    ("slice_board_pours", DocumentState::plan_slice_board_pours),
    ("sync_sheet_pins", DocumentState::plan_sync_sheet_pins),
    (
        "place_board_polygon_pour",
        DocumentState::plan_place_board_polygon_pour,
    ),
    (
        "place_board_pour_cutout",
        DocumentState::plan_place_board_pour_cutout,
    ),
    (
        "place_timing_diagram",
        DocumentState::plan_place_timing_diagram,
    ),
    (
        "remove_length_group",
        DocumentState::plan_remove_length_group,
    ),
    ("add_board_graphic", DocumentState::plan_add_board_graphic),
    ("set_board_graphic", DocumentState::plan_set_board_graphic),
    ("set_length_group", DocumentState::plan_set_length_group),
    (
        "set_mechanical_pair",
        DocumentState::plan_set_mechanical_pair,
    ),
    ("set_pour_corners", DocumentState::plan_set_pour_corners),
    ("set_pour_fill", DocumentState::plan_set_pour_fill),
    (
        "set_pour_properties",
        DocumentState::plan_set_pour_properties,
    ),
    ("set_timing_diagram", DocumentState::plan_set_timing_diagram),
    ("add_net_class", DocumentState::plan_add_net_class),
    ("add_sheet_keepout", DocumentState::plan_add_sheet_keepout),
    ("add_teardrops", DocumentState::plan_add_teardrops),
    ("arrange_in_box", DocumentState::plan_arrange_in_box),
    (
        "assign_board_net_class",
        DocumentState::plan_assign_board_net_class,
    ),
    ("assign_net_class", DocumentState::plan_assign_net_class),
    ("block_add", DocumentState::plan_block_add),
    ("block_group", DocumentState::plan_block_group),
    ("block_group_set", DocumentState::plan_block_group_set),
    ("block_link", DocumentState::plan_block_link),
    ("block_link_set", DocumentState::plan_block_link_set),
    ("block_port_add", DocumentState::plan_block_port_add),
    ("block_port_remove", DocumentState::plan_block_port_remove),
    ("block_set", DocumentState::plan_block_set),
    ("block_ungroup", DocumentState::plan_block_ungroup),
    ("block_unlink", DocumentState::plan_block_unlink),
    (
        "board_shape_from_selection",
        DocumentState::plan_board_shape_from_selection,
    ),
    ("delete_net_class", DocumentState::plan_delete_net_class),
    (
        "gloss_selected_routes",
        DocumentState::plan_gloss_selected_routes,
    ),
    (
        "keepout_from_selection",
        DocumentState::plan_keepout_from_selection,
    ),
    ("layout_plan_set", DocumentState::plan_layout_plan_set),
    ("place_board_fill", DocumentState::plan_place_board_fill),
    (
        "place_board_keepout",
        DocumentState::plan_place_board_keepout,
    ),
    ("place_board_region", DocumentState::plan_place_board_region),
    (
        "project_add_checklist_item",
        DocumentState::plan_project_add_checklist_item,
    ),
    (
        "project_add_requirement",
        DocumentState::plan_project_add_requirement,
    ),
    (
        "project_duplicate_variant",
        DocumentState::plan_project_duplicate_variant,
    ),
    (
        "project_set_variant_fit",
        DocumentState::plan_project_set_variant_fit,
    ),
    (
        "project_set_variant_alternate",
        DocumentState::plan_project_set_variant_alternate,
    ),
    (
        "project_set_variant_override",
        DocumentState::plan_project_set_variant_override,
    ),
    (
        "project_add_variant",
        DocumentState::plan_project_add_variant,
    ),
    (
        "project_enable_requirement",
        DocumentState::plan_project_enable_requirement,
    ),
    (
        "project_remove_checklist_item",
        DocumentState::plan_project_remove_checklist_item,
    ),
    (
        "project_remove_requirement",
        DocumentState::plan_project_remove_requirement,
    ),
    (
        "project_remove_variant",
        DocumentState::plan_project_remove_variant,
    ),
    (
        "project_rename_variant",
        DocumentState::plan_project_rename_variant,
    ),
    (
        "project_set_active_variant",
        DocumentState::plan_project_set_active_variant,
    ),
    (
        "project_set_annotate_numbering",
        DocumentState::plan_project_set_annotate_numbering,
    ),
    (
        "project_set_annotate_undo",
        DocumentState::plan_project_set_annotate_undo,
    ),
    (
        "project_set_board_coordinate_limit",
        DocumentState::plan_project_set_board_coordinate_limit,
    ),
    (
        "project_set_checklist_item",
        DocumentState::plan_project_set_checklist_item,
    ),
    (
        "project_set_checklist_state",
        DocumentState::plan_project_set_checklist_state,
    ),
    (
        "project_start_checklist",
        DocumentState::plan_project_start_checklist,
    ),
    (
        "project_reset_checklist",
        DocumentState::plan_project_reset_checklist,
    ),
    (
        "project_run_checklist",
        DocumentState::plan_project_run_checklist,
    ),
    (
        "project_export_checklist_csv",
        DocumentState::plan_project_export_checklist_csv,
    ),
    (
        "project_set_default_variant",
        DocumentState::plan_project_set_default_variant,
    ),
    ("project_set_rail", DocumentState::plan_project_set_rail),
    (
        "project_set_requirement",
        DocumentState::plan_project_set_requirement,
    ),
    (
        "remove_module_members",
        DocumentState::plan_remove_module_members,
    ),
    (
        "remove_sheet_keepout",
        DocumentState::plan_remove_sheet_keepout,
    ),
    ("remove_teardrops", DocumentState::plan_remove_teardrops),
    (
        "remove_unused_pad_shapes",
        DocumentState::plan_remove_unused_pad_shapes,
    ),
    ("rename_module", DocumentState::plan_rename_module),
    ("rename_net_class", DocumentState::plan_rename_net_class),
    (
        "resize_sheet_keepout",
        DocumentState::plan_resize_sheet_keepout,
    ),
    ("restore_pad_shapes", DocumentState::plan_restore_pad_shapes),
    ("rules_add", DocumentState::plan_rules_add),
    ("rules_enable", DocumentState::plan_rules_enable),
    ("rules_matrix_set", DocumentState::plan_rules_matrix_set),
    ("rules_preset_apply", DocumentState::plan_rules_preset_apply),
    ("rules_remove", DocumentState::plan_rules_remove),
    ("rules_set", DocumentState::plan_rules_set),
    ("rules_set_apply", DocumentState::plan_rules_set_apply),
    ("rules_set_create", DocumentState::plan_rules_set_create),
    ("rules_set_edit", DocumentState::plan_rules_set_edit),
    ("rules_set_unapply", DocumentState::plan_rules_set_unapply),
    ("set_module_core", DocumentState::plan_set_module_core),
    (
        "set_net_class_rules",
        DocumentState::plan_set_net_class_rules,
    ),
    ("set_sheet_rule", DocumentState::plan_set_sheet_rule),
    ("stitch_vias", DocumentState::plan_stitch_vias),
    ("edit_symbol_pins", DocumentState::plan_edit_symbol_pins),
    (
        "footprint_align_pads",
        DocumentState::plan_footprint_align_pads,
    ),
    (
        "footprint_move_pads",
        DocumentState::plan_footprint_move_pads,
    ),
    (
        "footprint_sketch_move",
        DocumentState::plan_footprint_sketch_move,
    ),
    ("project_move_sheet", DocumentState::plan_project_move_sheet),
    (
        "project_set_font_license",
        DocumentState::plan_project_set_font_license,
    ),
    (
        "project_set_version_control",
        DocumentState::plan_project_set_version_control,
    ),
    ("reannotate_board", DocumentState::plan_reannotate_board),
    ("set_board_string", DocumentState::plan_set_board_string),
    ("symbol_draw_bezier", DocumentState::plan_symbol_draw_bezier),
    (
        "symbol_draw_elliptical_arc",
        DocumentState::plan_symbol_draw_elliptical_arc,
    ),
    ("symbol_draw_pie", DocumentState::plan_symbol_draw_pie),
    (
        "symbol_draw_round_rectangle",
        DocumentState::plan_symbol_draw_round_rectangle,
    ),
    (
        "unwaive_drc_violation",
        DocumentState::plan_unwaive_drc_violation,
    ),
    (
        "waive_drc_violation",
        DocumentState::plan_waive_drc_violation,
    ),
    ("clear_preview", DocumentState::plan_clear_preview),
    (
        "swap_schematic_gates",
        DocumentState::plan_swap_schematic_gates,
    ),
    (
        "swap_schematic_pins",
        DocumentState::plan_swap_schematic_pins,
    ),
    ("import_dxf", DocumentState::plan_import_dxf),
    ("import_dxf_outline", DocumentState::plan_import_dxf_outline),
    (
        "place_board_reuse_block",
        DocumentState::plan_place_board_reuse_block,
    ),
    ("swap_gates", DocumentState::plan_swap_gates),
    ("swap_pins", DocumentState::plan_swap_pins),
    ("add_bus_entry", DocumentState::plan_add_bus_entry),
    (
        "add_harness_connector",
        DocumentState::plan_add_harness_connector,
    ),
    ("add_harness_entry", DocumentState::plan_add_harness_entry),
    ("add_harness_wire", DocumentState::plan_add_harness_wire),
    ("add_sheet_drawing", DocumentState::plan_add_sheet_drawing),
    ("add_sheet_table", DocumentState::plan_add_sheet_table),
    ("split_wire", DocumentState::plan_split_wire),
    ("tune_diff_pair", DocumentState::plan_tune_diff_pair),
    ("tune_net_length", DocumentState::plan_tune_net_length),
    ("add_module_members", DocumentState::plan_add_module_members),
    ("create_module", DocumentState::plan_create_module),
    (
        "set_net_drawing_policy",
        DocumentState::plan_set_net_drawing_policy,
    ),
    (
        "set_diff_pair_width",
        DocumentState::plan_set_diff_pair_width,
    ),
    ("add_job_output", DocumentState::plan_add_job_output),
    ("set_job_output", DocumentState::plan_set_job_output),
    ("set_job_profile", DocumentState::plan_set_job_profile),
    ("set_job_triggers", DocumentState::plan_set_job_triggers),
    (
        "set_job_gerber_units",
        DocumentState::plan_set_job_gerber_units,
    ),
    (
        "set_job_gerber_format",
        DocumentState::plan_set_job_gerber_format,
    ),
    (
        "set_job_gerber_zeros",
        DocumentState::plan_set_job_gerber_zeros,
    ),
    (
        "set_job_gerber_layers",
        DocumentState::plan_set_job_gerber_layers,
    ),
    (
        "set_job_gerber_apertures",
        DocumentState::plan_set_job_gerber_apertures,
    ),
    (
        "set_job_gerber_legend_clip",
        DocumentState::plan_set_job_gerber_legend_clip,
    ),
];

/// The document the call names, or why it names none.
fn named(call: &CommandCall) -> Result<&DocumentEntry, String> {
    call.target.as_ref().map_err(Clone::clone)
}

/// Refuse an edit of a symbol file that opened repaired, until the person's
/// own Save has written the repair (`docs/DECISIONS.md`, #3129).
fn refuse_repaired(draft: &SymbolDraft) -> Result<(), PlanRefusal> {
    if draft.is_read_only() {
        let reason = Translatable::new(ids::EDITORS_SYMBOL_READ_ONLY_REPAIRED);
        return Err(PlanRefusal::Named(reason));
    }
    Ok(())
}

/// The text operand `name`.
fn text<'a>(operands: &'a OperandValues, name: &str) -> Result<&'a str, String> {
    match operands.get(name) {
        Some(OperandValue::Text(value)) => Ok(value),
        _ => Err(format!("operand `{name}` is missing")),
    }
}

/// The file operand `path`.
fn path_operand(operands: &OperandValues) -> Result<&Path, String> {
    match operands.get("path") {
        Some(OperandValue::Path(path)) => Ok(Path::new(path)),
        _ => Err("operand `path` is missing".to_string()),
    }
}

/// The objects `ids` names; none when it was not given.
fn targets(operands: &OperandValues) -> &[Uuid] {
    match operands.get("ids") {
        Some(OperandValue::Targets(ids)) => ids,
        _ => &[],
    }
}
