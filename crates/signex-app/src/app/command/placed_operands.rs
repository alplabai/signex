//! The placed-object edits (#2418): `set_object_position`,
//! `set_object_rotation`, `set_sheet_symbol_size`, `set_symbol_parameter`,
//! `set_net_tie` (#1277) and `set_text_note_format` (#1114).
//! A Properties row and an operand run call the same `Signex` method here, so
//! a typed value, a CLI call and an agent's edit end in one engine command
//! and one undo step. Coordinates are stored mm (Y down from the paper's
//! top), as every operand point is; the Properties rows convert the shown
//! unit and page origin before they call in. Rules: `docs/CLI.md`, "Editing
//! placed objects". `set_object_text` (#2953) is in `text`.

pub(crate) mod field_text;
mod part_text;
mod text;
mod text_nets;
pub(super) use part_text::set_part_text;
pub(super) use text::set_object_text;

use serde_json::{Value, json};
use signex_types::schematic::{Point, SchematicSheet, SelectedItem, SelectedKind, TextNoteFormat};

use super::placed_move::{Kept, plan_keeping_wires, plan_move};
use super::placement_operands::{Planned, run_edit, run_on_document, run_on_target, text};
use super::{CommandArgs, CommandOutcome, OperandValue};
use crate::app::Signex;
use crate::app::mutation_gateway::MutationOutcome as Applied;

use super::Ran;

/// Why an edit did not happen. `logged` is set when the gateway already put
/// the reason in Messages, so a Properties row does not say it twice.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct PlacedRefusal {
    pub reason: String,
    pub logged: bool,
}

impl PlacedRefusal {
    pub(crate) fn new(reason: impl Into<String>) -> Self {
        Self {
            reason: reason.into(),
            logged: false,
        }
    }
}

type Placed = Result<Value, PlacedRefusal>;

/// `set_object_position id=.. at=x,y [keep_wires=..] [wiring=..] [document=..]`.
/// A wire's or bus's position is its start, and setting it stretches the
/// start only, the end kept, as the Properties Start row does (#2640).
pub(super) fn set_object_position(app: &mut Signex, args: &CommandArgs) -> Ran {
    run_keeping_wires(app, args, |app| {
        let item = app.placed_item_operand(args)?;
        let at = coordinate(args, "at")?;
        let wiring = super::placed_move::wiring(args)?;
        let keep_wires = super::placed_move::keep_wires(args);
        if matches!(item.kind, SelectedKind::Wire | SelectedKind::Bus) {
            let answer = app.set_run_end(item, true, at).map_err(|r| r.reason)?;
            return Ok(Planned {
                commands: Vec::new(),
                kept: Kept::Answer(answer),
            });
        }
        plan_move(app, item, at, keep_wires, wiring).map_err(|r| r.reason)
    })
}

/// A move or a turn from operands: `plan` on the sheet the edit targets, its
/// commands run by the core, and the answer with the wires that changed.
fn run_keeping_wires(
    app: &mut Signex,
    args: &CommandArgs,
    plan: impl FnOnce(&mut Signex) -> Result<Planned<Kept>, String>,
) -> Ran {
    run_on_document(app, args, |app| {
        let (kept, notices) = run_on_target(app, plan)?;
        answered(kept.answer(app, &notices))
    })
}

/// `set_object_rotation id=.. rotation=deg [keep_wires=..] [document=..]`.
pub(super) fn set_object_rotation(app: &mut Signex, args: &CommandArgs) -> Ran {
    run_keeping_wires(app, args, |app| {
        let item = app.placed_item_operand(args)?;
        let Some(OperandValue::Angle(degrees)) = args.operand("rotation") else {
            return Err("operand `rotation` is missing".to_string());
        };
        let keep_wires = super::placed_move::keep_wires(args);
        plan_rotation(app, item, *degrees, keep_wires).map_err(|r| r.reason)
    })
}

