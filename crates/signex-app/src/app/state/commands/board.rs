//! The plan of a board edit, and what the board commands share: the board a
//! call names, in the words each command uses, and the answer read from the
//! board the run left.

use std::fmt;
use std::path::{Path, PathBuf};

use serde_json::Value;
use signex_engine::pcb::{BoardCommand, BoardEngine};
use signex_i18n_ids::{Arg, MessageId, Translatable, ids};
use signex_types::pcb::PcbBoard;
use uuid::Uuid;

use super::{CommandCall, CommandPlan, PlanRefusal, named};
use crate::app::core::event::Notice;
use crate::app::core::operand_value::{OperandValue, OperandValues};
use crate::app::document::DocumentKey;
use crate::app::state::DocumentState;

/// Board commands, run as one undo step.
#[derive(Debug)]
pub(crate) struct BoardPlan {
    pub(crate) board: PathBuf,
    /// None when the edit would change nothing: then nothing is run.
    pub(crate) commands: Vec<BoardCommand>,
    /// The name of the undo step, if it has one.
    pub(crate) label: Option<MessageId>,
    /// The refusal that gives a failed run's reason as its `$why`; without
    /// one the reason is said as it is.
    pub(crate) refused_as: Option<MessageId>,
    /// Whether that refusal is a line in Messages too.
    pub(crate) logs_refusal: bool,
    /// Said once the run has landed; not when it changed nothing.
    pub(crate) notices: Vec<Notice>,
    pub(crate) answer: BoardAnswer,
}

/// What a board command answers.
#[derive(Debug)]
pub(crate) enum BoardAnswer {
    /// Known before the run, which fills in `changed` where the answer has
    /// it; with nothing to run the answer stands as it is.
    Planned(Value),
    /// Read from the board as the run left it.
    Read(ReadBoard),
}

impl BoardAnswer {
    /// The answer `read` gives after the run.
    pub(super) fn read(read: impl FnOnce(&Path, &BoardEngine, bool) -> Value + 'static) -> Self {
        Self::Read(ReadBoard(Box::new(read)))
    }
}

/// Reads an answer from the board after the run: where the board is held, its
/// engine, and whether the board changed.
pub(crate) struct ReadBoard(pub(crate) Box<ReadAnswer>);

type ReadAnswer = dyn FnOnce(&Path, &BoardEngine, bool) -> Value;

impl fmt::Debug for ReadBoard {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("ReadBoard")
    }
}

/// The plan of an edit in an undo step named `label`. A board opened
/// read-only refuses it once it has something to run.
pub(super) fn labelled_edit(
    path: &Path,
    board: &PcbBoard,
    commands: impl IntoIterator<Item = BoardCommand>,
    label: MessageId,
    answer: BoardAnswer,
) -> Result<CommandPlan, PlanRefusal> {
    let commands: Vec<BoardCommand> = commands.into_iter().collect();
    if !commands.is_empty() {
        check_editable(board)?;
    }
    Ok(CommandPlan::Board(BoardPlan {
        board: path.to_path_buf(),
        commands,
        label: Some(label),
        refused_as: None,
        logs_refusal: false,
        notices: Vec::new(),
        answer,
    }))
}

/// Whether the board was written by a newer Signex and takes no edit.
pub(super) fn is_read_only(board: &PcbBoard) -> bool {
    board.unknown.newer_minor_source.is_some()
}

fn check_editable(board: &PcbBoard) -> Result<(), PlanRefusal> {
    if is_read_only(board) {
        let reason = Translatable::new(ids::PCB_PRIM_READ_ONLY);
        return Err(PlanRefusal::Named(reason));
    }
    Ok(())
}

/// Refuse a read-only board before what the edit asks of it is looked at.
pub(super) fn refuse_read_only(board: &PcbBoard) -> Result<(), PlanRefusal> {
    if is_read_only(board) {
        let reason = Translatable::new(ids::PCB_PRIM_READ_ONLY);
        return Err(PlanRefusal::Named(reason));
    }
    Ok(())
}

/// `refusal` as the `$why` of the message `id`.
pub(super) fn refused_under(id: MessageId, refusal: PlanRefusal) -> PlanRefusal {
    let why: Arg = match refusal {
        PlanRefusal::Text(reason) => reason.into(),
        PlanRefusal::Named(reason) => reason.into(),
        other => return other,
    };
    PlanRefusal::Named(Translatable::new(id).arg("why", why))
}

/// `ids`: the items an edit acts on.
pub(super) fn item_ids(operands: &OperandValues) -> Result<&[Uuid], String> {
    match operands.get("ids") {
        Some(OperandValue::Targets(ids)) => Ok(ids),
        _ => Err("the operand `ids` is needed".to_string()),
    }
}

fn names_document(operands: &OperandValues) -> bool {
    matches!(operands.get("document"), Some(OperandValue::Document(_)))
}

impl DocumentState {
    /// The open board the call of `what` names. Refused with `what` in the
    /// reason.
    pub(super) fn board_for<'a>(
        &'a self,
        call: &'a CommandCall,
        operands: &OperandValues,
        what: &str,
    ) -> Result<(&'a Path, &'a PcbBoard), PlanRefusal> {
        if !names_document(operands) {
            return Err(format!("{what} needs the operand `document`").into());
        }
        let entry = named(call)?;
        let path = match &entry.key {
            Some(DocumentKey::Pcb(path)) => Some(path.as_path()),
            None => None,
            Some(_) => {
                let kind = entry.kind.as_str();
                let reason = format!("{what} acts on a board, and {} is a {kind}", entry.name);
                return Err(reason.into());
            }
        };
        path.and_then(|path| Some((path, self.pcb_board(path)?)))
            .ok_or_else(|| format!("{} is not open; open it first", entry.name).into())
    }

    /// The open board the call names, in the words of the board outputs
    /// ([`Self::output_board_of`]).
    pub(super) fn output_board<'a>(
        &'a self,
        call: &CommandCall,
        operands: &OperandValues,
    ) -> Result<(PathBuf, &'a PcbBoard), String> {
        if !names_document(operands) {
            return Err("needs the operand `document`".to_string());
        }
        let path = self.output_board_of(named(call)?)?;
        let board = self.pcb_board(&path).ok_or("the board is not open")?;
        Ok((path, board))
    }

    /// [`Self::output_board`], when it can be edited: a read-only one is
    /// refused before any other operand is read.
    pub(super) fn editable_output_board<'a>(
        &'a self,
        call: &CommandCall,
        operands: &OperandValues,
    ) -> Result<(PathBuf, &'a PcbBoard), PlanRefusal> {
        let (path, board) = self.output_board(call, operands)?;
        check_editable(board)?;
        Ok((path, board))
    }
}
