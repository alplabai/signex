//! `place_sheet_symbol` from operands (#2199, decision comment 6769277106),
//! one undoable engine edit of the sheet; it writes and creates no file (a
//! sheet symbol only refers to its child file). Rules and refusals:
//! `docs/CLI.md`, "Placing parts and hierarchy". What its checks read from
//! disk (the child file, a link out of the project) is read off the UI thread
//! before it runs (`edit_reads`). `place_sheet_entry` and `sync_sheet_pins`
//! are planned in the core (`state/commands/`); this one still asks the
//! windows' hierarchies which sheets are above the edited one.

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use crate::app::engine_ids::app_ids;
use serde_json::{Value, json};
use signex_engine::Command;
use signex_types::schematic::ChildSheet;

use super::placement_operands::{Planned, RunShown, run_on_document, run_on_target_sheet, text};
use super::{CommandArgs, CommandOutcome, OperandValue};
use crate::app::Signex;
use crate::app::handlers::canvas::{reference_from, resolve_new_sheet_path};
use crate::app::sheet_hierarchy::CaseFold;
use crate::app::state::commands::sheet_entries::refuse_pin_ref;

use super::Ran;

/// `place_sheet_symbol start=x,y end=x,y name=.. file=.. [allow_merge=..]
/// [document=..]`.
pub(super) fn place_sheet_symbol(app: &mut Signex, args: &CommandArgs) -> Ran {
    place_and_answer(app, args, |app, sheet| {
        planned_sheet_symbol(app, sheet, args)
    })
}

/// Place what `plan` makes, one undo step of the core's (#2704), and answer
/// what it says.
fn place_and_answer(
    app: &mut Signex,
    args: &CommandArgs,
    plan: impl FnOnce(&Signex, &Path) -> Result<(Command, Value), String>,
) -> Ran {
    run_on_document(app, args, |app| {
        let landed = run_on_target_sheet(app, RunShown::COMMAND_OVERLAY_KEPT, |app, sheet| {
            let (command, kept) = plan(app, sheet)?;
            Ok(Planned {
                commands: vec![command],
                kept,
                step: None,
            })
        })?;
        if landed.changed {
            Ok(CommandOutcome::Answered(landed.kept))
        } else {
            Err("nothing was placed".to_string())
        }
    })
}

impl Signex {
    /// The child file `file` names from the folder of `sheet`, checked without
    /// a read: the project folder, the file's path and its reference. Refused
    /// unless it is a `.snxsch` inside the project folder.
    pub(super) fn child_file_target(
        &self,
        sheet: &Path,
        file: &str,
    ) -> Result<(PathBuf, PathBuf, String), String> {
        child_file_target(self, sheet, file)
    }

    /// The child file reference `file` on `sheet`:
    /// [`Self::child_file_target`], then the file rules of
    /// `signex_engine::check_sheet_file` (no link out of the project folder,
    /// not this sheet, one above it nor one that places it; unless
    /// `allow_merge`, no unreadable subtree and not placed already). Nothing
    /// is created or opened.
    pub(super) fn child_file_reference(
        &self,
        sheet: &Path,
        file: &str,
        allow_merge: bool,
    ) -> Result<String, String> {
        child_file_reference(self, sheet, file, allow_merge)
    }

    /// The keys of the sheets above `sheet`: in its project's hierarchy built
    /// from the project as the edit's checks read it (the closed sheets read
    /// before the edit ran, `edit_reads`), and in the hierarchy a window
    /// already holds for it (a sheet the project does not own yet).
    pub(super) fn sheets_above_edited(
        &self,
        sheet: &Path,
        fold: CaseFold,
    ) -> Result<HashSet<String>, String> {
        sheets_above_edited(self, sheet, fold)
    }

    /// The keys of the sheets above `sheet` in the hierarchy a window already
    /// holds for it (the Navigator's, built off the UI thread): no read. The
    /// first half of [`Self::sheets_above_edited`].
    fn sheets_above_known(&self, sheet: &Path, fold: CaseFold) -> HashSet<String> {
        sheets_above_known(self, sheet, fold)
    }

    /// The sheet symbol the operands describe, checked: corners, name and
    /// file, none taken on `sheet`.
    fn new_sheet_symbol(
        &self,
        sheet: &Path,
        args: &CommandArgs,
        allow_merge: bool,
    ) -> Result<ChildSheet, String> {
        new_sheet_symbol(self, sheet, args, allow_merge)
    }
}

