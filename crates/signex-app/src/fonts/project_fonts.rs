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

struct Registry {
    /// Per open project (its folder), the families whose file is on disk.
    by_project: BTreeMap<PathBuf, Vec<String>>,
    /// All of them, rebuilt on every change.
    merged: Option<Arc<ProjectFamilies>>,
}

static REGISTRY: RwLock<Registry> = RwLock::new(Registry {
    by_project: BTreeMap::new(),
    merged: None,
});

fn rebuild(registry: &mut Registry) {
    registry.merged = Some(Arc::new(ProjectFamilies::from_families(
        registry.by_project.values().flatten(),
    )));
}

/// Make `families` the project fonts of the project in `project_dir`,
/// replacing what that project registered before.
pub fn register(project_dir: &Path, families: Vec<String>) {
    let mut registry = REGISTRY.write().unwrap_or_else(|e| e.into_inner());
    registry
        .by_project
        .insert(project_dir.to_path_buf(), families);
    rebuild(&mut registry);
}

/// The project in `project_dir` closed: its families stop resolving.
pub fn forget(project_dir: &Path) {
    let mut registry = REGISTRY.write().unwrap_or_else(|e| e.into_inner());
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
