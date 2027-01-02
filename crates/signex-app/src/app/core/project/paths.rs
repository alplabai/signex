//! Path keys, "is it under" and "who owns it", compared without a disk read.

use std::collections::HashSet;
use std::path::{Component, Path, PathBuf};

use signex_types::lexical_path::{lexically_normalize, normalize_clamped};
use signex_types::path_key::CaseFold;

use crate::app::core::loaded_project::LoadedProject;

/// Comparison key for a filesystem path under an explicit [`CaseFold`].
///
/// The host family is only a proxy for the per-volume truth (#543, #694): it
/// under-folds on a case-insensitive macOS APFS volume and over-folds on an
/// NTFS directory with per-directory case sensitivity. A loaded project
/// therefore carries its probed `LoadedProject::case_fold`, chosen once by the
/// caller that picked the project and passed down; `CaseFold::host_default`
/// is only for paths under no project.
///
/// Windows filesystems are case-insensitive and accept either separator, but
/// Rust's `Path` comparison is neither: a `.snxprj` recording `Top.snxsch`
/// against a tab opened as `top.snxsch` would otherwise report the sheet as
/// loose and degrade a project export to a single page.
pub(crate) fn path_key_with(path: &Path, fold: CaseFold) -> String {
    signex_types::path_key::fold_key(path, fold)
}

/// [`path_key_with`] of `path` with its `.` and `..` segments resolved.
pub(crate) fn normalised_key(path: &Path, fold: CaseFold) -> String {
    path_key_with(&lexically_normalize(path), fold)
}

/// `std::fs::canonicalize` returns `\\?\C:\…` on Windows; strip the
/// verbatim prefix so the label and the native dialogs show the path the
/// user knows. A `\\?\UNC\` path keeps its spelling.
pub(crate) fn strip_verbatim_prefix(path: PathBuf) -> PathBuf {
    match path.to_str().and_then(|s| s.strip_prefix(r"\\?\")) {
        Some(rest) if !rest.starts_with("UNC") => PathBuf::from(rest),
        _ => path,
    }
}

/// Absolute path of every page `project` lists, in listed order.
pub(crate) fn project_pages(project: Option<&LoadedProject>) -> Vec<PathBuf> {
    project
        .map(|p| {
            let dir = p.dir();
            p.data
                .sheets
                .iter()
                .map(|s| dir.join(&s.filename))
                .collect()
        })
        .unwrap_or_default()
}

/// Absolute path of a project's declared root schematic (`schematic_root`
/// joined to the project directory). `None` when the project declares none.
pub(crate) fn project_root_sheet_path(project: &LoadedProject) -> Option<PathBuf> {
    let filename = project.data.schematic_root.as_ref()?;
    Some(project.dir().join(filename))
}

/// The libraries that own the symbol / footprint draft at `path`: among the
/// `.snxlib` files in `libraries`, those whose folder contains the draft and
/// is deepest, so a library nested in another's folder owns its own drafts.
/// Several libraries in one folder all own what sits there; one library listed
/// under two spellings counts once (by [`path_key_with`]). The Close Library
/// prompts list the draft for every owner. A library path whose folder is
/// empty (a Windows path read on macOS or Linux, a bare file name) names no
/// folder and owns nothing (#3834).
pub(crate) fn owning_libraries<'a>(
    path: &Path,
    libraries: &'a [PathBuf],
    fold: CaseFold,
) -> Vec<&'a PathBuf> {
    let mut owners = deepest_owners(
        path,
        libraries.iter().filter_map(|lib| {
            let folder = lib.parent()?;
            (!folder.as_os_str().is_empty()).then_some((lib, folder))
        }),
        fold,
    );
    let mut seen = HashSet::new();
    owners.retain(|lib| seen.insert(path_key_with(lib, fold)));
    owners
}

/// The one library that owns the draft at `path`, or `None` when none does or
/// several share its folder (no single one can claim it: Close Project keeps
/// such a draft).
#[cfg(test)]
pub(crate) fn owning_library<'a>(
    path: &Path,
    libraries: &'a [PathBuf],
    fold: CaseFold,
) -> Option<&'a PathBuf> {
    match owning_libraries(path, libraries, fold).as_slice() {
        [only] => Some(*only),
        _ => None,
    }
}

/// Every candidate whose folder is the DEEPEST one holding `path`, by
/// [`path_is_under`]; empty when none holds it.
pub(crate) fn deepest_owners<'a, T>(
    path: &Path,
    candidates: impl IntoIterator<Item = (T, &'a Path)>,
    fold: CaseFold,
) -> Vec<T> {
    let mut best: Vec<T> = Vec::new();
    let mut deepest = 0;
    for (owner, dir) in candidates {
        if !path_is_under(path, dir, fold) {
            continue;
        }
        let depth = path_key_with(dir, fold).len();
        if best.is_empty() || depth > deepest {
            best.clear();
            deepest = depth;
        }
        if depth == deepest {
            best.push(owner);
        }
    }
    best
}

