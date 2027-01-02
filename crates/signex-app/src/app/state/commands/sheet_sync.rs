//! `sync_sheet_entries symbol=<id or name> direction=to_symbol|to_sheet`
//! (#1276): the non-interactive form of Design ▸ Synchronize Sheet Entries and
//! Ports. The same engine rules as the dialog (`signex_engine::sheet_sync`),
//! worked out from the sheets as they are now. `to_symbol` edits the sheet of
//! the call; `to_sheet` edits the child, which the call does not name, and is
//! a plan of its own. Rules: `docs/CLI.md`, "Bottom-up hierarchy".

use std::path::{Path, PathBuf};

use serde_json::{Value, json};
use signex_engine::{Command, SheetSyncDirection, SheetSyncPreview};
use signex_types::schematic::{ChildSheet, SchematicSheet};
use uuid::Uuid;

use super::edit_sheet::plan_as_on_edit_sheet;
use super::sheet_entries::sheet_symbol_named;
use super::{
    AskedAs, CommandCall, CommandPlan, PlanRefusal, RunShown, SheetAnswer, SheetPlan, text,
};
use crate::app::core::operand_value::OperandValues;
use crate::app::project_sheets::resolve_child_reference_quiet;
use crate::app::state::DocumentState;

/// The ports of a child sheet made to follow the entries of its symbol.
/// Nothing is written to disk: the child is left unsaved.
#[derive(Debug)]
pub(crate) struct ChildPortsPlan {
    /// The sheet that holds the symbol. It does not change, and has to take
    /// an edit.
    pub(crate) parent: PathBuf,
    pub(crate) child: PathBuf,
    /// The child as the plan read it, for one that no engine holds.
    pub(crate) read: Box<SchematicSheet>,
    pub(crate) symbol: Box<ChildSheet>,
    /// What differs; never empty.
    pub(crate) changes: SheetSyncPreview,
    pub(crate) answer: Value,
}

impl DocumentState {
    pub(super) fn plan_sync_sheet_entries(
        &self,
        call: &CommandCall,
        operands: &OperandValues,
    ) -> Result<CommandPlan, PlanRefusal> {
        plan_as_on_edit_sheet(call, operands, |sheet| {
            let direction = direction(operands)?;
            let parent = (self.engines.get(sheet))
                .ok_or_else(|| "no schematic is open".to_string())?
                .document();
            let symbol = symbol_by_key(parent, text(operands, "symbol")?)?;
            let (path, child) = self.synced_child(sheet, symbol)?;
            let changes = match direction {
                SheetSyncDirection::SheetToSymbol => signex_engine::entry_changes_from_sheet(
                    symbol,
                    &signex_engine::exposed_sheet_ports(&child),
                ),
                SheetSyncDirection::SymbolToSheet => {
                    signex_engine::port_changes_from_symbol(symbol, &child)
                }
            };
            let answer = answer(symbol, direction, &changes);
            if direction == SheetSyncDirection::SymbolToSheet && !changes.is_empty() {
                return Ok(CommandPlan::ChildPorts(ChildPortsPlan {
                    parent: sheet.to_path_buf(),
                    child: path,
                    read: Box::new(child),
                    symbol: Box::new(symbol.clone()),
                    changes,
                    answer,
                }));
            }
            let commands = if changes.is_empty() {
                Vec::new()
            } else {
                let ports = signex_engine::ports_for_pin_sync(&child, parent, &symbol.filename);
                let command = signex_engine::sync_from_sheet_command(symbol, ports, &changes);
                self.refuse_contacts(sheet, std::slice::from_ref(&command), "synced entries")?;
                vec![command]
            };
            Ok(CommandPlan::Sheet(entries_plan(sheet, commands, answer)))
        })
    }

    /// The child sheet of `symbol` on `sheet`, and its path: open, else as it
    /// was read before the command ran.
    fn synced_child(
        &self,
        sheet: &Path,
        symbol: &ChildSheet,
    ) -> Result<(PathBuf, SchematicSheet), String> {
        // Its child is a library sheet, which a sync never writes (#3511).
        if symbol.library_sheet.is_some() {
            return Err(format!(
                "sheet symbol `{}` is a device sheet symbol: its ports come from its library sheet",
                symbol.name
            ));
        }
        let dir = sheet.parent().unwrap_or_else(|| Path::new(""));
        let path = resolve_child_reference_quiet(dir, &symbol.filename).map_err(|_| {
            format!(
                "sheet symbol `{}` refers to no usable file (`{}`)",
                symbol.name, symbol.filename
            )
        })?;
        self.refuse_child_place(&path)?;
        let child = (self.prefetched_child(sheet, &path)?)
            .ok_or_else(|| format!("child schematic not found: {}", path.display()))?;
        Ok((path, child))
    }
}

fn entries_plan(sheet: &Path, commands: Vec<Command>, answer: Value) -> SheetPlan {
    SheetPlan {
        sheet: sheet.to_path_buf(),
        commands,
        answer: SheetAnswer::Planned(answer),
        shown: RunShown::COMMAND,
        asked: AskedAs::Operands,
        notices: Vec::new(),
    }
}

fn direction(operands: &OperandValues) -> Result<SheetSyncDirection, String> {
    match text(operands, "direction")?.trim() {
        "to_symbol" => Ok(SheetSyncDirection::SheetToSymbol),
        "to_sheet" => Ok(SheetSyncDirection::SymbolToSheet),
        other => Err(format!(
            "`direction` must be to_symbol or to_sheet, not `{other}`"
        )),
    }
}

/// The sheet symbol `key` names on `sheet`: by id, else by its (unique) name.
fn symbol_by_key<'a>(sheet: &'a SchematicSheet, key: &str) -> Result<&'a ChildSheet, String> {
    let Ok(id) = Uuid::parse_str(key.trim()) else {
        return sheet_symbol_named(sheet, key);
    };
    (sheet.child_sheets.iter())
        .find(|c| c.uuid == id)
        .ok_or_else(|| format!("no sheet symbol `{key}` on this sheet"))
}

fn answer(symbol: &ChildSheet, direction: SheetSyncDirection, changes: &SheetSyncPreview) -> Value {
    let renamed: Vec<Value> = (changes.renamed.iter())
        .map(|r| json!({"from": r.from, "to": r.to}))
        .collect();
    json!({
        "symbol": symbol.uuid.to_string(),
        "name": symbol.name,
        "file": symbol.filename,
        "direction": match direction {
            SheetSyncDirection::SheetToSymbol => "to_symbol",
            SheetSyncDirection::SymbolToSheet => "to_sheet",
        },
        "added": changes.added,
        "removed": changes.removed,
        "renamed": renamed,
    })
}
