//! The Properties edits of one placed object that run in the core (#2326):
//! `set_net_tie` (#1277), `set_symbol_parameter` (#2418),
//! `set_text_note_format`, `set_text_note_frame` and `set_text_note_size`
//! (#1114). The Properties rows plan the same engine
//! commands here. Rules: docs/CLI.md, "Editing placed objects" and "Rich text
//! notes".

use signex_engine::{Command, Engine, SymbolFlag, TextNoteProps};
use signex_types::schematic::{
    NoteFrame, NoteSize, Point, RichNoteLayout, SchematicSheet, SelectedItem, SelectedKind,
    TextNoteFormat,
};

use serde_json::{Value, json};
use uuid::Uuid;

use super::edit_sheet::plan_on_edit_sheet;
use super::{
    AskedAs, CommandCall, CommandPlan, PlanRefusal, RunShown, SheetAnswer, SheetPlan, text,
};
use crate::app::core::operand_value::{OperandValue, OperandValues};
use crate::app::state::DocumentState;

/// An edit of one placed object: the command, and the fields its answer has
/// besides the object's own.
pub(super) struct ObjectEdit {
    pub(super) command: Command,
    pub(super) adds: Vec<(&'static str, Value)>,
}

impl DocumentState {
    /// `set_net_tie id=.. on=true|false [document=..]`.
    pub(super) fn plan_set_net_tie(
        &self,
        call: &CommandCall,
        operands: &OperandValues,
    ) -> Result<CommandPlan, PlanRefusal> {
        self.plan_object_edit(call, operands, |sheet, item| {
            let Some(OperandValue::Bool(on)) = operands.get("on") else {
                return Err("operand `on` is missing".to_string());
            };
            Ok(ObjectEdit {
                command: net_tie_command(sheet, item, *on)?,
                adds: vec![("net_tie", json!(on))],
            })
        })
    }

    /// `set_symbol_parameter id=.. name=.. [value=..] [document=..]`. Left
    /// out, the value is empty.
    pub(super) fn plan_set_symbol_parameter(
        &self,
        call: &CommandCall,
        operands: &OperandValues,
    ) -> Result<CommandPlan, PlanRefusal> {
        self.plan_object_edit(call, operands, |_, item| {
            let name = text(operands, "name")?.trim();
            let value = text(operands, "value").unwrap_or_default();
            Ok(ObjectEdit {
                command: parameter_command(item, name, value)?,
                adds: vec![("parameter", json!({ "name": name, "value": value }))],
            })
        })
    }

    /// `set_text_note_format id=.. format=plain|typst [document=..]`. The
    /// text is kept as it is.
    pub(super) fn plan_set_text_note_format(
        &self,
        call: &CommandCall,
        operands: &OperandValues,
    ) -> Result<CommandPlan, PlanRefusal> {
        self.plan_object_edit(call, operands, |sheet, item| {
            let word = text(operands, "format")?;
            let format = TextNoteFormat::from_word(word.trim())
                .ok_or_else(|| format!("`format` is `plain` or `typst`, got `{word}`"))?;
            let props = TextNoteProps {
                format: Some(format),
                ..Default::default()
            };
            Ok(ObjectEdit {
                command: note_command(sheet, item, props)?,
                adds: vec![("format", json!(format.as_str()))],
            })
        })
    }

    /// `set_text_note_frame id=.. frame=none|border|filled|sticky
    /// [border=mm|auto] [padding=mm] [document=..]`.
    pub(super) fn plan_set_text_note_frame(
        &self,
        call: &CommandCall,
        operands: &OperandValues,
    ) -> Result<CommandPlan, PlanRefusal> {
        self.plan_object_edit(call, operands, |sheet, item| {
            let word = text(operands, "frame")?;
            let frame = NoteFrame::from_word(word.trim()).ok_or_else(|| {
                format!("`frame` is `none`, `border`, `filled` or `sticky`, got `{word}`")
            })?;
            let mut layout = note_layout(sheet, item)?;
            layout.frame = frame;
            if let Some(border) = optional(operands, "border") {
                layout.border_mm = border_mm(border)?;
            }
            if let Some(padding) = optional(operands, "padding") {
                layout.padding_mm = length_mm(padding, "padding")?;
            }
            layout_edit(sheet, item, layout)
        })
    }

