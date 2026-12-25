//! #668 — sheet rename and Save As must re-key every path-keyed map.
//!
//! A schematic is keyed by its on-disk path in `engines`, `dirty_paths`,
//! the tab and the engine's own save target. Re-keying only some of those
//! leaves the quit guard / tab-close check looking at a path no engine
//! backs, so unsaved edits are dropped or Save All fails. Save As onto a
//! path another tab hosts must also refuse instead of replacing that
//! tab's engine.

use signex_app::app::{
    FileMsg, LoadedProject, Message, RenameDialogState, RenameMsg, Signex, TabInfo, TabKind,
};
use signex_types::project::{ProjectData, SheetEntry};
use signex_types::schematic::SchematicSheet;
use std::collections::HashMap;
use std::path::Path;
use tempfile::TempDir;

fn empty_sheet() -> SchematicSheet {
    SchematicSheet {
        uuid: uuid::Uuid::now_v7(),
        paper_size: "A4".to_string(),
        ..Default::default()
    }
}

/// Open a schematic tab + engine at `path`, optionally flagged dirty.
/// Returns the sheet uuid so a test can tell engines apart.
fn open_sheet(app: &mut Signex, path: &Path, dirty: bool) -> uuid::Uuid {
    let sheet = empty_sheet();
    let uuid = sheet.uuid;
    let mut engine = signex_engine::Engine::new(sheet).expect("engine");
    engine.set_path(Some(path.to_path_buf()));
    app.document_state
        .engines
        .insert(path.to_path_buf(), engine);
    app.document_state.tabs.push(TabInfo {
        title: path.file_stem().unwrap().to_string_lossy().into_owned(),
        path: path.to_path_buf(),
        project_id: None,
        kind: TabKind::Schematic,
    });
    if dirty {
        app.document_state.mark_document_dirty(path);
    }
    uuid
}

fn activate(app: &mut Signex, tab: usize) {
    app.document_state.active_tab = tab;
    app.document_state.active_path = Some(app.document_state.tabs[tab].path.clone());
}

#[test]
fn renaming_a_dirty_sheet_moves_its_dirty_marker_and_dirties_the_project() {
    let tmp = TempDir::new().expect("tempdir");
    let dir = tmp.path();
    let prj_path = dir.join("Proj.snxprj");
    let old = dir.join("Power.snxsch");
    let new = dir.join("PSU.snxsch");
    std::fs::write(&old, b"x").expect("write sheet");

    let (mut app, _task) = Signex::new();
    let id = app.document_state.mint_project_id();
    app.document_state.projects.push(LoadedProject {
        id,
        path: prj_path.clone(),
        data: ProjectData {
            document_id: None,
            description: None,
            name: "Proj".to_string(),
            dir: dir.to_string_lossy().into_owned(),
            schematic_root: Some("Power.snxsch".to_string()),
            pcb_file: None,
            sheets: vec![SheetEntry {
                name: "Power".to_string(),
                filename: "Power.snxsch".to_string(),
                symbols_count: 0,
                wires_count: 0,
                labels_count: 0,
                unknown: Default::default(),
            }],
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
            extensions: Default::default(),
            lib_symbols: Default::default(),
            requirements: Default::default(),
            parameters: Default::default(),
            unknown: Default::default(),
        },
        pending_libraries: HashMap::new(),
        case_fold: Default::default(),
        case_probed: false,
        case_decided: false,
    });
    app.document_state.active_project = Some(id);
    open_sheet(&mut app, &old, true);
    activate(&mut app, 0);

    app.ui_state.rename_dialog = Some(Box::new(RenameDialogState {
        project_id: None,
        target_path: old.clone(),
        tree_path: vec![0],
        buffer: "PSU.snxsch".to_string(),
        error: None,
        is_project_rename: false,
        placing_symbols: Vec::new(),
        name_clash: None,
        placing_known: true,
    }));
    crate::settle_support::settle(&mut app, Message::Rename(RenameMsg::Submit));

    let dirty = &app.document_state;
    assert!(
        dirty.is_document_dirty(&new),
        "dirty marker must follow the rename"
    );
    assert!(
        !dirty.is_document_dirty(&old),
        "stale dirty marker must be gone"
    );
    assert!(
        dirty.is_document_dirty(&prj_path),
        "the edited .snxprj must be marked dirty so the rename is saved"
    );
    let engine = app
        .document_state
        .engines
        .get(&new)
        .expect("engine re-keyed");
    assert_eq!(
        engine.path(),
        Some(new.as_path()),
        "engine save target must follow the rename"
    );
}

