//! What the window adds to a command's operands before the core plans it:
//! values only a window holds, for an operand the caller left out. The core
//! refuses a missing one and never picks it (ADR-0006, driving ports). And
//! what no operand names: the names of the net index, the sheets above the
//! one edited, the grid in view, how a paste is numbered, the folders
//! snippets are kept under, the board in view, and the sheet a board
//! component's part is on.

use std::borrow::Cow;
use std::collections::HashSet;
use std::path::{Path, PathBuf};

use signex_i18n::{ids, t};
use signex_types::format::pcb_layer_token;
use signex_types::pcb_graphic::BoardGraphicKind;
use uuid::Uuid;

use super::{CommandArgs, OperandValue};
use crate::app::core::call_context::{IndexedNames, LinkedSheet, ReuseFolders};
use crate::app::core::paste_numbering::PasteFacts;
use crate::app::document_ids::DocumentEntry;
use crate::app::handlers::pcb_primitive::selected_tracks_on;
use crate::app::handlers::pcb_tune::{selected_tracks, text_operand};
use crate::app::project_tab::copy_name;
use crate::app::state::commands::variant_edits::copied_variant;
use crate::app::state::commands::wires::corner_token;
use crate::app::state::project_case::fold_of;
use crate::app::{Signex, TuneMsg, project_tab};
use crate::keymap::AppCommandId;

/// `args` with the window's value for each operand `command` takes one for
/// and the caller left out.
pub(super) fn with_window_values<'a>(
    app: &Signex,
    command: &AppCommandId,
    args: &'a CommandArgs,
) -> Cow<'a, CommandArgs> {
    let values = match command.as_str() {
        "place_wire" | "draw_wire" | "place_bus" | "draw_bus" => vec![run_corner(app, args)],
        "add_board_graphic" => {
            let board = app.named_output_board(args).ok();
            vec![active_layer(app, args, board), frame_text(app, args)]
        }
        "import_dxf" => {
            let board = match args.operand("document") {
                Some(_) => app.named_output_board(args).ok(),
                None => implied_board(app, command, args),
            };
            vec![active_layer(app, args, board)]
        }
        "project_duplicate_variant" => vec![copy_name_of(app, args)],
        "tune_net_length" => vec![tuned_tracks(app, args, TuneMsg::NetLengthRequested)],
        "tune_diff_pair" => vec![tuned_tracks(app, args, TuneMsg::DiffPairRequested)],
        "set_diff_pair_width" => vec![selected_ids(app, args, selected_tracks_on)],
        _ => return Cow::Borrowed(args),
    };
    let mut filled = Cow::Borrowed(args);
    for (name, value) in values.into_iter().flatten() {
        let operands = &mut filled.to_mut().operands.values;
        operands.insert(name.to_string(), value);
    }
    filled
}

/// The names of the last net index of the project `target` names, for a
/// command that notes the names it does not find; none for any other.
pub(super) fn indexed_names(
    app: &Signex,
    command: &AppCommandId,
    target: &Result<DocumentEntry, String>,
) -> IndexedNames {
    if !matches!(
        command.as_str(),
        "create_module" | "add_module_members" | "set_net_drawing_policy"
    ) {
        return IndexedNames::default();
    }
    // A target that names no project is refused by the core.
    (target.as_ref().ok())
        .and_then(|entry| app.document_state.project_of_entry(entry).ok())
        .map(|project| project_tab::indexed_names(app, project.id))
        .unwrap_or_default()
}

/// The sheets above `sheet` for a command that places a sheet symbol there;
/// none for any other.
pub(super) fn sheets_above(
    app: &Signex,
    command: &AppCommandId,
    sheet: Option<&Path>,
) -> HashSet<String> {
    match (command.as_str(), sheet) {
        ("place_sheet_symbol" | "create_sheet_symbol_from_sheet", Some(sheet)) => {
            sheets_above_known(app, sheet)
        }
        _ => HashSet::new(),
    }
}

/// The keys of the sheets above `sheet` in the hierarchy a window holds for
/// it; none without one.
pub(crate) fn sheets_above_known(app: &Signex, sheet: &Path) -> HashSet<String> {
    let fold = fold_of(app.document_state.document_project(sheet));
    app.hierarchy_describing(sheet)
        .map(|(hierarchy, _)| hierarchy.sheets_above(sheet, fold))
        .unwrap_or_default()
}

/// The pitch of the grid in view for a command that places the content of a
/// file; 0 for any other.
pub(super) fn view_grid_mm(app: &Signex, command: &AppCommandId) -> f64 {
    match command.as_str() {
        "import_graphics" | "place_design_block" | "place_graphic" | "place_snippet" => {
            app.fragment_grid_mm()
        }
        _ => 0.0,
    }
}