    /// `set_text_note_size id=.. sizing=fit_text|fixed_width|fixed_box
    /// [width=mm] [height=mm] [document=..]`.
    pub(super) fn plan_set_text_note_size(
        &self,
        call: &CommandCall,
        operands: &OperandValues,
    ) -> Result<CommandPlan, PlanRefusal> {
        self.plan_object_edit(call, operands, |sheet, item| {
            let word = text(operands, "sizing")?;
            let size = NoteSize::from_word(word.trim()).ok_or_else(|| {
                format!("`sizing` is `fit_text`, `fixed_width` or `fixed_box`, got `{word}`")
            })?;
            let mut layout = note_layout(sheet, item)?;
            layout.size = size;
            if let Some(width) = optional(operands, "width") {
                layout.width_mm = length_mm(width, "width")?;
            }
            if let Some(height) = optional(operands, "height") {
                layout.height_mm = length_mm(height, "height")?;
            }
            layout_edit(sheet, item, layout)
        })
    }

    /// Plan what `edit` makes of the placed object `id` names, on the sheet
    /// `document` names, or without it on the sheet edits go to. A refusal
    /// gives way to what bars the sheet, and a lock is named last.
    pub(super) fn plan_object_edit(
        &self,
        call: &CommandCall,
        operands: &OperandValues,
        edit: impl FnOnce(&SchematicSheet, SelectedItem) -> Result<ObjectEdit, String>,
    ) -> Result<CommandPlan, PlanRefusal> {
        plan_on_edit_sheet(call, operands, |sheet| {
            let (command, answer) = object_edit(self.engines.get(sheet), operands, edit)?;
            Ok(SheetPlan {
                sheet: sheet.to_path_buf(),
                commands: vec![command],
                answer: SheetAnswer::Planned(answer),
                shown: RunShown::COMMAND,
                asked: AskedAs::Operands,
                notices: Vec::new(),
            })
        })
    }
}

/// The command `edit` makes and what it answers once it has run.
fn object_edit(
    engine: Option<&Engine>,
    operands: &OperandValues,
    edit: impl FnOnce(&SchematicSheet, SelectedItem) -> Result<ObjectEdit, String>,
) -> Result<(Command, Value), String> {
    let (engine, item) = named_object(engine, operands)?;
    let sheet = engine.document();
    let ObjectEdit { command, adds } = edit(sheet, item)?;
    unless_locked(engine, &command)?;
    let mut answer = placed_answer(&object_after(sheet, item, &command), item)?;
    for (key, value) in adds {
        answer[key] = value;
    }
    Ok((command, answer))
}

/// The engine of an open sheet and the object the `id` operand names there.
pub(super) fn named_object<'a>(
    engine: Option<&'a Engine>,
    operands: &OperandValues,
) -> Result<(&'a Engine, SelectedItem), String> {
    let id = object_id(operands)?;
    let engine = engine.ok_or("no schematic is open")?;
    let item = placed_object(engine.document(), id)?;
    Ok((engine, item))
}

/// The lock's reason when one holds what `command` touches.
pub(super) fn unless_locked(engine: &Engine, command: &Command) -> Result<(), String> {
    engine.lock_refusal(command).map_or(Ok(()), Err)
}

/// The `id` operand as an object id.
pub(crate) fn object_id(operands: &OperandValues) -> Result<Uuid, String> {
    let id = text(operands, "id")?;
    Uuid::parse_str(id.trim())
        .map_err(|_| format!("`id` must be an object id (a uuid), got `{id}`"))
}

