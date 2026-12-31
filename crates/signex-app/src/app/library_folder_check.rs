//! A folder an export writes into is refused when it is a place of a
//! library the app need not know (#4306): listed by no project and not open.
//! The folder is listed through the store under the export's own grant, one
//! level, names only, and judged by the rule the known libraries' places are
//! judged by (`library_place`, #4287). Above a granted folder the store says
//! only which folders hold the one file named after them (`<Name>.snxlib`),
//! so a kind folder of such a library is found too (#4348).

use std::path::{Path, PathBuf};

use signex_i18n::RenderTranslatable as _;
use signex_io::{
    Failure, FolderListAsk, FolderListOutcome, FolderListing, Listed, ListedKind, Placement,
    StoreKey,
};

use super::folder_export::{library_folder_refusal, library_place};
use super::store_failure::failure_text;
use crate::app::Signex;
use crate::app::state::scope::CaseFold;

/// The extension of a library's file.
const LIBRARY_EXTENSION: &str = "snxlib";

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

    /// The listing to ask for `folder`, a granted folder.
    pub(crate) fn ask(folder: StoreKey) -> FolderListAsk {
        FolderListAsk {
            folder,
            named_after: LIBRARY_EXTENSION.to_string(),
        }
    }

    /// Refuse the folder `placed` names, where it really lies below its
    /// bound root (a link inside the project followed, #4348), when
    /// `listed`, its listing, holds a `.snxlib` whose own folder it is. A
    /// folder that is not there passes, as the write makes it; one that
    /// could not be listed otherwise is refused, so no file lands in a
    /// folder nobody looked at.
    pub(crate) fn judge(
        &self,
        placed: &Placement,
        listed: Result<Vec<Listed>, Failure>,
    ) -> Result<(), String> {
        let folder = path_of_placement(placed).ok_or_else(|| unlisted(&Failure::UnsupportedKey))?;
        match listed {
            Ok(entries) => self.judge_entries(&folder, &entries, &[]),
            Err(failure) => unlisted_unless_missing(failure),
        }
    }

    /// [`Self::judge`] for a granted folder's listing, judged where the
    /// folder really lies, links and `..` followed (#4344), not as `named`,
    /// the text that named it, and under the case rule of that folder's
    /// volume when the store could tell it (#4348). A folder that is not
    /// there is judged at its deepest part that is there, where the write
    /// makes it (#4348); the store answers so only when the folders still to
    /// be made below that part hold no `..`, which past a missing folder
    /// could lead anywhere.
    pub(crate) fn judge_granted(
        &self,
        named: &Path,
        listed: FolderListOutcome,
    ) -> Result<(), String> {
        let listing = match listed {
            Ok(listing) => listing,
            Err(failure) => return unlisted_unless_missing(failure),
        };
        let path =
            |key: &StoreKey| path_of_key(key).ok_or_else(|| unlisted(&Failure::UnsupportedKey));
        let (resolved, at) = (path(&listing.resolved)?, path(&listing.listed)?);
        let check = self.on_volume(&listing);
        let exempt: Vec<&Path> = (check.resolves_to_project(named, &resolved, &at, &listing))
            .then_some(at.as_path())
            .into_iter()
            .collect();
        check.judge_entries(&at, &listing.entries, &exempt)?;
        let owners = (listing.named_after.iter().map(path)).collect::<Result<Vec<_>, _>>()?;
        check.judge_owners(&[at.as_path(), resolved.as_path()], &owners, &exempt)
    }

    /// This check under the case rule of the volume `listing` was taken on,
    /// when the store could tell it, else under the named folder's.
    fn on_volume(&self, listing: &FolderListing) -> Self {
        Self {
            projects: self.projects.clone(),
            fold: (listing.ignores_case).map_or(self.fold, CaseFold::from_probe),
        }
    }

    /// Whether `at`, the folder listed, is an open project's folder: the
    /// named text of it (`named` without the folders still to be made from
    /// `at` to `resolved`) is that project's folder, and `at` holds that
    /// project's own `.snxprj` file. So an open project's folder named
    /// through a link keeps its exemption. The named text alone never
    /// exempts: `/proj/Amp/ln/..` may lead into a library.
    fn resolves_to_project(
        &self,
        named: &Path,
        resolved: &Path,
        at: &Path,
        listing: &FolderListing,
    ) -> bool {
        let mut named = signex_types::lexical_path::normalize_clamped(named);
        let made = (resolved.strip_prefix(at)).map_or(0, |made| made.components().count());
        for _ in 0..made {
            named.pop();
        }
        let key = |path: &Path| signex_types::path_key::fold_key(path, self.fold);
        let name = |text: &str| signex_types::path_key::fold_name(text, self.fold);
        let holds = |file: &str| {
            (listing.entries.iter())
                .any(|e| e.kind != ListedKind::Folder && name(&e.name) == name(file))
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
        let others = self.others(exempt);
        let library = (entries.iter())
            .filter(|entry| entry.kind != ListedKind::Folder && is_library_file(&entry.name))
            .map(|entry| folder.join(&entry.name))
            .find(|file| library_place(file, folder, &others, self.fold));
        match library {
            Some(file) => Err(library_folder_refusal(&file, folder).render_en_us()),
            None => Ok(()),
        }
    }

    /// Refuse when one of `places` is a place of the library whose own
    /// folder is one of `owners` (each holds `<its name>.snxlib`): that
    /// folder itself, or a folder in one of its kind folders at any depth.
    fn judge_owners(
        &self,
        places: &[&Path],
        owners: &[PathBuf],
        exempt: &[&Path],
    ) -> Result<(), String> {
        let others = self.others(exempt);
        for owner in owners {
            let Some(name) = owner.file_name() else {
                continue;
            };
            let file = owner.join(format!("{}.{LIBRARY_EXTENSION}", name.to_string_lossy()));
            let place =
                (places.iter()).find(|place| library_place(&file, place, &others, self.fold));
            if let Some(place) = place {
                return Err(library_folder_refusal(&file, place).render_en_us());
            }
        }
        Ok(())
    }

    /// The open projects' folders and `exempt`: folders that are no
    /// library's own folder.
    fn others<'a>(&'a self, exempt: &[&'a Path]) -> Vec<&'a Path> {
        (self.projects.iter().map(|p| p.folder.as_path()))
            .chain(exempt.iter().copied())
            .collect()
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
    let mut path = PathBuf::from(utf8(key.root_bytes())?);
    for name in key.names() {
        path.push(utf8(name)?);
    }
    Some(path)
}

/// The host path of where `placed` lies: its root's path and each name
/// below it, links followed.
fn path_of_placement(placed: &Placement) -> Option<PathBuf> {
    let mut path = path_of_key(&placed.root)?;
    for name in &placed.below {
        path.push(utf8(name)?);
    }
    Some(path)
}

fn utf8(bytes: &[u8]) -> Option<&str> {
    std::str::from_utf8(bytes).ok()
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
        .is_some_and(|extension| extension == LIBRARY_EXTENSION)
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

    fn check(fold: CaseFold) -> LibraryFolderCheck {
        LibraryFolderCheck {
            projects: Vec::new(),
            fold,
        }
    }

    fn key(path: &str) -> StoreKey {
        let mut parts = path.split('/').filter(|part| !part.is_empty());
        let root = StoreKey::root("/").expect("a root");
        parts
            .try_fold(root, |key, name| key.join(name))
            .expect("a key")
    }

    fn library_file(name: &str) -> Listed {
        Listed {
            name: name.into(),
            kind: ListedKind::File,
        }
    }

    /// `judged` is the refusal of a place of the library `library`.
    fn refused_as(judged: Result<(), String>, library: &str) {
        let why = judged.expect_err("refused");
        let plain: String = (why.chars())
            .filter(|c| !matches!(u32::from(*c), 0x2068 | 0x2069))
            .collect();
        let said = format!("is a place of the library {library} (");
        assert!(plain.contains(&said), "{why}");
    }

    /// A listing of `listed`, the folder as the write reaches it.
    fn listing(listed: &str, owners: &[&str], ignores_case: Option<bool>) -> FolderListing {
        FolderListing {
            entries: Vec::new(),
            resolved: key(listed),
            listed: key(listed),
            named_after: owners.iter().map(|owner| key(owner)).collect(),
            ignores_case,
        }
    }

    /// A relative folder that is only `..` once its `..` are taken out has
    /// no name to judge its listing by: refused, nothing written.
    #[test]
    fn a_folder_left_as_dot_dot_is_refused_unchecked() {
        let why = check(CaseFold::PRESERVE)
            .judge_entries(Path::new("a/../.."), &[library_file("Lib.snxlib")], &[])
            .expect_err("a folder named only by `..` was judged");
        assert!(why.contains("could not be checked"), "{why}");
    }

    /// A plain relative folder is still judged and passes when it holds no
    /// library of its own.
    #[test]
    fn a_plain_relative_folder_is_judged() {
        let judged = check(CaseFold::PRESERVE).judge_entries(Path::new("out/fab"), &[], &[]);
        assert_eq!(judged, Ok(()));
    }

    /// #4348: a kind folder of a library found above it, at any depth, is
    /// refused; another folder below that library's own folder is not.
    #[test]
    fn a_kind_folder_of_a_library_above_is_refused() {
        let check = check(CaseFold::PRESERVE);
        for folder in [
            "/libs/X/symbols",
            "/libs/X/symbols/sub",
            "/libs/X/assets/datasheets",
        ] {
            let listed = listing(folder, &["/libs/X"], None);
            refused_as(check.judge_granted(Path::new(folder), Ok(listed)), "X");
        }
        let outputs = listing("/libs/X/Outputs", &["/libs/X"], None);
        assert_eq!(
            check.judge_granted(Path::new("/libs/X/Outputs"), Ok(outputs)),
            Ok(())
        );
    }

    /// #4348: names compare under the case rule of the volume the folder
    /// lies on, not of the named folder: `Symbols` is the kind folder
    /// `symbols` on a volume that ignores case, and is not on one that
    /// keeps it.
    #[test]
    fn names_compare_under_the_resolved_folders_volume() {
        let named_on_a_volume_keeping_case = check(CaseFold::PRESERVE);
        let folder = "/libs/X/Symbols";
        let judge = |ignores_case| {
            let listed = listing(folder, &["/libs/X"], ignores_case);
            named_on_a_volume_keeping_case.judge_granted(Path::new("/p/ln"), Ok(listed))
        };
        refused_as(judge(Some(true)), "X");
        assert_eq!(judge(Some(false)), Ok(()));
        assert_eq!(judge(None), Ok(()), "the named folder's rule stands");
    }

    /// #4348: a folder still to be made is judged at its deepest part that
    /// is there: one made in a library's own folder is refused, one made
    /// in a plain folder is not.
    #[test]
    fn a_missing_folder_is_judged_at_its_deepest_part_that_is_there() {
        let check = check(CaseFold::PRESERVE);
        let missing = |at: &str, entries: Vec<Listed>| FolderListing {
            entries,
            resolved: key(&format!("{at}/new")),
            listed: key(at),
            named_after: Vec::new(),
            ignores_case: None,
        };
        let in_library = missing("/libs/Y", vec![library_file("Y.snxlib")]);
        refused_as(
            check.judge_granted(Path::new("/libs/Y/new"), Ok(in_library)),
            "Y",
        );
        let in_plain = missing("/out", vec![library_file("Other.snxlib")]);
        assert_eq!(
            check.judge_granted(Path::new("/out/new"), Ok(in_plain)),
            Ok(())
        );
    }
}
