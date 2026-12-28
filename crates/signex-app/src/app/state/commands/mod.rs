//! The commands that moved into the core. A handler plans: it reads the core
//! and answers what to run on one document, or why not. The router runs each
//! kind of plan through that kind's one commit (`command/core_route.rs`;
//! ADR-0006 command inventory, question 14).
//!
//! Missing on purpose: a plan for effects, and project edits other than
//! modules in [`ProjectPlan`]. The area that needs one first adds it.

use std::path::PathBuf;

use serde_json::Value;
use signex_engine::pcb::BoardCommand;
use signex_engine::{Command, ProjectModulesCommand};
use signex_i18n_ids::Translatable;
use uuid::Uuid;

use super::{DocumentState, ProjectId};
use crate::app::core::block_diagram_edit::DiagramEdit;
use crate::app::core::call_context::CallContext;
use crate::app::core::operand_value::{OperandValue, OperandValues};
use crate::app::document_ids::DocumentEntry;

pub(crate) mod arrange;
pub(crate) mod block_diagram;
pub(crate) mod drawing;
mod edit_sheet;
pub(crate) mod hierarchy;
pub(crate) mod images;
pub(crate) mod modules;
pub(crate) mod properties;
mod run_shown;
pub(crate) mod selection;
mod timing_lanes;
pub(crate) mod transform;

pub(crate) use run_shown::RunShown;

/// The call a handler plans for. Its target is the document the `document`
/// operand names, of any kind, or why it names none: each command refuses in
/// its own words.
pub(crate) type CommandCall = CallContext<Result<DocumentEntry, String>>;

/// What a handler wants run, by the kind of document it changes.
#[derive(Debug)]
pub(crate) enum CommandPlan {
    Sheet(SheetPlan),
    Board(BoardPlan),
    Project(ProjectPlan),
    Diagram(DiagramPlan),
}

/// Engine commands for one sheet, run as one undo step.
#[derive(Debug)]
pub(crate) struct SheetPlan {
    pub(crate) sheet: PathBuf,
    /// None when the edit would change nothing.
    pub(crate) commands: Vec<Command>,
    /// The run fills in `changed`.
    pub(crate) answer: Value,
    pub(crate) shown: RunShown,
    pub(crate) asked: AskedAs,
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

/// Board commands, run as one undo step.
#[derive(Debug)]
pub(crate) struct BoardPlan {
    pub(crate) board: PathBuf,
    pub(crate) commands: Vec<BoardCommand>,
    /// The run fills in `changed`.
    pub(crate) answer: Value,
}

/// An edit of a project file, one step of its history.
#[derive(Debug)]
pub(crate) struct ProjectPlan {
    pub(crate) project: ProjectId,
    /// `None` when the edit would change nothing, or on a dry run.
    pub(crate) modules: Option<ProjectModulesCommand>,
    pub(crate) answer: Value,
}

/// An edit of a block diagram. The run answers what it changed.
#[derive(Debug)]
pub(crate) struct DiagramPlan {
    pub(crate) diagram: PathBuf,
    pub(crate) edit: Box<DiagramEdit>,
}

/// Why a handler plans nothing.
#[derive(Debug)]
pub(crate) enum PlanRefusal {
    /// English without a catalog id yet (#2644).
    Text(String),
    Named(Translatable),
    /// Said only when `sheet` takes an edit; else what bars it is said.
    OnSheet {
        sheet: PathBuf,
        reason: Box<PlanRefusal>,
    },
    /// The block diagram named is not open. The router reads it first where
    /// it can, and the command is planned again.
    DiagramNotOpen(Translatable),
}

impl From<String> for PlanRefusal {
    fn from(reason: String) -> Self {
        Self::Text(reason)
    }
}

/// Plans one command from its operands.
pub(crate) type CoreHandler =
    fn(&DocumentState, &CommandCall, &OperandValues) -> Result<CommandPlan, PlanRefusal>;

/// The commands of the core, by id. `scripts/check_sheet_change_seam.sh`
/// reads the handlers' names here.
pub(crate) const CORE_COMMANDS: &[(&str, CoreHandler)] = &[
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
    ("set_part_text", DocumentState::plan_set_part_text),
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
];

/// The document the call names, or why it names none.
fn named(call: &CommandCall) -> Result<&DocumentEntry, String> {
    call.target.as_ref().map_err(Clone::clone)
}

/// The text operand `name`.
fn text<'a>(operands: &'a OperandValues, name: &str) -> Result<&'a str, String> {
    match operands.get(name) {
        Some(OperandValue::Text(value)) => Ok(value),
        _ => Err(format!("operand `{name}` is missing")),
    }
}

/// The objects `ids` names; none when it was not given.
fn targets(operands: &OperandValues) -> &[Uuid] {
    match operands.get("ids") {
        Some(OperandValue::Targets(ids)) => ids,
        _ => &[],
    }
}