/// The candidate whose folder is the DEEPEST one holding `path`, by
/// [`path_is_under`]. The one "which library holds this file" rule: Close
/// Project, Close Library, the symbol delete warning and the picker all go
/// through it, so nested library folders resolve the same way everywhere.
/// Two different candidates in the same folder tie for deepest: the owner is
/// then unknown (`None`), whatever the order they were mounted in.
pub(crate) fn deepest_owner<'a, T: PartialEq>(
    path: &Path,
    candidates: impl IntoIterator<Item = (T, &'a Path)>,
    fold: CaseFold,
) -> Option<T> {
    let mut owners = deepest_owners(path, candidates, fold).into_iter();
    let first = owners.next()?;
    owners.all(|other| other == first).then_some(first)
}

/// True when `path` is `root` or lies under it, compared component-wise on
/// [`path_key_with`] keys so a differently-cased or `\\`-separated spelling of
/// the same file still matches.
pub(crate) fn path_is_under(path: &Path, root: &Path, fold: CaseFold) -> bool {
    let path_key = path_key_with(path, fold);
    let root_key = path_key_with(root, fold);
    Path::new(&path_key).starts_with(Path::new(&root_key))
}

/// `path` with `.` and `..` folded lexically. A `..` that would climb above
/// the start stays, so the caller's containment check sees the escape.
pub(crate) fn fold_dots(path: &Path) -> PathBuf {
    let mut out: Vec<Component<'_>> = Vec::new();
    for component in path.components() {
        match component {
            Component::CurDir => {}
            Component::ParentDir => match out.last() {
                Some(Component::Normal(_)) => {
                    out.pop();
                }
                Some(Component::ParentDir) | None => out.push(component),
                Some(Component::RootDir | Component::Prefix(_) | Component::CurDir) => {}
            },
            other => out.push(other),
        }
    }
    out.iter().map(|c| c.as_os_str()).collect()
}

/// `path` as a relative path below `dir` (components after `dir`), or `None`
/// when it is not [`path_is_under`] it, both with their dots folded: never a
/// string prefix.
pub(crate) fn relative_within(dir: &Path, path: &Path, fold: CaseFold) -> Option<PathBuf> {
    let (dir, path) = (fold_dots(dir), fold_dots(path));
    if !path_is_under(&path, &dir, fold) {
        return None;
    }
    let depth = dir.components().count();
    Some(path.components().skip(depth).collect())
}

