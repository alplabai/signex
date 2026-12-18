//! The hierarchy edits from operands (#2199, decision comment 6769277106):
//! `place_sheet_symbol`, `place_sheet_entry` and `sync_sheet_pins`. Each is one
//! undoable engine edit of the sheet; none writes or creates a file (a sheet
//! symbol only refers to its child file). Rules and refusals: `docs/CLI.md`,
//! "Placing parts and hierarchy". What their checks read from disk (a child
//! file, a link out of the project) is read off the UI thread before they run
//! (`edit_reads`).

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use crate::app::engine_ids::app_ids;
use serde_json::json;
use signex_engine::Command;
use signex_types::schematic::{ChildSheet, normalize_port_name};

use super::placement_operands::{run_edit, text};
use super::{CommandArgs, CommandOutcome, OperandValue};
use crate::app::Signex;
use crate::app::handlers::canvas::{reference_from, resolve_new_sheet_path};
use crate::app::mutation_gateway::MutationOutcome as Applied;
use crate::app::sheet_hierarchy::CaseFold;

use super::Ran;

/// `place_sheet_symbol start=x,y end=x,y name=.. file=.. [allow_merge=..]
/// [document=..]`.
pub(super) fn place_sheet_symbol(app: &mut Signex, args: &CommandArgs) -> Ran {
    run_edit(app, args, |app| app.place_sheet_symbol_from_operands(args))
}

/// `place_sheet_entry sheet=.. at=x,y name=.. [direction=..] [document=..]`.
pub(super) fn place_sheet_entry(app: &mut Signex, args: &CommandArgs) -> Ran {
    run_edit(app, args, |app| app.place_sheet_entry_from_operands(args))
}

/// `sync_sheet_pins sheet=.. [document=..]`.
pub(super) fn sync_sheet_pins(app: &mut Signex, args: &CommandArgs) -> Ran {
    run_edit(app, args, |app| app.sync_sheet_pins_from_operands(args))
}

/// A point operand that must be a coordinate: a pin reference names a pin's
/// tip, which is no corner or border point of a sheet symbol.
pub(super) fn refuse_pin_ref(args: &CommandArgs, name: &str) -> Result<(), String> {
    match args.operand(name) {
        Some(OperandValue::PinRef { .. }) => Err(format!(
            "`{name}` is a coordinate here, not a pin reference"
        )),
        _ => Ok(()),
    }
}

pub(super) fn applied(outcome: Applied, reason: Option<String>) -> Result<(), String> {
    match outcome {
        Applied::Changed => Ok(()),
        Applied::Unchanged => Err("nothing was placed".to_string()),
        Applied::Failed => Err(reason.unwrap_or_else(|| "the engine refused the edit".into())),
    }
}

/// The entry `name` on `symbol` at `at`: a new name, on the border (away
/// from the corners), with a known `direction`.
fn checked_entry(
    symbol: &ChildSheet,
    at: signex_types::schematic::Point,
    name: &str,
    direction: Option<&str>,
    sheet_name: &str,
) -> Result<signex_types::schematic::SheetPin, String> {
    let Some(wanted) = normalize_port_name(name) else {
        return Err("`name` is empty".to_string());
    };
    if symbol
        .pins
        .iter()
        .any(|p| normalize_port_name(&p.name) == Some(wanted))
    {
        return Err(format!(
            "sheet `{sheet_name}` already has an entry `{wanted}`"
        ));
    }
    let pin = signex_engine::new_sheet_entry(symbol, at, name, direction, &mut app_ids());
    if signex_net::pt_key(&pin.position) != signex_net::pt_key(&at) {
        return Err(format!(
            "{},{} is not on the border of sheet `{sheet_name}` (away from its corners); the nearest border point is {},{}",
            at.x, at.y, pin.position.x, pin.position.y
        ));
    }
    if let Some(given) = direction
        && given.trim().to_ascii_lowercase() != pin.direction
    {
        return Err(format!(
            "`direction` must be input, output, bidirectional, tri_state or passive, not `{given}`"
        ));
    }
    Ok(pin)
}

