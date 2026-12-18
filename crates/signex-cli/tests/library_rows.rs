//! The library row writes of #2944 end to end: they hold `library-write`
//! only when named, they fail closed on a library they cannot confine, and
//! what they write is the library file the check named.

use crate::support;

use std::path::Path;

use serde_json::{Value, json};
use signex_library::adapters::local_git::{LibraryInitOptions, LocalGitAdapter};
use signex_library::library_file::{FORMAT_TOKEN, LibrarySection, SnxlibManifest};
use signex_library::manifest::{LibraryMode, UsersConfig, WorkflowConfig};
use signex_library::{
    ComponentClass, ComponentRow, DatasheetRef, InternalPn, LibraryAdapter, LifecycleState,
    ManufacturerPart, ParamMap, PlmReserved, PrimitiveRef,
};
use support::{fixture, jsonl, list_libraries, run_cli, snapshot, temp_root};

/// A library file at `path` holding the row `R-1` in table `R`.
fn library_at(path: &Path) {
    let manifest = SnxlibManifest {
        format: FORMAT_TOKEN.into(),
        library_id: uuid::Uuid::now_v7(),
        library: LibrarySection {
            name: "parts".into(),
            description: None,
            ..Default::default()
        },
        mode: LibraryMode::default(),
        workflow: WorkflowConfig::default(),
        users: UsersConfig::default(),
        classes: Vec::new(),
    };
    let options = LibraryInitOptions {
        enable_git: false,
        use_lfs: false,
    };
    let adapter = LocalGitAdapter::init(path, manifest, options).expect("init library");
    let now = chrono::Utc::now();
    let row = ComponentRow {
        row_id: uuid::Uuid::now_v7(),
        internal_pn: InternalPn::new("R-1"),
        class: ComponentClass::generic(),
        datasheet: DatasheetRef::default(),
        datasheet_label: String::new(),
        description: String::new(),
        more_datasheets: Vec::new(),
        state: LifecycleState::Draft,
        symbol_ref: PrimitiveRef::new(adapter.library_id(), uuid::Uuid::now_v7()),
        alternate_symbols: Vec::new(),
        footprint_ref: None,
        alternate_footprints: Vec::new(),
        sim_ref: None,
        pin_map_overrides: Vec::new(),
        primary_mpn: ManufacturerPart::draft("Acme", "RC0603"),
        alternates: Vec::new(),
        supply: Vec::new(),
        parameters: ParamMap::new(),
        plm: PlmReserved::default(),
        version: "0.0.1".into(),
        released: false,
        symbol_version: "0.0.1".into(),
        footprint_version: String::new(),
        sim_version: String::new(),
        created: now,
        updated: now,
        content_hash: [0u8; 32],
        server_revision: None,
    };
    adapter.insert_row("R", row, "seed").expect("insert row");
}

fn set_state(library: Option<&Path>) -> String {
    let mut args = json!({"part": "R-1", "state": "released"});
    if let Some(library) = library {
        args["library"] = Value::String(library.display().to_string());
    }
    jsonl(&[json!({"id": "library_set_state", "args": args})])
}

#[test]
fn a_library_write_that_names_no_library_is_refused_and_writes_nothing() {
    let (_guard, root) = temp_root();
    let fx = fixture(&root);
    let library = fx.dir.join("parts.snxlib");
    library_at(&library);
    list_libraries(&fx, &[library.as_path()]);
    let project = fx.project.to_str().unwrap();
    let before = snapshot(&root);
    let out = run_cli(
        &["run", project, "--allow", "library-write"],
        set_state(None),
    );
    assert_eq!(out.lines[0]["status"], "refused", "{}", out.stdout);
    assert!(
        out.lines[0]["reason"].as_str().unwrap().contains("library"),
        "{}",
        out.stdout
    );
    assert_eq!(snapshot(&root), before);
}