/// How the window numbers the parts pasted onto `sheet`, for a command that
/// places a file with parts; the default for any other.
pub(super) fn paste_facts(
    app: &Signex,
    command: &AppCommandId,
    sheet: Option<&Path>,
) -> PasteFacts {
    match (command.as_str(), sheet) {
        ("place_design_block" | "place_snippet", Some(sheet)) => app.paste_facts(sheet),
        _ => PasteFacts::default(),
    }
}

/// The folders snippets are kept under for `place_snippet`; none for any
/// other command.
pub(super) fn reuse_folders(app: &Signex, command: &AppCommandId) -> ReuseFolders {
    match command.as_str() {
        "place_snippet" => app.reuse_folders(),
        _ => ReuseFolders::default(),
    }
}

/// The board in view for a DXF import that names no `document`; none for any
/// other command.
pub(super) fn implied_board(
    app: &Signex,
    command: &AppCommandId,
    args: &CommandArgs,
) -> Option<PathBuf> {
    let imports = matches!(command.as_str(), "import_dxf" | "import_dxf_outline");
    if !imports || args.operand("document").is_some() || !app.has_active_pcb() {
        return None;
    }
    app.active_tab_path()
}

/// The sheet with the part of the component a pin or gate swap names; none
/// for any other command, and for a component the core refuses.
pub(super) fn linked_sheet(
    app: &Signex,
    command: &AppCommandId,
    args: &CommandArgs,
) -> Option<LinkedSheet> {
    if !matches!(command.as_str(), "swap_pins" | "swap_gates") {
        return None;
    }
    let path = app.named_output_board(args).ok()?;
    let board = app.document_state.pcb_board(&path)?;
    let component = (app.document_state)
        .board_component(&path, board, &args.operands.values)
        .ok()?;
    app.linked_sheet_of(&path, component)
}

/// An operand's name and the window's value for it.
type WindowValue = Option<(&'static str, OperandValue)>;

/// `corner` of a wire or bus run: as the window's draw mode bends one.
fn run_corner(app: &Signex, args: &CommandArgs) -> WindowValue {
    if args.operand("corner").is_some() {
        return None;
    }
    let corner = corner_token(app.interaction_state.corner_rule);
    Some(("corner", OperandValue::Text(corner.to_string())))
}

/// `ids` of a length tuning that names no net: the tracks selected on the
/// board named, when it is the one in view.
fn tuned_tracks(app: &Signex, args: &CommandArgs, tuning: TuneMsg) -> WindowValue {
    selected_ids(app, args, |app, board| selected_tracks(app, board, tuning))
}

/// `ids` of a command that names no net: the tracks `selected` finds on the
/// board named.
fn selected_ids(
    app: &Signex,
    args: &CommandArgs,
    selected: impl FnOnce(&Signex, &Path) -> Vec<Uuid>,
) -> WindowValue {
    if args.operand("ids").is_some() || text_operand(args, "net").is_some() {
        return None;
    }
    // A board that is not found is refused by the core, before its tracks.
    let board = app.named_output_board(args).ok()?;
    let tracks = selected(app, &board);
    (!tracks.is_empty()).then_some(("ids", OperandValue::Targets(tracks)))
}

/// `layer` of a drawing: the active layer of `board`, the one drawn on. A
/// board that is not found is refused by the core, before its layer.
fn active_layer(app: &Signex, args: &CommandArgs, board: Option<PathBuf>) -> WindowValue {
    if args.operand("layer").is_some() {
        return None;
    }
    let active = app.pcb_layer_view(&board?).active();
    Some(("layer", OperandValue::Text(pcb_layer_token(active))))
}

/// `text` of a text frame: the word its tool starts with, in the language of
/// the window.
fn frame_text(app: &Signex, args: &CommandArgs) -> WindowValue {
    let kind = match args.operand("kind") {
        Some(OperandValue::Text(kind)) => BoardGraphicKind::from_id(kind),
        _ => None,
    };
    if kind != Some(BoardGraphicKind::TextFrame) || args.operand("text").is_some() {
        return None;
    }
    let word = t!(app.ui_state.i18n, ids::PCB_TOOL_TEXT_FRAME_TEXT).into_string();
    Some(("text", OperandValue::Text(word)))
}

/// `value` of a copied variant: the first free name the Variant Manager gives
/// a copy, in the language of the window.
fn copy_name_of(app: &Signex, args: &CommandArgs) -> WindowValue {
    if args.operand("value").is_some() {
        return None;
    }
    let Some(OperandValue::Document(target)) = args.operand("document") else {
        return None;
    };
    // A project that is not found is refused by the core, before its name.
    let data = &app.project_named(target).ok()?.data;
    let from = copied_variant(data, text_operand(args, "name").unwrap_or_default());
    let name = copy_name(data, from, &app.ui_state.i18n)?;
    Some(("value", OperandValue::Text(name)))
}