/// The names of `list` that `keep` keeps, sorted.
fn names(list: &[String], keep: impl Fn(&String) -> bool) -> Vec<String> {
    let mut kept: Vec<String> = list.iter().filter(|n| keep(n)).cloned().collect();
    kept.sort_unstable();
    kept
}

impl Signex {
    /// The one sheet symbol named `name` on the sheet an edit acts on.
    pub(super) fn sheet_symbol_named(&self, name: &str) -> Result<&ChildSheet, String> {
        sheet_symbol_named(self, name)
    }

    /// The child file `file` names from the sheet's folder, checked without a
    /// read: the project folder, the file's path and its reference. Refused
    /// unless it is a `.snxsch` inside the project folder.
    pub(super) fn child_file_target(
        &self,
        file: &str,
    ) -> Result<(PathBuf, PathBuf, String), String> {
        child_file_target(self, file)
    }

    /// The child file reference `file`: [`Self::child_file_target`], then the
    /// file rules of `signex_engine::check_sheet_file` (no link out of the
    /// project folder, not this sheet, one above it nor one that places it;
    /// unless `allow_merge`, no unreadable subtree and not placed already).
    /// Nothing is created or opened.
    pub(super) fn child_file_reference(
        &self,
        file: &str,
        allow_merge: bool,
    ) -> Result<String, String> {
        child_file_reference(self, file, allow_merge)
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
    /// file, none taken on this sheet.
    fn new_sheet_symbol(
        &self,
        args: &CommandArgs,
        allow_merge: bool,
    ) -> Result<ChildSheet, String> {
        new_sheet_symbol(self, args, allow_merge)
    }

    fn place_sheet_symbol_from_operands(
        &mut self,
        args: &CommandArgs,
    ) -> Result<CommandOutcome, String> {
        place_sheet_symbol_from_operands(self, args)
    }

    fn place_sheet_entry_from_operands(
        &mut self,
        args: &CommandArgs,
    ) -> Result<CommandOutcome, String> {
        place_sheet_entry_from_operands(self, args)
    }

    fn sync_sheet_pins_from_operands(
        &mut self,
        args: &CommandArgs,
    ) -> Result<CommandOutcome, String> {
        sync_sheet_pins_from_operands(self, args)
    }
}

fn sheet_symbol_named<'app>(app: &'app Signex, name: &str) -> Result<&'app ChildSheet, String> {
    let engine = app
        .document_state
        .edit_engine()
        .ok_or("no schematic is open")?;
    let found: Vec<&ChildSheet> = engine
        .document()
        .child_sheets
        .iter()
        .filter(|c| c.name == name)
        .collect();
    match found.as_slice() {
        [only] => Ok(only),
        [] => Err(format!("no sheet symbol `{name}` on this sheet")),
        many => Err(format!(
            "{} sheet symbols on this sheet are named `{name}`; rename one first",
            many.len()
        )),
    }
}

