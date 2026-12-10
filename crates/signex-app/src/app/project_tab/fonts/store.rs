//! Copying a font file into the project (#1178): read it, check it is a font
//! the project may carry, and write it to `assets/fonts/<sha256>.<ext>`.
//! Blocking file IO: it only ever runs on a worker, never in `update`. The
//! project lists the file only after this returns, so a saved project never
//! names a font file that is not on disk. A file already at the target with
//! other bytes is replaced only when the project's list does not name it (a
//! leftover, Q14); a listed one is refused and says so (Caner, 2026-12-02,
//! #3401 Q8).

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use iced::Task;
use sha2::{Digest, Sha256};
use signex_i18n::{I18n, Translatable, ids, t};
use signex_output::font_file::{FontFileProblem, inspect_font_file};
use signex_types::atomic_io::atomic_write;
use signex_types::project::{
    FontFileInfo, MAX_PROJECT_FONT_BYTES, is_project_font_asset_path, project_font_asset_path,
    project_font_extension,
};

use super::ProjectFontsMsg;
use crate::app::Message;
use crate::app::handlers::canvas::escapes_through_symlink;
use crate::app::state::ProjectId;
use crate::app::state::untrusted_file::{UntrustedRead, read_regular_file};
use crate::ignore::IgnoreResult;

/// A font file copied into the project, and what it said about itself.
#[derive(Debug, Clone, PartialEq)]
pub struct StoredFont {
    /// The file name it was added from, for the Messages line.
    pub file_name: String,
    /// Where it is now, relative to the project folder.
    pub path: String,
    /// The project folder it was stored in, so a copy can be removed by
    /// path after its project closed.
    pub dir: PathBuf,
    pub info: FontFileInfo,
    /// False when the same bytes were already in the folder.
    pub copied: bool,
}

/// Copy `source` into `project_dir`'s font folder, or say why not. Nothing
/// is written for a refused file. `listed` holds the font paths the
/// project's list names (`listed_font_paths`).
pub(super) fn store_font_file(
    source: &Path,
    project_dir: &Path,
    listed: &HashSet<String>,
) -> Result<StoredFont, Translatable> {
    let file_name = source
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_else(|| source.display().to_string());
    let io = |error: std::io::Error| {
        Translatable::new(ids::PROJECT_FONTS_IO)
            .arg("file", file_name.clone())
            .arg("why", error.to_string())
    };
    let Some(extension) = project_font_extension(&file_name) else {
        return Err(
            Translatable::new(ids::PROJECT_FONTS_NOT_A_FONT_FILE).arg("file", file_name.clone())
        );
    };
    // One open, the kind read from the handle, never more than the cap: a
    // FIFO hangs no worker and a growing file reads no further (#3249).
    let bytes = read_regular_file(source, MAX_PROJECT_FONT_BYTES).map_err(|error| match error {
        UntrustedRead::TooLarge { .. } => too_large(&file_name),
        UntrustedRead::NotARegularFile => {
            Translatable::new(ids::PROJECT_FONTS_NOT_A_REGULAR_FILE).arg("file", file_name.clone())
        }
        UntrustedRead::Io(error) => io(error),
    })?;
    let info = inspect_font_file(&bytes).map_err(|problem| match problem {
        FontFileProblem::TooLarge { .. } => too_large(&file_name),
        FontFileProblem::NotAFont => {
            Translatable::new(ids::PROJECT_FONTS_UNREADABLE_FILE).arg("file", file_name.clone())
        }
        FontFileProblem::NoFamily => Translatable::new(ids::PROJECT_FONTS_NO_FAMILY),
    })?;
    if !info.embedding.allows_project_copy() {
        let family = info
            .faces
            .first()
            .map(|face| face.family.clone())
            .unwrap_or_default();
        return Err(Translatable::new(ids::PROJECT_FONTS_RESTRICTED).arg("family", family));
    }
    let path = project_font_asset_path(&format!("{:x}", Sha256::digest(&bytes)), extension);
    let target = project_dir.join(&path);
    // A cloned project's `assets/fonts` may link anywhere, the person's own
    // font folder included: never write through a link out of the project.
    if escapes_through_symlink(project_dir, &target) {
        return Err(Translatable::new(ids::PROJECT_FONTS_OUTSIDE_PROJECT).arg("path", path));
    }
    // Content-addressed: the same bytes under this name are this font. Other
    // bytes there that the project's list names are refused and left as they
    // are (Q8); other bytes it does not name are a leftover of an add that
    // was not listed, and are replaced (Caner, 2026-12-02, #3401 Q14).
    let present =
        read_regular_file(&target, MAX_PROJECT_FONT_BYTES).is_ok_and(|on_disk| on_disk == bytes);
    if !present {
        if listed.contains(&path) && std::fs::symlink_metadata(&target).is_ok() {
            return Err(Translatable::new(ids::PROJECT_FONTS_TARGET_EXISTS)
                .arg("file", file_name.clone())
                .arg("path", path.clone()));
        }
        // Temp file, fsync, rename: atomic on every file system, and a
        // leftover is replaced whole. `listed` is the list as the add began.
        atomic_write(&target, &bytes).map_err(io)?;
    }
    Ok(StoredFont {
        file_name,
        path,
        dir: project_dir.to_path_buf(),
        info,
        copied: !present,
    })
}

/// [`store_font_file`] for each of `files`, in order, with what came of it:
/// the files of an installed family (Add <family> to project, #3401).
pub(super) fn store_font_files(
    files: &[PathBuf],
    project_dir: &Path,
    listed: &HashSet<String>,
) -> Vec<(PathBuf, Result<StoredFont, Translatable>)> {
    (files.iter())
        .map(|file| (file.clone(), store_font_file(file, project_dir, listed)))
        .collect()
}

/// Remove `path` (relative to `project_dir`), a font file an add copied that
/// the project did not list, on a worker. Only a file of the project's font
/// folder is removed, never one reached through a link out of the project;
/// a failure is said in Messages. `CopyRemoved` tells the project when it is
/// done, so a branch switch does not start meanwhile.
pub(super) fn remove_unlisted_copy(
    project_id: ProjectId,
    project_dir: PathBuf,
    path: String,
    i18n: Arc<I18n>,
) -> Task<Message> {
    Task::perform(
        async move {
            tokio::task::spawn_blocking(move || remove_copy_now(&project_dir, &path, &i18n))
                .await
                .ignore("the removal says its own failure");
        },
        move |()| super::message(project_id, ProjectFontsMsg::CopyRemoved),
    )
}

fn remove_copy_now(project_dir: &Path, path: &str, i18n: &I18n) {
    let target = project_dir.join(path);
    if !is_project_font_asset_path(path) || escapes_through_symlink(project_dir, &target) {
        return;
    }
    match std::fs::remove_file(&target) {
        Ok(()) => {}
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
        Err(error) => {
            let line = t!(
                i18n,
                ids::PROJECT_FONTS_COPY_LEFT,
                "path" => target.display().to_string(),
                "why" => error.to_string()
            );
            // Whole: the reason follows the full path (#3491).
            crate::diagnostics::log_worded_warning(line.into_string());
        }
    }
}

fn too_large(file_name: &str) -> Translatable {
    Translatable::new(ids::PROJECT_FONTS_TOO_LARGE)
        .arg("file", file_name.to_string())
        .arg("mib", MAX_PROJECT_FONT_BYTES / (1024 * 1024))
}

#[cfg(test)]
#[path = "store_tests.rs"]
mod tests;
