//! #4205, end to end through the real `signex-cli` binary: a notebook PDF
//! export reads the person's own record of the project's cell results once,
//! read-only, and writes neither that record nor the results file, with
//! and without `run-cells`. A record that cannot be read is named in the
//! answer.

use crate::support;

use std::path::{Path, PathBuf};

use serde_json::Value;
use signex_io::ContentHash;
use support::{Fixture, fixture, run_cli_env, snapshot, temp_root};

const NOTEBOOK: &str = "#import \"@signex/notebook:0.1.0\": *\n\
    = Ripple\n\
    #python(label: \"ripple\")[```python\nprint(1)\n```]\n";
const RESULTS: &[u8] = br#"{"format":"notebook-cells/1","cells":{}}"#;

fn sha256(bytes: &[u8]) -> String {
    let digest = ContentHash::of(bytes).to_raw();
    digest.iter().map(|byte| format!("{byte:02x}")).collect()
}

/// The fixture project with a notebook of one cell and a results file.
fn project_with_results(root: &Path) -> Fixture {
    let fx = fixture(root);
    for folder in ["notebook", ".signex"] {
        std::fs::create_dir_all(fx.dir.join(folder)).expect("a folder");
    }
    std::fs::write(fx.dir.join("notebook/design.snxnbk"), NOTEBOOK).expect("the notebook");
    std::fs::write(fx.dir.join(".signex/notebook-cells.json"), RESULTS).expect("the results");
    fx
}

/// Where the person's record of the project in `dir` is, under `data`.
fn record_file(data: &Path, dir: &Path) -> PathBuf {
    let real = std::fs::canonicalize(dir).expect("the real path");
    let folder = data.join("cell-results");
    std::fs::create_dir_all(&folder).expect("the kind's folder");
    folder.join(format!(
        "{}.json",
        sha256(real.to_string_lossy().as_bytes())
    ))
}

/// Export the notebook with `allow` beside the export itself; the answer.
fn export(fx: &Fixture, data: &Path, allow: &str) -> Value {
    let project = fx.project.to_str().expect("a path");
    let args = [
        "notebook",
        "export-pdf",
        "--project",
        project,
        "--overwrite",
        "--allow",
        allow,
    ];
    let user = signex_app::config_root::TEST_USER_CONFIG_ROOT_ENV;
    let out = run_cli_env(&args, "", &[(user, data)]);
    assert_eq!(out.code, Some(0), "{}\n{}", out.stdout, out.stderr);
    out.lines[0]["data"].clone()
}

#[test]
fn an_export_reads_the_persons_record_and_writes_neither_file() {
    let (_guard, root) = temp_root();
    let data = tempfile::tempdir().expect("the person's data folder");
    let fx = project_with_results(&root);
    let record = record_file(data.path(), &fx.dir);
    let kept = format!(r#"{{"cache":"{}","helpers":"h"}}"#, sha256(RESULTS));
    std::fs::write(&record, kept).expect("the record");
    let before = snapshot(data.path());

    for allow in ["export", "export,run-cells"] {
        let answer = export(&fx, data.path(), allow);
        assert_eq!(answer.get("cell_results_unread"), None, "{answer}");
        assert_eq!(answer.get("cell_results_saved"), None, "no cell ran");
    }

    assert_eq!(snapshot(data.path()), before, "the person's data folder");
    let results = std::fs::read(fx.dir.join(".signex/notebook-cells.json"));
    assert_eq!(results.expect("the results file"), RESULTS);
}

#[test]
fn an_export_names_a_record_it_could_not_read_and_still_makes_the_pdf() {
    let (_guard, root) = temp_root();
    let data = tempfile::tempdir().expect("the person's data folder");
    let fx = project_with_results(&root);
    let record = record_file(data.path(), &fx.dir);

    std::fs::write(&record, "{\"cache\":").expect("a cut record");
    let damaged = export(&fx, data.path(), "export");
    let why = damaged["cell_results_unread"].as_str().expect("said");
    assert!(why.starts_with("it is damaged ("), "{why}");
    assert!(Path::new(damaged["path"].as_str().expect("a path")).exists());

    std::fs::remove_file(&record).expect("removed");
    std::fs::create_dir(&record).expect("a folder in its place");
    let unreadable = export(&fx, data.path(), "export");
    assert!(unreadable["cell_results_unread"].is_string());
}
