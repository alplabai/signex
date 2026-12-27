//! Which project the document on screen belongs to.
//!
//! `DocumentState.active_project` is a *sticky* workspace pointer: it keeps
//! naming the last-loaded project while the user focuses a tab that has no
//! project of its own (a loose schematic, a symbol / footprint editor). Every
//! subsystem that operates on "the sheet set the user is working in" — export,
//! ERC, annotate, hierarchical child-sheet resolution — must instead resolve
//! from the *active document*, or it silently pulls another project's sheets
//! into the run (#406).
//!
//! Membership is decided two ways, in order:
//!
//! 1. the path is in the project's persisted `sheets` list (`.snxprj`);
//! 2. the path is reachable from a listed sheet by following the loaded
//!    `child_sheets` graph. Descending into a hierarchical child opens it as a
//!    tab without adding it to `sheets`, so rule 1 alone reports every child
//!    sheet as loose.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use super::LoadedProject;
pub(crate) use super::ownership_index::OwnershipIndex;
use crate::app::project_sheets::{normalize_clamped, ownership_reference};

pub(crate) use super::CaseFold;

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

/// `child path → parent path` over every loaded sheet, built from the parents'
/// own `child_sheets` references (each resolved against the parent's
/// directory, matching `project_sheets::project_graph`).
///
/// `loaded` is a `HashMap`, whose iteration order is per-instance random —
/// sorted by parent path first so that when two parents claim the same
/// resolved child key, the first-wins tie-break (lexicographically-smallest
/// parent path) is the same every run, matching the identical hazard fixed in
/// `project_sheets::project_graph`.
pub(super) fn parent_of(
    loaded: &HashMap<PathBuf, Vec<String>>,
    fold: CaseFold,
) -> HashMap<String, PathBuf> {
    let mut entries: Vec<(&PathBuf, &Vec<String>)> = loaded.iter().collect();
    entries.sort_by(|a, b| a.0.cmp(b.0));

    let mut parents: HashMap<String, PathBuf> = HashMap::new();
    for (parent_path, child_refs) in entries {
        let dir = parent_path.parent().unwrap_or_else(|| Path::new(""));
        for filename in child_refs {
            parents
                .entry(path_key_with(&dir.join(filename), fold))
                .or_insert_with(|| parent_path.clone());
        }
    }
    parents
}

/// Project that owns `path`, directly or as a hierarchical descendant of one
/// of its sheets. `loaded` maps each open sheet's path to the `filename`
/// strings it references as children.
///
/// Builds a throwaway [`OwnershipIndex`]; callers that ask repeatedly use the
/// one `DocumentState` keeps (`DocumentState::document_project`).
#[cfg(test)]
pub(crate) fn project_owning_sheet<'a>(
    projects: &'a [LoadedProject],
    loaded: &HashMap<PathBuf, Vec<String>>,
    path: &Path,
) -> Option<&'a LoadedProject> {
    OwnershipIndex::build(0, projects, loaded, None).owner(projects, path)
}

/// Every open engine whose sheet belongs to project `id`, by the same
/// ownership rule as [`project_owning_sheet`].
pub(crate) fn engines_in_project<'a>(
    projects: &[LoadedProject],
    index: &OwnershipIndex,
    engines: &'a HashMap<PathBuf, signex_engine::Engine>,
    id: super::ProjectId,
) -> Vec<&'a signex_engine::Engine> {
    engine_entries_in_project(projects, index, engines, id)
        .into_iter()
        .map(|(_, engine)| engine)
        .collect()
}

/// [`engines_in_project`] keeping each engine's sheet path.
pub(crate) fn engine_entries_in_project<'a>(
    projects: &[LoadedProject],
    index: &OwnershipIndex,
    engines: &'a HashMap<PathBuf, signex_engine::Engine>,
    id: super::ProjectId,
) -> Vec<(&'a PathBuf, &'a signex_engine::Engine)> {
    engines
        .iter()
        .filter(|(path, _)| {
            index
                .owner(projects, path)
                .is_some_and(|owner| owner.id == id)
        })
        .collect()
}

