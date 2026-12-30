//! The snippet and template commands from their operands (#1283):
//! `save_snippet name=.. [scope=..] [ids=..] [document=..] [overwrite=..]`,
//! `place_snippet name=.. [scope=..] at=x,y [document=..]`, and the queries
//! `list_snippets` and `list_templates [kind=..]`. A snippet is placed as a
//! design block (`placement_extras_operands`); its file is read off the UI
//! thread first (`edit_reads`), and a save or a listing is answered when its
//! file work lands.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use crate::app::engine_ids::app_ids;
use serde_json::json;
use signex_types::reuse::{ReuseKind, ReuseScope};
use signex_types::schematic::SchematicSheet;

use super::document_operands::named_sheet;
use super::part_operands::place_from_payload;
use super::placement_operands::run_on_document;
use super::queries::{refused, text_operand};
use super::{CommandArgs, CommandOutcome, OperandValue};
use crate::app::Signex;
use crate::app::design_reuse::{self, ListAnswer, SavedSnippet};
use crate::keymap::AppCommandId;

use super::Ran;

/// The `scope` operand; `project` when left out.
pub(super) fn scope_operand(args: &CommandArgs) -> Result<ReuseScope, String> {
    design_reuse::scope_of(text_operand(args, "scope"))
}

/// The snippet `name` of `scope` an edit of `sheet` names: its scope, its
/// checked name and its file. Reads no disk.
pub(super) fn snippet_file(
    app: &Signex,
    args: &CommandArgs,
    sheet: &Path,
) -> Result<(ReuseScope, String, PathBuf), String> {
    let scope = scope_operand(args)?;
    let name = design_reuse::checked_name(text_operand(args, "name").unwrap_or(""), "snippet")?;
    let root = app.reuse_root(scope, Some(sheet))?;
    let file = ReuseKind::Snippet.entry_path(&root, &name);
    Ok((scope, name, file))
}

/// `place_snippet name=.. [scope=..] at=x,y [document=..]`: the snippet
/// placed with its centre on `at` as one undo step; answers with what was
/// placed.
pub(super) fn place_snippet(app: &mut Signex, args: &CommandArgs) -> Ran {
    run_on_document(app, args, |app| {
        let (_, answer) = place_from_payload(app, |app| {
            let sheet = app
                .document_state
                .edit_path()
                .map(Path::to_path_buf)
                .ok_or("no schematic is open")?;
            let (scope, name, file) = snippet_file(app, args, &sheet)?;
            let docs = &app.document_state;
            let file = (docs.prefetched_snippet_file(&file).cloned())
                .unwrap_or_else(|| app.reuse_file(ReuseKind::Snippet, &file));
            let at = app.grid_point(args, "at")?;
            let read = app
                .document_state
                .prefetched_sheet(&file)?
                .ok_or_else(|| format!("the {} has no snippet named {name}", scope.token()))?;
            let block = app.design_block_from(&file, Ok(Arc::new(read)))?;
            let answer = json!({
                "name": name,
                "scope": scope.token(),
                "file": file,
                "placed": block.copied.payload.item_count(),
                "skipped_sheet_symbols": block.skipped_sheet_symbols,
            });
            Ok((app.fragment_commands(&block.copied, at)?, answer))
        })?;
        Ok(CommandOutcome::Answered(answer))
    })
}

/// `save_snippet name=.. [scope=..] [ids=..] [document=..]
/// [overwrite=..]`: the items `ids` names (the selection on the sheet in
/// view when left out) written as the snippet's file; answered when the
/// write lands.
pub(super) fn save_snippet(app: &mut Signex, args: &CommandArgs) -> Ran {
    let overwrite = matches!(args.operand("overwrite"), Some(OperandValue::Bool(true)));
    match snippet_to_save(app, args) {
        Ok((saved, text)) => app.start_snippet_write(args, saved, text, overwrite),
        Err(reason) => refused(reason),
    }
}

