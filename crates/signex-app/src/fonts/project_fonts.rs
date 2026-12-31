//! The families the open projects carry in `assets/fonts/` (#3358).
//!
//! Text names a family; the project's font folder is where a family that no
//! machine has travels with the project. The files are read in a `Task` and
//! loaded into the font system (`app::project_tab::fonts`); what lands here
//! is only the *names*, so the one resolver ([`super::resolve`]), the
//! pickers and the missing-font report can tell a project family from an
//! installed one without reaching into app state from `view`.
//!
//! The registry is process-wide like the installed catalog
//! ([`super::catalog`]): the render path has no app state to read. It is
//! written from `update` only, and a closed project's names are dropped.
//! iced cannot unload a face, so a closed project's glyphs stay in the font
//! system; the name stops resolving, which is all the picker and the report
//! read.
//!
//! The registry also remembers which font *content* was handed to the font
//! system (keyed by the file's hash name), for the life of the process: a
//! face cannot be unloaded, so closing and reopening a project, or another
//! project carrying the same file, must neither load it again nor reset the
//! per-project caps (`note_loaded`, written from the load worker).

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::sync::{Arc, RwLock};

/// A set of project font family names, looked up without case.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ProjectFamilies {
    /// Sorted display names.
    names: Vec<String>,
    /// Lower-cased name to the spelling the project's font gives.
    keys: HashMap<String, String>,
}

impl ProjectFamilies {
    pub fn from_families<I, S>(families: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: AsRef<str>,
    {
        let mut keys: HashMap<String, String> = HashMap::new();
        for family in families {
            let family = family.as_ref().trim();
            if !family.is_empty() {
                keys.entry(family.to_lowercase())
                    .or_insert_with(|| family.to_string());
            }
        }
        let names: BTreeSet<String> = keys.values().cloned().collect();
        Self {
            names: names.into_iter().collect(),
            keys,
        }
    }

    /// The project's spelling of `family`, whatever case it was asked in.
    pub fn canonical(&self, family: &str) -> Option<&str> {
        self.keys
            .get(&family.trim().to_lowercase())
            .map(String::as_str)
    }

    /// Whether `family` is a project font.
    pub fn has(&self, family: &str) -> bool {
        self.canonical(family).is_some()
    }

    /// Every project family, sorted.
    pub fn names(&self) -> &[String] {
        &self.names
    }

    pub fn is_empty(&self) -> bool {
        self.names.is_empty()
    }
}

/// What one font file, already in the font system, holds.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LoadedContent {
    pub bytes: u64,
    /// Every family name the font system registered for it.
    pub families: Vec<String>,
    /// The faces in the font system, each once: a collection is loaded face
    /// by face, a project at a time.
    pub faces: Vec<LoadedFace>,
}

/// One face of a file, in the font system.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LoadedFace {
    /// The face's index in the file; 0 for a file handed over whole.
    pub index: usize,
    /// Every family name the font system registered for the face.
    pub families: Vec<String>,
    /// The size of the standalone font cut out of a collection for it, which
    /// counts toward a project's font budget; 0 for a file handed over whole.
    pub cut_bytes: u64,
}

struct Registry {
    /// Per open project (its folder), the families whose file is on disk.
    by_project: BTreeMap<PathBuf, Vec<String>>,
    /// All of them, rebuilt on every change.
    merged: Option<Arc<ProjectFamilies>>,
    /// Files handed to the font system, by hash name. Never shrinks.
    content: BTreeMap<String, LoadedContent>,
    /// Per project, per family (lower case), the hash-named files it
    /// registered the family from. Empty for a family registered without one.
    sources: BTreeMap<PathBuf, BTreeMap<String, BTreeSet<String>>>,
}

static REGISTRY: RwLock<Registry> = RwLock::new(Registry {
    by_project: BTreeMap::new(),
    merged: None,
    content: BTreeMap::new(),
    sources: BTreeMap::new(),
});

/// The content of the file named `name` (`assets/fonts/<sha256>.<ext>`) if
/// it was handed to the font system by any project this run.
pub fn loaded_content(name: &str) -> Option<LoadedContent> {
    REGISTRY
        .read()
        .unwrap_or_else(|e| e.into_inner())
        .content
        .get(name)
        .cloned()
}

/// Remember that the file named `name` is in the font system. A collection
/// is loaded face by face, a project at a time: what was noted before stays,
/// with the new family names and faces added.
pub fn note_loaded(name: &str, content: LoadedContent) {
    let mut registry = REGISTRY.write().unwrap_or_else(|e| e.into_inner());
    match registry.content.get_mut(name) {
        Some(known) => {
            known.bytes = known.bytes.max(content.bytes);
            known.families.extend(content.families);
            known.families.sort();
            known.families.dedup();
            for face in content.faces {
                if !known.faces.iter().any(|seen| seen.index == face.index) {
                    known.faces.push(face);
                }
            }
        }
        None => {
            registry.content.insert(name.to_string(), content);
        }
    }
}

/// Whether a project other than the one in `project_dir` has registered
/// `family` from different content than `content` (the hash-named file the
/// caller means to register it from; `None` for content not loaded yet):
/// a project may not shadow another project's font. The same file under the
/// same name in two projects is not shadowing, the glyphs are identical.
pub fn registered_by_other(project_dir: &Path, family: &str, content: Option<&str>) -> bool {
    let family = family.trim();
    let key = family.to_lowercase();
    let registry = REGISTRY.read().unwrap_or_else(|e| e.into_inner());
    registry
        .by_project
        .iter()
        .filter(|(dir, _)| dir.as_path() != project_dir)
        .filter(|(_, families)| {
            families
                .iter()
                .any(|f| f.trim().eq_ignore_ascii_case(family))
        })
        .any(|(dir, _)| {
            let same = content.is_some_and(|content| {
                registry
                    .sources
                    .get(dir)
                    .and_then(|by_family| by_family.get(&key))
                    .is_some_and(|files| files.contains(content))
            });
            !same
        })
}