/// [`project_owning_sheet`] with one explicit case policy for every project.
#[cfg(test)]
pub(crate) fn project_owning_sheet_with<'a>(
    projects: &'a [LoadedProject],
    loaded: &HashMap<PathBuf, Vec<String>>,
    path: &Path,
    fold: CaseFold,
) -> Option<&'a LoadedProject> {
    OwnershipIndex::build(0, projects, loaded, Some(fold)).owner(projects, path)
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
    let mut seen = std::collections::HashSet::new();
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

/// `path`, which lies [`path_is_under`] `old_root`, moved under `new_root`.
/// Both are dot-segment resolved first, as the key is, so `W/x/../Foo/a`
/// under `W/Foo` rebases to `<new_root>/a`. Counting components (not
/// matching text) also rebases a differently-cased spelling of `old_root`.
pub(crate) fn rebase_under(path: &Path, old_root: &Path, new_root: &Path) -> PathBuf {
    let depth = normalize_clamped(old_root).components().count();
    let rel: PathBuf = normalize_clamped(path).components().skip(depth).collect();
    new_root.join(rel)
}

/// Comparison keys for ownership: the lexical [`path_key_with`] key of the
/// NORMALISED path, replaced by the key of its real (canonical) spelling when
/// the off-thread resolve could find one.
///
/// Two spellings of one file (a case variant on a case-insensitive volume, a
/// path through a symlinked directory) have different lexical keys but the
/// same real path, so ownership compares file identity, not path text. `real`
/// is filled by the resolve Task (it is disk IO); a path it never saw falls
/// back to the lexical key.
///
/// A sheet's children are resolved against its REAL directory
/// ([`KeyMap::child_dir`]), so every spelling of a sheet yields the same
/// child paths and the same keys below it.
#[derive(Debug, Clone)]
pub(crate) struct KeyMap {
    pub(crate) fold: CaseFold,
    /// Lexical key of a normalised path -> its real path.
    pub(crate) real: HashMap<String, PathBuf>,
}

impl Default for KeyMap {
    fn default() -> Self {
        Self::lexical(CaseFold::host_default())
    }
}

impl KeyMap {
    /// A map with no real paths: every key is lexical.
    pub(crate) fn lexical(fold: CaseFold) -> Self {
        Self {
            fold,
            real: HashMap::new(),
        }
    }

    /// The lexical key of `path`, normalised first.
    pub(crate) fn lexical_key(&self, path: &Path) -> String {
        path_key_with(&normalize_clamped(path), self.fold)
    }

    /// The ownership key of `path`.
    pub(crate) fn key(&self, path: &Path) -> String {
        match self.real.get(&self.lexical_key(path)) {
            Some(real) => path_key_with(real, self.fold),
            None => self.lexical_key(path),
        }
    }

    /// The directory `path`'s child references resolve against: the real
    /// directory when the resolve found one, else the lexical parent.
    pub(crate) fn child_dir(&self, path: &Path) -> PathBuf {
        let real = self.real.get(&self.lexical_key(path));
        let dir = real
            .map(PathBuf::as_path)
            .unwrap_or(path)
            .parent()
            .unwrap_or_else(|| Path::new(""));
        dir.to_path_buf()
    }

    /// True when the resolve Task has already keyed `path`.
    pub(crate) fn knows(&self, path: &Path) -> bool {
        self.real.contains_key(&self.lexical_key(path))
    }
}

/// Comparison keys of every sheet `project` reaches: the sheets it lists plus
/// every child reachable through `by_key`'s references, on normalized paths.
///
/// A sheet shared by two projects is in BOTH sets — unlike
/// [`project_owning_sheet`], which keeps one parent per child and so
/// names a single owner.
///
/// Every reference is followed, absolute and `../` alike, through the one
/// ownership rule ([`ownership_reference`]); containment applies only to
/// opening a file in the editor. `..` is clamped at the filesystem root and
/// each key is visited once, so a loop or a `/../..` chain terminates.
///
/// The flag is true when the walk reached a sheet `by_key` holds no
/// references for: its children are unknown, so the set may be incomplete.
fn reachable_keys(
    project: &LoadedProject,
    by_key: &HashMap<String, &Vec<String>>,
    keys: &KeyMap,
) -> (HashSet<String>, bool) {
    let dir = project.dir();
    let mut pending: Vec<PathBuf> = project
        .data
        .sheets
        .iter()
        .map(|s| normalize_clamped(&dir.join(&s.filename)))
        .collect();
    let mut reached: HashSet<String> = HashSet::new();
    let mut unread = false;
    while let Some(path) = pending.pop() {
        let key = keys.key(&path);
        if !reached.insert(key.clone()) {
            continue;
        }
        let Some(children) = by_key.get(&key) else {
            unread = true;
            continue;
        };
        let parent_dir = keys.child_dir(&path);
        pending.extend(
            children
                .iter()
                .filter_map(|c| ownership_reference(&parent_dir, c)),
        );
    }
    (reached, unread)
}