/// What `save_snippet` writes: the snippet and its file's text.
fn snippet_to_save(app: &Signex, args: &CommandArgs) -> Result<(SavedSnippet, String), String> {
    let sheet = match args.operand("document") {
        Some(_) => named_sheet(app, args, "a snippet")?,
        None => app
            .document_state
            .edit_path()
            .map(Path::to_path_buf)
            .ok_or("`save_snippet` needs a schematic sheet in view or the operand `document`")?,
    };
    let scope = scope_operand(args)?;
    let name = design_reuse::checked_name(text_operand(args, "name").unwrap_or(""), "snippet")?;
    let root = app.reuse_root(scope, Some(&sheet))?;
    let engine = app
        .document_state
        .engines
        .get(&sheet)
        .ok_or("the sheet is not open")?;
    let items = match args.targets("ids") {
        Some(ids) => ids
            .iter()
            .map(|id| {
                engine
                    .item_by_uuid(*id)
                    .ok_or_else(|| format!("no object {id} on the sheet"))
            })
            .collect::<Result<Vec<_>, _>>()?,
        None if app.document_state.active_path.as_deref() == Some(sheet.as_path()) => {
            app.interaction_state.active_canvas().selected.clone()
        }
        None => return Err("name the objects to save with `ids`".to_string()),
    };
    let fragment = engine
        .snippet_sheet(&items, &mut app_ids())
        .map_err(|error| format!("the snippet could not be made ({error})"))?
        .ok_or("nothing named can be saved as a snippet: name parts, wires, labels or text")?;
    let count = signex_engine::PlacementPayload::new(fragment.clone()).item_count();
    let text = snippet_text(fragment, &engine.document().paper_size)?;
    // A snippet of that name in any extension case is that file (#3756).
    let entry = ReuseKind::Snippet.entry_path(&root, &name);
    let saved = SavedSnippet {
        file: app.reuse_file(ReuseKind::Snippet, &entry),
        name,
        scope,
        items: count,
        document: sheet,
    };
    Ok((saved, text))
}

/// The file text of the snippet `fragment`: a sheet of its own, with the
/// header a new sheet has and the paper size of the sheet it came from.
fn snippet_text(fragment: SchematicSheet, paper_size: &str) -> Result<String, String> {
    let blank = crate::app::handlers::document_files::blank_schematic_sheet_for_new_doc();
    let sheet = SchematicSheet {
        version: blank.version,
        generator: blank.generator,
        generator_version: blank.generator_version,
        root_sheet_page: blank.root_sheet_page,
        paper_size: paper_size.to_string(),
        ..fragment
    };
    signex_types::format::SnxSchematic::new(sheet)
        .write_string()
        .map_err(|error| format!("the snippet could not be written out: {error}"))
}

impl Signex {
    /// `list_snippets`: the snippets of the project in view and of the
    /// user's library, answered when the folders are read.
    pub(super) fn list_snippets(&mut self, command: &AppCommandId, args: &CommandArgs) -> Ran {
        list_snippets(self, command, args)
    }

    /// `list_templates [kind=sheet|project]`: the sheet templates of the
    /// project in view and of the library, and the library's project
    /// templates, answered when the folders are read.
    pub(super) fn list_templates(&mut self, command: &AppCommandId, args: &CommandArgs) -> Ran {
        list_templates(self, command, args)
    }

    /// A command that names a snippet or a sheet template by name (#3756):
    /// the listing `list_snippets` or `list_templates` reads is started
    /// first, and the command runs again on it when it lands
    /// (`design_reuse::reuse_listed`), so the name finds its file in any
    /// extension case, a file made outside the app since included. From the
    /// person's own surfaces only Save as Snippet lists first. `None` runs it
    /// now: inside an edit list (the list listed first), or running again on
    /// the listing or on its reads (which it planned on the listing).
    pub(super) fn list_reuse_first(
        &mut self,
        command: &AppCommandId,
        args: &CommandArgs,
    ) -> Option<Ran> {
        list_reuse_first(self, command, args)
    }

    /// The folders a listing for `command` reads (#3756): those in view,
    /// and the folder a command that names a snippet or template by name
    /// names, which can be another project's.
    pub(crate) fn reuse_roots_for(
        &self,
        command: &AppCommandId,
        args: &CommandArgs,
    ) -> Vec<(ReuseScope, PathBuf)> {
        reuse_roots_for(self, command, args)
    }
}

fn list_snippets(app: &mut Signex, command: &AppCommandId, args: &CommandArgs) -> Ran {
    app.start_reuse_listing(
        command,
        args,
        vec![ReuseKind::Snippet],
        ListAnswer::Snippets,
    )
}

