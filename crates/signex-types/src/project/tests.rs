use super::*;

/// `.snxprj` files written before the `libraries` field landed
/// must round-trip cleanly with an empty list. Backwards-compat
/// is the load-bearing constraint here — we cannot break
/// existing project files.
#[test]
fn project_data_loads_without_libraries_field() {
    let json = r#"{
            "name": "test",
            "dir": "/tmp/test",
            "schematic_root": null,
            "pcb_file": null
        }"#;
    let parsed: ProjectData = serde_json::from_str(json).expect("parse");
    assert_eq!(parsed.name, "test");
    assert!(parsed.libraries.is_empty());
}

// ── Persistence robustness (issue #104) ──────────────────────────

/// True if `dir` contains a leftover atomic-write temp sibling
/// (`*.tmp`). `atomic_write` picks a unique per-writer name (#416),
/// so tests must scan for any match instead of a fixed name.
fn has_stray_tmp(dir: &Path) -> bool {
    std::fs::read_dir(dir)
        .unwrap()
        .filter_map(Result::ok)
        .any(|entry| entry.path().extension().is_some_and(|ext| ext == "tmp"))
}

/// Net classes (#1042) and project rules (#1085) are sibling top-level
/// keys: a file carrying both, plus a key from a newer build, must keep
/// all three through a load and save.
#[test]
fn net_classes_rules_and_unknown_keys_all_round_trip() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("Both.snxprj");
    let data: ProjectData = serde_json::from_str(
        r##"{"name":"Both","dir":"","schematic_root":null,"pcb_file":null,
                "net_classes":[{"name":"Power","nets":["GND"]}],
                "rules":{"schema":1,"erc":{"severity":{"pin_type_conflict":"error"}}},
                "future_key":{"a":1}}"##,
    )
    .unwrap();
    assert_eq!(data.net_classes.len(), 1);
    assert!(data.rules.is_some());
    write_project(&path, &data).unwrap();
    let back = parse_project(&path).unwrap();
    assert_eq!(back.net_classes, data.net_classes);
    assert!(back.rules.is_some());
    let raw: Value = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
    assert!(raw.get("net_classes").is_some());
    assert!(raw.get("rules").is_some());
    assert_eq!(raw["future_key"]["a"], 1);
}

#[test]
fn write_project_round_trips_atomically_leaving_no_tmp() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("Proj.snxprj");
    let data: ProjectData = serde_json::from_str(
        r#"{"name":"Proj","dir":"","schematic_root":"Proj.snxsch","pcb_file":null}"#,
    )
    .unwrap();
    write_project(&path, &data).unwrap();
    // The atomic writer must not leave its temp file behind.
    assert!(!has_stray_tmp(dir.path()));
    let back = parse_project(&path).unwrap();
    assert_eq!(back.schematic_root.as_deref(), Some("Proj.snxsch"));
}

#[test]
fn parse_project_errors_on_corrupt_json_instead_of_degrading() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("Bad.snxprj");
    // Starts with '{' (meant to be JSON) but is truncated — must NOT
    // silently fall back to the directory probe (which would drop
    // libraries/variants and let the next save overwrite the file).
    std::fs::write(&path, b"{ \"name\": \"Bad\", \"libraries\": [ ").unwrap();
    let err = parse_project(&path).unwrap_err();
    assert!(matches!(err, ProjectError::Corrupt { .. }), "got {err:?}");
}

#[test]
fn parse_project_probes_directory_for_non_json_marker() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("Legacy.snxprj");
    // Empty (non-JSON) legacy marker → directory-driven probe still
    // recovers the schematic from disk layout.
    std::fs::write(&path, b"").unwrap();
    std::fs::write(dir.path().join("Legacy.snxsch"), b"sch").unwrap();
    let data = parse_project(&path).unwrap();
    assert_eq!(data.schematic_root.as_deref(), Some("Legacy.snxsch"));
}

