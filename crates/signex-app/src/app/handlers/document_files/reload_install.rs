//! What each kind of document does with its file read back, for a reload and
//! a History restore alike: put it in the place of the open document
//! (`FileReader::install`), or drop the open one when the file cannot be read
//! (`FileReader::drop_unread`), so that no save writes it over the file.

use std::path::Path;

use iced::Task;
use signex_types::pcb::PcbBoard;
use signex_types::schematic::SchematicSheet;

use super::history::report_restore_failure;
use super::reload_sheet::land_reloaded_sheet;
use crate::app::state::ReloadInput;
use crate::app::state::document_kinds::{LandedRead, ReadTarget};
use crate::app::{Message, Signex};

/// Replaces the engine's sheet and keeps the camera. A restore is committed
/// as it was written, repaired or read-only (#1402) too, as a footprint's and
/// a symbol's is (#1025).
pub(crate) fn install_sheet(
    app: &mut Signex,
    sheet: SchematicSheet,
    at: ReadTarget<'_>,
) -> LandedRead {
    let input = ReloadInput {
        in_view: at.tab == app.document_state.active_tab,
        read_from: at.read_from,
        disk: at.disk,
    };
    let (is_installed, is_repaired) = land_reloaded_sheet(app, at.path, sheet, input);
    LandedRead {
        is_installed,
        is_repaired,
        commits: is_installed,
    }
}

/// Replaces the tab's board; `DocumentState::settle_reread_board` says
/// whether it reads modified and what a restore commits.
pub(crate) fn install_board(
    app: &mut Signex,
    mut board: PcbBoard,
    at: ReadTarget<'_>,
) -> LandedRead {
    crate::app::load_gateway::report_unusable_zone_holes(at.path, &board);
    crate::app::source_fill_notes::report_source_fills(at.path, &board);
    let i18n = &app.ui_state.i18n;
    // A board read again says what its open says (#4486, #4227).
    crate::app::load_gateway::report_vias_covered_without_tenting(i18n, at.path, &board);
    crate::app::board_limit_report::report(&app.document_state, at.path, &board, i18n);
    let is_repaired = crate::app::sheet_repairs::take_and_log_board(at.path, &mut board);
    // A board read from disk ends its sketch mode (#2234).
    app.end_board_sketch_of(at.path);
    app.document_state.set_pcb_board(at.tab, board);
    if at.tab == app.document_state.active_tab {
        // Refresh canvas; preserve camera (don't fit-to-board).
        app.show_loaded_board(false, false);
    }
    (app.document_state).settle_reread_board(at.path, is_repaired)
}

/// Replaces the editor (`DocumentState::replace_reread_footprint`).
pub(crate) fn install_footprint(
    app: &mut Signex,
    file: signex_library::FootprintFile,
    at: ReadTarget<'_>,
) -> LandedRead {
    // It reads the editor about to go.
    app.warn_if_cascade_owed(at.path);
    let is_snap_enabled = app.ui_state.snap_enabled;
    let landed = (app.document_state).replace_reread_footprint(at.path, file, is_snap_enabled);
    if let Some(editor) = app.document_state.footprint_editors.get_mut(at.path) {
        editor.gui.canvas_cache.clear();
    }
    landed
}

/// Replaces the editor (`DocumentState::replace_reread_symbol`).
pub(crate) fn install_symbol(
    app: &mut Signex,
    file: signex_library::SymbolFile,
    at: ReadTarget<'_>,
) -> LandedRead {
    // It reads the editor about to go.
    app.warn_if_cascade_owed(at.path);
    app.document_state.replace_reread_symbol(at.path, file)
}

/// The sheet's file cannot be read: the core drops its engine, the shell what
/// it drew of it. `card` is what the error card says.
pub(crate) fn drop_unread_sheet(app: &mut Signex, tab: usize, path: &Path, card: String) {
    if tab == app.document_state.active_tab {
        app.discard_state_of_replaced_engine();
    }
    app.document_state.drop_unread_sheet(path);
    report_restore_failure(app, card);
}

/// The same for a board: a save then refuses, and the canvas stops drawing
/// it.
pub(crate) fn drop_unread_board(app: &mut Signex, tab: usize, path: &Path, card: String) {
    app.end_board_sketch_of(path);
    app.document_state.drop_unread_board(tab, path);
    if tab == app.document_state.active_tab {
        app.show_empty_document(false);
    }
    report_restore_failure(app, card);
}

/// The same for a symbol or a footprint, whose editor goes. A tab whose file
/// nothing reads back comes here too: it holds no editor to drop.
pub(crate) fn drop_unread_primitive(app: &mut Signex, path: &Path, card: String) {
    app.warn_if_cascade_owed(path);
    app.document_state.drop_primitive_draft(path);
    report_restore_failure(app, card);
}

/// The same for a block diagram, whose tab goes too: with no diagram it
/// shows nothing.
pub(crate) fn drop_unread_block_diagram(
    app: &mut Signex,
    tab: usize,
    path: &Path,
    card: String,
) -> Task<Message> {
    app.document_state.drop_block_diagram(path);
    app.document_view.block_diagrams.remove(path);
    report_restore_failure(app, card);
    app.close_block_diagram_tab(tab, false)
}
