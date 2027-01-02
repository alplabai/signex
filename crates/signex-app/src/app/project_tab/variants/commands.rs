//! The Variant Manager's Open in BOM Studio as a query (#2949), for a command
//! client and the CLI: `variant_bom {document, name?}` answers the BOM lines
//! of the project and changes nothing. Its sheets are read by the rules of
//! `compare_variants` (`bom_sheets`, `state::reads`). Shapes:
//! `docs/PROJECT_TAB.md`, "Commands".

use serde_json::{Value, json};
use signex_output::{BomOptions, ExportContext};
use signex_types::project::is_base_variant;

use super::bom_sheets::{BomSheets, read_bom_sheets};
use crate::app::Signex;
use crate::app::command::{CommandArgs, OperandValue};
use crate::app::handlers::menu::export::scope_over;
use crate::app::sheet_templates::TemplateSet;
use crate::app::state::ProjectId;
use crate::app::state::queries::QueryRefusal;
use crate::app::state::reads::StartPage;

fn text<'a>(args: &'a CommandArgs, name: &str) -> Option<&'a str> {
    match args.operand(name) {
        Some(OperandValue::Text(text)) => Some(text.as_str()),
        _ => None,
    }
}

impl Signex {
    /// `variant_bom {document, name?}`: the BOM lines of the project with
    /// `name` picked (`Base` is Base), as Open in BOM Studio opens them;
    /// none is the active variant.
    pub(crate) fn variant_bom(&mut self, args: &CommandArgs) -> Result<Value, QueryRefusal> {
        variant_bom(self, args)
    }

    /// The project's sheets as a BOM needs them, with the title block of an open
    /// sheet (`DocumentState::bom_source`), and where they start. Refused when one of
    /// them was not read: its parts would be missing from the BOM.
    fn project_parts_context(
        &self,
        id: ProjectId,
    ) -> Result<(ExportContext, StartPage), QueryRefusal> {
        project_parts_context(self, id)
    }
}

fn variant_bom(app: &mut Signex, args: &CommandArgs) -> Result<Value, QueryRefusal> {
    let id = app.rules_project_named(args)?;
    let project = app
        .document_state
        .project_by_id(id)
        .ok_or("the project is no longer open")?;
    let data = &project.data;
    let variant = match text(args, "name") {
        None => data.active_variant_name().to_string(),
        Some(name) if is_base_variant(name) => signex_types::project::BASE_VARIANT.to_string(),
        Some(name) => data
            .variant_definitions
            .iter()
            .find(|defined| defined.eq_ignore_ascii_case(name.trim()))
            .cloned()
            .ok_or_else(|| format!("the project has no variant named `{}`", name.trim()))?,
    };
    let path = project.path.display().to_string();
    let (ctx, start) = app.project_parts_context(id)?;
    let opts = BomOptions {
        active_variant: Some(variant.clone()).filter(|name| !is_base_variant(name)),
        ..BomOptions::default()
    };
    let scope = app.project_library_ids(Some(project));
    let (table, _) = app.bom_table_of(
        ctx,
        &opts,
        scope.as_ref(),
        app.document_state.active_path.as_deref(),
    );
    let lines: Vec<Value> = table
        .rows
        .iter()
        .map(|row| {
            json!({
                "designators": row.references,
                "quantity": row.fitted_qty,
                "name": row.name,
                "value": row.value,
                "footprint": row.footprint,
            })
        })
        .collect();
    let parts: u32 = table.rows.iter().map(|row| row.fitted_qty).sum();
    let mut answer = json!({
        "project": path,
        "variant": variant,
        "lines": lines,
        "parts": parts,
    });
    start.note_in(&mut answer);
    Ok(answer)
}

fn project_parts_context(
    app: &Signex,
    id: ProjectId,
) -> Result<(ExportContext, StartPage), QueryRefusal> {
    let docs = &app.document_state;
    let source = docs
        .bom_source(id)
        .ok_or("no sheet of the project is open; open one first (`open_document`)")?;
    let project = docs
        .project_by_id(id)
        .ok_or("the project is no longer open")?;
    let confine = app.read_confinement(project.dir());
    let BomSheets { start, pages, set } = read_bom_sheets(docs, project, confine.as_deref())?;
    // A BOM prints no frame: the cross-reference zones are not read.
    scope_over(docs, &source, &TemplateSet::default(), &pages, set)
        .map(|(ctx, _)| (ctx, start))
        .ok_or_else(|| "the project's sheets could not be read".into())
}
