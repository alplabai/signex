//! The Properties rows of every placed object (#2418). A row plans the same
//! engine command as its id, which runs in the core
//! (`state/commands/placed_moves.rs`, `properties.rs`, `part_texts.rs`,
//! `hierarchy.rs`, `object_texts.rs`), so a typed value, a CLI call and a
//! command client's edit end in one undo step. Coordinates are stored mm (Y
//! down from the paper's top), as every operand point is; the rows convert
//! the shown unit and page origin before they call in. Rules: `docs/CLI.md`,
//! "Editing placed objects".

#[cfg(test)]
mod core_edit_tests;
pub(crate) mod field_text;
#[cfg(test)]
mod moved_edit_tests;
#[cfg(test)]
mod moved_text_tests;
#[cfg(test)]
mod part_text_tests;
#[cfg(test)]
mod project_rename_tests;
mod sheet_text;
#[cfg(test)]
mod sheet_text_tests;
mod text;
pub(crate) use sheet_text::set_sheet_text_size;
pub(crate) use text::{rename_regroup_warning, set_text_style};

use std::path::Path;

use serde_json::Value;
use signex_types::corner::DragWiringMode;
use signex_types::schematic::{Point, SchematicSheet, SelectedItem};

use super::placement_operands::{Planned, run_from_row};
use crate::app::Signex;
use crate::app::state::commands::{hierarchy, placed_moves, properties};

/// Why an edit did not happen. `logged` is set when the run already put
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

impl Signex {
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
    /// passes the person's "keep wires" preference.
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
    /// net and is never a tie.
    pub(crate) fn set_net_tie(
        &mut self,
        item: SelectedItem,
        on: bool,
    ) -> Result<(), PlacedRefusal> {
        set_net_tie_body(self, item, on)
    }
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
    run_placed_edits(app, vec![command])
}

/// Run `commands`, which no lock holds, as one undo step.
fn run_placed_edits(
    app: &mut Signex,
    commands: Vec<signex_engine::Command>,
) -> Result<(), PlacedRefusal> {
    let planned = Planned {
        commands,
        kept: (),
        step: None,
    };
    run_from_row(app, planned)
        .map(|_| ())
        .map_err(|reason| PlacedRefusal {
            reason,
            logged: true,
        })
}

fn end_parameter_typing_run(app: &mut Signex) {
    if let Some(sheet) = app.document_state.edit_path().map(Path::to_path_buf) {
        app.document_state.end_typing_run_on(&sheet);
    }
}

fn placed_answer(app: &Signex, item: SelectedItem) -> Placed {
    properties::placed_answer(edited_sheet(app)?, item).map_err(PlacedRefusal::new)
}

/// The sheet an edit acts on.
fn edited_sheet(app: &Signex) -> Result<&SchematicSheet, PlacedRefusal> {
    (app.document_state.edit_engine())
        .map(|engine| engine.document())
        .ok_or_else(|| PlacedRefusal::new("no schematic is open"))
}

fn set_placed_position(
    app: &mut Signex,
    item: SelectedItem,
    at: Point,
    keep_wires: bool,
) -> Placed {
    let wiring = DragWiringMode::Auto;
    let command = placed_moves::position_command(edited_sheet(app)?, item, at, keep_wires, wiring)
        .map_err(PlacedRefusal::new)?;
    app.apply_placed_edit(command)?;
    app.placed_answer(item)
}

fn run_end(sheet: &SchematicSheet, item: &SelectedItem) -> Option<Point> {
    signex_engine::run_ends(sheet, item).map(|(_, end)| end)
}

fn set_run_end(app: &mut Signex, item: SelectedItem, start: bool, to: Point) -> Placed {
    let command = placed_moves::end_command(edited_sheet(app)?, item, start, to)
        .map_err(PlacedRefusal::new)?;
    app.apply_placed_edit(command)?;
    app.placed_answer(item)
}

fn set_text_note_props(
    app: &mut Signex,
    item: SelectedItem,
    props: signex_engine::TextNoteProps,
) -> Placed {
    let engine = app
        .document_state
        .edit_engine()
        .ok_or_else(|| PlacedRefusal::new("no schematic is open"))?;
    let command =
        properties::note_command(engine.document(), item, props).map_err(PlacedRefusal::new)?;
    app.apply_placed_edit(command)?;
    app.placed_answer(item)
}

fn set_placed_rotation(
    app: &mut Signex,
    item: SelectedItem,
    degrees: f64,
    keep_wires: bool,
) -> Placed {
    let command = placed_moves::rotation_command(edited_sheet(app)?, item, degrees, keep_wires)
        .map_err(PlacedRefusal::new)?;
    app.apply_placed_edit(command)?;
    app.placed_answer(item)
}

fn set_sheet_symbol_size_body(app: &mut Signex, item: SelectedItem, size: (f64, f64)) -> Placed {
    let command = hierarchy::sheet_symbol_size_command(item, size).map_err(PlacedRefusal::new)?;
    app.apply_placed_edit(command)?;
    app.placed_answer(item)
}

fn set_symbol_parameter_body(
    app: &mut Signex,
    item: SelectedItem,
    name: &str,
    value: &str,
) -> Placed {
    let command = properties::parameter_command(item, name, value).map_err(PlacedRefusal::new)?;
    // A commit is a whole value, not a keystroke: it neither joins nor
    // is joined by a typing run of the same cell (one undo step each).
    app.end_parameter_typing_run();
    let applied = app.apply_placed_edit(command);
    app.end_parameter_typing_run();
    applied?;
    app.placed_answer(item)
}

fn set_net_tie_body(app: &mut Signex, item: SelectedItem, on: bool) -> Result<(), PlacedRefusal> {
    let engine = app
        .document_state
        .edit_engine()
        .ok_or_else(|| PlacedRefusal::new("no schematic is open"))?;
    let command =
        properties::net_tie_command(engine.document(), item, on).map_err(PlacedRefusal::new)?;
    app.apply_placed_edit(command)
}
