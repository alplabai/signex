//! May the save of a document start now: the core decides
//! (`state/save_start.rs`), the shell looks for a folder a rename left.

use std::path::Path;

use anyhow::{Result, anyhow};

use crate::app::Signex;
use crate::app::handlers::dock::project_navigation::folder_moved_away;
use crate::app::path_ops::PathOpId;
use crate::app::state::{Check, SaveStart};

/// Refuse a save of `path` that may not start now, asked in `order`
/// (`save_order`); `queued_before` marks a save that waited.
pub(crate) fn may_save_start(
    app: &Signex,
    path: &Path,
    order: &'static [Check],
    queued_before: Option<PathOpId>,
) -> Result<()> {
    let moved_away = (order.contains(&Check::FolderMoves))
        .then(|| folder_moved_away(app, path))
        .flatten();
    let start = SaveStart {
        path,
        order,
        queued_before,
        moved_away,
    };
    (app.document_state.may_save_start(&start)).map_err(|why| anyhow!(why.save_line(path)))
}