fn list_templates(app: &mut Signex, command: &AppCommandId, args: &CommandArgs) -> Ran {
    let kinds = match text_operand(args, "kind").map(str::trim) {
        None => vec![ReuseKind::SheetTemplate, ReuseKind::ProjectTemplate],
        Some("sheet") => vec![ReuseKind::SheetTemplate],
        Some("project") => vec![ReuseKind::ProjectTemplate],
        Some(other) => {
            return refused(format!("`kind` is `sheet` or `project`, not `{other}`"));
        }
    };
    app.start_reuse_listing(command, args, kinds, ListAnswer::Templates)
}

fn list_reuse_first(app: &mut Signex, command: &AppCommandId, args: &CommandArgs) -> Option<Ran> {
    let edits = &app.document_state.agent_edits;
    let listed_or_inside = edits.reuse_listing.is_some() || edits.reads.is_some();
    let view_lists = !args.context.from_view || command.as_str() == "save_snippet";
    if !view_lists || listed_or_inside || edits.target.is_some() {
        return None;
    }
    match named_reuse_kind(app, command, args)? {
        ReuseKind::Snippet => Some(app.list_snippets(command, args)),
        _ => Some(app.list_templates(command, args)),
    }
}

fn reuse_roots_for(
    app: &Signex,
    command: &AppCommandId,
    args: &CommandArgs,
) -> Vec<(ReuseScope, PathBuf)> {
    let mut roots = app.reuse_roots_in_view();
    for named in named_reuse_roots(app, command, args) {
        if !roots.contains(&named) {
            roots.push(named);
        }
    }
    roots
}

/// The folders a by-name `command` names its snippet or template in.
fn named_reuse_roots(
    app: &Signex,
    command: &AppCommandId,
    args: &CommandArgs,
) -> Vec<(ReuseScope, PathBuf)> {
    match command.as_str() {
        "save_snippet" | "place_snippet" => snippet_root(app, args, None).into_iter().collect(),
        "apply_edits" | "preview_edits" => super::agent_edits::listed_edits(app, args)
            .unwrap_or_default()
            .iter()
            .filter(|(id, ..)| matches!(id.as_str(), "place_snippet" | "save_snippet"))
            .filter_map(|(_, edit, sheet)| snippet_root(app, edit, Some(sheet.as_path())))
            .collect(),
        "new_schematic_sheet" => template_root(app, args).into_iter().collect(),
        _ => Vec::new(),
    }
}

/// The folder of the snippet `args` names: its scope's, for the sheet it
/// acts on (`sheet`, else its `document`, else the sheet in view).
fn snippet_root(
    app: &Signex,
    args: &CommandArgs,
    sheet: Option<&Path>,
) -> Option<(ReuseScope, PathBuf)> {
    let scope = scope_operand(args).ok()?;
    let sheet = match (sheet, args.operand("document")) {
        (Some(sheet), _) => sheet.to_path_buf(),
        (None, Some(_)) => named_sheet(app, args, "a snippet").ok()?,
        (None, None) => app.document_state.edit_path()?.to_path_buf(),
    };
    Some((scope, app.reuse_root(scope, Some(&sheet)).ok()?))
}

/// The project folder `new_schematic_sheet template=..` names its template
/// in when its `document` names a project; the others are in view.
fn template_root(app: &Signex, args: &CommandArgs) -> Option<(ReuseScope, PathBuf)> {
    if text_operand(args, "template").is_none() || scope_operand(args).ok()? != ReuseScope::Project
    {
        return None;
    }
    let Some(OperandValue::Document(target)) = args.operand("document") else {
        return None;
    };
    let project = app.project_named(target).ok()?;
    Some((ReuseScope::Project, project.dir().to_path_buf()))
}

/// The kind of store entry `command` names by name, if it names one.
fn named_reuse_kind(app: &Signex, command: &AppCommandId, args: &CommandArgs) -> Option<ReuseKind> {
    match command.as_str() {
        "save_snippet" | "place_snippet" => Some(ReuseKind::Snippet),
        "new_schematic_sheet" => text_operand(args, "template").map(|_| ReuseKind::SheetTemplate),
        "apply_edits" | "preview_edits" => super::agent_edits::listed_edits(app, args)?
            .iter()
            .any(|(id, ..)| matches!(id.as_str(), "place_snippet" | "save_snippet"))
            .then_some(ReuseKind::Snippet),
        _ => None,
    }
}
