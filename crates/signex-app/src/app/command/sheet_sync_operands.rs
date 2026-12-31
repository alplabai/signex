//! Bottom-up hierarchy from operands (#1276): `create_sheet_symbol_from_sheet`
//! and `sync_sheet_entries`, the non-interactive forms of Design ▸ Create
//! Sheet Symbol From Sheet and Design ▸ Synchronize Sheet Entries and Ports.
//! The same engine rules as the dialog (`signex_engine::sheet_sync`), applied
//! at once. What they read from disk (the sheet file, the child file, a link
//! out of the project) is read off the UI thread before they run
//! (`edit_reads`). Rules and refusals: `docs/CLI.md`, "Bottom-up hierarchy".

use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};

use serde_json::{Value, json};
use signex_engine::{Command, SheetSyncDirection, SheetSyncPreview};
use signex_types::schematic::{ChildSheet, SchematicSheet};

use super::placement_extras_operands::path_operand;
use super::placement_operands::{RunShown, run_edit, text};
use super::{CommandArgs, CommandOutcome, OperandValue};
use crate::app::handlers::dock::row_edit::row_edit_reporting;
use crate::app::project_sheets::resolve_child_reference_quiet;
use crate::app::sheet_write::{SheetWrite, SheetWriteRefusal};
use crate::app::state::commands::sheet_entries::{refuse_pin_ref, sheet_symbol_named};
use crate::app::{Signex, UndoGroupKind};

use super::Ran;

/// `create_sheet_symbol_from_sheet path=<.snxsch> [at=x,y] [allow_merge=..]
/// [document=..]`.
pub(super) fn create_sheet_symbol_from_sheet(app: &mut Signex, args: &CommandArgs) -> Ran {
    run_edit(app, args, |app| app.symbol_from_sheet_from_operands(args))
}

/// `sync_sheet_entries symbol=<id or name> direction=to_symbol|to_sheet
/// [document=..]`.
pub(super) fn sync_sheet_entries(app: &mut Signex, args: &CommandArgs) -> Ran {
    run_edit(app, args, |app| app.sync_sheet_entries_from_operands(args))
}

/// The sheet symbol Create Sheet Symbol From Sheet placed.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct SymbolFromSheet {
    pub(crate) id: uuid::Uuid,
    pub(crate) name: String,
    /// The file reference it carries.
    pub(crate) reference: String,
    pub(crate) at: signex_types::schematic::Point,
    pub(crate) size: (f64, f64),
    /// Its sheet entries, one per port of the file.
    pub(crate) entries: Vec<String>,
}

impl SymbolFromSheet {
    /// What the operand form answers.
    fn answer(&self) -> Value {
        json!({
            "id": self.id.to_string(),
            "name": self.name,
            "file": self.reference,
            "at": [self.at.x, self.at.y],
            "size": [self.size.0, self.size.1],
            "entries": self.entries,
        })
    }
}

/// The `path` operand as the text `child_file_target` resolves.
pub(super) fn sheet_file_operand(args: &CommandArgs) -> Result<String, String> {
    path_operand(args).map(|path| path.to_string_lossy().into_owned())
}

fn direction_operand(args: &CommandArgs) -> Result<SheetSyncDirection, String> {
    match text(args, "direction")?.trim() {
        "to_symbol" => Ok(SheetSyncDirection::SheetToSymbol),
        "to_sheet" => Ok(SheetSyncDirection::SymbolToSheet),
        other => Err(format!(
            "`direction` must be to_symbol or to_sheet, not `{other}`"
        )),
    }
}

/// The answer's `added`, `removed` and `renamed` (`[{"from", "to"}]`).
fn preview_json(preview: &SheetSyncPreview) -> (Value, Value, Value) {
    let renamed: Vec<Value> = preview
        .renamed
        .iter()
        .map(|r| json!({"from": r.from, "to": r.to}))
        .collect();
    (
        json!(preview.added),
        json!(preview.removed),
        Value::Array(renamed),
    )
}

/// Why the grouped write to the child sheet changed nothing.
fn write_refusal(refusal: SheetWriteRefusal) -> String {
    match refusal {
        SheetWriteRefusal::Busy(path) => format!("{} is being saved or moved", path.display()),
        SheetWriteRefusal::ReadOnly(path) => format!("{} opens read-only", path.display()),
        SheetWriteRefusal::NotLoaded(path) => format!("{} could not be loaded", path.display()),
        SheetWriteRefusal::NotChanged(path) => format!("{} refused the change", path.display()),
    }
}

