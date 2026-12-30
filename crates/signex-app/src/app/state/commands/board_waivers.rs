//! `waive_drc_violation document=.. id=K [text=note] [author=name]` and
//! `unwaive_drc_violation document=.. id=K` (#2399): a waiver of the last DRC
//! run's violation, stored in the board as one undo step. The DRC panel's
//! Waive and Unwaive plan with [`DocumentState::drc_waiver_edit`] too.

use std::path::Path;

use serde_json::{Value, json};
use signex_engine::pcb::BoardCommand;
use signex_i18n_ids::{MessageId, ids};
use signex_types::pcb::PcbBoard;
use signex_types::pcb_options::DrcWaiver;

use super::net_classes::{named_board, required};
use super::{BoardAnswer, BoardPlan, CommandCall, CommandPlan, PlanRefusal};
use crate::app::core::checks::drc::DrcDone;
use crate::app::core::operand_value::OperandValues;
use crate::app::state::DocumentState;
use crate::app::state::queries::text;

/// What a DRC waiver says: why it is accepted, and who accepted it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct DrcWaiverText {
    pub(crate) note: String,
    pub(crate) author: String,
}

impl From<&str> for DrcWaiverText {
    /// A note with no author (a command that names none).
    fn from(note: &str) -> Self {
        Self {
            note: note.to_string(),
            author: String::new(),
        }
    }
}

/// The edit that sets or takes back one waiver.
#[derive(Debug)]
pub(crate) struct DrcWaiverEdit {
    pub(crate) command: BoardCommand,
    /// The name of its undo step.
    pub(crate) label: MessageId,
    answer: Value,
}

impl DocumentState {
    pub(super) fn plan_waive_drc_violation(
        &self,
        call: &CommandCall,
        operands: &OperandValues,
    ) -> Result<CommandPlan, PlanRefusal> {
        let given = |name| text(operands, name).unwrap_or_default().to_string();
        let waiver = DrcWaiverText {
            note: given("text"),
            author: given("author"),
        };
        self.waiver_plan(call, operands, "`waive_drc_violation`", Some(waiver))
    }

    pub(super) fn plan_unwaive_drc_violation(
        &self,
        call: &CommandCall,
        operands: &OperandValues,
    ) -> Result<CommandPlan, PlanRefusal> {
        self.waiver_plan(call, operands, "`unwaive_drc_violation`", None)
    }

    fn waiver_plan(
        &self,
        call: &CommandCall,
        operands: &OperandValues,
        what: &str,
        waiver: Option<DrcWaiverText>,
    ) -> Result<CommandPlan, PlanRefusal> {
        let board = named_board(call, operands, what)?;
        let key = required(operands, "id", what)?;
        let edit = self.drc_waiver_edit(&board, key, waiver)?;
        Ok(CommandPlan::Board(BoardPlan {
            board,
            commands: vec![edit.command],
            label: Some(edit.label),
            refused_as: None,
            logs_refusal: false,
            notices: Vec::new(),
            answer: BoardAnswer::Planned(edit.answer),
        }))
    }

    /// Waive the last run's violation `key` on `board` with `waiver`'s note
    /// and author, or take its waiver back (`None`). A waiver is refused on a
    /// stale run: it would fingerprint geometry the run never checked (#2307).
    pub(crate) fn drc_waiver_edit(
        &self,
        board: &Path,
        key: &str,
        waiver: Option<DrcWaiverText>,
    ) -> Result<DrcWaiverEdit, String> {
        let revision = self.pcb_revisions.get(board).copied().unwrap_or(0);
        let run = self.pcb_drc.done_for(board);
        let is_stale =
            run.is_some_and(|done| done.is_stale(revision, self.net_classes_of_board(board)));
        if waiver.is_some() && is_stale {
            return Err(
                "the board changed since the last DRC run; run DRC again before waiving".into(),
            );
        }
        let pcb = self
            .pcb_board(board)
            .ok_or_else(|| format!("{} is not open", board.display()))?;
        let mut options = pcb.options.clone();
        options.drc_waivers.retain(|w| w.key != key);
        let (label, said) = match waiver {
            Some(waiver) => {
                let stored = waiver_of(run, pcb, key, &waiver)?;
                let said = (stored.note.clone(), stored.author.clone());
                options.drc_waivers.push(stored);
                (ids::DRC_PANEL_WAIVE_UNDO, Some(said))
            }
            None if options.drc_waivers.len() == pcb.options.drc_waivers.len() => {
                return Err(format!("violation `{key}` is not waived"));
            }
            None => (ids::DRC_PANEL_UNWAIVE_UNDO, None),
        };
        let (note, author) = said.unzip();
        Ok(DrcWaiverEdit {
            command: BoardCommand::SetBoardOptions {
                options: Box::new(options),
            },
            label,
            answer: json!({
                "board": board.display().to_string(),
                "id": key,
                "waived": note.is_some(),
                "note": note,
                "author": author,
            }),
        })
    }
}

/// The waiver of `run`'s violation `key`, saying `text`, as `pcb` stores it.
fn waiver_of(
    run: Option<&DrcDone>,
    pcb: &PcbBoard,
    key: &str,
    text: &DrcWaiverText,
) -> Result<DrcWaiver, String> {
    let violation = run
        .and_then(|done| {
            let mut violations = done.report.violations.iter();
            violations.find(|v| signex_drc::waiver_key(v) == key)
        })
        .ok_or_else(|| format!("the last DRC run of this board has no violation `{key}`"))?;
    Ok(DrcWaiver {
        key: key.to_string(),
        rule: signex_drc::rule_id(violation).to_string(),
        note: text.note.trim().to_string(),
        // Its objects as they are now: a later change lapses it (#2307).
        fingerprint: signex_drc::fingerprint(violation, pcb),
        author: text.author.trim().to_string(),
    })
}
