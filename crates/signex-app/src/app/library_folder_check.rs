//! A folder an export writes into is refused when it holds a library's
//! `.snxlib` (#4306), a library the app need not know: listed by no project
//! and not open. The folder is listed through the store under the export's
//! own grant, one level, names only, and judged by the rule the known
//! libraries' places are judged by (`library_place`, #4287).

use std::path::{Path, PathBuf};

use signex_i18n::RenderTranslatable as _;
use signex_io::{Failure, FolderListOutcome, Listed, ListedKind, StoreKey};

use super::folder_export::{library_folder_refusal, library_place};
use super::store_failure::failure_text;
use crate::app::Signex;
use crate::app::state::scope::CaseFold;

/// What a folder's listing is judged by, taken when the export is admitted
/// so the job that writes needs nothing of the app.
#[derive(Debug, Clone)]
pub(crate) struct LibraryFolderCheck {
    projects: Vec<OpenProject>,
    fold: CaseFold,
}

/// An open project's folder and the name of its `.snxprj` file in it.
#[derive(Debug, Clone)]
struct OpenProject {
    folder: PathBuf,
    file: String,
}

impl LibraryFolderCheck {
    /// The open projects' folders and the identity rule of `folder`.
    pub(crate) fn of(app: &Signex, folder: &Path) -> Self {
        let projects = (app.document_state.projects.iter())
            .filter_map(|project| {
                Some(OpenProject {
                    folder: project.path.parent()?.to_path_buf(),
                    file: project.path.file_name()?.to_string_lossy().into_owned(),
                })
            })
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
        match listed {
            Ok(entries) => self.judge_entries(folder, &entries, &[]),
            Err(failure) => unlisted_unless_missing(failure),
        }
    }

    /// [`Self::judge`] for a granted folder's listing, judged where the
    /// folder really lies, links and `..` followed (#4344), not as `named`,
    /// the text that named it. A folder that is not there passes only when
    /// `named` holds no `..`: past a missing folder, `..` could lead
    /// anywhere once the write makes it.
    pub(crate) fn judge_granted(
        &self,
        named: &Path,
        listed: FolderListOutcome,
    ) -> Result<(), String> {
        let listing = match listed {
            Ok(listing) => listing,
            Err(Failure::NotFound) if has_dot_dot(named) => {
                return Err(unlisted(&Failure::NotFound));
            }
            Err(failure) => return unlisted_unless_missing(failure),
        };
        let resolved =
            path_of_key(&listing.resolved).ok_or_else(|| unlisted(&Failure::UnsupportedKey))?;
        let exempt: Vec<&Path> = (self.resolves_to_project(named, &listing.entries))
            .then_some(resolved.as_path())
            .into_iter()
            .collect();
        self.judge_entries(&resolved, &listing.entries, &exempt)
    }

    /// Whether `named` is an open project's folder and the folder it
    /// resolves to holds that project's own `.snxprj` file, so an open
    /// project's folder named through a link keeps its exemption. The named
    /// text alone never exempts: `/proj/Amp/ln/..` may lead into a library.
    fn resolves_to_project(&self, named: &Path, entries: &[Listed]) -> bool {
        let named = signex_types::lexical_path::normalize_clamped(named);
        let key = |path: &Path| signex_types::path_key::fold_key(path, self.fold);
        let name = |text: &str| signex_types::path_key::fold_name(text, self.fold);
        let holds = |file: &str| {
            (entries.iter()).any(|e| e.kind != ListedKind::Folder && name(&e.name) == name(file))
        };
        (self.projects.iter())
            .any(|project| key(&project.folder) == key(&named) && holds(&project.file))
    }

    /// Refuse `folder` when `entries` hold a `.snxlib` whose own folder it
    /// is; `exempt` are more folders taken as projects' own.
    fn judge_entries(
        &self,
        folder: &Path,
        entries: &[Listed],
        exempt: &[&Path],
    ) -> Result<(), String> {
        // `X/symbols/..` names `X/`: judged with its `..` taken out, as
        // `refuse_export_folder` judges a folder.
        let folder = &signex_types::lexical_path::normalize_clamped(folder);
        // A relative `a/../..` keeps a leading `..`: no folder name to judge
        // by, so nothing is written rather than nothing checked.
        if !is_judgeable(folder) {
            return Err(unlisted(&Failure::RefusedReference));
        }
        let projects: Vec<&Path> = (self.projects.iter().map(|p| p.folder.as_path()))
            .chain(exempt.iter().copied())
            .collect();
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

/// A listing that failed: a folder not there passes, as the write makes
/// it; any other failure is refused, so no file lands in a folder nobody
/// looked at.
fn unlisted_unless_missing(failure: Failure) -> Result<(), String> {
    match failure {
        Failure::NotFound => Ok(()),
        failure => Err(unlisted(&failure)),
    }
}

/// Whether `path` holds a `..` part.
fn has_dot_dot(path: &Path) -> bool {
    (path.components()).any(|part| part == std::path::Component::ParentDir)
}

/// The host path of `key`, a folder's key as the store resolved it; `None`
/// for a part that is not UTF-8, which the caller refuses rather than
/// judge a name it cannot read.
fn path_of_key(key: &StoreKey) -> Option<PathBuf> {
    let text = |bytes: &[u8]| std::str::from_utf8(bytes).ok().map(str::to_string);
    let mut path = PathBuf::from(text(key.root_bytes())?);
    for name in key.names() {
        path.push(text(name)?);
    }
    Some(path)
}

/// Whether a folder with its `..` taken out still has a name of its own and
/// no `..` left, so its listing can be judged against it.
fn is_judgeable(folder: &Path) -> bool {
    folder.file_name().is_some() && !has_dot_dot(folder)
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