impl Signex {
    /// The sheet symbol `key` names on `sheet`: by id, else by its (unique)
    /// name.
    pub(super) fn sheet_symbol_by_key(
        &self,
        sheet: &Path,
        key: &str,
    ) -> Result<&ChildSheet, String> {
        sheet_symbol_by_key(self, sheet, key)
    }

    /// `create_sheet_symbol_from_sheet` from its operands:
    /// [`Self::place_symbol_from_sheet_file`], answered with the new symbol.
    fn symbol_from_sheet_from_operands(
        &mut self,
        args: &CommandArgs,
    ) -> Result<CommandOutcome, String> {
        symbol_from_sheet_from_operands(self, args)
    }

    /// Create Sheet Symbol From Sheet on `sheet`, the edit target, for the GUI
    /// and the operand form alike (one command id, one behaviour): the file
    /// rules (`check_sheet_file`: the project folder, a loop at any
    /// depth, and unless `allow_merge` an unreadable subtree and a file placed
    /// already), placed once on this sheet, the connection rule and, unless
    /// `allow_merge`, the frozen name rule; then one sheet symbol with an
    /// entry for every port of the file as one undo step. `at` left out puts
    /// it under the sheet's content. Reads nothing: what the checks need was
    /// read before (`edit_reads`).
    pub(crate) fn place_symbol_from_sheet_file(
        &mut self,
        sheet: &Path,
        file: &str,
        at: Option<signex_types::schematic::Point>,
        allow_merge: bool,
    ) -> Result<SymbolFromSheet, String> {
        place_symbol_from_sheet_file(self, sheet, file, at, allow_merge)
    }

    /// The dialog's Apply for `direction`, without the dialog: the changes
    /// worked out from the sheets as they are now, applied as one undo step.
    fn sync_sheet_entries_from_operands(
        &mut self,
        args: &CommandArgs,
    ) -> Result<CommandOutcome, String> {
        sync_sheet_entries_from_operands(self, args)
    }

    /// Sheet to symbol: the reconcile with the preview's renames on `sheet`,
    /// the edit target, under the connection rule.
    fn sync_entries_to_symbol(
        &mut self,
        sheet: &Path,
        symbol: &ChildSheet,
        child: &SchematicSheet,
        preview: &SheetSyncPreview,
    ) -> Result<(), String> {
        sync_entries_to_symbol(self, sheet, symbol, child, preview)
    }

    /// Symbol on `sheet` to its child: the port changes, left unsaved (a
    /// closed child goes to a tabless engine from the copy read for this
    /// edit). On its own, one undo step of the child; inside an edit list or
    /// an agent's one-step run, the child joins that step (#2501), so one
    /// undo reverts the parent and the child.
    fn sync_ports_to_sheet(
        &mut self,
        sheet: &Path,
        symbol: &ChildSheet,
        child_path: PathBuf,
        child: SchematicSheet,
        preview: &SheetSyncPreview,
    ) -> Result<(), String> {
        sync_ports_to_sheet(self, sheet, symbol, child_path, child, preview)
    }

    /// [`Self::sync_ports_to_sheet`] inside an agent step: the child joins the
    /// step (`join_agent_step`, the grouped write's checks) and the port
    /// changes go into its transaction, committed or rolled back with the
    /// step's other sheets. A transaction that is not an agent step's keeps
    /// the refusal: nothing would commit the child.
    fn sync_ports_in_agent_step(
        &mut self,
        symbol: &ChildSheet,
        child_path: &Path,
        child: &SchematicSheet,
        preview: &SheetSyncPreview,
    ) -> Result<(), String> {
        sync_ports_in_agent_step(self, symbol, child_path, child, preview)
    }
}

fn sheet_symbol_by_key<'app>(
    app: &'app Signex,
    sheet: &Path,
    key: &str,
) -> Result<&'app ChildSheet, String> {
    let engine = (app.document_state.engines.get(sheet)).ok_or("no schematic is open")?;
    let Ok(id) = uuid::Uuid::parse_str(key.trim()) else {
        return sheet_symbol_named(engine.document(), key);
    };
    engine
        .document()
        .child_sheets
        .iter()
        .find(|c| c.uuid == id)
        .ok_or_else(|| format!("no sheet symbol `{key}` on this sheet"))
}

