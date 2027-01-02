//! `query_rail_budget document=<project, or one of its sheets or its board>`
//! (#2943): every rail of the project with its voltage, its source, each load
//! and its current, the total and the headroom, from the project's rails and
//! the parts its BOM buys (`app::project_bom`,
//! `signex_req::rail_budget_answer`). Refused when a sheet of the project was
//! not read: its loads would be missing from the totals. A board that was not
//! read only leaves parts out, so the answer comes and is marked incomplete,
//! with the board and the figures it touches. See `docs/CLI.md`, "Rail
//! budgets".

use std::collections::{BTreeMap, HashMap};
use std::path::PathBuf;

use serde_json::{Value, json};
use signex_i18n_ids::{Translatable, ids};
use signex_types::pcb::SymbolLink;
use signex_types::project::RailSpec;

use super::sheet_set::TakenSet;
use super::{AnswerJob, BoardUnread, ProjectReads, ReadingQuery, SheetReads};
use crate::app::project_bom::BomPlan;
use crate::app::state::queries::project_reads::named_project;
use crate::app::state::queries::{QueryAnswer, QueryRefusal};
use crate::app::state::{DocumentState, LoadedProject};
use crate::app::unread_sheets::UnreadSheet;

/// `query_rail_budget`. An operand that names no open project, rails that
/// cannot be read and a project with no root sheet are refused before
/// anything is read.
pub(super) const QUERY_RAIL_BUDGET: ReadingQuery = ReadingQuery {
    reads: ProjectReads::SheetsAndBoards,
    project: |docs, call, operands| {
        named_project(docs, call, operands)
            .map(|project| project.id)
            .map_err(|why| not_read(format!("`query_rail_budget` {why}")))
    },
    wants: |docs, _call, _operands, project, reads| {
        rails(project)?;
        plan(docs, project).root().map_err(not_read)?;
        let mut wanted = reads.wanted(docs, project);
        wanted.extend(reads.wanted_board(docs, project));
        Ok(wanted)
    },
    answer: |docs, _call, _operands, project, reads| {
        let run = RailBudgetRun::of(docs, project, reads)?;
        Ok(Box::new(move || run.answer()) as AnswerJob)
    },
};

struct RailBudgetRun {
    rails: BTreeMap<String, RailSpec>,
    plan: BomPlan,
    sheets: TakenSet,
    /// The parts the project's board leaves out of the BOM, or why it was
    /// not read; `None` when the project has no board.
    board: Option<(PathBuf, Result<Vec<SymbolLink>, BoardUnread>)>,
    project: PathBuf,
}

impl RailBudgetRun {
    fn of(
        docs: &DocumentState,
        project: &LoadedProject,
        reads: &SheetReads,
    ) -> Result<Self, QueryRefusal> {
        Ok(Self {
            rails: rails(project)?,
            plan: plan(docs, project),
            sheets: TakenSet::of(docs, project, reads),
            board: reads.left_out_by_board(docs, project),
            project: project.path.clone(),
        })
    }

    fn answer(self) -> QueryAnswer {
        let set = self.sheets.whole()?;
        let mut warnings = Vec::new();
        let mut unread = None;
        let left_out = match self.board {
            None => Vec::new(),
            Some((_, Ok(left_out))) => left_out,
            Some((path, Err(why))) => {
                warnings.push(format!(
                    "The board {} could not be read ({}), so parts it leaves out of the BOM are counted",
                    path.display(),
                    why.reason.in_words()
                ));
                unread = Some(UnreadSheet::new(path, why.reason));
                Vec::new()
            }
        };
        let boms = self.plan.boms(&set, left_out).map_err(not_read)?;
        warnings.extend(boms.warnings);
        let mut answer = signex_req::rail_budget_answer(&self.rails, &boms.parts, unread.is_some());
        if let Value::Object(fields) = &mut answer {
            let project = self.project.display().to_string();
            let unread_boards: Vec<Value> = unread.iter().map(UnreadSheet::to_json).collect();
            fields.insert("project".into(), json!(project));
            fields.insert("warnings".into(), json!(warnings));
            fields.insert("incomplete".into(), json!(unread.is_some()));
            fields.insert("unread_boards".into(), json!(unread_boards));
        }
        Ok(answer.into())
    }
}

fn rails(project: &LoadedProject) -> Result<BTreeMap<String, RailSpec>, QueryRefusal> {
    (project.data.rails())
        .map_err(|why| not_read(format!("the project's rails cannot be read: {why}")))
}

/// The BOM of the active variant. The rails read each part's designator, fit
/// and parameters, never a library's part name.
fn plan(docs: &DocumentState, project: &LoadedProject) -> BomPlan {
    BomPlan::of(docs, project, HashMap::new())
}

/// Why there is no rail budget, under the catalog's "not read" line.
fn not_read(why: String) -> QueryRefusal {
    let line = Translatable::new(ids::REQUIREMENTS_RAIL_BUDGET_REFUSED);
    QueryRefusal::Named(line.arg("why", why))
}