fn child_file_target(app: &Signex, file: &str) -> Result<(PathBuf, PathBuf, String), String> {
    let docs = &app.document_state;
    let sheet = docs.edit_path().ok_or("no schematic is open")?;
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

fn child_file_reference(app: &Signex, file: &str, allow_merge: bool) -> Result<String, String> {
    let (_, path, reference) = app.child_file_target(file)?;
    app.check_sheet_symbol_file(&path, allow_merge)?;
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
    let set = app.edit_project_set(sheet)?;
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
    args: &CommandArgs,
    allow_merge: bool,
) -> Result<ChildSheet, String> {
    refuse_pin_ref(args, "start")?;
    refuse_pin_ref(args, "end")?;
    let (start, end) = (app.grid_point(args, "start")?, app.grid_point(args, "end")?);
    let name = text(args, "name")?.trim().to_string();
    let filename = app.child_file_reference(&text(args, "file")?, allow_merge)?;
    let sheet = app
        .document_state
        .edit_engine()
        .ok_or("no schematic is open")?
        .document();
    if sheet.child_sheets.iter().any(|c| c.name == name) {
        return Err(format!("a sheet symbol `{name}` is already on this sheet"));
    }
    if let Some(other) = signex_engine::other_sheet_symbol_using_file(
        &sheet.child_sheets,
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

fn place_sheet_symbol_from_operands(
    app: &mut Signex,
    args: &CommandArgs,
) -> Result<CommandOutcome, String> {
    let allow_merge = matches!(args.operand("allow_merge"), Some(OperandValue::Bool(true)));
    let child_sheet = app.new_sheet_symbol(args, allow_merge)?;
    let (id, at, size) = (child_sheet.uuid, child_sheet.position, child_sheet.size);
    let (name, filename) = (child_sheet.name.clone(), child_sheet.filename.clone());
    let command = Command::PlaceChildSheet { child_sheet };
    app.refuse_contacts(std::slice::from_ref(&command), "sheet symbol")?;
    if !allow_merge {
        let (_, path, _) = app.child_file_target(&text(args, "file")?)?;
        app.refuse_child_names(&command, &path, at)?;
    }
    let (outcome, reason) = app.apply_engine_commands_reporting(vec![command], false, true);
    applied(outcome, reason)?;
    Ok(CommandOutcome::Answered(json!({
        "id": id.to_string(),
        "name": name,
        "file": filename,
        "at": [at.x, at.y],
        "size": [size.0, size.1],
    })))
}

fn place_sheet_entry_from_operands(
    app: &mut Signex,
    args: &CommandArgs,
) -> Result<CommandOutcome, String> {
    refuse_pin_ref(args, "at")?;
    let at = app.grid_point(args, "at")?;
    let sheet_name = text(args, "sheet")?;
    let name = text(args, "name")?;
    let direction = text(args, "direction").ok();
    let symbol = app.sheet_symbol_named(&sheet_name)?;
    let pin = checked_entry(symbol, at, &name, direction.as_deref(), &sheet_name)?;
    let entry = json!({
        "sheet": sheet_name,
        "name": pin.name,
        "direction": pin.direction,
        "at": [pin.position.x, pin.position.y],
    });
    let command = Command::PlaceSheetPin {
        sheet_id: symbol.uuid,
        pin,
    };
    app.refuse_contacts(std::slice::from_ref(&command), "sheet entry")?;
    let (outcome, reason) = app.apply_engine_commands_reporting(vec![command], false, true);
    applied(outcome, reason)?;
    Ok(CommandOutcome::Answered(entry))
}

fn sync_sheet_pins_from_operands(
    app: &mut Signex,
    args: &CommandArgs,
) -> Result<CommandOutcome, String> {
    let sheet_name = text(args, "sheet")?;
    let filename = app.sheet_symbol_named(&sheet_name)?.filename.clone();
    // The child file was read before the edit ran.
    let load = |path: &Path| app.prefetched_sheet(path);
    let sync = app.prepare_child_file_sync(&filename, &load)?;
    let command = sync.command();
    app.refuse_contacts(std::slice::from_ref(&command), "synced entries")?;
    let (outcome, reason) = app.apply_engine_commands_reporting(vec![command], true, true);
    let before = sync.names_before.clone();
    let after = app.pin_names_for(&filename);
    match outcome {
        Applied::Failed => {
            return Err(reason.unwrap_or_else(|| "the engine refused the sync".into()));
        }
        Applied::Changed | Applied::Unchanged => app.report_file_sync(&sync),
    }
    Ok(CommandOutcome::Answered(json!({
        "sheet": sheet_name,
        "file": filename,
        "added": names(&after, |n| !before.contains(n)),
        "removed": names(&before, |n| !after.contains(n)),
        "kept": names(&after, |n| before.contains(n)),
    })))
}