/// The sheet the command acts on, read once; its steps are told.
fn edited_sheet(app: &Signex) -> Result<PathBuf, String> {
    let sheet = app.document_state.edit_path();
    Ok(sheet.ok_or("no schematic is open")?.to_path_buf())
}

fn symbol_from_sheet_from_operands(
    app: &mut Signex,
    args: &CommandArgs,
) -> Result<CommandOutcome, String> {
    let allow_merge = matches!(args.operand("allow_merge"), Some(OperandValue::Bool(true)));
    let file = sheet_file_operand(args)?;
    let sheet = edited_sheet(app)?;
    let at = match args.operand("at") {
        Some(_) => {
            refuse_pin_ref(&args.operands.values, "at")?;
            Some(app.grid_point(&sheet, args, "at")?)
        }
        None => None,
    };
    let placed = app.place_symbol_from_sheet_file(&sheet, &file, at, allow_merge)?;
    Ok(CommandOutcome::Answered(placed.answer()))
}

fn place_symbol_from_sheet_file(
    app: &mut Signex,
    sheet: &Path,
    file: &str,
    at: Option<signex_types::schematic::Point>,
    allow_merge: bool,
) -> Result<SymbolFromSheet, String> {
    let reference = app.child_file_reference(sheet, file, allow_merge)?;
    let (_, path, _) = app.child_file_target(sheet, file)?;
    let child = app
        .document_state
        .prefetched_sheet(&path)?
        .ok_or_else(|| format!("there is no file at {}", path.display()))?;
    let document = (app.document_state.engines.get(sheet))
        .ok_or("no schematic is open")?
        .document();
    if let Some(other) = signex_engine::other_sheet_symbol_using_file(
        &document.child_sheets,
        uuid::Uuid::nil(),
        &reference,
    ) {
        return Err(format!(
            "sheet symbol `{}` already refers to {reference}; one file is placed once",
            other.name
        ));
    }
    let stem = path
        .file_stem()
        .map_or_else(|| "sheet".to_string(), |s| s.to_string_lossy().into_owned());
    let name = signex_engine::unused_sheet_symbol_name(document, &stem);
    let at = at.unwrap_or_else(|| signex_engine::sheet_symbol_spot(document));
    let symbol = signex_engine::sheet_symbol_from_sheet(
        &child,
        &reference,
        &name,
        at,
        &mut crate::app::engine_ids::app_ids(),
    );
    let placed = SymbolFromSheet {
        id: symbol.uuid,
        name,
        reference,
        at,
        size: symbol.size,
        entries: symbol.pins.iter().map(|p| p.name.clone()).collect(),
    };
    let command = Command::PlaceChildSheet {
        child_sheet: symbol,
    };
    let docs = &app.document_state;
    docs.refuse_contacts(sheet, std::slice::from_ref(&command), "sheet symbol")?;
    if !allow_merge {
        app.refuse_child_names(sheet, &command, &path, at)?;
    }
    if !row_edit_reporting(app, RunShown::COMMAND_OVERLAY_KEPT, vec![command])? {
        return Err("nothing was placed".to_string());
    }
    Ok(placed)
}