#[test]
fn a_library_outside_the_allowed_folders_is_refused_and_writes_nothing() {
    let (_guard, root) = temp_root();
    let fx = fixture(&root);
    let (_other_guard, other) = temp_root();
    let outside = other.join("parts.snxlib");
    library_at(&outside);
    list_libraries(&fx, &[outside.as_path()]);
    let project = fx.project.to_str().unwrap();
    let before = snapshot(&other);
    let out = run_cli(
        &["run", project, "--allow", "library-write"],
        set_state(Some(&outside)),
    );
    assert_eq!(out.lines[0]["status"], "refused", "{}", out.stdout);
    assert!(
        out.lines[0]["reason"]
            .as_str()
            .unwrap()
            .contains("outside the project"),
        "{}",
        out.stdout
    );
    assert_eq!(snapshot(&other), before);
}

/// #4048: a relative library path is read against the run's own project. A
/// project B outside the run's folders, with a library at that same relative
/// path, is out of scope: naming its sheet as `document` is refused for a
/// read and a row write alike, no refusal tells of B's library, and B's files
/// keep their bytes.
#[test]
fn another_projects_relative_library_is_neither_read_nor_written() {
    let (_guard, root) = temp_root();
    let fx = fixture(&root);
    let (_other_guard, other) = temp_root();
    let b = other.join("B");
    std::fs::create_dir_all(b.join("libs")).unwrap();
    library_at(&b.join("libs/Parts"));
    std::fs::write(
        b.join("B.snxprj"),
        json!({"name": "B", "dir": "", "schematic_root": "b.snxsch", "pcb_file": null,
            "sheets": [{"name": "b", "filename": "b.snxsch"}],
            "libraries": [{"kind": "project_local", "path": "libs/Parts"}]})
        .to_string(),
    )
    .unwrap();
    let b_sheet = b.join("b.snxsch").display().to_string();
    let before = snapshot(&other);
    let project = fx.project.to_str().unwrap();
    let out = run_cli(
        &["run", project, "--keep-going", "--allow", "library-write"],
        jsonl(&[
            json!({"id": "query_library",
                "args": {"library": "libs/Parts", "part": "R-1", "document": b_sheet}}),
            json!({"id": "library_add_row", "args": {"library": "libs/Parts", "table": "R",
                "part": "R-9", "document": b_sheet}}),
            json!({"id": "library_add_row",
                "args": {"library": "libs/Parts", "table": "R", "part": "R-9"}}),
        ]),
    );
    assert_eq!(out.lines.len(), 3, "{}", out.stdout);
    for line in &out.lines {
        assert_eq!(line["status"], "refused", "{}", out.stdout);
    }
    for line in &out.lines[..2] {
        let reason = line["reason"].as_str().unwrap_or_default();
        assert!(!reason.contains("declare"), "{reason}");
    }
    assert_eq!(snapshot(&other), before, "B's files are untouched");
}

#[test]
fn a_library_write_needs_the_library_write_capability() {
    let (_guard, root) = temp_root();
    let fx = fixture(&root);
    let library = fx.dir.join("parts.snxlib");
    library_at(&library);
    list_libraries(&fx, &[library.as_path()]);
    let project = fx.project.to_str().unwrap();
    let before = snapshot(&root);
    let out = run_cli(&["run", project], set_state(Some(&library)));
    assert_eq!(out.lines[0]["status"], "refused", "{}", out.stdout);
    assert!(
        out.lines[0]["reason"]
            .as_str()
            .unwrap()
            .contains("library-write"),
        "{}",
        out.stdout
    );
    assert_eq!(snapshot(&root), before);
}

#[test]
fn a_library_inside_the_project_is_written_and_the_row_answered() {
    let (_guard, root) = temp_root();
    let fx = fixture(&root);
    let library = fx.dir.join("parts.snxlib");
    library_at(&library);
    list_libraries(&fx, &[library.as_path()]);
    let project = fx.project.to_str().unwrap();
    let out = run_cli(
        &["run", project, "--allow", "library-write"],
        set_state(Some(&library)),
    );
    assert_eq!(out.lines[0]["status"], "answered", "{}", out.stdout);
    let row = &out.lines[0]["data"]["rows"][0];
    assert_eq!(row["internal_pn"], "R-1", "{}", out.stdout);
    assert_eq!(row["state"], "released");
    let stored = LocalGitAdapter::open(&library).expect("opens");
    let id = signex_library::RowId::from_uuid(row["id"].as_str().unwrap().parse().unwrap());
    assert_eq!(
        stored.read_row("R", id).expect("row").state,
        LifecycleState::Released
    );
}
