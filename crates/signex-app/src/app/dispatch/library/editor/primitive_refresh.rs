//! What a finished primitive write refreshes: the picker, the library caches
//! and the open Component Previews read the new bytes.

use std::path::Path;

use super::*;
use crate::persist::PrimitiveWritten;

/// How a finished primitive write brings the library caches and open
/// previews up to date.
pub(super) enum PostSaveRefresh<'a> {
    /// Off the UI thread; the tasks are collected for the caller to run.
    Background(&'a mut Vec<Task<Message>>),
    /// On this thread, for the blocking save (tests only), which has no task
    /// to return.
    #[cfg(test)]
    Inline,
}

/// Refresh after `written` landed at `path`. Rows the cascade moved changed
/// under their open previews: clean ones reload, dirty ones keep their draft
/// and are refused as stale on save (#1072).
///
/// The refresh follows the library the worker wrote through, which is not
/// always the one the UI thread picked (#1972): `elsewhere` is that other
/// one. An open one is refreshed as the cascade's own, an unmounted one has
/// no cache.
pub(super) fn refresh_after_write(
    app: &mut Signex,
    path: &Path,
    written: &PrimitiveWritten,
    elsewhere: Option<&Path>,
    refresh: PostSaveRefresh<'_>,
) {
    match refresh {
        PostSaveRefresh::Background(tasks) => {
            match elsewhere {
                None => {
                    tasks.push(app.refresh_primitive_cache_for(path));
                    tasks.push(app.refresh_editors_after_cascade(path, &written.cascaded_rows));
                }
                Some(root) if app.library.library_at(root).is_some() => {
                    tasks.push(app.refresh_cascaded_library(root, &written.cascaded_rows));
                }
                Some(_) => {}
            }
            for (root, rows) in &written.cascaded_elsewhere {
                tasks.push(app.refresh_cascaded_library(root, rows));
            }
        }
        #[cfg(test)]
        PostSaveRefresh::Inline => {
            match elsewhere {
                None => {
                    app.refresh_primitive_cache_blocking(path);
                    app.refresh_editors_after_cascade_blocking(path, &written.cascaded_rows);
                }
                Some(root) if app.library.library_at(root).is_some() => {
                    app.refresh_cascaded_library_blocking(root, &written.cascaded_rows);
                }
                Some(_) => {}
            }
            for (root, rows) in &written.cascaded_elsewhere {
                app.refresh_cascaded_library_blocking(root, rows);
            }
        }
    }
}
