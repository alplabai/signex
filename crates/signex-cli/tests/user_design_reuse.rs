//! End to end: a headless run reads none of the person's design-reuse
//! folder. Its `library` scope is the `library` folder of the run's own
//! throwaway config root, so a snippet the person keeps in their user
//! library is neither listed nor placed, and its file is named nowhere
//! (`docs/CLI.md`, "Only this run's folders are shown").

use crate::support;

use std::path::{Path, PathBuf};

use serde_json::{Value, json};
use support::{fixture, jsonl, run_cli_env, temp_root};

/// The name of the snippet kept in the person's own library.
const PERSONS: &str = "Kept";

/// The name of the snippet kept in the project's folder.
const PROJECTS: &str = "Local";

/// `sheet` copied as the snippet `name` under the design-reuse `root`.
fn keep_snippet(root: &Path, name: &str, sheet: &Path) -> PathBuf {
    let folder = root.join("snippets");
    std::fs::create_dir_all(&folder).expect("a snippets folder");
    let file = folder.join(format!("{name}.snxsch"));
    std::fs::copy(sheet, &file).expect("the snippet");
    file
}

/// The names `list_snippets` answered.
fn listed_names(line: &Value) -> Vec<String> {
    line["data"]["snippets"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|entry| entry["name"].as_str().map(str::to_string))
        .collect()
}

/// The person's library holds a snippet, in both folders the person's config
/// can be read from (the stand-in user config root and the OS config
/// folder). The run lists the project's snippet but not the person's, does
/// not place the person's, and tells neither its file nor its folder.
#[test]
fn a_headless_run_reads_no_snippet_of_the_persons_library() {
    let (_guard, root) = temp_root();
    let fx = fixture(&root);
    keep_snippet(&fx.dir, PROJECTS, &fx.sheet);

    let (_home, home) = temp_root();
    let user_config = home.join("user-config");
    let config_home = home.join(".config");
    let mut kept = Vec::new();
    for config in [user_config.clone(), config_home.join("signex")] {
        let library = config.join("library");
        kept.push((library.clone(), keep_snippet(&library, PERSONS, &fx.sheet)));
    }
    let env = [
        ("HOME", home.as_path()),
        ("XDG_CONFIG_HOME", config_home.as_path()),
        (
            signex_app::config_root::TEST_USER_CONFIG_ROOT_ENV,
            user_config.as_path(),
        ),
    ];
    let commands = [
        json!({"id": "open_document", "args": {"path": "main.snxsch"}}),
        json!({"id": "list_snippets", "args": {}}),
        json!({"id": "place_snippet", "args": {
            "name": PERSONS, "scope": "library", "at": [50.8, 50.8],
            "document": "main.snxsch"}}),
    ];
    let project = fx.project.to_str().unwrap();

    let out = run_cli_env(&["run", project, "--keep-going"], jsonl(&commands), &env);

    let shown = format!("{}\n{}", out.stdout, out.stderr);
    assert_eq!(out.lines.len(), commands.len(), "{shown}");
    let list = &out.lines[1];
    assert_eq!(list["status"], "answered", "{list}");
    let names = listed_names(list);
    assert!(names.iter().any(|name| name == PROJECTS), "{list}");
    assert!(!names.iter().any(|name| name == PERSONS), "{list}");
    let place = &out.lines[2];
    assert_ne!(place["status"], "ran", "{place}");
    assert_ne!(place["status"], "answered", "{place}");
    for (folder, file) in &kept {
        let folder = folder.display().to_string();
        let file = file.display().to_string();
        assert!(!shown.contains(&folder), "{shown}");
        assert!(!shown.contains(&file), "{shown}");
    }
}
