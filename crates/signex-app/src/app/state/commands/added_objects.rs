//! The plan and the typed answer of the commands that add objects to a sheet
//! as a click of a tool does (#4418): what was added, by id.

use std::path::Path;

use signex_commands::reply::{SheetObjectsReply, reply_data};
use signex_engine::Command;
use uuid::Uuid;

use super::{AskedAs, PlanRefusal, RunShown, SheetAnswer, SheetPlan};

/// What a command adds, as its answer names it.
pub(super) struct Added {
    pub(super) kind: &'static str,
    /// In the order the reply gives them.
    pub(super) ids: Vec<Uuid>,
    /// A harness type or an entry's name.
    pub(super) name: Option<String>,
}

impl Added {
    pub(super) fn one(kind: &'static str, id: Uuid) -> Self {
        Self {
            kind,
            ids: vec![id],
            name: None,
        }
    }
}

/// `commands` as one undo step of the sheet at `sheet`, answered with `added`.
pub(super) fn added_plan(
    sheet: &Path,
    commands: Vec<Command>,
    shown: RunShown,
    added: Added,
) -> Result<SheetPlan, PlanRefusal> {
    let reply = SheetObjectsReply {
        document: sheet.display().to_string(),
        kind: added.kind.to_string(),
        ids: added.ids.iter().map(Uuid::to_string).collect(),
        name: added.name,
    };
    Ok(SheetPlan {
        sheet: sheet.to_path_buf(),
        commands,
        answer: SheetAnswer::Planned(reply_data(&reply)?),
        shown,
        asked: AskedAs::Operands,
        notices: Vec::new(),
    })
}
