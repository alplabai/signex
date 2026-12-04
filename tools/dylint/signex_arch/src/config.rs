//! The `[signex_arch]` table of `dylint.toml`: data only, read once per crate.

use std::collections::{BTreeMap, HashSet};
use std::path::Path;
use std::sync::Arc;

use serde::Deserialize;

#[derive(Deserialize, Default)]
#[serde(deny_unknown_fields)]
struct Raw {
    /// `role -> [crate or module path]`; a trailing `*` matches a prefix.
    #[serde(default)]
    roles: BTreeMap<String, Vec<String>>,
    #[serde(default)]
    io_call_sites: RawIoCallSites,
}

#[derive(Deserialize, Default)]
#[serde(deny_unknown_fields)]
struct RawIoCallSites {
    /// A file of callee names, one per line (`#` comments), relative to the
    /// directory cargo runs in (the workspace root).
    catalogue: Option<String>,
    /// Callee path prefixes (`std::fs::`), matched on the definition path.
    #[serde(default)]
    paths: Vec<String>,
}

#[derive(Clone)]
pub struct Config(Arc<Inner>);

pub struct Inner {
    pub names: HashSet<String>,
    pub paths: Vec<String>,
    /// `(pattern, role)`, longest pattern first.
    roles: Vec<(String, String)>,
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
            // Loaded through the source map, so it lands in the dep-info and
            // cargo re-runs the lint when the list changes.
            let source = sess
                .source_map()
                .load_file(Path::new(file))
                .unwrap_or_else(|e| panic!("signex_arch: cannot read the catalogue {file}: {e}"));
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
        let mut roles: Vec<(String, String)> = raw
            .roles
            .into_iter()
            .flat_map(|(role, pats)| pats.into_iter().map(move |p| (p, role.clone())))
            .collect();
        roles.sort_by(|a, b| b.0.len().cmp(&a.0.len()));
        Config(Arc::new(Inner {
            names,
            paths: raw.io_call_sites.paths,
            roles,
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

fn matches(pattern: &str, path: &str) -> bool {
    match pattern.strip_suffix('*') {
        Some(prefix) => path.starts_with(prefix),
        None => {
            path == pattern
                || path
                    .strip_prefix(pattern)
                    .is_some_and(|r| r.starts_with("::"))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::matches;

    #[test]
    fn module_patterns_match_at_segment_boundaries() {
        assert!(matches("signex_app::app::view", "signex_app::app::view"));
        assert!(matches(
            "signex_app::app::view",
            "signex_app::app::view::panels"
        ));
        assert!(!matches(
            "signex_app::app::view",
            "signex_app::app::viewport"
        ));
        assert!(matches("signex_io_*", "signex_io_native::fs"));
        assert!(!matches("signex_io_*", "signex_app"));
    }
}
