//! The data-loss guard on `--out`: a report must never replace the project
//! file or a sheet of the project.
//!
//! Every subcommand writes its report with an atomic replace, so
//! `erc p.snxprj --out p.snxprj` would swap the project for the report. The
//! check runs once, before any subcommand body, and compares paths the way
//! the loader keys them: made absolute through the port, lexically
//! normalised, then folded by the project's [`CaseFold`], so `./x/../p.snxprj`
//! and `P.SNXPRJ` on a case-folding volume name the same file.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use signex_net::assemble::DeclaredPageRefusalKind;
use signex_types::lexical_path::{lexically_normalize, normalize_clamped};
use signex_types::output_job::is_design_file;
use signex_types::path_key::{CaseFold, fold_key};

use crate::files::ProjectFiles;
use crate::outcome::Outcome;
use crate::project::{Project, ProjectRead, SheetSet};

#[cfg(test)]
mod tests;

/// The refusal (exit 2, nothing written) when `out` is the project file at
/// `project`, any sheet the project consists of (also reached through a
/// symlinked folder), or any other Signex document (`.snx*`); `None` when
/// `out` is not given or names another file. `read` is the run's own read of
/// the project, so the guard checks the sheets the run uses. A project that
/// cannot be read leaves the sheet check to the run itself, which reports it
/// before it writes.
pub(crate) fn refuse_overwrite(
    project: &Path,
    out: Option<&Path>,
    files: &dyn ProjectFiles,
    read: &ProjectRead,
) -> Option<Outcome> {
    let out = out?;
    let target = lexically_normalize(&files.absolute(out).ok()?);
    let project_file = lexically_normalize(&files.absolute(project).ok()?);
    let loaded = read.as_ref();
    let fold = loaded.map_or_else(|_| CaseFold::host_default(), |(loaded, _)| loaded.fold);
    // Every path is clamped at the root as the OS resolves it, so `/../x` and
    // `/x`, one file, have one key.
    let key = |path: &Path| fold_key(&normalize_clamped(path), fold);
    let target_key = key(&target);

    if target_key == key(&project_file) {
        return Some(refusal(out, "the project file"));
    }
    let sheet_paths: Vec<PathBuf> = loaded
        .map(|(loaded, set)| sheet_paths(loaded, set))
        .unwrap_or_default();
    let sheets: BTreeSet<String> = sheet_paths.iter().map(|path| key(path)).collect();
    if sheets.contains(&target_key) {
        return Some(refusal(out, "a sheet of the project"));
    }
    // Any Signex document (board, library, Export Job) is as good as lost
    // under a report, whether or not this project lists it.
    if is_design_path(&target) {
        return Some(refusal(out, "a design file"));
    }
    // A link in the target's folders can name the same file by another path.
    let resolved = files.resolve(&target)?;
    if is_design_path(&resolved) {
        return Some(refusal(out, "a design file"));
    }
    let resolved_key = key(&resolved);
    if files
        .resolve(&project_file)
        .is_some_and(|project| key(&project) == resolved_key)
    {
        return Some(refusal(out, "the project file"));
    }
    sheet_paths
        .iter()
        .filter_map(|path| files.resolve(path))
        .any(|sheet| key(&sheet) == resolved_key)
        .then(|| refusal(out, "a sheet of the project"))
}

fn is_design_path(path: &Path) -> bool {
    path.file_name()
        .is_some_and(|name| is_design_file(&name.to_string_lossy()))
}

/// Every sheet path the project consists of, read or not.
fn sheet_paths(loaded: &Project, set: &SheetSet) -> Vec<PathBuf> {
    set.assembled
        .sheets
        .keys()
        .chain(set.assembled.failed.iter().map(|(path, _)| path))
        .chain(&set.assembled.absent)
        .chain(&loaded.pages)
        .chain([&loaded.root])
        .cloned()
        .chain(
            // A refused page is never read, but the app still opens it as a
            // sheet: its lexical target is protected all the same. A blank
            // entry names no file.
            loaded
                .refused_pages
                .iter()
                .filter(|refused| refused.kind != DeclaredPageRefusalKind::Blank)
                .map(|refused| loaded.dir.join(&refused.entry)),
        )
        .collect()
}

fn refusal(out: &Path, what: &str) -> Outcome {
    Outcome::usage(format!(
        "--out {} is {what}; refusing to replace it with a report",
        out.display()
    ))
}
