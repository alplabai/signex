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
use std::path::Path;

use signex_net::assemble::DeclaredPageRefusalKind;
use signex_types::lexical_path::{lexically_normalize, normalize_clamped};
use signex_types::path_key::{CaseFold, fold_key};

use crate::files::ProjectFiles;
use crate::outcome::Outcome;
use crate::project::{load_project, load_sheets};

#[cfg(test)]
mod tests;

/// The refusal (exit 2, nothing written) when `out` is the project file at
/// `project` or any sheet the project consists of; `None` when `out` is not
/// given or names another file. A project that cannot be read leaves the
/// sheet check to the run itself, which reports it before it writes.
pub(crate) fn refuse_overwrite(
    project: &Path,
    out: Option<&Path>,
    files: &dyn ProjectFiles,
) -> Option<Outcome> {
    let out = out?;
    let target = lexically_normalize(&files.absolute(out).ok()?);
    let project_file = lexically_normalize(&files.absolute(project).ok()?);
    let loaded = load_project(files, project);
    let fold = loaded
        .as_ref()
        .map_or_else(|_| CaseFold::host_default(), |loaded| loaded.fold);
    let key = |path: &Path| fold_key(&lexically_normalize(path), fold);
    let target_key = key(&target);

    if target_key == key(&project_file) {
        return Some(refusal(out, "the project file"));
    }
    let loaded = loaded.ok()?;
    let set = load_sheets(files, &loaded);
    let sheets: BTreeSet<String> = set
        .assembled
        .sheets
        .keys()
        .chain(set.assembled.failed.iter().map(|(path, _)| path))
        .chain(&set.assembled.absent)
        .chain(&loaded.pages)
        .chain([&loaded.root])
        .map(|path| key(path))
        .chain(
            // A refused page is never read, but the app still opens it as a
            // sheet: its lexical target is protected all the same. A blank
            // entry names no file; a climb past the root is clamped as the
            // OS resolves it, so it matches the same file typed absolutely.
            loaded
                .refused_pages
                .iter()
                .filter(|refused| refused.kind != DeclaredPageRefusalKind::Blank)
                .map(|refused| key(&normalize_clamped(&loaded.dir.join(&refused.entry)))),
        )
        .collect();
    sheets
        .contains(&target_key)
        .then(|| refusal(out, "a sheet of the project"))
}

fn refusal(out: &Path, what: &str) -> Outcome {
    Outcome::usage(format!(
        "--out {} is {what}; refusing to replace it with a report",
        out.display()
    ))
}