/// Loaded child references keyed on the NORMALISED path, so a sheet opened
/// through a raw `../b.snxsch` spelling is found by the walk's lookups.
pub(crate) fn refs_by_key<'a>(
    loaded: &'a HashMap<PathBuf, Vec<String>>,
    keys: &KeyMap,
) -> HashMap<String, &'a Vec<String>> {
    loaded
        .iter()
        .map(|(path, refs)| (keys.key(path), refs))
        .collect()
}

/// What every open project's ownership walk reaches, computed once per close.
///
/// A file is reached by a project when the project lists it or follows a
/// reference to it. That is the only evidence of ownership the close flow
/// accepts: where a file sits, which tab shows it or a library mount proves
/// nothing.
pub(crate) struct ReachSets {
    per_project: Vec<HashSet<String>>,
    /// Per project: the walk met a sheet with no known references, so its
    /// set may miss children. Always false once the disk walk has run.
    unread: Vec<bool>,
    keys: KeyMap,
}

impl ReachSets {
    /// Lexical keys under `fold`; no disk was consulted.
    #[cfg(test)]
    pub(crate) fn new(
        projects: &[LoadedProject],
        loaded: &HashMap<PathBuf, Vec<String>>,
        fold: CaseFold,
    ) -> Self {
        Self::with_keys(projects, loaded, &KeyMap::lexical(fold))
    }

    /// Keys through `keys`, so file identity (not path text) decides.
    pub(crate) fn with_keys(
        projects: &[LoadedProject],
        loaded: &HashMap<PathBuf, Vec<String>>,
        keys: &KeyMap,
    ) -> Self {
        let by_key = refs_by_key(loaded, keys);
        let (per_project, unread) = projects
            .iter()
            .map(|p| reachable_keys(p, &by_key, keys))
            .unzip();
        Self {
            per_project,
            unread,
            keys: keys.clone(),
        }
    }

    /// Every key some open project reaches.
    pub(crate) fn all_keys(&self) -> impl Iterator<Item = &String> {
        self.per_project.iter().flatten()
    }

    /// True when `projects[project]` reaches `path`.
    pub(crate) fn reached_by(&self, project: usize, path: &Path) -> bool {
        let key = self.keys.key(path);
        self.per_project
            .get(project)
            .is_some_and(|set| set.contains(&key))
    }

    /// True when any open project other than `projects[owner]` reaches `root`
    /// or anything under it (component-wise, on ownership keys).
    pub(crate) fn reached_under_by_other(&self, owner: usize, root: &Path) -> bool {
        let root_key = self.keys.key(root);
        let root_key = Path::new(&root_key);
        self.per_project
            .iter()
            .enumerate()
            .filter(|(i, _)| *i != owner)
            .any(|(_, set)| set.iter().any(|k| Path::new(k).starts_with(root_key)))
    }

    /// True when some open project other than `projects[owner]` has a walk
    /// that could not read every sheet it reached, so what it reaches is
    /// unknown rather than empty.
    pub(crate) fn other_walk_incomplete(&self, owner: usize) -> bool {
        self.unread
            .iter()
            .enumerate()
            .any(|(i, unread)| i != owner && *unread)
    }

