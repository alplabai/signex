//! `compare_variants document=<project, or one of its documents>
//! [from=<variant>] [to=<variant>]` (#2949): two variants of the project side
//! by side, the comparison the Variant Manager shows. Refused when a sheet of
//! the project was not read: its parts would be missing from the differences.
//! Shapes: `docs/PROJECT_TAB.md`, "Commands".

use std::collections::HashMap;
use std::path::PathBuf;

use serde_json::{Value, json};
use signex_output::context::{BuiltinTemplates, ContextInput, ProjectInput, build};
use signex_output::{CompareProblem, DocumentFacts};
use signex_types::project::{ProjectData, is_base_variant};
use signex_types::schematic::SchematicSheet;

use super::sheet_set::TakenSet;
use super::{AnswerJob, ProjectReads, ReadingQuery, SheetReads};
use crate::app::core::operand_value::OperandValues;
use crate::app::core::project::paths::project_pages;
use crate::app::state::queries::project_reads::named_project;
use crate::app::state::queries::{QueryAnswer, QueryRefusal, text};
use crate::app::state::{DocumentState, LoadedProject};

/// `compare_variants`. An operand that names no open project, a project with
/// no variant besides Base or with no open sheet, and a name the project does
/// not have are refused before anything is read.
pub(super) const COMPARE_VARIANTS: ReadingQuery = ReadingQuery {
    reads: ProjectReads::Sheets,
    project: |docs, call, operands| {
        let project = named_project(docs, call, operands)?;
        let sides = Sides::of(project, operands)?;
        source_sheet(docs, project)?;
        sides.defined_in(&project.data)?;
        Ok(project.id)
    },
    wants: |docs, _call, _operands, project, reads| Ok(reads.wanted(docs, project)),
    answer: |docs, _call, operands, project, reads| {
        let run = CompareRun::of(docs, project, operands, reads)?;
        Ok(Box::new(move || run.answer()) as AnswerJob)
    },
};

/// The two variants compared; `None` is Base.
struct Sides {
    from: Option<String>,
    to: Option<String>,
}

impl Sides {
    /// `from` defaults to Base, `to` to the active variant, or to the first
    /// one while Base is active.
    fn of(project: &LoadedProject, operands: &OperandValues) -> Result<Self, QueryRefusal> {
        let data = &project.data;
        let Some(first) = data.variant_definitions.first() else {
            return Err("the project has no variant besides Base to compare".into());
        };
        let active = data.active_variant_name();
        let to = match text(operands, "to") {
            Some(to) => to,
            None if is_base_variant(active) => first.as_str(),
            None => active,
        };
        Ok(Self {
            from: text(operands, "from").map(str::to_string),
            to: Some(to.to_string()),
        })
    }

    /// Refused for the first name `data` does not define.
    fn defined_in(&self, data: &ProjectData) -> Result<(), QueryRefusal> {
        let is_known = |name: &str| {
            is_base_variant(name)
                || (data.variant_definitions.iter())
                    .any(|defined| defined.eq_ignore_ascii_case(name.trim()))
        };
        let names = [&self.from, &self.to].into_iter().flatten();
        match names.into_iter().find(|name| !is_known(name)) {
            Some(name) => Err(CompareProblem::Unknown(name.clone()).to_string().into()),
            None => Ok(()),
        }
    }
}

/// The open sheet whose title block the parts are shown with.
fn source_sheet<'docs>(
    docs: &'docs DocumentState,
    project: &LoadedProject,
) -> Result<(PathBuf, &'docs SchematicSheet), QueryRefusal> {
    docs.bom_source(project.id)
        .and_then(|path| {
            let sheet = docs.engines.get(&path)?.document();
            Some((path, sheet))
        })
        .ok_or_else(|| "no sheet of the project is open; open one first (`open_document`)".into())
}

struct CompareRun {
    sides: Sides,
    data: ProjectData,
    dir: PathBuf,
    file: PathBuf,
    pages: Vec<PathBuf>,
    source: PathBuf,
    title_block: HashMap<String, String>,
    facts: DocumentFacts,
    sheets: TakenSet,
}

impl CompareRun {
    fn of(
        docs: &DocumentState,
        project: &LoadedProject,
        operands: &OperandValues,
        reads: &SheetReads,
    ) -> Result<Self, QueryRefusal> {
        let (source, sheet) = source_sheet(docs, project)?;
        Ok(Self {
            sides: Sides::of(project, operands)?,
            data: project.data.clone(),
            dir: project.dir().to_path_buf(),
            file: project.path.clone(),
            pages: project_pages(Some(project)),
            source,
            title_block: sheet.title_block.clone(),
            facts: docs.times.facts(),
            sheets: TakenSet::of(docs, project, reads),
        })
    }

    fn answer(self) -> QueryAnswer {
        let set = self.sheets.whole()?;
        // The comparison prints no frame, so no template is read.
        let (ctx, _) = build(ContextInput {
            project: Some(ProjectInput {
                data: &self.data,
                dir: &self.dir,
                pages: &self.pages,
            }),
            loose_pages: Vec::new(),
            sheets: &set.sheets,
            root: set.root.as_deref(),
            pages_outside_the_hierarchy: &set.pages_outside_the_hierarchy,
            unreadable: &set.unreadable,
            fold: set.fold,
            current: &self.source,
            title_block: &self.title_block,
            document_facts: self.facts,
            templates: &BuiltinTemplates,
        });
        let compared = signex_output::variant_matrix(&ctx, &self.data.variant_definitions)
            .compare(
                &self.data.variant_settings,
                self.sides.from.as_deref(),
                self.sides.to.as_deref(),
            )
            .map_err(|why| why.to_string())?;
        let mut answer = serde_json::to_value(&compared).map_err(|why| why.to_string())?;
        if let Value::Object(fields) = &mut answer {
            let project = self.file.display().to_string();
            fields.insert("project".into(), json!(project));
        }
        if let Some(start) = self.sheets.start() {
            start.note_in(&mut answer);
        }
        Ok(answer.into())
    }
}
