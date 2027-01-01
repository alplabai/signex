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
use crate::app::{FootprintDocument, Message, Signex, SymbolDocument};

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

/// Replaces the tab's board. Leaving it dirty would let Ctrl+S encode the
/// board again and drop the restored file's comments and formatting, so the
/// bytes on disk are committed as they are. A board repaired on load (#1886)
/// is the exception: the file does not hold the repair, so it stays modified.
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
    set_reloaded_dirty(app, at.path, is_repaired);
    LandedRead {
        is_installed: true,
        is_repaired,
        commits: !is_repaired,
    }
}

/// Replaces the editor. A load repair makes it differ from disk, so it is
/// dirty, after a Reload too (#3197); otherwise it matches disk and the stale
/// marker must go.
pub(crate) fn install_footprint(
    app: &mut Signex,
    file: signex_library::FootprintFile,
    at: ReadTarget<'_>,
) -> LandedRead {
    let snap_disabled = !app.ui_state.snap_enabled;
    let editor = FootprintDocument::reloaded(at.path.to_path_buf(), file)
        .with_global_snap_disabled(snap_disabled);
    let is_repaired = editor.is_dirty();
    app.warn_if_cascade_owed(at.path);
    let editors = &mut app.document_state.footprint_editors;
    editors.insert(at.path.to_path_buf(), editor);
    set_reloaded_dirty(app, at.path, is_repaired);
    if let Some(editor) = app.document_state.footprint_editors.get_mut(at.path) {
        editor.gui.canvas_cache.clear();
    }
    LandedRead {
        is_repaired,
        ..LandedRead::CLEAN
    }
}

pub(crate) fn install_symbol(
    app: &mut Signex,
    file: signex_library::SymbolFile,
    at: ReadTarget<'_>,
) -> LandedRead {
    let mut editor = SymbolDocument::new(at.path.to_path_buf(), file);
    // Carry the counter over so a delete warning raised on the replaced
    // editor reads stale (#1903).
    let replaced = app.document_state.symbol_editors.get(at.path);
    let carried = replaced.map(|old| old.draft.history_generation + 1);
    editor.draft.history_generation =
        carried.unwrap_or_else(|| app.document_state.next_symbol_history_base());
    app.warn_if_cascade_owed(at.path);
    let editors = &mut app.document_state.symbol_editors;
    editors.insert(at.path.to_path_buf(), editor);
    set_reloaded_dirty(app, at.path, false);
    LandedRead::CLEAN
}

/// The engine still holds the sheet of before and is what Ctrl+S writes, so
/// drop it. Saving then has no open schematic to write. `card` is what the
/// error card says.
pub(crate) fn drop_unread_sheet(app: &mut Signex, tab: usize, path: &Path, card: String) {
    if tab == app.document_state.active_tab {
        app.discard_state_of_replaced_engine();
    }
    app.document_state.remove_engine(path);
    set_reloaded_dirty(app, path, false);
    report_restore_failure(app, card);
}

/// The same for a board: a save then refuses, and the canvas stops drawing
/// it.
pub(crate) fn drop_unread_board(app: &mut Signex, tab: usize, path: &Path, card: String) {
    app.end_board_sketch_of(path);
    app.document_state.drop_pcb_board(tab);
    set_reloaded_dirty(app, path, false);
    if tab == app.document_state.active_tab {
        app.show_empty_document(false);
    }
    report_restore_failure(app, card);
}

/// The same for a symbol or a footprint, whose editor goes. A tab whose file
/// nothing reads back comes here too: it holds no editor to drop.
pub(crate) fn drop_unread_primitive(app: &mut Signex, path: &Path, card: String) {
    app.warn_if_cascade_owed(path);
    app.document_state.footprint_editors.remove(path);
    app.document_state.symbol_editors.remove(path);
    set_reloaded_dirty(app, path, false);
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

/// Record whether a document just read back is dirty. Every kind but a
/// sheet, which the core settles (`replace_reloaded_sheet`), goes through
/// here so a stale marker cannot outlive the read (#780).
fn set_reloaded_dirty(app: &mut Signex, path: &Path, dirty: bool) {
    if dirty {
        app.document_state.mark_document_dirty(path);
    } else {
        app.document_state.mark_document_clean(path);
    }
}