fn sync_sheet_entries_from_operands(
    app: &mut Signex,
    args: &CommandArgs,
) -> Result<CommandOutcome, String> {
    let direction = direction_operand(args)?;
    let sheet = edited_sheet(app)?;
    let key = text(args, "symbol")?;
    let symbol = app.sheet_symbol_by_key(&sheet, &key)?.clone();
    // Its child is a library sheet, which a sync never writes (#3511).
    if symbol.library_sheet.is_some() {
        return Err(format!(
            "sheet symbol `{}` is a device sheet symbol: its ports come from its library sheet",
            symbol.name
        ));
    }
    let dir = sheet.parent().unwrap_or_else(|| Path::new(""));
    let child_path = resolve_child_reference_quiet(dir, &symbol.filename).map_err(|_| {
        format!(
            "sheet symbol `{}` refers to no usable file (`{}`)",
            symbol.name, symbol.filename
        )
    })?;
    // The child file was read before the edit ran.
    let child = app
        .document_state
        .prefetched_sheet(&child_path)?
        .ok_or_else(|| format!("child schematic not found: {}", child_path.display()))?;
    let preview = match direction {
        SheetSyncDirection::SheetToSymbol => signex_engine::entry_changes_from_sheet(
            &symbol,
            &signex_engine::exposed_sheet_ports(&child),
        ),
        SheetSyncDirection::SymbolToSheet => {
            signex_engine::port_changes_from_symbol(&symbol, &child)
        }
    };
    if !preview.is_empty() {
        match direction {
            SheetSyncDirection::SheetToSymbol => {
                app.sync_entries_to_symbol(&sheet, &symbol, &child, &preview)?;
            }
            SheetSyncDirection::SymbolToSheet => {
                app.sync_ports_to_sheet(&sheet, &symbol, child_path, child, &preview)?;
            }
        }
    }
    let (added, removed, renamed) = preview_json(&preview);
    Ok(CommandOutcome::Answered(json!({
        "symbol": symbol.uuid.to_string(),
        "name": symbol.name,
        "file": symbol.filename,
        "direction": match direction {
            SheetSyncDirection::SheetToSymbol => "to_symbol",
            SheetSyncDirection::SymbolToSheet => "to_sheet",
        },
        "added": added,
        "removed": removed,
        "renamed": renamed,
    })))
}

fn sync_entries_to_symbol(
    app: &mut Signex,
    sheet: &Path,
    symbol: &ChildSheet,
    child: &SchematicSheet,
    preview: &SheetSyncPreview,
) -> Result<(), String> {
    let docs = &app.document_state;
    let parent = (docs.engines.get(sheet))
        .ok_or("no schematic is open")?
        .document();
    let ports = signex_engine::ports_for_pin_sync(child, parent, &symbol.filename);
    let command = signex_engine::sync_from_sheet_command(symbol, ports, preview);
    docs.refuse_contacts(sheet, std::slice::from_ref(&command), "synced entries")?;
    row_edit_reporting(app, RunShown::COMMAND, vec![command]).map(|_| ())
}

fn sync_ports_to_sheet(
    app: &mut Signex,
    sheet: &Path,
    symbol: &ChildSheet,
    child_path: PathBuf,
    child: SchematicSheet,
    preview: &SheetSyncPreview,
) -> Result<(), String> {
    if (app.document_state.engines.get(sheet)).is_some_and(|engine| engine.in_transaction()) {
        return app.sync_ports_in_agent_step(symbol, &child_path, &child, preview);
    }
    let loaded: HashMap<PathBuf, SchematicSheet> =
        if app.document_state.engines.contains_key(&child_path) {
            HashMap::new()
        } else {
            HashMap::from([(child_path.clone(), child)])
        };
    let write = SheetWrite {
        label: "sync_sheet_entries",
        outcome: "synced",
        kind: UndoGroupKind::SheetEntrySync,
        loaded: &loaded,
    };
    app.write_sheets_as_group(&write, BTreeMap::from([(child_path, ())]), |document, _| {
        signex_engine::port_sync_commands(
            document,
            symbol,
            preview,
            &mut crate::app::engine_ids::app_ids(),
        )
    })
    .map(|_| ())
    .map_err(write_refusal)
}

fn sync_ports_in_agent_step(
    app: &mut Signex,
    symbol: &ChildSheet,
    child_path: &Path,
    child: &SchematicSheet,
    preview: &SheetSyncPreview,
) -> Result<(), String> {
    if app.document_state.agent_edits.target.is_none() {
        return Err(
                "direction=to_sheet edits the child sheet, which this edit's undo step does not cover; run it as a command of its own"
                    .to_string(),
            );
    }
    let path = app.join_agent_step("sync_sheet_entries", child_path, Some(child))?;
    let Some(engine) = app.document_state.engines.get_mut(&path) else {
        return Err(format!("{} could not be loaded", path.display()));
    };
    let batch = signex_engine::port_sync_commands(
        engine.document(),
        symbol,
        preview,
        &mut crate::app::engine_ids::app_ids(),
    );
    // An error leaves the child's transaction failed: the step rolls back.
    engine
        .execute_batch(batch)
        .map(|_| ())
        .map_err(|error| format!("{} refused the change: {error}", path.display()))
}
