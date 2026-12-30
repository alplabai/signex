//! `add_board_graphic` (#2424): the Graphics tools as an agent or the CLI
//! runs them, on the board `document` names. Points are read from the board
//! origin with Y up, as the status bar shows them. The drawing is one board
//! undo step through the same engine command a click runs, and is the
//! answer as JSON. `set_board_graphic` plans in the core
//! (`state/commands/board_graphics.rs`).

use iced::Task;
use serde_json::Value;
use signex_engine::pcb::graphic as gfx;
use signex_i18n::{ids, t};
use signex_types::format::parse_pcb_layer;
use signex_types::pcb::{BoardGraphic, PcbBoard, Point};
use signex_types::pcb_graphic::{BoardGraphicKind, takes_board_graphics, text_from_field};
use uuid::Uuid;

use super::operand_handlers::refused;
use super::{CommandArgs, CommandOutcome, OperandValue, Ran};
use crate::app::Signex;
use crate::app::pcb_tools::BoardPlaceTool;
use crate::app::state::commands::board_graphics::graphic_answer;
use crate::app::state::pcb_edit::CheckedStep;

fn text<'a>(args: &'a CommandArgs, name: &str) -> Option<&'a str> {
    match args.operand(name) {
        Some(OperandValue::Text(text)) => Some(text.as_str()),
        _ => None,
    }
}

fn point(args: &CommandArgs, name: &str) -> Option<Point> {
    match args.operand(name) {
        Some(OperandValue::Point(x, y)) => Some(Point::new(*x, *y)),
        _ => None,
    }
}

impl Signex {
    /// The board `document` names, when it is open and can be edited.
    pub(super) fn editable_named_board(
        &self,
        args: &CommandArgs,
    ) -> Result<std::path::PathBuf, String> {
        editable_named_board(self, args)
    }

    /// Run `command` on the board at `path` as one undo step labelled
    /// `label`, then answer with the drawing `id` as it is.
    fn run_graphic_command(
        &mut self,
        path: &std::path::Path,
        command: signex_engine::pcb::BoardCommand,
        label: &str,
        id: Uuid,
    ) -> Result<Value, String> {
        run_graphic_command(self, path, command, label, id)
    }
}

fn editable_named_board(app: &Signex, args: &CommandArgs) -> Result<std::path::PathBuf, String> {
    let path = app.named_output_board(args)?;
    let engine = app
        .document_state
        .board_engine(&path)
        .ok_or("the board is not open")?;
    if engine.board().unknown.newer_minor_source.is_some() {
        return Err(t!(app.ui_state.i18n, ids::PCB_PRIM_READ_ONLY).into_string());
    }
    Ok(path)
}

fn run_graphic_command(
    app: &mut Signex,
    path: &std::path::Path,
    command: signex_engine::pcb::BoardCommand,
    label: &str,
    id: Uuid,
) -> Result<Value, String> {
    let revision = app
        .document_state
        .board_engine(path)
        .map(|engine| engine.revision())
        .ok_or("the board is not open")?;
    let step = CheckedStep {
        label,
        expected_revision: revision,
    };
    app.execute_board_commands(path, vec![command], Some(step))
        .map_err(|error| error.to_string())?;
    let engine = app
        .document_state
        .board_engine(path)
        .ok_or("the board is not open")?;
    let graphic = gfx::graphic_of(engine.board(), id).ok_or("the drawing is gone")?;
    Ok(graphic_answer(path, graphic, engine.revision()))
}

/// The drawing the operands of `add_board_graphic` make on `board`.
fn new_graphic(app: &Signex, board: &PcbBoard, args: &CommandArgs) -> Result<BoardGraphic, String> {
    let kind = text(args, "kind")
        .and_then(BoardGraphicKind::from_id)
        .ok_or_else(|| {
            let kinds: Vec<&str> = BoardGraphicKind::ALL.iter().map(|k| k.id()).collect();
            format!("`kind` is one of {}", kinds.join(", "))
        })?;
    let path = app.named_output_board(args)?;
    let layer = match text(args, "layer") {
        Some(token) => parse_pcb_layer(token.trim())
            .ok_or_else(|| format!("`{token}` is not a board layer name"))?,
        None => app.pcb_layer_view(&path).active(),
    };
    if !takes_board_graphics(layer) {
        return Err(
            "a drawing goes on any layer but a keep-out; name one with `layer`".to_string(),
        );
    }
    let origin = board.options.origin;
    let need = |name: &str| {
        point(args, name)
            .map(|p| origin.from_user(p))
            .ok_or_else(|| format!("a {} needs the operand `{name}`", kind.id()))
    };
    // The project's drawing defaults, not the person's tool form (#2876).
    let defaults = app.document_state.board_drawing_defaults_for(&path);
    let style = gfx::GraphicStyle {
        layer,
        width_mm: defaults.width_mm,
    };
    let id = Uuid::now_v7();
    let drawing = match kind {
        BoardGraphicKind::Line => gfx::new_line(id, need("start")?, need("end")?, style),
        BoardGraphicKind::Arc => gfx::new_arc(id, need("at")?, need("start")?, need("end")?, style),
        BoardGraphicKind::Circle => gfx::new_circle(id, need("at")?, need("end")?, style),
        BoardGraphicKind::Rectangle => gfx::new_rectangle(id, need("start")?, need("end")?, style),
        BoardGraphicKind::TextFrame => {
            let body = text(args, "text").map_or_else(
                || t!(app.ui_state.i18n, ids::PCB_TOOL_TEXT_FRAME_TEXT).into_string(),
                text_from_field,
            );
            let (a, b) = (need("start")?, need("end")?);
            gfx::new_text_frame(id, a, b, style, body, defaults.text_height_mm)
        }
    };
    drawing.ok_or_else(|| format!("the points make no {}", kind.id()))
}

/// `add_board_graphic document=<board> kind=<kind> [at=x,y] [start=x,y]
/// [end=x,y] [layer=..] [text=..]`: one drawing, one undo step.
pub(super) fn add_board_graphic(app: &mut Signex, args: &CommandArgs) -> Ran {
    let path = match app.editable_named_board(args) {
        Ok(path) => path,
        Err(reason) => return refused(reason),
    };
    let Some(board) = app.document_state.pcb_board(&path) else {
        return refused("the board is not open");
    };
    let drawing = match new_graphic(app, board, args) {
        Ok(drawing) => drawing,
        Err(reason) => return refused(reason),
    };
    let id = drawing.uuid;
    let label = drawing
        .kind()
        .map(|kind| t!(app.ui_state.i18n, BoardPlaceTool::for_graphic(kind).name()).into_string())
        .unwrap_or_default();
    match app.run_graphic_command(&path, gfx::place_graphic(drawing), &label, id) {
        Ok(answer) => (CommandOutcome::Answered(answer), Task::none()),
        Err(reason) => refused(reason),
    }
}
