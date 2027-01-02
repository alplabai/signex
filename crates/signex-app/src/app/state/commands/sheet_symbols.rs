//! `place_sheet_symbol start=.. end=.. name=.. file=..` (#2199, decision
//! comment 6769277106) and `create_sheet_symbol_from_sheet path=.. [at=..]`
//! (#1276): one sheet symbol on a sheet, which only refers to its child file;
//! no file is written or created. The picker of Create Sheet Symbol From Sheet
//! plans with the same [`DocumentState::plan_symbol_from_sheet`]
//! (`sheet_sync/create.rs`). Rules: `docs/CLI.md`, "Placing parts and
//! hierarchy" and "Bottom-up hierarchy".

use std::path::Path;

use serde_json::{Value, json};
use signex_engine::Command;
use signex_types::schematic::{ChildSheet, Point, SchematicSheet};
use uuid::Uuid;

use super::edit_sheet::plan_on_edit_sheet;
use super::sheet_entries::refuse_pin_ref;
use super::{
    AskedAs, CommandCall, CommandPlan, PlanRefusal, RunShown, SheetAnswer, SheetPlan, path_operand,
    text,
};
use crate::app::core::call_context::CallContext;
use crate::app::core::operand_value::{OperandValue, OperandValues};
use crate::app::state::DocumentState;

/// The sheet symbol Create Sheet Symbol From Sheet places.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct SymbolFromSheet {
    pub(crate) id: Uuid,
    pub(crate) name: String,
    /// The file reference it carries.
    pub(crate) reference: String,
    pub(crate) at: Point,
    pub(crate) size: (f64, f64),
    /// Its sheet entries, one per port of the file.
    pub(crate) entries: Vec<String>,
}

impl SymbolFromSheet {
    /// What the command answers.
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

impl DocumentState {
    pub(super) fn plan_place_sheet_symbol(
        &self,
        call: &CommandCall,
        operands: &OperandValues,
    ) -> Result<CommandPlan, PlanRefusal> {
        plan_on_edit_sheet(call, operands, |sheet| {
            let allow_merge = allows_merge(operands);
            let child_sheet = self.new_sheet_symbol(call, sheet, operands, allow_merge)?;
            let (at, size) = (child_sheet.position, child_sheet.size);
            let answer = json!({
                "id": child_sheet.uuid.to_string(),
                "name": child_sheet.name,
                "file": child_sheet.filename,
                "at": [at.x, at.y],
                "size": [size.0, size.1],
            });
            let command = Command::PlaceChildSheet { child_sheet };
            self.refuse_contacts(sheet, std::slice::from_ref(&command), "sheet symbol")?;
            if !allow_merge {
                let (_, path, _) = self.child_file_target(sheet, text(operands, "file")?)?;
                self.refuse_child_names(sheet, &command, &path, at)?;
            }
            Ok(symbol_plan(sheet, command, answer))
        })
    }