#[test]
fn renaming_a_non_sheet_file_does_not_dirty_the_project() {
    let tmp = TempDir::new().expect("tempdir");
    let dir = tmp.path();
    let prj_path = dir.join("Proj.snxprj");
    let old = dir.join("R0603.snxfpt");
    std::fs::write(&old, b"x").expect("write footprint");

    let (mut app, _task) = Signex::new();
    let id = app.document_state.mint_project_id();
    app.document_state.projects.push(LoadedProject {
        id,
        path: prj_path.clone(),
        data: ProjectData {
            document_id: None,
            description: None,
            name: "Proj".to_string(),
            dir: dir.to_string_lossy().into_owned(),
            schematic_root: Some("Power.snxsch".to_string()),
            pcb_file: None,
            sheets: vec![SheetEntry {
                name: "Power".to_string(),
                filename: "Power.snxsch".to_string(),
                symbols_count: 0,
                wires_count: 0,
                labels_count: 0,
                unknown: Default::default(),
            }],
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
            extensions: Default::default(),
            lib_symbols: Default::default(),
            requirements: Default::default(),
            parameters: Default::default(),
            unknown: Default::default(),
        },
        pending_libraries: HashMap::new(),
        case_fold: Default::default(),
        case_probed: false,
        case_decided: false,
    });
    app.document_state.active_project = Some(id);

    app.ui_state.rename_dialog = Some(Box::new(RenameDialogState {
        project_id: None,
        target_path: old.clone(),
        tree_path: vec![0],
        buffer: "R0402.snxfpt".to_string(),
        error: None,
        is_project_rename: false,
        placing_symbols: Vec::new(),
        name_clash: None,
        placing_known: true,
    }));
    crate::settle_support::settle(&mut app, Message::Rename(RenameMsg::Submit));

    assert!(
        dir.join("R0402.snxfpt").exists(),
        "the rename itself must have happened"
    );
    assert!(
        !app.document_state.is_document_dirty(&prj_path),
        "renaming a file the project does not list must not dirty the .snxprj"
    );
}

#[test]
fn save_as_onto_another_open_sheet_is_refused() {
    let tmp = TempDir::new().expect("tempdir");
    let a = tmp.path().join("A.snxsch");
    let b = tmp.path().join("B.snxsch");

    let (mut app, _task) = Signex::new();
    let a_uuid = open_sheet(&mut app, &a, false);
    let b_uuid = open_sheet(&mut app, &b, true);
    activate(&mut app, 0);

    let _ = app.update(Message::File(FileMsg::SaveAs {
        from_path: a.clone(),
        to_path: b.clone(),
    }));

    let engines = &app.document_state.engines;
    assert_eq!(engines.get(&a).expect("A kept").document().uuid, a_uuid);
    assert_eq!(
        engines.get(&b).expect("B kept").document().uuid,
        b_uuid,
        "B's engine (with its unsaved edits) must not be replaced"
    );
    assert!(app.document_state.is_document_dirty(&b));
    assert!(!b.exists(), "nothing may be written over B");
}

#[test]
fn save_as_drops_the_old_path_from_dirty_paths() {
    let tmp = TempDir::new().expect("tempdir");
    let a = tmp.path().join("A.snxsch");
    let c = tmp.path().join("C.snxsch");

    let (mut app, _task) = Signex::new();
    open_sheet(&mut app, &a, true);
    activate(&mut app, 0);

    signex_app::test_adapter::saves_to_disk(&mut app);
    let write = app.update(Message::File(FileMsg::SaveAs {
        from_path: a.clone(),
        to_path: c.clone(),
    }));
    // The write runs off the UI thread; deliver its completion to `update`.
    if let Some(mut stream) = iced_runtime::task::into_stream(write) {
        let runtime = tokio::runtime::Runtime::new().unwrap();
        let done = runtime.block_on(async {
            let mut out = Vec::new();
            while let Some(action) = futures::StreamExt::next(&mut stream).await {
                if let iced_runtime::Action::Output(message) = action {
                    out.push(message);
                }
            }
            out
        });
        for message in done {
            let _ = app.update(message);
        }
    }

    assert!(c.exists(), "Save As must write the new file");
    assert!(app.document_state.engines.contains_key(&c));
    assert!(
        !app.document_state.is_document_dirty(&a),
        "old path has no engine; leaving it dirty makes Save All fail on quit: {:?}",
        app.document_state.dirty_document_paths()
    );
}
