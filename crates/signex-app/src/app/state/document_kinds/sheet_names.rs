//! Which names the file of a sheet cannot have: those another kind claims.

use std::path::Path;

use super::{claimed_reader, kinds_claiming};
use crate::app::restore_job::RestoreKind;

/// Does the sheet kind claim the extension of `path`, in any letter case? By
/// the name alone. A sheet listed or placed under any other name is not read
/// (`signex_types::listed_files`).
pub(crate) fn has_sheet_extension(path: &Path) -> bool {
    claimed_reader(path).is_some_and(|reader| reader.reads() == RestoreKind::Schematic)
}

/// Refuse `path` as the file of a sheet when another kind of document claims
/// its extension, in any letter case: that kind would open and save the file.
/// A name no kind claims passes, and each caller keeps its own rule for it.
/// The reason is English: the command line and the dialogs share it (#2061).
pub(crate) fn refuse_other_kinds_name(path: &Path) -> Result<(), String> {
    if has_sheet_extension(path) {
        return Ok(());
    }
    let Some(kind) = kinds_claiming(path).next() else {
        return Ok(());
    };
    let shown = |part: Option<&std::ffi::OsStr>| {
        part.map_or_else(String::new, |part| part.to_string_lossy().into_owned())
    };
    Err(format!(
        "{} cannot be the file of a sheet: the extension .{} belongs to another kind of \
         document ({})",
        shown(path.file_name()),
        shown(path.extension()),
        kind.noun()
    ))
}

/// `stem` with each extension the other kinds claim, in both letter cases,
/// and what the kind is called.
#[cfg(test)]
pub(crate) fn names_of_other_kinds(stem: &str) -> Vec<(String, &'static str)> {
    let kinds = super::document_kinds();
    let claimed = kinds.iter().flat_map(|kind| {
        let extensions = kind.file_extensions().iter();
        extensions.map(move |extension| (*extension, kind.noun()))
    });
    let mut names: Vec<(String, &'static str)> = claimed
        .flat_map(|(extension, noun)| {
            let upper = extension.to_uppercase();
            [
                (format!("{stem}.{extension}"), noun),
                (format!("{stem}.{upper}"), noun),
            ]
        })
        .filter(|(name, _)| !has_sheet_extension(Path::new(name)))
        .collect();
    // The two kinds of one extension are one name.
    names.sort_unstable();
    names.dedup();
    names
}
