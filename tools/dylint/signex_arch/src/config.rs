//! The `[signex_arch]` table of `dylint.toml`: data only, read once per crate.

use std::collections::{BTreeMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use serde::Deserialize;

#[derive(Deserialize, Default)]
#[serde(deny_unknown_fields)]
struct Raw {
    /// `role -> [crate name or module path]`, exact names; a module path
    /// covers the modules under it.
    #[serde(default)]
    roles: BTreeMap<String, Vec<String>>,
    #[serde(default)]
    io_call_sites: RawIoCallSites,
    #[serde(default)]
    type_uses: RawTypeUses,
    /// Set by scripts/io-census/collect_facts.sh for each run, not in the
    /// checked-in file.
    #[serde(default)]
    run: RawRun,
}

#[derive(Deserialize, Default)]
#[serde(deny_unknown_fields)]
struct RawRun {
    /// The repository root, absolute: facts name files relative to it,
    /// whichever workspace (and so rustc working folder) is linted.
    root: Option<String>,
}

#[derive(Deserialize, Default)]
#[serde(deny_unknown_fields)]
struct RawIoCallSites {
    /// A file of callee names, one per line (`#` comments), relative to the
    /// repository root (`run.root`), else to the folder rustc runs in.
    catalogue: Option<String>,
    /// Callee path prefixes (`std::fs::`), matched on the definition path.
    #[serde(default)]
    paths: Vec<String>,
}

#[derive(Deserialize, Default)]
#[serde(deny_unknown_fields)]
struct RawTypeUses {
    /// The crates (crate names, `signex_app`) whose types, fields and module
    /// references are reported; none when absent.
    #[serde(default)]
    crates: Vec<String>,
}

#[derive(Clone)]
pub struct Config(Arc<Inner>);

pub struct Inner {
    pub names: HashSet<String>,
    pub paths: Vec<String>,
    /// The crates `type_uses` reports on.
    pub type_use_crates: HashSet<String>,
    /// `(path, role)`, longest path first.
    roles: Vec<(String, String)>,
    /// The repository root (`run.root`), when the run names one.
    pub root: Option<String>,
}

impl std::ops::Deref for Config {
    type Target = Inner;
    fn deref(&self) -> &Inner {
        &self.0
    }
}

impl Config {
    pub fn load(sess: &rustc_session::Session) -> Self {
        let raw: Raw = dylint_linting::config_or_default("signex_arch");
        let mut names = HashSet::new();
        if let Some(file) = &raw.io_call_sites.catalogue {
            let path = match &raw.run.root {
                Some(root) if Path::new(file).is_relative() => Path::new(root).join(file),
                _ => PathBuf::from(file),
            };
            // Loaded through the source map, so it lands in the dep-info and
            // cargo re-runs the lint when the list changes.
            let source = sess.source_map().load_file(&path).unwrap_or_else(|e| {
                panic!(
                    "signex_arch: cannot read the catalogue {}: {e}",
                    path.display()
                )
            });
            let text = source
                .src
                .as_deref()
                .map(String::as_str)
                .unwrap_or_default();
            names.extend(
                text.lines()
                    .map(str::trim)
                    .filter(|l| !l.is_empty() && !l.starts_with('#'))
                    .map(str::to_owned),
            );
        }
        let roles = roles_from(raw.roles).unwrap_or_else(|e| panic!("signex_arch: {e}"));
        Config(Arc::new(Inner {
            names,
            paths: raw.io_call_sites.paths,
            type_use_crates: raw.type_uses.crates.into_iter().collect(),
            roles,
            root: raw.run.root,
        }))
    }
}

impl Inner {
    /// The role of a crate or module path: the longest matching pattern.
    pub fn role_of(&self, path: &str) -> Option<&str> {
        self.roles
            .iter()
            .find(|(p, _)| matches(p, path))
            .map(|(_, r)| r.as_str())
    }
}

/// `(path, role)` pairs, longest path first. Every entry is an exact crate
/// name or module path: a role is declared, never inferred from a name, so
/// a pattern (`*`) is refused.
fn roles_from(raw: BTreeMap<String, Vec<String>>) -> Result<Vec<(String, String)>, String> {
    let mut roles = Vec::new();
    for (role, paths) in raw {
        for path in paths {
            if path.contains('*') {
                return Err(format!(
                    "role `{role}` lists `{path}`: name each crate or module, patterns are not allowed"
                ));
            }
            roles.push((path, role.clone()));
        }
    }
    roles.sort_by(|a, b| b.0.len().cmp(&a.0.len()));
    Ok(roles)
}

/// A module path is in a declared path: the path itself or a module under it.
fn matches(declared: &str, path: &str) -> bool {
    path == declared
        || path
            .strip_prefix(declared)
            .is_some_and(|r| r.starts_with("::"))
}

#[cfg(test)]
mod tests {
    use super::{matches, roles_from};

    #[test]
    fn module_paths_match_at_segment_boundaries() {
        assert!(matches("signex_app::app::view", "signex_app::app::view"));
        assert!(matches(
            "signex_app::app::view",
            "signex_app::app::view::panels"
        ));
        assert!(!matches(
            "signex_app::app::view",
            "signex_app::app::viewport"
        ));
        assert!(matches("signex_io_fs", "signex_io_fs::store"));
        assert!(!matches("signex_io_fs", "signex_io_fs_extra"));
    }

    #[test]
    fn a_pattern_entry_is_refused() {
        let raw = [("adapter".to_owned(), vec!["signex_io_*".to_owned()])].into();
        let err = roles_from(raw).unwrap_err();
        assert!(err.contains("signex_io_*"), "{err}");
        let ok = [("adapter".to_owned(), vec!["signex_io_fs".to_owned()])].into();
        assert_eq!(
            roles_from(ok).unwrap(),
            vec![("signex_io_fs".to_owned(), "adapter".to_owned())]
        );
    }
}