fn rebuild(registry: &mut Registry) {
    registry.merged = Some(Arc::new(ProjectFamilies::from_families(
        registry.by_project.values().flatten(),
    )));
}

/// Make `families` the project fonts of the project in `project_dir`,
/// replacing what that project registered before.
pub fn register(project_dir: &Path, families: Vec<String>) {
    register_sourced(
        project_dir,
        families
            .into_iter()
            .map(|family| (family, Vec::new()))
            .collect(),
    );
}

/// [`register`] with, per family, the hash-named files it comes from, so
/// another project loading the same file under the same name is recognised
/// as not shadowing it ([`registered_by_other`]).
pub fn register_sourced(project_dir: &Path, families: Vec<(String, Vec<String>)>) {
    let mut registry = REGISTRY.write().unwrap_or_else(|e| e.into_inner());
    let mut sources: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    for (family, files) in &families {
        sources
            .entry(family.trim().to_lowercase())
            .or_default()
            .extend(files.iter().cloned());
    }
    registry.sources.insert(project_dir.to_path_buf(), sources);
    registry.by_project.insert(
        project_dir.to_path_buf(),
        families.into_iter().map(|(family, _)| family).collect(),
    );
    rebuild(&mut registry);
}

/// The project in `project_dir` closed: its families stop resolving.
pub fn forget(project_dir: &Path) {
    let mut registry = REGISTRY.write().unwrap_or_else(|e| e.into_inner());
    registry.sources.remove(project_dir);
    if registry.by_project.remove(project_dir).is_some() {
        rebuild(&mut registry);
    }
}

/// The families registered for the project in `project_dir`.
pub fn of_project(project_dir: &Path) -> Vec<String> {
    REGISTRY
        .read()
        .unwrap_or_else(|e| e.into_inner())
        .by_project
        .get(project_dir)
        .cloned()
        .unwrap_or_default()
}

/// Per family (lower case), the hash-named files the fonts tab accepted it
/// from for the project in `project_dir`: what its schematic exports draw
/// in (#4410).
pub fn accepted_files(project_dir: &Path) -> BTreeMap<String, BTreeSet<String>> {
    REGISTRY
        .read()
        .unwrap_or_else(|e| e.into_inner())
        .sources
        .get(project_dir)
        .cloned()
        .unwrap_or_default()
}

/// The families of every open project. Cheap: one `Arc` clone.
pub fn current() -> Arc<ProjectFamilies> {
    REGISTRY
        .read()
        .unwrap_or_else(|e| e.into_inner())
        .merged
        .clone()
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lookup_ignores_case_and_keeps_the_projects_spelling() {
        let families = ProjectFamilies::from_families(["Fira Code", " fira code ", "Zed"]);
        assert_eq!(families.canonical("FIRA CODE"), Some("Fira Code"));
        assert!(families.has("zed"));
        assert!(
            !families.has("Iosevka"),
            "bundled families are not project fonts"
        );
        assert_eq!(families.names(), ["Fira Code", "Zed"]);
    }

    #[test]
    fn a_family_another_project_registered_is_reported_but_ones_own_is_not() {
        let a = Path::new("/registry-test/shadow-a");
        let b = Path::new("/registry-test/shadow-b");
        register(a, vec!["Reg Shadow Alpha".into()]);
        assert!(registered_by_other(b, "reg shadow alpha", None));
        assert!(
            !registered_by_other(a, "Reg Shadow Alpha", None),
            "its own is fine"
        );
        forget(a);
        assert!(!registered_by_other(b, "Reg Shadow Alpha", None));
    }

    /// The same file under the same name in two projects is not shadowing;
    /// another file claiming the name is.
    #[test]
    fn the_same_content_under_the_same_name_is_not_shadowing() {
        let a = Path::new("/registry-test/same-a");
        let b = Path::new("/registry-test/same-b");
        register_sourced(
            a,
            vec![("Reg Same".into(), vec!["assets/fonts/aaa.ttf".into()])],
        );
        assert!(!registered_by_other(
            b,
            "reg same",
            Some("assets/fonts/aaa.ttf")
        ));
        assert!(registered_by_other(
            b,
            "reg same",
            Some("assets/fonts/bbb.ttf")
        ));
        assert!(
            registered_by_other(b, "reg same", None),
            "content not loaded yet"
        );
        forget(a);
    }

    #[test]
    fn loaded_content_outlives_the_project_that_loaded_it() {
        let name = "assets/fonts/registry-test-content.ttf";
        assert_eq!(loaded_content(name), None);
        let content = LoadedContent {
            bytes: 12,
            families: vec!["Reg Content".into()],
            faces: Vec::new(),
        };
        note_loaded(name, content.clone());
        forget(Path::new("/registry-test/content"));
        assert_eq!(loaded_content(name), Some(content));
    }

    #[test]
    fn a_project_registers_replaces_and_forgets_its_families() {
        let a = Path::new("/registry-test/a");
        let b = Path::new("/registry-test/b");
        register(a, vec!["Reg Test Alpha".into()]);
        register(b, vec!["Reg Test Beta".into()]);
        assert!(current().has("reg test alpha") && current().has("Reg Test Beta"));

        register(a, vec!["Reg Test Gamma".into()]);
        assert!(!current().has("Reg Test Alpha"), "re-register replaces");
        assert!(current().has("Reg Test Gamma"));

        forget(a);
        forget(b);
        assert!(!current().has("Reg Test Gamma") && !current().has("Reg Test Beta"));
    }
}
