//! The operand forms of the sheet timing diagram commands (#3522 W5,
//! mockup #m231), for a CLI or an agent:
//!
//! - `place_timing_diagram at=x,y [template=<id> | source=<WaveJSON>]
//!   [scale=<percent>] [name=..] [document=..]`: one diagram with its
//!   top-left corner on `at` (refused off the grid, as any placement),
//!   holding the timing skeleton without `template` or `source`; one undo
//!   step, the size stored from the drawing.
//! - `set_timing_diagram id=.. [source=.. | template=..] [scale=..]
//!   [rotation=0|90|180|270] [name=..] [document=..]`: what Properties sets,
//!   as one undo step.
//!
//! A source that does not read is placed or set all the same (the text is
//! the caller's) and the answer carries its `error`. A typed Source draft
//! on the sheet lands first, as its own undo step, so the edit is what the
//! sheet keeps. See docs/CLI.md, "Timing diagrams".

use std::path::Path;

use serde_json::Value;
use signex_engine::Command;
use signex_types::schematic::{SchDrawing, SchTimingDiagram};
use uuid::Uuid;

use super::placement_operands::{
    Planned, RunShown, run_edit, run_on_document, run_on_target, text,
};
use super::{CommandArgs, CommandOutcome, OperandValue};
use crate::app::Signex;
use crate::app::timing::edit::{TimingEdit, timing_answer};
use crate::app::timing::place::{SHEET_TIMING_SKELETON, template_named, unknown_template};
use crate::keymap::AppCommandId;

use super::Ran;

/// The optional text operand `name`.
fn optional_text(args: &CommandArgs, name: &str) -> Result<Option<String>, String> {
    match args.operand(name) {
        None => Ok(None),
        Some(_) => text(args, name).map(Some),
    }
}

/// The source the operands name: `source`, the `template` of that id, or
/// none; both is refused.
fn source_operand(args: &CommandArgs) -> Result<Option<String>, String> {
    let source = optional_text(args, "source")?;
    let template = optional_text(args, "template")?;
    match (source, template) {
        (Some(_), Some(_)) => Err("give `source` or `template`, not both".to_string()),
        (Some(source), None) => Ok(Some(source)),
        (None, Some(id)) => template_named(id.trim())
            .map(|template| Some(template.source.to_string()))
            .ok_or_else(|| unknown_template(id.trim())),
        (None, None) => Ok(None),
    }
}

/// The optional `scale` operand: whole percent, 10 to 1000.
fn scale_operand(args: &CommandArgs) -> Result<Option<u16>, String> {
    let Some(raw) = optional_text(args, "scale")? else {
        return Ok(None);
    };
    let value = raw.trim().trim_end_matches('%').trim();
    let scale: u16 = value
        .parse()
        .map_err(|_| format!("`scale` must be a whole percent, got `{raw}`"))?;
    let range = signex_types::schematic::TIMING_SCALE_MIN_PERCENT
        ..=signex_types::schematic::TIMING_SCALE_MAX_PERCENT;
    if !range.contains(&scale) {
        return Err(format!("`scale` must be 10 to 1000 percent, got `{raw}`"));
    }
    Ok(Some(scale))
}

/// The optional `rotation` operand: 0, 90, 180 or 270 degrees, as quarter
/// turns clockwise.
fn rotation_operand(args: &CommandArgs) -> Result<Option<u8>, String> {
    match args.operand("rotation") {
        None => Ok(None),
        Some(OperandValue::Angle(degrees)) => {
            let turns = degrees.rem_euclid(360.0) / 90.0;
            if (turns - turns.round()).abs() > 1e-9 {
                return Err(format!(
                    "`rotation` must be 0, 90, 180 or 270, got {degrees}"
                ));
            }
            Ok(Some((turns.round() as u8) % 4))
        }
        Some(_) => Err("`rotation` must be an angle in degrees".to_string()),
    }
}

/// Whether `command` first writes the person's typed timing source on the
/// sheet it acts on, as its own undo step: the operand edits of timing
/// diagrams, a delete by ids and an agent's save (#3522). The edit then
/// applies over the typed text instead of being overwritten by it later.
/// `apply_edits` lands every sheet's drafts itself, after its revision
/// checks (`agent_edits::apply`, #3577).
pub(super) fn lands_timing_drafts_first(command: &AppCommandId) -> bool {
    matches!(
        command.as_str(),
        "place_timing_diagram" | "set_timing_diagram" | "delete_selection" | "save_document"
    )
}

/// Write the typed timing drafts of the sheet the edit acts on. An agent's
/// request or edit list has done it already, outside its own step.
fn land_drafts_of_target(app: &mut Signex) {
    if let Some(path) = app.document_state.edit_path().map(Path::to_path_buf) {
        app.commit_timing_drafts_where(&|sheet: &Path| sheet == path);
    }
}

/// `place_timing_diagram at=x,y [template | source] [scale] [name]
/// [document]`.
pub(super) fn place_timing_diagram(app: &mut Signex, args: &CommandArgs) -> Ran {
    run_on_document(app, args, |app| {
        let landed = run_on_target(app, RunShown::COMMAND, |app| {
            land_drafts_of_target(app);
            let diagram = diagram_from(app, args)?;
            let command = Command::PlaceSchDrawing {
                drawing: SchDrawing::TimingDiagram(diagram.clone()),
            };
            Ok(Planned {
                commands: vec![command],
                kept: diagram,
                step: None,
            })
        })?;
        if landed.changed {
            Ok(answered(timing_answer(&landed.kept, true)))
        } else {
            Err("the diagram was not placed".to_string())
        }
    })
}

/// The new diagram `args` describe.
fn diagram_from(app: &Signex, args: &CommandArgs) -> Result<SchTimingDiagram, String> {
    let at = app.grid_point(args, "at")?;
    let source = source_operand(args)?.unwrap_or_else(|| SHEET_TIMING_SKELETON.to_string());
    let scale = scale_operand(args)?;
    let name = optional_text(args, "name")?;
    let target = app
        .document_state
        .edit_path()
        .ok_or("no schematic is open")?;
    let mut diagram = app.new_timing_diagram(target, at, source);
    if let Some(scale) = scale {
        diagram.scale_percent = scale;
    }
    if let Some(name) = name {
        diagram.name = name.trim().to_string();
    }
    Ok(diagram)
}

/// `set_timing_diagram id=.. [source | template] [scale] [rotation] [name]
/// [document]`.
pub(super) fn set_timing_diagram(app: &mut Signex, args: &CommandArgs) -> Ran {
    run_edit(app, args, |app| {
        land_drafts_of_target(app);
        let raw = text(args, "id")?;
        let id = Uuid::parse_str(raw.trim())
            .map_err(|_| format!("`id` must be a timing diagram id (a uuid), got `{raw}`"))?;
        let edit = TimingEdit {
            source: source_operand(args)?,
            scale_percent: scale_operand(args)?,
            rotation: rotation_operand(args)?,
            name: optional_text(args, "name")?,
            position: None,
        };
        if edit.is_empty() {
            return Err(
                "`set_timing_diagram` needs `source`, `template`, `scale`, `rotation` or `name`"
                    .to_string(),
            );
        }
        app.edit_timing_diagram(id, &edit).map(answered)
    })
}

fn answered(answer: Value) -> CommandOutcome {
    CommandOutcome::Answered(answer)
}
