//! The parts of a project for the edit of a variant (#3038), from what was
//! read of its sheets. A sheet that was not read does not fail the read: the
//! edit says which sheets it needs (`docs/DECISIONS.md`, 2026-12-27, #4221).

use std::path::{Path, PathBuf};

use signex_output::VariantMatrix;
use signex_types::path_key::CaseFold;

use super::sheet_set::TakenSet;
use super::{SheetReads, lies_under};
use crate::app::core::project::paths::{path_key_with, project_root_sheet_path};
use crate::app::state::variant_parts::{PartsInputs, PartsReadError, WholeReadError, unread_of};
use crate::app::state::{DocumentState, LoadedProject};
use crate::app::unread_sheets::UnreadReason;

/// The matrix of the parts, and every sheet whose parts are not in it; the
/// root sheet with its reason when that one was not read.
pub(crate) fn parts_of_reads(
    docs: &DocumentState,
    project: &LoadedProject,
    reads: &SheetReads,
) -> Result<(VariantMatrix, Vec<WholeReadError>), WholeReadError> {
    let no_root = || WholeReadError::Parts(PartsReadError::NoRootSheet);
    let root = project_root_sheet_path(project).ok_or_else(no_root)?;
    let (set, without_bodies) = TakenSet::of(docs, project, reads)
        .for_parts()
        .ok_or_else(no_root)?;
    let mut unread = unread_of(&set);
    if reads.not_bound().is_some() {
        unread
            .iter_mut()
            .for_each(|sheet| name_folder(project, sheet));
    }
    // A root without its symbol bodies still leads to the sheets below it.
    if let Some(why) = unread.iter().find(|sheet| is_of(sheet, &root, set.fold)) {
        return Err(with_reason_word(why.clone()));
    }
    let mut unread: Vec<WholeReadError> = unread.into_iter().map(with_reason_word).collect();
    unread.extend(without_bodies);
    let matrix =
        (PartsInputs::of(docs, project).matrix(&root, set)).map_err(WholeReadError::Parts)?;
    Ok((matrix, unread))
}

/// `unread` as a command says it: with the reason word a program matches on
/// (`docs/CLI.md`, "Why a file was not read").
fn with_reason_word(unread: WholeReadError) -> WholeReadError {
    match unread {
        WholeReadError::SheetMissing(path) => WholeReadError::SheetUnreadable {
            path,
            why: format!("is not there ({})", UnreadReason::Missing.as_str()),
        },
        WholeReadError::ReferenceRefused { parent, reference } => WholeReadError::SheetUnreadable {
            path: PathBuf::from(reference),
            why: format!(
                "(placed by {}) is outside its folder, so it is not read ({})",
                parent.display(),
                UnreadReason::OutsideProject.as_str()
            ),
        },
        as_it_is @ (WholeReadError::SheetUnreadable { .. } | WholeReadError::Parts(_)) => as_it_is,
    }
}

/// Whether `unread` is about the sheet at `path`.
fn is_of(unread: &WholeReadError, path: &Path, fold: CaseFold) -> bool {
    match unread {
        WholeReadError::SheetUnreadable { path: at, .. } | WholeReadError::SheetMissing(at) => {
            path_key_with(at, fold) == path_key_with(path, fold)
        }
        WholeReadError::Parts(_) | WholeReadError::ReferenceRefused { .. } => false,
    }
}

/// Say of a sheet in the project folder that the folder is not bound, with the
/// word for it.
fn name_folder(project: &LoadedProject, sheet: &mut WholeReadError) {
    if let WholeReadError::SheetUnreadable { path, why } = sheet
        && lies_under(project.dir(), path)
    {
        *why = format!(
            "was not read, because the project folder is not bound ({})",
            UnreadReason::FolderNotBound.as_str()
        );
    }
}
