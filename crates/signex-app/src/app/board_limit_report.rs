//! What Messages says when a board opens or reloads, or its project's limit
//! is set, with stored points past the board coordinate limit (#4227): the
//! board is not refused and the items are named. Rules: `docs/PCB_TOOLS.md`,
//! "Board coordinate limit".

use std::path::{Path, PathBuf};

use signex_engine::pcb::coordinate_limit::outside_limit;
use signex_i18n::{Arg, I18n, ids};
use signex_types::pcb::PcbBoard;

use crate::app::Signex;
use crate::app::state::{DocumentState, ProjectId};

/// How many items a line names before it counts the rest.
const NAMED: usize = 5;

/// Write the line for `board`, read from `path`, to Messages when any of
/// its stored points lie past its project's limit.
pub(crate) fn report(docs: &DocumentState, path: &Path, board: &PcbBoard, i18n: &I18n) {
    if let Some(line) = outside_line(docs, path, board, i18n) {
        crate::diagnostics::log_worded_warning(line);
    }
}

/// After `project`'s limit is set (#4227): the line for each of its boards
/// open in a tab, in path order. A lower limit is not refused for items
/// already past it; they are named here as on open.
pub(crate) fn report_project_boards(app: &Signex, project: ProjectId) {
    let docs = &app.document_state;
    let is_of_project = |path: &&PathBuf| {
        (docs.board_project(path, None)).is_some_and(|loaded| loaded.id == project)
    };
    let mut paths: Vec<&PathBuf> = docs.boards.keys().filter(is_of_project).collect();
    paths.sort();
    for path in paths {
        let board = docs.boards[path].board();
        report(docs, path, board, &app.ui_state.i18n);
    }
}

/// The Messages line naming what of `board` lies past its project's limit;
/// none when all of it is inside.
pub(crate) fn outside_line(
    docs: &DocumentState,
    path: &Path,
    board: &PcbBoard,
    i18n: &I18n,
) -> Option<String> {
    let limit = docs.board_coordinate_limit(path);
    let outside = outside_limit(board, limit);
    if outside.is_empty() {
        return None;
    }
    let named: Vec<String> = (outside.keys().take(NAMED))
        .map(ToString::to_string)
        .collect();
    let file = path.file_name().unwrap_or_default().to_string_lossy();
    let args = [
        ("file", Arg::from(file.to_string())),
        ("count", Arg::from(outside.len())),
        ("limit", Arg::from(limit.to_string())),
        ("items", Arg::from(named.join(", "))),
        ("more", Arg::from(outside.len() - named.len())),
    ];
    Some(i18n.message_plain(ids::PROJECT_BOARD_LIMIT_OUTSIDE_ON_OPEN, &args))
}