#[test]
fn parse_project_errors_on_conflict_marker_text() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("Merge.snxprj");
    std::fs::write(
        &path,
        "<<<<<<< HEAD
{ \"name\": \"A\" }
=======
{}
>>>>>>> x
",
    )
    .unwrap();
    assert!(matches!(
        parse_project(&path),
        Err(ProjectError::Corrupt { .. })
    ));
}

#[test]
fn parse_project_reads_bom_prefixed_json() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("Bom.snxprj");
    std::fs::write(
        &path,
        "\u{feff}{ \"name\": \"Bom\", \"dir\": \"\", \"schematic_root\": \"X.snxsch\", \"pcb_file\": null }",
    )
    .unwrap();
    let data = parse_project(&path).unwrap();
    assert_eq!(data.schematic_root.as_deref(), Some("X.snxsch"));
}

#[test]
fn parse_project_errors_on_non_utf8() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("Bin.snxprj");
    std::fs::write(&path, [0xffu8, 0xfe, b'{']).unwrap();
    let err = parse_project(&path).unwrap_err();
    assert!(matches!(err, ProjectError::Corrupt { .. }), "got {err:?}");
}

#[test]
fn library_entry_round_trips_through_serde() {
    let entry = LibraryEntry {
        path: PathBuf::from("MyLib.snxlib"),
        kind: LibraryEntryKind::ProjectLocal,
        library_id: Some(Uuid::nil()),
        unknown: Default::default(),
    };
    let json = serde_json::to_string(&entry).expect("serialize");
    let back: LibraryEntry = serde_json::from_str(&json).expect("deserialize");
    assert_eq!(entry, back);
}

#[test]
fn library_entry_loads_without_library_id_field() {
    // Older snapshots may omit `library_id` when the library has
    // never been mounted. `#[serde(default)]` on the field must
    // keep that path working.
    let json = r#"{
            "path": "lib/Power.snxlib",
            "kind": "shared"
        }"#;
    let parsed: LibraryEntry = serde_json::from_str(json).expect("parse");
    assert_eq!(parsed.path, PathBuf::from("lib/Power.snxlib"));
    assert_eq!(parsed.kind, LibraryEntryKind::Shared);
    assert!(parsed.library_id.is_none());
}

#[test]
fn resolve_library_path_joins_project_local() {
    let project = ProjectData {
        document_id: None,
        description: None,
        name: "p".into(),
        dir: "/projects/foo".into(),
        schematic_root: None,
        pcb_file: None,
        sheets: vec![],
        variant_definitions: vec![],
        active_variant: None,
        variant_settings: Default::default(),
        libraries: vec![],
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
        extensions: Default::default(),
        lib_symbols: Default::default(),
        requirements: Default::default(),
        parameters: Default::default(),
        unknown: Default::default(),
    };
    let local = LibraryEntry {
        path: PathBuf::from("foo-lib.snxlib"),
        kind: LibraryEntryKind::ProjectLocal,
        library_id: None,
        unknown: Default::default(),
    };
    assert_eq!(
        project.resolve_library_path(&local),
        PathBuf::from("/projects/foo").join("foo-lib.snxlib")
    );
}

#[test]
fn resolve_library_path_keeps_absolute_for_shared() {
    let project = ProjectData {
        document_id: None,
        description: None,
        name: "p".into(),
        dir: "/projects/foo".into(),
        schematic_root: None,
        pcb_file: None,
        sheets: vec![],
        variant_definitions: vec![],
        active_variant: None,
        variant_settings: Default::default(),
        libraries: vec![],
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
        extensions: Default::default(),
        lib_symbols: Default::default(),
        requirements: Default::default(),
        parameters: Default::default(),
        unknown: Default::default(),
    };
    let shared = LibraryEntry {
        path: PathBuf::from("/var/signex/Power.snxlib"),
        kind: LibraryEntryKind::Shared,
        library_id: None,
        unknown: Default::default(),
    };
    assert_eq!(
        project.resolve_library_path(&shared),
        PathBuf::from("/var/signex/Power.snxlib")
    );
}
