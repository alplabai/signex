//! Copying a font file into the project (#1178): read it, check it is a font
//! the project may carry, and write it to `assets/fonts/<sha256>.<ext>`
//! through the document store, admitted for the subject that asked
//! (`handlers/document_files/store_create.rs`).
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
use signex_commands::admission::Subject;
use signex_i18n::{I18n, Translatable, ids, t};
use signex_output::font_file::{FontFileProblem, inspect_font_file};
use signex_types::project::{
    FontFileInfo, MAX_PROJECT_FONT_BYTES, is_project_font_asset_path, project_font_asset_path,
    project_font_extension,
};

use super::{ProjectFontsMsg, message};
use crate::app::handlers::canvas::escapes_through_symlink;
use crate::app::handlers::document_files::store_create::{CreatePlace, Creation, StoreFiles};
use crate::app::state::ProjectId;
use crate::app::state::untrusted_file::{UntrustedRead, read_regular_file};
use crate::app::{Message, Signex};
use crate::ignore::IgnoreResult;
use crate::persist::ContentHash;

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
    /// The bytes it was stored with: only these are taken back.
    pub written: ContentHash,
    /// False when the same bytes were already in the folder.
    pub copied: bool,
}

/// A picked font file the project may carry, read and checked.
#[derive(Debug)]
pub(super) struct FontToStore {
    file_name: String,
    /// Where the project keeps it, relative to its folder.
    path: String,
    info: FontFileInfo,
    bytes: Vec<u8>,
}

/// Where the copy of a font called `name` is asked for: anywhere below the
/// project's folder, admitted for that project.
pub(super) fn font_place(project_id: ProjectId, project_dir: &Path, name: &Path) -> CreatePlace {
    let file = project_dir.join(name.file_name().unwrap_or(name.as_os_str()));
    CreatePlace {
        project: Some(project_id),
        folder: project_dir.to_path_buf(),
        beside: file.clone(),
        file,
    }
}

/// `file` could not be read or copied, and why.
pub(super) fn not_copied(file: impl Into<String>, why: impl Into<String>) -> Translatable {
    Translatable::new(ids::PROJECT_FONTS_IO)
        .arg("file", file.into())
        .arg("why", why.into())
}

/// Read `source` and check it is a font file the project may carry.
pub(super) fn read_font_file(source: &Path) -> Result<FontToStore, Translatable> {
    let file_name = source
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_else(|| source.display().to_string());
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
        UntrustedRead::Io(error) => not_copied(&file_name, error.to_string()),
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
    Ok(FontToStore {
        file_name,
        path,
        info,
        bytes,
    })
}

/// Copy `source` into `project_dir`'s font folder through `files`, or say why
/// not. Nothing is written for a refused file. `listed` holds the font paths
/// the project's list names (`listed_font_paths`).
pub(super) fn store_font_file(
    source: &Path,
    project_dir: &Path,
    listed: &HashSet<String>,
    files: &mut StoreFiles,
) -> Result<StoredFont, Translatable> {
    let font = read_font_file(source)?;
    let target = project_dir.join(&font.path);
    // A cloned project's `assets/fonts` may link anywhere, the person's own
    // font folder included: never write through a link out of the project.
    // The store refuses it too; this names the reason.
    if escapes_through_symlink(project_dir, &target) {
        return Err(Translatable::new(ids::PROJECT_FONTS_OUTSIDE_PROJECT).arg("path", font.path));
    }
    let copied = place_copy(&font, &target, listed.contains(&font.path), files)?;
    Ok(StoredFont {
        written: ContentHash::of(&font.bytes),
        file_name: font.file_name,
        path: font.path,
        dir: project_dir.to_path_buf(),
        info: font.info,
        copied,
    })
}