/// `set_sheet_symbol_size id=.. size=w,h [document=..]`.
pub(super) fn set_sheet_symbol_size(app: &mut Signex, args: &CommandArgs) -> Ran {
    run_edit(app, args, |app| {
        let item = app.placed_item_operand(args)?;
        let size = coordinate(args, "size")?;
        answered(app.set_sheet_symbol_size(item, (size.x, size.y)))
    })
}

/// `set_symbol_parameter id=.. name=.. [value=..] [document=..]`.
pub(super) fn set_symbol_parameter(app: &mut Signex, args: &CommandArgs) -> Ran {
    run_edit(app, args, |app| {
        let item = app.placed_item_operand(args)?;
        let name = text(args, "name")?;
        let value = text(args, "value").unwrap_or_default();
        answered(app.set_symbol_parameter(item, &name, &value))
    })
}

/// `set_text_note_format id=.. format=plain|typst [document=..]`: the Format
/// row of a text note. The text is kept as it is; the answer adds `format`.
pub(super) fn set_text_note_format(app: &mut Signex, args: &CommandArgs) -> Ran {
    run_edit(app, args, |app| {
        let item = app.placed_item_operand(args)?;
        let word = text(args, "format")?;
        let format = TextNoteFormat::from_word(word.trim())
            .ok_or_else(|| format!("`format` is `plain` or `typst`, got `{word}`"))?;
        let props = signex_engine::TextNoteProps {
            format: Some(format),
            ..Default::default()
        };
        let mut answer = app
            .set_text_note_props(item, props)
            .map_err(|refusal| refusal.reason)?;
        answer["format"] = json!(format.as_str());
        Ok(CommandOutcome::Answered(answer))
    })
}

/// `set_net_tie id=.. on=true|false [document=..]` (#1277).
pub(super) fn set_net_tie(app: &mut Signex, args: &CommandArgs) -> Ran {
    run_edit(app, args, |app| {
        let item = app.placed_item_operand(args)?;
        let Some(OperandValue::Bool(on)) = args.operand("on") else {
            return Err("operand `on` is missing".to_string());
        };
        answered(app.set_net_tie(item, *on))
    })
}

/// `set_sheet_variable name=.. [value=..] [remove=true] [document=..]`: the
/// Sheet Variables rows' [`Signex::set_sheet_variable`]. Answers with the
/// variable as stored and the sheet's variables.
pub(super) fn set_sheet_variable(app: &mut Signex, args: &CommandArgs) -> Ran {
    run_edit(app, args, |app| {
        let name = text(args, "name")?.trim().to_string();
        let remove = matches!(args.operand("remove"), Some(OperandValue::Bool(true)));
        let value = match (remove, args.operand("value")) {
            (true, Some(_)) => return Err("`remove=true` takes no `value`".to_string()),
            (true, None) => None,
            (false, _) => Some(text(args, "value").unwrap_or_default().trim().to_string()),
        };
        app.set_sheet_variable(&name, value)?;
        let variables = app
            .document_state
            .edit_engine()
            .map(|engine| engine.document().variables.clone())
            .unwrap_or_default();
        Ok(CommandOutcome::Answered(json!({
            "name": name,
            "value": variables.get(&name),
            "variables": variables,
        })))
    })
}

fn answered(placed: Placed) -> Result<CommandOutcome, String> {
    placed
        .map(CommandOutcome::Answered)
        .map_err(|refusal| refusal.reason)
}

