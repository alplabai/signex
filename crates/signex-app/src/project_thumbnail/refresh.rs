//! The start-up refresh (#2590): a preview whose board or root sheet changed
//! outside Signex is redrawn, and a project never saved in Signex gets its
//! first one. Blocking: boot runs it on a worker, never in `update`.
//!
//! A project's preview is stale when its cache file is missing, does not
//! read as this project's render, or is older than the file it is drawn
//! from (the project's board, else its root sheet). Rules:
//! `docs/PROJECT_THUMBNAILS.md`.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::SystemTime;

use signex_types::format::{FormatError, SnxPcb, SnxSchematic};
use signex_types::listed_files::{may_read_as_board, may_read_as_sheet};
use signex_types::project::{ProjectData, parse_project};

use super::{Thumbnail, ThumbnailKind, cache, snapshot};

/// What the refresh redrew, and the projects it could not.
#[derive(Debug, Clone, Default)]
pub struct RefreshedThumbnails {
    /// Fresh renders, already written to the cache, by listed project path.
    pub drawn: Vec<(PathBuf, Arc<Thumbnail>)>,
    /// A project whose source could not be read or whose render could not
    /// be written, with the reason in English.
    pub failed: Vec<(PathBuf, String)>,
}

/// The file a project's preview is drawn from: its board (a project names
/// one, `pcb_file`, and that board is the cover), else its root sheet.
pub fn preview_source(project: &Path, data: &ProjectData) -> Option<(ThumbnailKind, PathBuf)> {
    let dir = project.parent().unwrap_or_else(|| Path::new(""));
    let named = |file: Option<&String>| {
        let file = file?.trim();
        (!file.is_empty()).then(|| dir.join(file))
    };
    if let Some(board) = named(data.pcb_file.as_ref()) {
        return Some((ThumbnailKind::Board, board));
    }
    named(data.schematic_root.as_ref()).map(|sheet| (ThumbnailKind::Sheet, sheet))
}

/// Whether a render cached at `cached` (`None`: no usable cache file) is
/// older than its source, changed at `source`.
pub fn is_stale(source: SystemTime, cached: Option<SystemTime>) -> bool {
    cached.is_none_or(|cached| source > cached)
}

/// Redraw every stale preview of `projects` under the config `root`.
pub fn refresh_all(root: &Path, projects: &[PathBuf]) -> RefreshedThumbnails {
    let mut refreshed = RefreshedThumbnails::default();
    for project in projects {
        match refresh_one(root, project) {
            Ok(Some(drawn)) => refreshed.drawn.push((project.clone(), Arc::new(drawn))),
            Ok(None) => {}
            Err(reason) => refreshed.failed.push((project.clone(), reason)),
        }
    }
    refreshed
}

/// The fresh render of `project`, written to the cache, or `None` when the
/// cached one is current or there is nothing to draw (a project missing on
/// disk keeps its dashed tile; one naming no board or sheet, or a source
/// that is not there, has no preview).
fn refresh_one(root: &Path, project: &Path) -> Result<Option<Thumbnail>, String> {
    if !project.is_file() {
        return Ok(None);
    }
    let data = parse_project(project).map_err(|e| e.to_string())?;
    let Some((kind, source)) = preview_source(project, &data) else {
        return Ok(None);
    };
    let unreadable = |e: std::io::Error| format!("{}: {e}", source.display());
    let changed = match std::fs::metadata(&source).and_then(|m| m.modified()) {
        Ok(changed) => changed,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(unreadable(e)),
    };
    let may_read = match kind {
        ThumbnailKind::Board => may_read_as_board(&source),
        ThumbnailKind::Sheet => may_read_as_sheet(&source),
    };
    may_read.map_err(|why| format!("{} {why}", source.display()))?;
    if !is_stale(changed, cached_at(root, project)) {
        return Ok(None);
    }
    let text = std::fs::read_to_string(&source).map_err(unreadable)?;
    let unparsable = |e: FormatError| format!("{}: {e}", source.display());
    let thumbnail = match kind {
        ThumbnailKind::Board => snapshot::board(&SnxPcb::parse(&text).map_err(unparsable)?.board),
        ThumbnailKind::Sheet => {
            snapshot::sheet(&SnxSchematic::parse(&text).map_err(unparsable)?.sheet)
        }
    };
    cache::write(root, project, &thumbnail)?;
    Ok(Some(thumbnail))
}

/// When the cache file of `project` was written, if it reads as this
/// project's render of this version.
fn cached_at(root: &Path, project: &Path) -> Option<SystemTime> {
    let path = cache::cache_path(root, project);
    let bytes = std::fs::read(&path).ok()?;
    cache::decode(project, &bytes)?;
    std::fs::metadata(&path).and_then(|m| m.modified()).ok()
}