    /// True when any open project other than `projects[closing]` reaches
    /// `path`.
    pub(crate) fn reached_by_other(&self, closing: usize, path: &Path) -> bool {
        let key = self.keys.key(path);
        self.per_project
            .iter()
            .enumerate()
            .any(|(i, set)| i != closing && set.contains(&key))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::state::ProjectId;
    use signex_types::project::{ProjectData, SheetEntry};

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

    #[cfg(not(windows))]
    #[test]
    fn a_windows_library_path_owns_no_draft_on_this_host() {
        // A .snxprj saved on Windows, opened on macOS or Linux (#3834).
        let libs = vec![PathBuf::from("C:\\Libs\\common.snxlib")];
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

    fn project(id: u32, dir: &str, filenames: &[&str]) -> LoadedProject {
        LoadedProject {
            id: ProjectId::test_id(id),
            path: PathBuf::from(dir).join("proj.snxprj"),
            data: ProjectData {
                document_id: None,
                description: None,
                name: "proj".to_string(),
                dir: dir.to_string(),
                schematic_root: filenames.first().map(|f| (*f).to_string()),
                pcb_file: None,
                sheets: filenames
                    .iter()
                    .map(|f| SheetEntry {
                        name: (*f).to_string(),
                        filename: (*f).to_string(),
                        symbols_count: 0,
                        wires_count: 0,
                        labels_count: 0,
                        unknown: Default::default(),
                    })
                    .collect(),
                variant_definitions: Vec::new(),
                active_variant: None,
                variant_settings: Default::default(),
                libraries: Vec::new(),
                enable_git: false,
                net_classes: Vec::new(),
                rules: None,
                annotation: None,
                schematic_defaults: Default::default(),
                project_defaults: Default::default(),
                agent_journal: Default::default(),
                schematic_design: Default::default(),
                fab_outputs: None,
                router_tool_diameter: None,
                bom_alternates: Vec::new(),
                layout: None,
                lib_symbols: Default::default(),
                extensions: Default::default(),
                requirements: Default::default(),
                parameters: Default::default(),
                unknown: Default::default(),
            },
            pending_libraries: std::collections::HashMap::new(),
            case_fold: Default::default(),
            case_probed: false,
            case_decided: false,
        }
    }

    /// Spell a `/`-written fixture path with the host's separator.
    ///
    /// `Path::join` inserts the host separator, so a `/`-spelled directory
    /// joined to a filename is `/w\b.snxsch` on Windows. Under
    /// [`CaseFold::PRESERVE`] (verbatim key, no separator folding) that never
    /// equals the `/`-spelled lookup path; spelling every fixture path
    /// natively keeps both sides identical on any host.
    fn native(path: &str) -> String {
        path.replace('/', std::path::MAIN_SEPARATOR_STR)
    }

    fn loaded(entries: &[(&str, &[&str])]) -> HashMap<PathBuf, Vec<String>> {
        entries
            .iter()
            .map(|(p, kids)| {
                (
                    PathBuf::from(native(p)),
                    kids.iter().map(|k| (*k).to_string()).collect(),
                )
            })
            .collect()
    }

    #[test]
    fn a_projects_pages_and_root_sit_in_the_folder_of_its_file() {
        use crate::app::project_sheets::{project_pages, project_root_sheet_path};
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
    fn owning_project_is_the_one_listing_the_sheet() {
        let projects = vec![project(1, "/w/a", &["top.snxsch", "power.snxsch"])];
        let found = project_owning_sheet(
            &projects,
            &HashMap::new(),
            &PathBuf::from("/w/a").join("power.snxsch"),
        );
        assert_eq!(found.map(|p| p.id), Some(ProjectId::test_id(1)));
    }

    #[test]
    fn loose_sheet_in_another_directory_belongs_to_no_project() {
        let projects = vec![project(1, "/w/a", &["top.snxsch"])];
        assert!(
            project_owning_sheet(
                &projects,
                &HashMap::new(),
                &PathBuf::from("/w/loose").join("scratch.snxsch")
            )
            .is_none()
        );
    }

    #[test]
    fn sheet_inside_the_project_directory_but_unlisted_belongs_to_no_project() {
        // The case parent-directory matching (`project_for_path`) gets wrong —
        // it would claim this file for the project and export the project's
        // whole sheet list instead of this one document. Nothing references it
        // as a child either, so the hierarchy walk finds no parent.
        let projects = vec![project(1, "/w/a", &["top.snxsch"])];
        let open = loaded(&[("/w/a/top.snxsch", &[])]);
        assert!(
            project_owning_sheet(
                &projects,
                &open,
                &PathBuf::from("/w/a").join("stray.snxsch")
            )
            .is_none()
        );
    }

    #[test]
    fn hierarchical_child_resolves_to_the_project_of_its_root() {
        // #406 critical: descending into a child sheet opens a tab that is
        // never added to `data.sheets`. Rule 1 alone calls it loose, and the
        // export ships one page instead of the project.
        let projects = vec![project(1, "/w/a", &["top.snxsch"])];
        let open = loaded(&[
            ("/w/a/top.snxsch", &["child.snxsch"]),
            ("/w/a/child.snxsch", &[]),
        ]);
        let found = project_owning_sheet(&projects, &open, &PathBuf::from("/w/a/child.snxsch"));
        assert_eq!(found.map(|p| p.id), Some(ProjectId::test_id(1)));
    }

    #[test]
    fn grandchild_resolves_through_two_hops() {
        let projects = vec![project(1, "/w/a", &["top.snxsch"])];
        let open = loaded(&[
            ("/w/a/top.snxsch", &["sub/mid.snxsch"]),
            ("/w/a/sub/mid.snxsch", &["leaf.snxsch"]),
            ("/w/a/sub/leaf.snxsch", &[]),
        ]);
        let found = project_owning_sheet(&projects, &open, &PathBuf::from("/w/a/sub/leaf.snxsch"));
        assert_eq!(found.map(|p| p.id), Some(ProjectId::test_id(1)));
    }

    #[test]
    fn a_hierarchy_cycle_terminates_instead_of_looping() {
        let projects = vec![project(1, "/w/a", &["top.snxsch"])];
        // Two loose sheets referencing each other, neither reachable from the
        // project root. Without the visited set this walks forever.
        let open = loaded(&[
            ("/w/loose/x.snxsch", &["y.snxsch"]),
            ("/w/loose/y.snxsch", &["x.snxsch"]),
        ]);
        assert!(
            project_owning_sheet(&projects, &open, &PathBuf::from("/w/loose/x.snxsch")).is_none()
        );
    }

    #[test]
    fn shared_child_ownership_is_deterministic_regardless_of_map_order() {
        // Two loaded sheets in different directories both reference a child at
        // the same resolved path — a real project would never intend this, but
        // `parent_of` must pick the SAME owner every run rather than whichever
        // the HashMap iterates first.
        //
        // The nondeterminism only surfaces ACROSS separately-built maps
        // (production rebuilds `child_sheet_refs()` on every call), so reusing
        // one fixed instance proves nothing — a fixed map's iteration order
        // never changes between reads. Rebuild a FRESH map, in BOTH insertion
        // orders, on every iteration: sorted by parent path
        // "/w/a/top.snxsch" < "/w/b/top.snxsch", so project 1 must win every
        // time. Under the pre-fix unsorted first-wins the winner tracked the
        // fresh map's arbitrary iteration order, so across this many fresh
        // alternating-order builds a revert of the sort flips at least one.
        let projects = vec![
            project(1, "/w/a", &["top.snxsch"]),
            project(2, "/w/b", &["top.snxsch"]),
        ];
        // Both "top.snxsch" sheets reference the same child by an absolute
        // path, so they resolve to the exact same key regardless of the
        // parent's own directory (/w/a vs /w/b).
        let child = PathBuf::from("/w/shared/child.snxsch");
        let child_ref = child.to_str().expect("utf8 test path");
        for i in 0..64 {
            let open = if i % 2 == 0 {
                loaded(&[
                    ("/w/a/top.snxsch", &[child_ref]),
                    ("/w/b/top.snxsch", &[child_ref]),
                ])
            } else {
                loaded(&[
                    ("/w/b/top.snxsch", &[child_ref]),
                    ("/w/a/top.snxsch", &[child_ref]),
                ])
            };
            let found = project_owning_sheet(&projects, &open, &child).map(|p| p.id);
            assert_eq!(
                found,
                Some(ProjectId::test_id(1)),
                "owner must be the lexicographically-smallest parent path (iter {i})",
            );
        }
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
    fn the_host_default_policy_folds_on_windows_only() {
        assert_eq!(CaseFold::host_default() == CaseFold::FOLD, cfg!(windows));
    }

    #[test]
    fn fold_policy_matches_sheet_ownership_across_case() {
        // A `.snxprj` records `Top.snxsch`; the tab was opened as `top.snxsch`.
        let projects = vec![project(1, "/w/a", &["Top.snxsch"])];
        let found = project_owning_sheet_with(
            &projects,
            &HashMap::new(),
            &PathBuf::from("/w/a/top.snxsch"),
            CaseFold::FOLD,
        );
        assert_eq!(found.map(|p| p.id), Some(ProjectId::test_id(1)));
    }

    #[test]
    fn preserve_policy_keeps_sheet_ownership_case_sensitive() {
        let projects = vec![project(1, "/w/a", &["Top.snxsch"])];
        let found = project_owning_sheet_with(
            &projects,
            &HashMap::new(),
            &PathBuf::from("/w/a/top.snxsch"),
            CaseFold::PRESERVE,
        );
        assert!(found.is_none(), "preserve policy is case-sensitive");
    }

    #[test]
    fn fold_policy_resolves_hierarchical_child_across_case() {
        let projects = vec![project(1, "/w/a", &["Top.snxsch"])];
        let open = loaded(&[("/w/a/Top.snxsch", &["Child.snxsch"])]);
        let child = PathBuf::from("/w/a/child.snxsch");
        let fold = project_owning_sheet_with(&projects, &open, &child, CaseFold::FOLD);
        let keep = project_owning_sheet_with(&projects, &open, &child, CaseFold::PRESERVE);
        assert_eq!(fold.map(|p| p.id), Some(ProjectId::test_id(1)));
        assert!(keep.is_none());
    }

    fn project_at(id: u32, prj: &str, filenames: &[&str]) -> LoadedProject {
        let mut p = project(id, "", filenames);
        p.path = PathBuf::from(native(prj));
        p
    }

    /// Is `path` reached by a project other than A (index 0)?
    fn other_reaches(
        projects: &[LoadedProject],
        open: &HashMap<PathBuf, Vec<String>>,
        path: &str,
        fold: CaseFold,
    ) -> bool {
        ReachSets::new(projects, open, fold).reached_by_other(0, &PathBuf::from(native(path)))
    }

    #[test]
    fn child_sheet_of_a_same_directory_project_is_reached_by_the_other() {
        let projects = vec![
            project_at(1, "/w/A.snxprj", &["a.snxsch"]),
            project_at(2, "/w/B.snxprj", &["b.snxsch"]),
        ];
        let open = loaded(&[("/w/b.snxsch", &["b_child.snxsch"])]);
        assert!(other_reaches(
            &projects,
            &open,
            "/w/b_child.snxsch",
            CaseFold::PRESERVE
        ));
        assert!(!other_reaches(
            &projects,
            &open,
            "/w/a.snxsch",
            CaseFold::PRESERVE
        ));
    }

    #[test]
    fn a_child_shared_by_two_projects_outside_both_directories_is_reached_by_both() {
        let projects = vec![
            project_at(1, "/w/A/A.snxprj", &["a.snxsch"]),
            project_at(2, "/w/B/B.snxprj", &["b.snxsch"]),
        ];
        let shared = native("/w/shared/s.snxsch");
        let open = loaded(&[
            ("/w/A/a.snxsch", &[shared.as_str()]),
            ("/w/B/b.snxsch", &[shared.as_str()]),
        ]);
        let reach = ReachSets::new(&projects, &open, CaseFold::PRESERVE);
        let s = PathBuf::from(&shared);
        assert!(reach.reached_by(0, &s));
        assert!(reach.reached_by_other(0, &s));
    }

    #[test]
    fn a_dotdot_cycle_in_the_references_terminates() {
        let projects = vec![project_at(1, "/w/A/A.snxprj", &["a.snxsch"])];
        let open = loaded(&[("/w/A/a.snxsch", &["../A/a.snxsch"])]);
        let reach = ReachSets::new(&projects, &open, CaseFold::PRESERVE);
        assert!(reach.reached_by(0, &PathBuf::from(native("/w/A/a.snxsch"))));
    }

    #[test]
    fn a_child_reached_through_an_escaping_reference_is_reached_by_the_other() {
        // B's sheet reaches `../A/s.snxsch`, which references `g.snxsch`.
        let projects = vec![
            project_at(1, "/w/A/A.snxprj", &["a.snxsch"]),
            project_at(2, "/w/B/B.snxprj", &["b.snxsch"]),
        ];
        let open = loaded(&[
            ("/w/B/b.snxsch", &["../A/s.snxsch"]),
            ("/w/A/s.snxsch", &["g.snxsch"]),
        ]);
        assert!(other_reaches(
            &projects,
            &open,
            "/w/A/g.snxsch",
            CaseFold::PRESERVE
        ));
    }

    #[test]
    fn a_child_reached_through_an_absolute_reference_is_reached_by_the_other() {
        let projects = vec![
            project_at(1, "/w/A/A.snxprj", &["a.snxsch"]),
            project_at(2, "/w/B/B.snxprj", &["b.snxsch"]),
        ];
        let s = native("/w/A/s.snxsch");
        let open = loaded(&[
            ("/w/B/b.snxsch", &[s.as_str()]),
            ("/w/A/s.snxsch", &["g.snxsch"]),
        ]);
        assert!(other_reaches(
            &projects,
            &open,
            "/w/A/g.snxsch",
            CaseFold::PRESERVE
        ));
    }

    #[test]
    fn a_chain_of_parent_references_past_the_root_terminates_and_is_followed() {
        let projects = vec![
            project_at(1, "/w/A/A.snxprj", &["a.snxsch"]),
            project_at(2, "/w/B/B.snxprj", &["b.snxsch"]),
        ];
        // `/../..` clamps to `/`: the first reference folds onto b itself, the
        // second lands on `/w/x.snxsch`.
        let open = loaded(&[(
            "/w/B/b.snxsch",
            &["/../../w/B/b.snxsch", "../../../../../w/x.snxsch"],
        )]);
        assert!(other_reaches(
            &projects,
            &open,
            "/w/x.snxsch",
            CaseFold::PRESERVE
        ));
    }

    #[test]
    fn an_engine_loaded_through_a_raw_dotdot_path_is_found_by_the_walk() {
        // B lists `../b.snxsch`; its engine was opened under the RAW spelling
        // `/w/B/../b.snxsch` and holds a child `c`. The walk normalises its
        // lookups, so the loaded map must be keyed the same way.
        let projects = vec![
            project_at(1, "/w/A/A.snxprj", &["a.snxsch"]),
            project_at(2, "/w/B/B.snxprj", &["../b.snxsch"]),
        ];
        let open = loaded(&[("/w/B/../b.snxsch", &["c.snxsch"])]);
        assert!(other_reaches(
            &projects,
            &open,
            "/w/c.snxsch",
            CaseFold::PRESERVE
        ));
    }

    #[test]
    fn a_nested_projects_unreached_file_is_reached_by_nobody() {
        // Where a file sits proves nothing: a draft under a nested project's
        // folder is reached by no project.
        let projects = vec![
            project_at(1, "/w/A/A.snxprj", &["a.snxsch"]),
            project_at(2, "/w/A/N/N.snxprj", &["n.snxsch"]),
        ];
        let reach = ReachSets::new(&projects, &HashMap::new(), CaseFold::PRESERVE);
        let draft = PathBuf::from(native("/w/A/N/draft.snxsch"));
        assert!(!reach.reached_by(0, &draft));
        assert!(!reach.reached_by_other(0, &draft));
    }

    #[test]
    fn other_projects_sheet_is_reached_across_case_on_a_folding_host() {
        let projects = vec![
            project_at(1, "/w/A.snxprj", &["a.snxsch"]),
            project_at(2, "/w/B.snxprj", &["B.snxsch"]),
        ];
        let open = HashMap::new();
        assert!(other_reaches(
            &projects,
            &open,
            "/w/b.snxsch",
            CaseFold::FOLD
        ));
        assert!(!other_reaches(
            &projects,
            &open,
            "/w/b.snxsch",
            CaseFold::PRESERVE
        ));
    }

    #[test]
    fn a_sheet_listed_by_two_projects_is_reached_by_the_other() {
        let projects = vec![
            project_at(1, "/w/A.snxprj", &["shared.snxsch"]),
            project_at(2, "/w/B.snxprj", &["shared.snxsch"]),
        ];
        assert!(other_reaches(
            &projects,
            &HashMap::new(),
            "/w/shared.snxsch",
            CaseFold::PRESERVE
        ));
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

    #[test]
    fn rebase_resolves_dot_segments_before_counting_components() {
        let w = std::env::temp_dir();
        let spelled = w
            .join("x")
            .join("..")
            .join("Foo")
            .join(".")
            .join("a.snxsch");
        let old = w.join("Foo");
        assert!(path_is_under(&spelled, &old, CaseFold::host_default()));
        assert_eq!(
            rebase_under(&spelled, &old, &w.join("Bar")),
            w.join("Bar").join("a.snxsch")
        );
    }
}