/// A point operand that must be a coordinate pair, not a pin reference.
fn coordinate(args: &CommandArgs, name: &str) -> Result<Point, String> {
    match args.operand(name) {
        Some(OperandValue::Point(x, y)) => Ok(Point::new(*x, *y)),
        Some(OperandValue::PinRef { .. }) => Err(format!(
            "`{name}` is a coordinate here, not a pin reference"
        )),
        _ => Err(format!("operand `{name}` is missing")),
    }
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

impl Signex {
    /// The placed object the `id` operand names on the sheet the edit acts on.
    pub(super) fn placed_item_operand(&self, args: &CommandArgs) -> Result<SelectedItem, String> {
        placed_item_operand(self, args)
    }

    /// Run `command` on the sheet an edit acts on, unless a lock holds what
    /// it touches: the lock's reason then, with nothing sent.
    pub(crate) fn apply_placed_edit(
        &mut self,
        command: signex_engine::Command,
    ) -> Result<(), PlacedRefusal> {
        apply_placed_edit(self, command)
    }

    /// End the parameter-typing run of the sheet an edit acts on.
    fn end_parameter_typing_run(&mut self) {
        end_parameter_typing_run(self)
    }

    /// The object's id, kind and geometry after an edit, as the answer.
    pub(crate) fn placed_answer(&self, item: SelectedItem) -> Placed {
        placed_answer(self, item)
    }

    /// Put `item`'s position at `at` (stored mm), its wires following as a
    /// drag's do when `keep_wires`: the Properties row's move, which passes
    /// the person's "keep wires" preference.
    pub(crate) fn set_placed_position(
        &mut self,
        item: SelectedItem,
        at: Point,
        keep_wires: bool,
    ) -> Placed {
        set_placed_position(self, item, at, keep_wires)
    }

    /// The end of the wire or bus `item` on `sheet` (stored mm); `None` for
    /// any other kind. Its start is the `placed_geometry` position.
    pub(crate) fn run_end(sheet: &SchematicSheet, item: &SelectedItem) -> Option<Point> {
        run_end(sheet, item)
    }

    /// Put one end of the wire or bus `item` (its start when `start`) at
    /// `to` (stored mm), the other end kept: one engine edit, one undo step.
    /// Refused while a lock holds the run, and when the two ends would meet.
    pub(crate) fn set_run_end(&mut self, item: SelectedItem, start: bool, to: Point) -> Placed {
        set_run_end(self, item, start, to)
    }

    /// Set `props` on the text note `item` (its justification, turn, text
    /// size or format): one engine edit, one undo step, none when nothing
    /// changes.
    /// Refused while a lock holds the note.
    pub(crate) fn set_text_note_props(
        &mut self,
        item: SelectedItem,
        props: signex_engine::TextNoteProps,
    ) -> Placed {
        set_text_note_props(self, item, props)
    }

    /// Turn the part or label `item` to `degrees` (stored, counter-clockwise),
    /// a part's wires following when `keep_wires`: the Rotation row, which
    /// passes the person's "keep wires" preference. The answer adds
    /// `moved_wires`, `removed_wires` and `fallbacks`, as a move does (#2947).
    pub(crate) fn set_placed_rotation(
        &mut self,
        item: SelectedItem,
        degrees: f64,
        keep_wires: bool,
    ) -> Placed {
        set_placed_rotation(self, item, degrees, keep_wires)
    }

    /// Give the sheet symbol `item` the size `(width, height)` in mm.
    pub(crate) fn set_sheet_symbol_size(&mut self, item: SelectedItem, size: (f64, f64)) -> Placed {
        set_sheet_symbol_size_body(self, item, size)
    }

    /// Set the parameter `name` of the placed part `item` to `value`. The
    /// designator, value and footprint have their own rows and commands.
    pub(crate) fn set_symbol_parameter(
        &mut self,
        item: SelectedItem,
        name: &str,
        value: &str,
    ) -> Placed {
        set_symbol_parameter_body(self, item, name, value)
    }

    /// Make the placed part `item` a net tie (`on`), joining two named nets
    /// on purpose, or an ordinary part again (#1277). A power port names a
    /// net and is never a tie. Answers with the part and its `net_tie`.
    pub(crate) fn set_net_tie(&mut self, item: SelectedItem, on: bool) -> Placed {
        set_net_tie_body(self, item, on)
    }
}

fn placed_item_operand(app: &Signex, args: &CommandArgs) -> Result<SelectedItem, String> {
    let id = text(args, "id")?;
    let uuid = uuid::Uuid::parse_str(id.trim())
        .map_err(|_| format!("`id` must be an object id (a uuid), got `{id}`"))?;
    let engine = app
        .document_state
        .edit_engine()
        .ok_or("no schematic is open")?;
    signex_engine::placed_item(engine.document(), uuid)
        .ok_or_else(|| format!("no placed object {uuid} on this sheet"))
}

fn apply_placed_edit(
    app: &mut Signex,
    command: signex_engine::Command,
) -> Result<(), PlacedRefusal> {
    let engine = app
        .document_state
        .edit_engine()
        .ok_or_else(|| PlacedRefusal::new("no schematic is open"))?;
    if let Some(reason) = engine.lock_refusal(&command) {
        return Err(PlacedRefusal::new(reason));
    }
    let (outcome, reason) = app.apply_engine_commands_reporting(vec![command], true, true);
    match outcome {
        Applied::Changed | Applied::Unchanged => Ok(()),
        Applied::Failed => Err(PlacedRefusal {
            reason: reason.unwrap_or_else(|| "the engine refused the edit".into()),
            logged: true,
        }),
    }
}

fn end_parameter_typing_run(app: &mut Signex) {
    if let Some(engine) = app.document_state.edit_engine_mut() {
        engine.end_field_edit_run();
    }
}

fn placed_answer(app: &Signex, item: SelectedItem) -> Placed {
    let engine = app
        .document_state
        .edit_engine()
        .ok_or_else(|| PlacedRefusal::new("no schematic is open"))?;
    let sheet = engine.document();
    let geometry = signex_engine::placed_geometry(sheet, &item)
        .ok_or_else(|| PlacedRefusal::new("the object is no longer on this sheet"))?;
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

fn set_placed_position(
    app: &mut Signex,
    item: SelectedItem,
    at: Point,
    keep_wires: bool,
) -> Placed {
    let wiring = signex_types::corner::DragWiringMode::Auto;
    let command = app
        .document_state
        .edit_engine()
        .and_then(|e| signex_engine::move_to_command(e.document(), &item, at, keep_wires, wiring))
        .ok_or_else(|| PlacedRefusal::new("this object has no position to set"))?;
    app.apply_placed_edit(command)?;
    app.placed_answer(item)
}

fn run_end(sheet: &SchematicSheet, item: &SelectedItem) -> Option<Point> {
    signex_engine::run_ends(sheet, item).map(|(_, end)| end)
}

fn set_run_end(app: &mut Signex, item: SelectedItem, start: bool, to: Point) -> Placed {
    let engine = app
        .document_state
        .edit_engine()
        .ok_or_else(|| PlacedRefusal::new("no schematic is open"))?;
    let sheet = engine.document();
    let (from, end) = signex_engine::run_ends(sheet, &item)
        .ok_or_else(|| PlacedRefusal::new("only a wire or a bus has ends to set"))?;
    let kept = if start { end } else { from };
    if signex_net::pt_key(&to) == signex_net::pt_key(&kept) {
        return Err(PlacedRefusal::new("the two ends would meet"));
    }
    let command = signex_engine::run_end_command(sheet, &item, start, to)
        .ok_or_else(|| PlacedRefusal::new("only a wire or a bus has ends to set"))?;
    app.apply_placed_edit(command)?;
    app.placed_answer(item)
}

fn set_text_note_props(
    app: &mut Signex,
    item: SelectedItem,
    props: signex_engine::TextNoteProps,
) -> Placed {
    let command = app
        .document_state
        .edit_engine()
        .and_then(|e| signex_engine::text_note_props_command(e.document(), &item, props))
        .ok_or_else(|| PlacedRefusal::new("only a text note has this row"))?;
    app.apply_placed_edit(command)?;
    app.placed_answer(item)
}

fn set_placed_rotation(
    app: &mut Signex,
    item: SelectedItem,
    degrees: f64,
    keep_wires: bool,
) -> Placed {
    let planned = plan_rotation(app, item, degrees, keep_wires)?;
    // The row names the lock, the channel view and the lease before a
    // read-only sheet, which `run_on_target` asks about first.
    let barred = app
        .refuse_if_channel_view()
        .or_else(|| app.refuse_edit_path_if_leased());
    let ran = match barred {
        Some(reason) => Err(reason),
        None => run_on_target(app, |_| Ok(planned)),
    };
    let (kept, notices) = ran.map_err(|reason| PlacedRefusal {
        reason,
        logged: true,
    })?;
    kept.answer(app, &notices)
}

/// The command that turns `item` to `degrees`, a part's wires following when
/// `keep_wires`.
fn plan_rotation(
    app: &Signex,
    item: SelectedItem,
    degrees: f64,
    keep_wires: bool,
) -> Result<Planned<Kept>, PlacedRefusal> {
    let refused = || PlacedRefusal::new("only a part or a label has a rotation to set");
    let engine = app.document_state.edit_engine().ok_or_else(refused)?;
    let command = signex_engine::rotate_to_command(engine.document(), &item, degrees, keep_wires)
        .ok_or_else(refused)?;
    plan_keeping_wires(engine, item, command)
}

fn set_sheet_symbol_size_body(app: &mut Signex, item: SelectedItem, size: (f64, f64)) -> Placed {
    if item.kind != SelectedKind::ChildSheet {
        return Err(PlacedRefusal::new("only a sheet symbol has a size to set"));
    }
    app.apply_placed_edit(signex_engine::Command::ResizeChildSheet {
        sheet_id: item.uuid,
        size,
    })?;
    app.placed_answer(item)
}

fn set_symbol_parameter_body(
    app: &mut Signex,
    item: SelectedItem,
    name: &str,
    value: &str,
) -> Placed {
    let name = name.trim();
    if item.kind != SelectedKind::Symbol {
        return Err(PlacedRefusal::new("only a placed part has parameters"));
    }
    if name.is_empty() {
        return Err(PlacedRefusal::new("a parameter needs a name"));
    }
    if signex_engine::is_reserved_symbol_key(name) {
        return Err(PlacedRefusal::new(format!(
            "`{name}` has its own row and command; it is not a parameter"
        )));
    }
    // A commit is a whole value, not a keystroke: it neither joins nor
    // is joined by a typing run of the same cell (one undo step each).
    app.end_parameter_typing_run();
    let applied = app.apply_placed_edit(signex_engine::Command::SetSymbolField {
        symbol_id: item.uuid,
        key: name.to_string(),
        value: value.to_string(),
    });
    app.end_parameter_typing_run();
    applied?;
    let mut answer = app.placed_answer(item)?;
    answer["parameter"] = json!({ "name": name, "value": value });
    Ok(answer)
}

fn set_net_tie_body(app: &mut Signex, item: SelectedItem, on: bool) -> Placed {
    if item.kind != SelectedKind::Symbol {
        return Err(PlacedRefusal::new("only a placed part can be a net tie"));
    }
    let is_power = app
        .document_state
        .edit_engine()
        .and_then(|e| e.document().symbols.iter().find(|s| s.uuid == item.uuid))
        .is_some_and(|s| s.is_power);
    if is_power {
        return Err(PlacedRefusal::new(
            "a power port names its net; it cannot be a net tie",
        ));
    }
    app.apply_placed_edit(signex_engine::Command::SetSymbolFlag {
        symbol_id: item.uuid,
        flag: signex_engine::SymbolFlag::NetTie,
        value: on,
    })?;
    let mut answer = app.placed_answer(item)?;
    answer["net_tie"] = json!(on);
    Ok(answer)
}