/// `path`, which lies [`path_is_under`] `old_root`, moved under `new_root`.
/// Both are dot-segment resolved first, as the key is, so `W/x/../Foo/a`
/// under `W/Foo` rebases to `<new_root>/a`. Counting components (not
/// matching text) also rebases a differently-cased spelling of `old_root`.
pub(crate) fn rebase_under(path: &Path, old_root: &Path, new_root: &Path) -> PathBuf {
    let depth = normalize_clamped(old_root).components().count();
    let rel: PathBuf = normalize_clamped(path).components().skip(depth).collect();
    new_root.join(rel)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::core::project::reach::tests::project;

    #[test]
    fn one_library_under_two_spellings_owns_a_draft_once() {
        let libs = vec![
            PathBuf::from("/work/a/../shared/x.snxlib"),
            PathBuf::from("/work/b/../shared/x.snxlib"),
        ];
        let draft = Path::new("/work/shared/symbols/s.snxsym");
        let fold = CaseFold::PRESERVE;
        assert_eq!(owning_libraries(draft, &libs, fold).len(), 1);
        assert!(owning_library(draft, &libs, fold).is_some());
    }

    #[test]
    fn a_library_path_with_no_folder_owns_no_draft() {
        // A bare file name names no folder; its parent is "" (#3834).
        let libs = vec![PathBuf::from("common.snxlib")];
        let draft = Path::new("/tmp/loose/f.snxfpt");
        assert!(owning_libraries(draft, &libs, CaseFold::PRESERVE).is_empty());
    }

    #[test]
    fn a_library_in_a_folder_still_owns_its_drafts_beside_one_with_none() {
        let libs = vec![PathBuf::from("common.snxlib"), PathBuf::from("/d/a.snxlib")];
        let draft = Path::new("/d/symbols/s.snxsym");
        assert_eq!(
            owning_libraries(draft, &libs, CaseFold::PRESERVE),
            vec![&libs[1]]
        );
    }

    #[test]
    fn two_libraries_in_one_folder_both_own_a_draft_but_neither_claims_it_alone() {
        let libs = vec![PathBuf::from("/w/a.snxlib"), PathBuf::from("/w/b.snxlib")];
        let draft = Path::new("/w/symbols/s.snxsym");
        let fold = CaseFold::PRESERVE;
        assert_eq!(owning_libraries(draft, &libs, fold).len(), 2);
        // Close Project asks `owning_library`: a tied draft is kept.
        assert_eq!(owning_library(draft, &libs, fold), None);
    }

    #[test]
    fn a_unicode_look_alike_does_not_share_an_identity_key_with_the_real_path() {
        let real = Path::new("\\\\DESKTOP\\c$\\x.snxsch");
        let kelvin = Path::new("\\\\DES\u{212A}TOP\\c$\\x.snxsch");
        assert_ne!(
            path_key_with(real, CaseFold::FOLD),
            path_key_with(kelvin, CaseFold::FOLD)
        );
        assert_eq!(
            path_key_with(real, CaseFold::FOLD),
            path_key_with(Path::new("\\\\desktop\\C$\\X.snxsch"), CaseFold::FOLD)
        );
    }

    #[test]
    fn fold_policy_ignores_case_and_separator_on_any_host() {
        let a = Path::new("/w/a/Top.snxsch");
        let b = Path::new("/w/a/top.snxsch");
        assert_eq!(
            path_key_with(a, CaseFold::FOLD),
            path_key_with(b, CaseFold::FOLD)
        );
        assert_eq!(
            path_key_with(Path::new("W\\Sub\\Top.snxsch"), CaseFold::FOLD),
            "w/sub/top.snxsch"
        );
    }

    #[test]
    fn preserve_policy_keeps_case_and_separator_on_any_host() {
        let a = Path::new("/w/a/Top.snxsch");
        let b = Path::new("/w/a/top.snxsch");
        assert_ne!(
            path_key_with(a, CaseFold::PRESERVE),
            path_key_with(b, CaseFold::PRESERVE)
        );
        assert_eq!(
            path_key_with(Path::new("W\\Top.snxsch"), CaseFold::PRESERVE),
            "W\\Top.snxsch"
        );
    }

    #[test]
    fn a_normalised_key_resolves_dot_segments_and_follows_the_fold() {
        let key = |path: &str, fold| normalised_key(Path::new(path), fold);
        let (spelled, plain) = ("/proj/sub/../A.snxsch", "/proj/a.snxsch");
        assert_eq!(key(spelled, CaseFold::FOLD), key(plain, CaseFold::FOLD));
        assert_ne!(
            key(spelled, CaseFold::PRESERVE),
            key(plain, CaseFold::PRESERVE)
        );
        assert_eq!(
            key(spelled, CaseFold::PRESERVE),
            key("/proj/A.snxsch", CaseFold::PRESERVE)
        );
    }

    #[test]
    fn the_verbatim_drive_prefix_is_dropped_and_a_share_keeps_its_spelling() {
        let stripped = |path: &str| strip_verbatim_prefix(PathBuf::from(path));
        assert_eq!(
            stripped(r"\\?\C:\w\a.snxprj"),
            PathBuf::from(r"C:\w\a.snxprj")
        );
        for kept in [r"\\?\UNC\srv\w\a.snxprj", r"C:\w\a.snxprj", "/w/a.snxprj"] {
            assert_eq!(stripped(kept), PathBuf::from(kept));
        }
    }

    #[test]
    fn a_projects_pages_and_root_sit_in_the_folder_of_its_file() {
        let mut listed = project(1, "/w/a", &["top.snxsch", "sub/power.snxsch"]);
        // The folder comes from the file opened, never from the stored `dir`.
        listed.data.dir = "/elsewhere".to_string();
        let dir = Path::new("/w/a");
        assert_eq!(
            project_pages(Some(&listed)),
            [dir.join("top.snxsch"), dir.join("sub/power.snxsch")]
        );
        assert_eq!(
            project_root_sheet_path(&listed),
            Some(dir.join("top.snxsch"))
        );
        listed.data.schematic_root = None;
        assert_eq!(project_root_sheet_path(&listed), None);
        assert!(project_pages(None).is_empty());
    }

    #[test]
    fn path_is_under_is_component_wise_and_case_policy_aware() {
        let root = PathBuf::from("/w/Lib.snxlib");
        let inner = PathBuf::from("/w/lib.snxlib/footprints/g.snxfpt");
        assert!(path_is_under(&inner, &root, CaseFold::FOLD));
        assert!(!path_is_under(&inner, &root, CaseFold::PRESERVE));
        assert!(!path_is_under(
            &PathBuf::from("/w/Lib.snxlib2/x"),
            &root,
            CaseFold::FOLD
        ));
    }

    #[test]
    fn path_is_under_matches_case_variants_and_separators_only_when_folding() {
        let root = PathBuf::from("/w/Foo");
        for variant in ["/W/FOO/Foo.snxprj", "/w/fOO"] {
            let path = PathBuf::from(variant);
            assert!(path_is_under(&path, &root, CaseFold::FOLD), "{variant}");
            assert!(
                !path_is_under(&path, &root, CaseFold::PRESERVE),
                "{variant}"
            );
        }
        assert!(path_is_under(
            &PathBuf::from("/w/Foo/a"),
            &root,
            CaseFold::PRESERVE
        ));
    }
}