/// Write `font` at `target`; `false` when it is there already.
///
/// Content-addressed: the same bytes under this name are this font. Other
/// bytes there that the project's list names are refused and left as they
/// are (Q8); other bytes it does not name are a leftover of an add that was
/// not listed, and are replaced (Caner, 2026-12-02, #3401 Q14). `is_listed`
/// is the list as the add began.
fn place_copy(
    font: &FontToStore,
    target: &Path,
    is_listed: bool,
    files: &mut StoreFiles,
) -> Result<bool, Translatable> {
    let failed = |why: String| not_copied(&font.file_name, why);
    let found = files.read(target);
    if matches!(&found, Ok(Some(on_disk)) if *on_disk == font.bytes) {
        return Ok(false);
    }
    if is_listed && !matches!(found, Ok(None)) {
        return Err(Translatable::new(ids::PROJECT_FONTS_TARGET_EXISTS)
            .arg("file", font.file_name.clone())
            .arg("path", font.path.clone()));
    }
    let Some(leftover) = found.map_err(failed)? else {
        (files.create_with_folders(target, &font.bytes)).map_err(|why| failed(why.to_string()))?;
        return Ok(true);
    };
    let is_replaced = files
        .replace(target, &font.bytes, ContentHash::of(&leftover))
        .map_err(failed)?;
    if !is_replaced {
        return Err(failed("another program changed the file there".into()));
    }
    Ok(true)
}

/// [`store_font_file`] for each of `sources`, in order, with what came of it:
/// the files of an installed family (Add <family> to project, #3401).
pub(super) fn store_font_files(
    sources: &[PathBuf],
    project_dir: &Path,
    listed: &HashSet<String>,
    files: &mut StoreFiles,
) -> Vec<(PathBuf, Result<StoredFont, Translatable>)> {
    let mut stored = Vec::with_capacity(sources.len());
    for source in sources {
        let result = store_font_file(source, project_dir, listed, files);
        stored.push((source.clone(), result));
    }
    stored
}

/// Take `font`'s copy back out of the open project `project_id` in
/// `project_dir`, whose list does not name it, through the document store.
/// `asked_by` asked for the add. It ends in `CopyRemoved`.
pub(super) fn take_back_copy(
    app: &mut Signex,
    project_id: ProjectId,
    project_dir: &Path,
    font: &StoredFont,
    asked_by: Subject,
) -> Task<Message> {
    let target = project_dir.join(&font.path);
    let place = CreatePlace {
        file: target.clone(),
        ..font_place(project_id, project_dir, &target)
    };
    let (copy, written) = (target.clone(), font.written);
    Creation::new(
        place,
        asked_by,
        move |files| files.take_back(&copy, written),
        move |taken| {
            let left = taken.err().map(|failed| (target, failed.why));
            message(project_id, ProjectFontsMsg::CopyRemoved { left })
        },
    )
    .begin(app)
}

/// Remove `path` (relative to `project_dir`), a font file an add copied that
/// no project lists since its own closed, on a worker. Written directly: the
/// project's root is released, and no decision binds a closed project's
/// folder again.
/// Only a file of the project's font folder is removed, never one reached
/// through a link out of the project; a failure is said in Messages.
pub(super) fn remove_unlisted_copy(
    project_dir: PathBuf,
    path: String,
    i18n: Arc<I18n>,
) -> Task<Message> {
    Task::future(async move {
        // ast-grep-ignore: no-raw-blocking-spawn (remove_copy_now does file IO itself; census edit rule)
        tokio::task::spawn_blocking(move || remove_copy_now(&project_dir, &path, &i18n))
            .await
            .ignore("the removal says its own failure");
    })
    .discard()
}

fn remove_copy_now(project_dir: &Path, path: &str, i18n: &I18n) {
    let target = project_dir.join(path);
    if !is_project_font_asset_path(path) || escapes_through_symlink(project_dir, &target) {
        return;
    }
    match std::fs::remove_file(&target) {
        Ok(()) => {}
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
        Err(error) => say_copy_left(&target, &error.to_string(), i18n),
    }
}

/// Say in Messages that the copy at `target` is still there, and why.
pub(super) fn say_copy_left(target: &Path, why: &str, i18n: &I18n) {
    let line = t!(
        i18n,
        ids::PROJECT_FONTS_COPY_LEFT,
        "path" => target.display().to_string(),
        "why" => why
    );
    // Whole: the reason follows the full path (#3491).
    crate::diagnostics::log_worded_warning(line.into_string());
}

fn too_large(file_name: &str) -> Translatable {
    Translatable::new(ids::PROJECT_FONTS_TOO_LARGE)
        .arg("file", file_name.to_string())
        .arg("mib", MAX_PROJECT_FONT_BYTES / (1024 * 1024))
}

#[cfg(test)]
#[path = "store_tests.rs"]
mod tests;
