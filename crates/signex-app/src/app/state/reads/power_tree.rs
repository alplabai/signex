//! `query_power_tree document=<project, or one of its documents>
//! [variant=<name>]` (#1313, mockup row 171): the project's power tree
//! generated from its schematic (sources, converters, rails and loads with
//! the current each draws) and the power budget per sheet, for the variant
//! named or else the project's active one (`app::power_tree`). Refused when a
//! sheet of the project was not read: a load or a source on it would be
//! missing from every total. See `docs/POWER_TREE.md`.

use signex_i18n_ids::{Translatable, ids};

use super::sheet_set::TakenSet;
use super::{AnswerJob, ProjectReads, ReadingQuery};
use crate::app::core::operand_value::OperandValues;
use crate::app::power_tree::{PowerTreePlan, power_tree_variant};
use crate::app::state::LoadedProject;
use crate::app::state::queries::project_reads::named_project;
use crate::app::state::queries::{QueryAnswer, QueryRefusal, text};

/// `query_power_tree`. An operand that names no open project or a variant the
/// project does not have, and a project with no root sheet, are refused before
/// anything is read.
pub(super) const QUERY_POWER_TREE: ReadingQuery = ReadingQuery {
    reads: ProjectReads::Sheets,
    project: |docs, call, operands| {
        let project = named_project(docs, call, operands)
            .map_err(|why| QueryRefusal::Text(format!("`query_power_tree` {why}")))?;
        plan(project, operands).map(|_| project.id)
    },
    wants: |docs, _call, operands, project, reads| {
        plan(project, operands)?.root().map_err(not_read)?;
        Ok(reads.wanted(docs, project))
    },
    answer: |docs, _call, operands, project, reads| {
        let run = PowerTreeRun {
            plan: plan(project, operands)?,
            sheets: TakenSet::of(docs, project, reads),
        };
        Ok(Box::new(move || run.answer()) as AnswerJob)
    },
};

struct PowerTreeRun {
    plan: PowerTreePlan,
    sheets: TakenSet,
}

impl PowerTreeRun {
    fn answer(self) -> QueryAnswer {
        let set = self.sheets.whole()?;
        let answer = self.plan.answer(&set).map_err(not_read)?;
        Ok(answer.into())
    }
}

/// The plan for the variant the operands ask for.
fn plan(project: &LoadedProject, operands: &OperandValues) -> Result<PowerTreePlan, QueryRefusal> {
    let variant = power_tree_variant(project, text(operands, "variant"))
        .map_err(|why| QueryRefusal::Text(format!("`query_power_tree`: {why}")))?;
    Ok(PowerTreePlan::of(project, variant))
}

/// Why the run gave no power tree, as the tab words it.
fn not_read(reason: String) -> QueryRefusal {
    let line = Translatable::new(ids::BLOCK_DIAGRAM_POWER_UNREAD);
    QueryRefusal::Named(line.arg("reason", reason))
}