    /// The sheet symbol the operands describe, checked: corners, name and
    /// file, none taken on `sheet`.
    fn new_sheet_symbol(
        &self,
        call: &CommandCall,
        sheet: &Path,
        operands: &OperandValues,
        allow_merge: bool,
    ) -> Result<ChildSheet, String> {
        refuse_pin_ref(operands, "start")?;
        refuse_pin_ref(operands, "end")?;
        let (start, end) = (
            self.grid_point(call, sheet, operands, "start")?,
            self.grid_point(call, sheet, operands, "end")?,
        );
        let name = text(operands, "name")?.trim().to_string();
        let filename =
            self.child_file_reference(call, sheet, text(operands, "file")?, allow_merge)?;
        let document = self.open_sheet(sheet)?;
        if document.child_sheets.iter().any(|c| c.name == name) {
            return Err(format!("a sheet symbol `{name}` is already on this sheet"));
        }
        refuse_placed_file(document, &filename)?;
        let Some(child_sheet) =
            signex_engine::child_sheet_from_corners(start, end, &name, &mut &call.ids)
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

    pub(super) fn plan_create_sheet_symbol_from_sheet(
        &self,
        call: &CommandCall,
        operands: &OperandValues,
    ) -> Result<CommandPlan, PlanRefusal> {
        plan_on_edit_sheet(call, operands, |sheet| {
            let file = path_operand(operands)?.to_string_lossy();
            let at = match operands.get("at") {
                Some(_) => {
                    refuse_pin_ref(operands, "at")?;
                    Some(self.grid_point(call, sheet, operands, "at")?)
                }
                None => None,
            };
            let (placed, command) =
                self.plan_symbol_from_sheet(call, sheet, &file, at, allows_merge(operands))?;
            Ok(symbol_plan(sheet, command, placed.answer()))
        })
    }

    /// Create Sheet Symbol From Sheet on `sheet`, for the picker and the
    /// command alike (one command id, one behaviour): the file rules
    /// (`check_sheet_file`: the project folder, a loop at any depth, and
    /// unless `allow_merge` an unreadable subtree and a file placed already),
    /// placed once on this sheet, the connection rule and, unless
    /// `allow_merge`, the frozen name rule; then one sheet symbol with an
    /// entry for every port of the file. `at` left out puts it under the
    /// sheet's content. Reads nothing: what the checks need was read before
    /// (`command/edit_reads.rs`).
    pub(crate) fn plan_symbol_from_sheet<T>(
        &self,
        call: &CallContext<T>,
        sheet: &Path,
        file: &str,
        at: Option<Point>,
        allow_merge: bool,
    ) -> Result<(SymbolFromSheet, Command), String> {
        let reference = self.child_file_reference(call, sheet, file, allow_merge)?;
        let (_, path, _) = self.child_file_target(sheet, file)?;
        let child = (self.prefetched_child(sheet, &path)?)
            .ok_or_else(|| format!("there is no file at {}", path.display()))?;
        let document = self.open_sheet(sheet)?;
        refuse_placed_file(document, &reference)?;
        let stem = path
            .file_stem()
            .map_or_else(|| "sheet".to_string(), |s| s.to_string_lossy().into_owned());
        let name = signex_engine::unused_sheet_symbol_name(document, &stem);
        let at = at.unwrap_or_else(|| signex_engine::sheet_symbol_spot(document));
        let symbol =
            signex_engine::sheet_symbol_from_sheet(&child, &reference, &name, at, &mut &call.ids);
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
        self.refuse_contacts(sheet, std::slice::from_ref(&command), "sheet symbol")?;
        if !allow_merge {
            self.refuse_child_names(sheet, &command, &path, at)?;
        }
        Ok((placed, command))
    }

    fn open_sheet(&self, sheet: &Path) -> Result<&SchematicSheet, String> {
        let engine = self.engines.get(sheet).ok_or("no schematic is open")?;
        Ok(engine.document())
    }
}

fn allows_merge(operands: &OperandValues) -> bool {
    matches!(operands.get("allow_merge"), Some(OperandValue::Bool(true)))
}

/// One file is placed once on a sheet.
fn refuse_placed_file(document: &SchematicSheet, reference: &str) -> Result<(), String> {
    let other = signex_engine::other_sheet_symbol_using_file(
        &document.child_sheets,
        Uuid::nil(),
        reference,
    );
    match other {
        Some(other) => Err(format!(
            "sheet symbol `{}` already refers to {reference}; one file is placed once",
            other.name
        )),
        None => Ok(()),
    }
}

fn symbol_plan(sheet: &Path, command: Command, answer: Value) -> SheetPlan {
    SheetPlan {
        sheet: sheet.to_path_buf(),
        commands: vec![command],
        answer: SheetAnswer::Planned(answer),
        shown: RunShown::COMMAND_OVERLAY_KEPT,
        asked: AskedAs::Operands,
        notices: Vec::new(),
    }
}
