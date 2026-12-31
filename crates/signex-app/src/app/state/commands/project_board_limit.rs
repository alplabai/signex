//! `project_set_board_coordinate_limit` (#4227): how far from the board
//! file's zero point an edit of the project's boards may leave a stored
//! point. One step of the project's General history. A limit below items
//! already past it is not refused: Messages names them, as on open, and the
//! answer lists them. Rules: `docs/PCB_TOOLS.md`, "Board coordinate limit".

use serde_json::Value;
use signex_commands::reply::{BoardCoordinateLimitReply, BoardLimitItem, BoardLimitOutside};
use signex_engine::ProjectSectionCommand;
use signex_engine::pcb::coordinate_limit::{outside_limit, part_label};
use signex_types::project::{BOARD_COORDINATE_LIMIT_MAX_MM, is_usable_board_coordinate_limit};

use super::{CommandCall, CommandPlan, PlanRefusal};
use crate::app::core::operand_value::{OperandValue, OperandValues};
use crate::app::state::{DocumentState, LoadedProject};

impl DocumentState {
    /// `project_set_board_coordinate_limit document= [coordinate_limit=]`:
    /// none clears the limit, so the default is in use.
    pub(super) fn plan_project_set_board_coordinate_limit(
        &self,
        call: &CommandCall,
        operands: &OperandValues,
    ) -> Result<CommandPlan, PlanRefusal> {
        let limit_mm = match operands.get("coordinate_limit") {
            None => None,
            Some(OperandValue::Length(mm)) => Some(*mm),
            Some(_) => {
                return Err("`coordinate_limit` is a length, such as 2000mm"
                    .to_string()
                    .into());
            }
        };
        if let Some(mm) = limit_mm.filter(|mm| !is_usable_board_coordinate_limit(*mm)) {
            return Err(unusable_limit(mm).into());
        }
        let command = ProjectSectionCommand::SetBoardCoordinateLimit { limit_mm };
        self.plan_section(call, operands, command, board_limit_block)
    }
}

/// Why `mm` cannot be the limit.
fn unusable_limit(mm: f64) -> String {
    if mm.is_finite() && mm > 0.0 {
        format!(
            "`coordinate_limit` {mm} mm is past the largest board coordinate limit, \
             {BOARD_COORDINATE_LIMIT_MAX_MM} mm from the board file's zero point"
        )
    } else {
        format!("`coordinate_limit` {mm} mm must be above zero")
    }
}

/// The limit in use, whether the project sets it, and the items of each of
/// its open boards that lie past it, in path order, each by its full id and
/// named as the engine's refusals name it. The run sets `changed`.
fn board_limit_block(docs: &DocumentState, project: &LoadedProject) -> Value {
    let limit_mm = project.data.board_coordinate_limit_mm();
    let mut boards: Vec<_> = (docs.boards.iter())
        .filter(|(path, _)| {
            (docs.board_project(path, None)).is_some_and(|loaded| loaded.id == project.id)
        })
        .collect();
    boards.sort_by(|a, b| a.0.cmp(b.0));
    let outside = (boards.into_iter())
        .filter_map(|(path, engine)| {
            let board = engine.board();
            let items: Vec<BoardLimitItem> = (outside_limit(board, limit_mm).keys())
                .map(|part| BoardLimitItem {
                    id: part.id().map(|id| id.to_string()),
                    label: part_label(board, *part).to_string(),
                })
                .collect();
            let document = path.display().to_string();
            (!items.is_empty()).then_some(BoardLimitOutside { document, items })
        })
        .collect();
    let reply = BoardCoordinateLimitReply {
        document: project.path.display().to_string(),
        limit_mm,
        set: project.data.board_coordinate_limit_setting().is_some(),
        outside,
        changed: false,
    };
    serde_json::to_value(&reply).unwrap_or(Value::Null)
}

#[cfg(test)]
mod tests {
    use super::unusable_limit;

    /// A limit at or below zero, which the length operand already refuses,
    /// says so; one past the largest names the largest.
    #[test]
    fn an_unusable_limit_says_why() {
        assert_eq!(
            unusable_limit(0.0),
            "`coordinate_limit` 0 mm must be above zero"
        );
        assert_eq!(
            unusable_limit(-5.0),
            "`coordinate_limit` -5 mm must be above zero"
        );
        assert!(
            unusable_limit(6000.0).contains("past the largest board coordinate limit, 5000 mm")
        );
    }
}
