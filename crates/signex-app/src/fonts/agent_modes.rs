//! The agent permission mode per project (#2274): the `prefs.json` key
//! `agent_permission_modes`, an object from a project file's path to a mode
//! name. A person's trust choice, so it lives in their preferences and never
//! in the project's files (which may be shared through git). The projects
//! whose person granted agents `network-read` (#3686) sit beside them.

use std::collections::{BTreeMap, BTreeSet};

use signex_commands::permission::AgentPermissionMode;

use super::*;

/// The `prefs.json` key of the modes.
pub const AGENT_MODES_PREF_KEY: &str = "agent_permission_modes";

/// The saved mode of each project. An entry that names no mode is left out,
/// so that project asks as Manual does.
pub fn read_agent_modes_from(
    json: Option<&serde_json::Value>,
) -> BTreeMap<PathBuf, AgentPermissionMode> {
    let Some(object) = json.and_then(|json| json[AGENT_MODES_PREF_KEY].as_object()) else {
        return BTreeMap::new();
    };
    object
        .iter()
        .filter_map(|(path, mode)| {
            let mode = AgentPermissionMode::from_name(mode.as_str()?)?;
            Some((PathBuf::from(path), mode))
        })
        .collect()
}

/// The `prefs.json` key of the projects whose person granted agents
/// `network-read` (#3686): a list of project file paths.
pub const AGENT_NETWORK_READ_PREF_KEY: &str = "agent_network_read";

/// The projects the person granted agents `network-read`. An entry that is
/// not a path is left out, so a missing or broken key grants nothing.
pub fn read_agent_network_read_from(json: Option<&serde_json::Value>) -> BTreeSet<PathBuf> {
    let Some(list) = json.and_then(|json| json[AGENT_NETWORK_READ_PREF_KEY].as_array()) else {
        return BTreeSet::new();
    };
    list.iter()
        .filter_map(|path| path.as_str().map(PathBuf::from))
        .collect()
}

/// Write the mode of `project` into the user's `prefs.json`. Crate-only: an
/// extension must not change a project's agent mode (#4039).
pub(crate) fn write_agent_mode_pref(project: &Path, mode: AgentPermissionMode) {
    write_agent_mode_pref_at(&prefs_path(), project, mode);
}

/// [`write_agent_mode_pref`] into the prefs file at `path`: merged into what
/// is on disk, so every other project's entry and every other key stays.
fn write_agent_mode_pref_at(path: &Path, project: &Path, mode: AgentPermissionMode) {
    update_prefs_json(path, AGENT_MODES_PREF_KEY, |prefs| {
        let entry = prefs
            .entry(AGENT_MODES_PREF_KEY.to_string())
            .or_insert_with(|| serde_json::json!({}));
        if !entry.is_object() {
            *entry = serde_json::json!({});
        }
        if let Some(modes) = entry.as_object_mut() {
            modes.insert(
                project.to_string_lossy().into_owned(),
                serde_json::json!(mode.name()),
            );
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What is written is what the next launch reads; another project's mode
    /// and the other keys of the file stay.
    #[test]
    fn a_projects_mode_survives_a_write_and_a_read() {
        let dir = tempfile::tempdir().expect("a temp dir");
        let path = dir.path().join("prefs.json");
        std::fs::write(&path, r#"{ "ui_font": "Inter" }"#).expect("seeded");
        let (a, b) = (
            PathBuf::from("/w/a/A.snxprj"),
            PathBuf::from("/w/b/B.snxprj"),
        );
        write_agent_mode_pref_at(&path, &a, AgentPermissionMode::AutoEdit);
        write_agent_mode_pref_at(&path, &b, AgentPermissionMode::Plan);
        write_agent_mode_pref_at(&path, &a, AgentPermissionMode::FullAuto);
        let json = read_prefs_json(&path);
        let modes = read_agent_modes_from(json.as_ref());
        assert_eq!(modes.get(&a), Some(&AgentPermissionMode::FullAuto));
        assert_eq!(modes.get(&b), Some(&AgentPermissionMode::Plan));
        assert_eq!(json.expect("a file")["ui_font"], "Inter");
    }

    /// A missing key reads as no saved mode, and a value that names no mode
    /// is dropped, not read as a looser one.
    #[test]
    fn a_missing_or_unknown_mode_is_not_read() {
        assert!(read_agent_modes_from(None).is_empty());
        let json = serde_json::json!({
            AGENT_MODES_PREF_KEY: { "/w/A.snxprj": "yolo", "/w/B.snxprj": 3 }
        });
        assert!(read_agent_modes_from(Some(&json)).is_empty());
    }

    /// #3686: the person's `network-read` grant is off unless the key lists
    /// the project; an entry that is no path grants nothing.
    #[test]
    fn the_network_read_grant_lists_projects_and_is_off_by_default() {
        assert!(read_agent_network_read_from(None).is_empty());
        let json = serde_json::json!({
            AGENT_NETWORK_READ_PREF_KEY: ["/w/A.snxprj", 3, null]
        });
        let granted = read_agent_network_read_from(Some(&json));
        assert_eq!(granted, BTreeSet::from([PathBuf::from("/w/A.snxprj")]));
        let broken = serde_json::json!({ AGENT_NETWORK_READ_PREF_KEY: "/w/A.snxprj" });
        assert!(read_agent_network_read_from(Some(&broken)).is_empty());
    }
}
