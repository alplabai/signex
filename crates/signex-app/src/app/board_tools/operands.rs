//! `gloss_selected_routes` from its operands (#2408): what a CLI or an agent
//! runs, and the menu row through the translator. It names its board with
//! `document` and the tracks by uuid (`ids`), runs as one undo step and
//! answers with what it did (`ToolReport` as JSON). The other board Tools
//! commands plan in the core (`state/commands/board_tools.rs`,
//! `pad_shapes.rs`).

use std::collections::BTreeSet;
use std::path::PathBuf;

use iced::Task;
use signex_engine::pcb::board_tools::{ToolEdit, gloss_tracks};
use signex_i18n::{Translatable, ids};
use signex_types::pcb::PcbBoard;
use uuid::Uuid;

use super::{clearance_rules, pair_gap};
use crate::app::command::{CommandArgs, CommandOutcome, OperandValue};
use crate::app::{DocumentKey, Message, Signex};

type Ran = (CommandOutcome, Task<Message>);

fn refused(reason: impl Into<String>) -> Ran {
    (CommandOutcome::disabled(reason), Task::none())
}

/// The loaded board `document` names.
fn named_board(app: &Signex, args: &CommandArgs) -> Result<PathBuf, String> {
    let Some(OperandValue::Document(target)) = args.operand("document") else {
        return Err("the operand `document` is needed".to_string());
    };
    let entry = app.resolve_document_target(target)?;
    match entry.key {
        Some(DocumentKey::Pcb(path)) => Ok(path),
        Some(_) => Err(format!(
            "this acts on a board, and {} is a {}",
            entry.name,
            entry.kind.as_str()
        )),
        None => Err(format!(
            "{} is referenced by a project but not loaded; open it first",
            entry.name
        )),
    }
}

/// The items `ids` names; empty when it was not given.
fn targets(args: &CommandArgs) -> BTreeSet<Uuid> {
    args.targets("ids")
        .map_or_else(BTreeSet::new, |ids| ids.iter().copied().collect())
}

/// Refused whole when an id of `ids` names nothing `acts_on` takes on the
/// named board (#2326): a command never runs on the rest and skips one.
fn unknown_target(
    app: &Signex,
    args: &CommandArgs,
    acts_on: impl Fn(&PcbBoard, Uuid) -> bool,
) -> Option<Ran> {
    let path = named_board(app, args).ok()?;
    let board = app.document_state.pcb_board(&path)?;
    let id = args
        .targets("ids")?
        .iter()
        .find(|id| !acts_on(board, **id))?;
    let reason = Translatable::new(ids::BOARD_TARGET_UNKNOWN).arg("id", id.to_string());
    Some((CommandOutcome::Disabled { reason }, Task::none()))
}

fn is_track(board: &PcbBoard, id: Uuid) -> bool {
    board.segments.iter().any(|s| s.uuid == id)
}

/// Build an edit on the named board with `build`, run it as one undo step
/// and answer with its report. Refused when the board's clearance rule
/// cannot be read.
fn run(
    app: &mut Signex,
    args: &CommandArgs,
    build: impl FnOnce(&PcbBoard, &dyn Fn(u32, u32) -> i64) -> Result<ToolEdit, String>,
) -> Ran {
    let path = match named_board(app, args) {
        Ok(path) => path,
        Err(reason) => return refused(reason),
    };
    let Some(board) = app.document_state.pcb_board(&path) else {
        return refused(format!("no board is open at {}", path.display()));
    };
    let rules = match clearance_rules(app, &path, board) {
        Ok(rules) => rules,
        Err(refusal) => return refused(refusal.to_string()),
    };
    let gap = |a: u32, b: u32| pair_gap(Some(&rules), a, b);
    let built = match build(board, &gap) {
        Ok(edit) => Ok(edit),
        Err(reason) => return refused(reason),
    };
    match app.run_board_tool(&path, built) {
        Ok(report) => match serde_json::to_value(&report) {
            Ok(answer) => (CommandOutcome::Answered(answer), Task::none()),
            Err(error) => refused(error.to_string()),
        },
        Err(reason) => refused(reason),
    }
}

/// `gloss_selected_routes document=.. ids=<tracks>`.
pub(crate) fn gloss_by_operands(app: &mut Signex, args: &CommandArgs) -> Ran {
    if let Some(refused) = unknown_target(app, args, is_track) {
        return refused;
    }
    run(app, args, |board, gap| {
        gloss_tracks(board, &targets(args), gap).map_err(|r| r.to_string())
    })
}