/// The placed object `id` names on `sheet`.
pub(crate) fn placed_object(sheet: &SchematicSheet, id: Uuid) -> Result<SelectedItem, String> {
    signex_engine::placed_item(sheet, id)
        .ok_or_else(|| format!("no placed object {id} on this sheet"))
}

/// A point operand that must be a coordinate pair, not a pin reference.
pub(crate) fn coordinate(operands: &OperandValues, name: &str) -> Result<Point, String> {
    match operands.get(name) {
        Some(OperandValue::Point(x, y)) => Ok(Point::new(*x, *y)),
        Some(OperandValue::PinRef { .. }) => Err(format!(
            "`{name}` is a coordinate here, not a pin reference"
        )),
        _ => Err(format!("operand `{name}` is missing")),
    }
}

/// `item` alone on a sheet, as `command` leaves it: what the answer reads. As
/// it was when the engine refuses the command, since the run then says why.
/// No command planned here derives an id, so the engine needs no id source.
fn object_after(sheet: &SchematicSheet, item: SelectedItem, command: &Command) -> SchematicSheet {
    let id = item.uuid;
    let alone = SchematicSheet {
        symbols: (sheet.symbols.iter().filter(|s| s.uuid == id))
            .cloned()
            .collect(),
        child_sheets: (sheet.child_sheets.iter().filter(|c| c.uuid == id))
            .cloned()
            .collect(),
        text_notes: (sheet.text_notes.iter().filter(|n| n.uuid == id))
            .cloned()
            .collect(),
        ..Default::default()
    };
    let Ok(mut engine) = Engine::new(alone.clone()) else {
        return alone;
    };
    match engine.execute(command.clone()) {
        Ok(_) => engine.document().clone(),
        Err(_) => alone,
    }
}

/// The object's id, kind and geometry on `sheet`, as an edit answers them.
pub(crate) fn placed_answer(sheet: &SchematicSheet, item: SelectedItem) -> Result<Value, String> {
    let geometry = signex_engine::placed_geometry(sheet, &item)
        .ok_or("the object is no longer on this sheet")?;
    let power = sheet
        .symbols
        .iter()
        .any(|s| s.uuid == item.uuid && s.is_power);
    let mut answer = json!({
        "id": item.uuid.to_string(),
        "kind": kind_word(&item, power),
        "position": [geometry.position.x, geometry.position.y],
    });
    if let Some(rotation) = geometry.rotation {
        answer["rotation"] = json!(rotation);
    }
    if let Some((w, h)) = geometry.size {
        answer["size"] = json!([w, h]);
    }
    Ok(answer)
}

/// The word an answer names a kind with, as `find_items` does.
fn kind_word(item: &SelectedItem, power: bool) -> &'static str {
    match item.kind {
        SelectedKind::Symbol if power => "power_port",
        SelectedKind::Symbol => "symbol",
        SelectedKind::Label => "label",
        SelectedKind::ChildSheet => "sheet_entry",
        SelectedKind::SheetPin => "sheet_pin",
        SelectedKind::Wire => "wire",
        SelectedKind::Bus => "bus",
        SelectedKind::BusEntry => "bus_entry",
        SelectedKind::Junction => "junction",
        SelectedKind::NoConnect => "no_connect",
        SelectedKind::NoErcDirective => "no_erc",
        SelectedKind::Directive => "directive",
        SelectedKind::HarnessConnector => "harness_connector",
        SelectedKind::HarnessEntry => "harness_entry",
        SelectedKind::HarnessWire => "harness_wire",
        SelectedKind::TextNote => "text",
        SelectedKind::SymbolRefField
        | SelectedKind::SymbolValField
        | SelectedKind::SymbolParamField
        | SelectedKind::Drawing => "other",
    }
}

