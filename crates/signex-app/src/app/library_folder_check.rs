//! A folder an export writes into is refused when it holds a library's
//! `.snxlib` (#4306), a library the app need not know: listed by no project
//! and not open. The folder is listed through the store under the export's
//! own grant, one level, names only, and judged by the rule the known
//! libraries' places are judged by (`library_place`, #4287).

use std::path::{Path, PathBuf};

use signex_i18n::RenderTranslatable as _;
use signex_io::{Failure, Listed, ListedKind};

use super::folder_export::{library_folder_refusal, library_place};
use super::store_failure::failure_text;
use crate::app::Signex;
use crate::app::state::scope::CaseFold;

/// What a folder's listing is judged by, taken when the export is admitted
/// so the job that writes needs nothing of the app.
#[derive(Debug, Clone)]
pub(crate) struct LibraryFolderCheck {
    projects: Vec<PathBuf>,
    fold: CaseFold,
}

impl LibraryFolderCheck {
    /// The open projects' folders and the identity rule of `folder`.
    pub(crate) fn of(app: &Signex, folder: &Path) -> Self {
        let projects = (app.document_state.projects.iter())
            .filter_map(|project| project.path.parent().map(Path::to_path_buf))
            .collect();
        Self {
            projects,
            fold: app.identity_fold_for(folder),
        }
    }

    /// Refuse `folder` when `listed`, its listing, holds a `.snxlib` whose
    /// own folder it is. A folder that is not there passes, as the write
    /// makes it; one that could not be listed otherwise is refused, so no
    /// file lands in a folder nobody looked at.
    pub(crate) fn judge(
        &self,
        folder: &Path,
        listed: Result<Vec<Listed>, Failure>,
    ) -> Result<(), String> {
        let entries = match listed {
            Ok(entries) => entries,
            Err(Failure::NotFound) => return Ok(()),
            Err(failure) => return Err(unlisted(&failure)),
        };
        // `X/symbols/..` names `X/`: judged with its `..` taken out, as
        // `refuse_export_folder` judges a folder.
        let folder = &signex_types::lexical_path::normalize_clamped(folder);
        // A relative `a/../..` keeps a leading `..`: no folder name to judge
        // by, so nothing is written rather than nothing checked.
        if !is_judgeable(folder) {
            return Err(unlisted(&Failure::RefusedReference));
        }
        let projects: Vec<&Path> = self.projects.iter().map(PathBuf::as_path).collect();
        let library = (entries.iter())
            .filter(|entry| entry.kind != ListedKind::Folder && is_library_file(&entry.name))
            .map(|entry| folder.join(&entry.name))
            .find(|file| library_place(file, folder, &projects, self.fold));
        match library {
            Some(file) => Err(library_folder_refusal(&file, folder).render_en_us()),
            None => Ok(()),
        }
    }
}

/// Whether a folder with its `..` taken out still has a name of its own and
/// no `..` left, so its listing can be judged against it.
fn is_judgeable(folder: &Path) -> bool {
    folder.file_name().is_some()
        && !(folder.components()).any(|part| part == std::path::Component::ParentDir)
}

/// A library's file, as the library code finds one: its `.snxlib` name.
fn is_library_file(name: &str) -> bool {
    Path::new(name)
        .extension()
        .is_some_and(|extension| extension == "snxlib")
}

/// Why a folder that could not be listed is not written in.
fn unlisted(failure: &Failure) -> String {
    let why = failure_text(
        failure,
        "the folder the export may write in",
        "the store could not list it",
    );
    format!("it could not be checked for a library's files, so nothing was written: {why}")
}

#[cfg(test)]
mod judge_tests {
    use super::*;

    fn check() -> LibraryFolderCheck {
        LibraryFolderCheck {
            projects: Vec::new(),
            fold: CaseFold::PRESERVE,
        }
    }

    /// A relative folder that is only `..` once its `..` are taken out has
    /// no name to judge its listing by: refused, nothing written.
    #[test]
    fn a_folder_left_as_dot_dot_is_refused_unchecked() {
        let listed = vec![Listed {
            name: "Lib.snxlib".into(),
            kind: ListedKind::File,
        }];
        let why = check()
            .judge(Path::new("a/../.."), Ok(listed))
            .expect_err("a folder named only by `..` was judged");
        assert!(why.contains("could not be checked"), "{why}");
    }

    /// A plain relative folder is still judged and passes when it holds no
    /// library of its own.
    #[test]
    fn a_plain_relative_folder_is_judged() {
        assert_eq!(check().judge(Path::new("out/fab"), Ok(Vec::new())), Ok(()));
    }
}