fn child_file_target(
    app: &Signex,
    sheet: &Path,
    file: &str,
) -> Result<(PathBuf, PathBuf, String), String> {
    let docs = &app.document_state;
    let parent_dir = sheet.parent().unwrap_or_else(|| Path::new(""));
    let project = docs.document_project(sheet);
    let project_dir: PathBuf =
        project.map_or_else(|| parent_dir.to_path_buf(), |p| p.dir().to_path_buf());
    let fold = crate::app::state::project_case::fold_of(project);
    let path = resolve_new_sheet_path(parent_dir, &project_dir, file, fold)
        .map_err(|why| format!("`file`: {why}"))?;
    let reference = reference_from(parent_dir, &path, fold);
    Ok((project_dir, path, reference))
}

fn child_file_reference(
    app: &Signex,
    sheet: &Path,
    file: &str,
    allow_merge: bool,
) -> Result<String, String> {
    let (_, path, reference) = app.child_file_target(sheet, file)?;
    app.check_sheet_symbol_file(sheet, &path, allow_merge)?;
    Ok(reference)
}

fn sheets_above_edited(
    app: &Signex,
    sheet: &Path,
    fold: CaseFold,
) -> Result<HashSet<String>, String> {
    let mut above = app.sheets_above_known(sheet, fold);
    if app.document_state.document_project(sheet).is_none() {
        return Ok(above);
    }
    let set = app.document_state.edit_project_set(sheet)?;
    let docs = &app.document_state;
    let root = crate::app::project_sheets::resolve_netlist_root_for(docs, sheet);
    let hierarchy = crate::app::sheet_hierarchy::build_sheet_hierarchy(
        &set.sheets,
        &set.unreadable,
        &root,
        &set.pages_outside_the_hierarchy,
        set.fold,
    );
    above.extend(hierarchy.sheets_above(sheet, fold));
    Ok(above)
}

fn sheets_above_known(app: &Signex, sheet: &Path, fold: CaseFold) -> HashSet<String> {
    app.hierarchy_describing(sheet)
        .map(|(h, _)| h.sheets_above(sheet, fold))
        .unwrap_or_default()
}

fn new_sheet_symbol(
    app: &Signex,
    sheet: &Path,
    args: &CommandArgs,
    allow_merge: bool,
) -> Result<ChildSheet, String> {
    refuse_pin_ref(&args.operands.values, "start")?;
    refuse_pin_ref(&args.operands.values, "end")?;
    let (start, end) = (
        app.grid_point(sheet, args, "start")?,
        app.grid_point(sheet, args, "end")?,
    );
    let name = text(args, "name")?.trim().to_string();
    let filename = app.child_file_reference(sheet, &text(args, "file")?, allow_merge)?;
    let document = (app.document_state.engines.get(sheet))
        .ok_or("no schematic is open")?
        .document();
    if document.child_sheets.iter().any(|c| c.name == name) {
        return Err(format!("a sheet symbol `{name}` is already on this sheet"));
    }
    if let Some(other) = signex_engine::other_sheet_symbol_using_file(
        &document.child_sheets,
        uuid::Uuid::nil(),
        &filename,
    ) {
        return Err(format!(
            "sheet symbol `{}` already refers to {filename}; one file is placed once",
            other.name
        ));
    }
    let Some(child_sheet) =
        signex_engine::child_sheet_from_corners(start, end, &name, &mut app_ids())
    else {
        return Err(format!(
            "each edge must be at least {} mm",
            signex_engine::MIN_CHILD_SHEET_EDGE_MM
        ));
    };
    Ok(ChildSheet {
        filename,
        ..child_sheet
    })
}

/// The new sheet symbol's command on `sheet`, checked, and what the command
/// answers.
fn planned_sheet_symbol(
    app: &Signex,
    sheet: &Path,
    args: &CommandArgs,
) -> Result<(Command, Value), String> {
    let allow_merge = matches!(args.operand("allow_merge"), Some(OperandValue::Bool(true)));
    let docs = &app.document_state;
    let child_sheet = app.new_sheet_symbol(sheet, args, allow_merge)?;
    let (id, at, size) = (child_sheet.uuid, child_sheet.position, child_sheet.size);
    let (name, filename) = (child_sheet.name.clone(), child_sheet.filename.clone());
    let command = Command::PlaceChildSheet { child_sheet };
    docs.refuse_contacts(sheet, std::slice::from_ref(&command), "sheet symbol")?;
    if !allow_merge {
        let (_, path, _) = app.child_file_target(sheet, &text(args, "file")?)?;
        app.refuse_child_names(sheet, &command, &path, at)?;
    }
    let answer = json!({
        "id": id.to_string(),
        "name": name,
        "file": filename,
        "at": [at.x, at.y],
        "size": [size.0, size.1],
    });
    Ok((command, answer))
}