/// The command that makes the placed part `item` a net tie (`on`) or an
/// ordinary part again. A power port names a net and is never a tie.
pub(crate) fn net_tie_command(
    sheet: &SchematicSheet,
    item: SelectedItem,
    on: bool,
) -> Result<Command, String> {
    if item.kind != SelectedKind::Symbol {
        return Err("only a placed part can be a net tie".to_string());
    }
    let is_power = (sheet.symbols.iter().find(|s| s.uuid == item.uuid)).is_some_and(|s| s.is_power);
    if is_power {
        return Err("a power port names its net; it cannot be a net tie".to_string());
    }
    Ok(Command::SetSymbolFlag {
        symbol_id: item.uuid,
        flag: SymbolFlag::NetTie,
        value: on,
    })
}

/// The command that sets the parameter `name` of the placed part `item` to
/// `value`. The designator, value and footprint have commands of their own.
pub(crate) fn parameter_command(
    item: SelectedItem,
    name: &str,
    value: &str,
) -> Result<Command, String> {
    let name = name.trim();
    if item.kind != SelectedKind::Symbol {
        return Err("only a placed part has parameters".to_string());
    }
    if name.is_empty() {
        return Err("a parameter needs a name".to_string());
    }
    if signex_engine::is_reserved_symbol_key(name) {
        return Err(format!(
            "`{name}` has its own row and command; it is not a parameter"
        ));
    }
    Ok(Command::SetSymbolField {
        symbol_id: item.uuid,
        key: name.to_string(),
        value: value.to_string(),
    })
}

/// The command that sets `props` on the text note `item`.
pub(crate) fn note_command(
    sheet: &SchematicSheet,
    item: SelectedItem,
    props: TextNoteProps,
) -> Result<Command, String> {
    signex_engine::text_note_props_command(sheet, &item, props)
        .ok_or_else(|| "only a text note has this row".to_string())
}

/// The Frame and Size sections of the text note `item`.
pub(crate) fn note_layout(
    sheet: &SchematicSheet,
    item: SelectedItem,
) -> Result<RichNoteLayout, String> {
    (sheet.text_notes.iter())
        .find(|note| item.kind == SelectedKind::TextNote && note.uuid == item.uuid)
        .map(|note| note.rich)
        .ok_or_else(|| format!("{} is not a text note", item.uuid))
}

/// The properties that put both sections of a note at `layout`.
pub(crate) fn layout_props(layout: RichNoteLayout) -> TextNoteProps {
    TextNoteProps {
        rich: Some(layout),
        ..Default::default()
    }
}

/// The edit that puts the note's sections at `layout`; it answers them.
fn layout_edit(
    sheet: &SchematicSheet,
    item: SelectedItem,
    layout: RichNoteLayout,
) -> Result<ObjectEdit, String> {
    Ok(ObjectEdit {
        command: note_command(sheet, item, layout_props(layout))?,
        adds: vec![
            ("frame", json!(layout.frame.as_str())),
            ("border_mm", json!(layout.border_mm)),
            ("padding_mm", json!(layout.padding_mm)),
            ("sizing", json!(layout.size.as_str())),
            ("width_mm", json!(layout.width_mm)),
            ("height_mm", json!(layout.height_mm)),
        ],
    })
}

/// The text of the optional operand `name`, trimmed.
fn optional<'a>(operands: &'a OperandValues, name: &str) -> Option<&'a str> {
    match operands.get(name) {
        Some(OperandValue::Text(value)) => Some(value.trim()),
        _ => None,
    }
}

/// A length in mm at or above zero, from the operand `name`'s `text`.
pub(super) fn length_mm(text: &str, name: &str) -> Result<f64, String> {
    text.trim()
        .parse::<f64>()
        .ok()
        .filter(|mm| mm.is_finite() && *mm >= 0.0)
        .ok_or_else(|| format!("`{name}` is a length in mm at or above zero, got `{text}`"))
}

/// A border width: `auto` (the sheet's line width) or a length in mm.
fn border_mm(text: &str) -> Result<Option<f64>, String> {
    if text.trim().eq_ignore_ascii_case("auto") || text.trim().is_empty() {
        return Ok(None);
    }
    length_mm(text, "border").map(Some)
}
