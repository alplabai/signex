//! What each open project's sheet walk reaches, over references already read.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use signex_net::assemble::ownership_reference;
use signex_types::lexical_path::normalize_clamped;
use signex_types::path_key::CaseFold;

use crate::app::core::loaded_project::LoadedProject;
use crate::app::core::project::paths::path_key_with;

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
/// A sheet shared by two projects is in BOTH sets — unlike the ownership
/// index, which keeps one parent per child and so names a single owner.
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
fn refs_by_key<'a>(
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
pub(crate) mod tests {
    use super::*;
    use crate::app::core::project_id::ProjectId;
    use signex_types::project::{ProjectData, SheetEntry};

    pub(crate) fn project(id: u32, dir: &str, filenames: &[&str]) -> LoadedProject {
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
            pending_libraries: HashMap::new(),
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

    pub(crate) fn loaded(entries: &[(&str, &[&str])]) -> HashMap<PathBuf, Vec<String>> {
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
}
