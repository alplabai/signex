//! #145 — renaming a project-tree file keeps its native extension and keeps
//! hierarchical sheet references pointing at it.
//!
//! Real temp project on disk: `root.snxsch` references `child.snxsch`. The
//! rename goes through the same `RenameMsg::Submit` dispatcher the dialog uses.

use signex_app::app::{LoadedProject, Message, RenameDialogState, RenameMsg, Signex};
use signex_types::project::{ProjectData, SheetEntry};
use signex_types::schematic::{ChildSheet, FillType, Point, SchematicSheet};
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use tempfile::TempDir;

fn sheet(children: &[&str]) -> SchematicSheet {
    SchematicSheet {
        uuid: uuid::Uuid::now_v7(),
        paper_size: "A4".to_string(),
        child_sheets: children
            .iter()
            .map(|f| ChildSheet {
                uuid: uuid::Uuid::now_v7(),
                name: (*f).to_string(),
                filename: (*f).to_string(),
                position: Point::new(0.0, 0.0),
                size: (10.0, 10.0),
                stroke_width: 0.0,
                fill: FillType::None,
                stroke_color: None,
                fill_color: None,
                fields_autoplaced: false,
                pins: Vec::new(),
                instances: Vec::new(),
                library_sheet: None,
                name_font: Default::default(),
                filename_font: Default::default(),
            })
            .collect(),
        ..Default::default()
    }
}

fn write_sheet(path: &Path, s: SchematicSheet) {
    let text = signex_types::format::SnxSchematic::new(s)
        .write_string()
        .expect("serialise sheet");
    fs::write(path, text).expect("write sheet");
}

pub(crate) struct Fixture {
    pub(crate) app: Signex,
    _tmp: TempDir,
    pub(crate) root: PathBuf,
    pub(crate) child: PathBuf,
    prj: PathBuf,
}

/// `root.snxsch` (references `child.snxsch`) + `child.snxsch`, both listed in
/// a loaded project at tree index 0.
pub(crate) fn fixture() -> Fixture {
    fixture_with_child("child.snxsch")
}

/// [`fixture`] with the child's file named `child_name`.
fn fixture_with_child(child_name: &str) -> Fixture {
    let tmp = TempDir::new().expect("tempdir");
    let dir = tmp.path().to_path_buf();
    let root = dir.join("root.snxsch");
    let child = dir.join(child_name);
    let prj = dir.join("proj.snxprj");
    write_sheet(&root, sheet(&[child_name]));
    write_sheet(&child, sheet(&[]));

    let entry = |f: &str| SheetEntry {
        name: f.to_string(),
        filename: f.to_string(),
        symbols_count: 0,
        wires_count: 0,
        labels_count: 0,
        unknown: Default::default(),
    };
    let (mut app, _task) = Signex::new();
    let id = app.document_state.mint_project_id();
    app.document_state.projects.push(LoadedProject {
        id,
        path: prj.clone(),
        data: ProjectData {
            document_id: None,
            description: None,
            name: "proj".to_string(),
            dir: dir.to_string_lossy().into_owned(),
            schematic_root: Some("root.snxsch".to_string()),
            pcb_file: None,
            sheets: vec![entry("root.snxsch"), entry(child_name)],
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
    // A readable project: a sheet rename re-points its saved entry (#1821).
    signex_types::project::write_project(&prj, &app.document_state.projects[0].data)
        .expect("write prj");
    Fixture {
        app,
        _tmp: tmp,
        root,
        child,
        prj,
    }
}

pub(crate) fn submit_rename(app: &mut Signex, target: &Path, buffer: &str) {
    fill_rename_dialog(app, target, buffer);
    crate::settle_support::settle(app, Message::Rename(RenameMsg::Submit));
}

/// The Rename dialog of `target` with `buffer` typed, not submitted yet.
pub(crate) fn fill_rename_dialog(app: &mut Signex, target: &Path, buffer: &str) {
    app.ui_state.rename_dialog = Some(Box::new(RenameDialogState {
        project_id: None,
        target_path: target.to_path_buf(),
        tree_path: vec![0, 1],
        buffer: buffer.to_string(),
        error: None,
        is_project_rename: false,
        placing_symbols: Vec::new(),
        name_clash: None,
        placing_known: true,
    }));
}

fn disk_child_refs(parent: &Path) -> Vec<String> {
    let text = fs::read_to_string(parent).expect("read parent");
    signex_types::format::SnxSchematic::parse(&text)
        .expect("parse parent")
        .sheet
        .child_sheets
        .iter()
        .map(|c| c.filename.clone())
        .collect()
}

fn child_refs(app: &Signex, parent: &Path) -> Vec<String> {
    app.document_state
        .engines
        .get(parent)
        .expect("parent engine")
        .document()
        .child_sheets
        .iter()
        .map(|c| c.filename.clone())
        .collect()
}

#[test]
fn renaming_a_child_sheet_updates_the_unopened_parents_reference() {
    let mut f = fixture();
    let root_before = fs::read(&f.root).expect("read root");

    submit_rename(&mut f.app, &f.child, "renamed.snxsch");

    assert!(f.app.ui_state.rename_dialog.is_none(), "rename succeeded");
    assert!(!f.child.exists());
    assert!(f.child.with_file_name("renamed.snxsch").exists());
    assert_eq!(
        disk_child_refs(&f.root),
        vec!["renamed.snxsch"],
        "the saved parent follows the rename, so Discard All cannot strand it (#1849)"
    );
    assert!(
        !f.app.document_state.engines.contains_key(&f.root),
        "an unopened parent is patched on disk, not loaded"
    );
    assert!(!f.app.document_state.is_document_dirty(&f.root));
    assert_ne!(
        fs::read(&f.root).expect("read root"),
        root_before,
        "the parent's reference was written"
    );
    assert!(
        !f.app.document_state.is_document_dirty(&f.prj),
        "the saved project was updated with the move, so it is not left dirty (#1821)"
    );
    let data = &f.app.document_state.projects[0].data;
    assert!(data.sheets.iter().any(|s| s.filename == "renamed.snxsch"));
    assert!(!data.sheets.iter().any(|s| s.filename == "child.snxsch"));
}

#[test]
fn renaming_a_child_sheet_updates_an_open_parents_reference() {
    let mut f = fixture();
    let text = fs::read_to_string(&f.root).expect("read root");
    let parsed = signex_types::format::SnxSchematic::parse(&text).expect("parse root");
    let engine =
        signex_engine::Engine::new_with_path(parsed.sheet, Some(f.root.clone())).expect("engine");
    f.app.document_state.engines.insert(f.root.clone(), engine);
    f.app.document_state.tabs.push(signex_app::app::TabInfo {
        title: "root".to_string(),
        path: f.root.clone(),
        project_id: None,
        kind: signex_app::app::TabKind::Schematic,
    });

    submit_rename(&mut f.app, &f.child, "renamed.snxsch");

    assert_eq!(child_refs(&f.app, &f.root), vec!["renamed.snxsch"]);
    assert_eq!(disk_child_refs(&f.root), vec!["renamed.snxsch"]);
    assert!(
        !f.app.document_state.is_document_dirty(&f.root),
        "memory equals the re-pointed file, so the open tab is clean"
    );
}

/// A `.standard_sch` sheet is a sheet for a rename too: its parent follows,
/// and the file keeps its bytes and its extension.
#[test]
fn renaming_a_standard_sch_child_updates_the_parents_reference() {
    let mut f = fixture_with_child("child.standard_sch");
    let child_before = fs::read(&f.child).expect("read child");

    submit_rename(&mut f.app, &f.child, "renamed.standard_sch");

    assert!(f.app.ui_state.rename_dialog.is_none(), "rename succeeded");
    assert_eq!(disk_child_refs(&f.root), vec!["renamed.standard_sch"]);
    let renamed = f.child.with_file_name("renamed.standard_sch");
    assert_eq!(fs::read(&renamed).expect("read renamed"), child_before);
    let data = &f.app.document_state.projects[0].data;
    let listed: Vec<_> = data.sheets.iter().map(|s| s.filename.as_str()).collect();
    assert_eq!(listed, ["root.snxsch", "renamed.standard_sch"]);
}

/// A rename changes neither extension into the other.
#[test]
fn a_standard_sch_sheet_cannot_be_renamed_to_snxsch() {
    let mut f = fixture_with_child("child.standard_sch");

    submit_rename(&mut f.app, &f.child, "child.snxsch");

    let dialog = f.app.ui_state.rename_dialog.as_ref().expect("stays open");
    let why = dialog.error.as_deref().expect("a reason");
    assert!(why.contains(".standard_sch"), "{why}");
    assert!(f.child.exists(), "the file did not move");
    assert_eq!(disk_child_refs(&f.root), vec!["child.standard_sch"]);
}

#[test]
fn rename_cannot_drop_or_change_the_native_extension() {
    for bad in ["renamed", "renamed.txt", "renamed.snxpcb", "renamed."] {
        let mut f = fixture();
        submit_rename(&mut f.app, &f.child, bad);

        let dialog = f
            .app
            .ui_state
            .rename_dialog
            .as_ref()
            .unwrap_or_else(|| panic!("`{bad}` must keep the dialog open"));
        let msg = dialog.error.as_deref().expect("visible validation message");
        assert!(
            msg.contains(".snxsch"),
            "message names the extension: {msg}"
        );
        assert!(f.child.exists(), "`{bad}`: file must not move");
        assert!(
            !f.app.document_state.engines.contains_key(&f.root),
            "`{bad}`: no references touched"
        );
        assert!(!f.app.document_state.has_dirty_documents());
    }
}

#[test]
fn renaming_the_pcb_repoints_the_projects_pcb_file() {
    let mut f = fixture();
    let pcb = f.prj.with_file_name("board.snxpcb");
    fs::write(&pcb, b"").expect("write pcb");
    f.app.document_state.projects[0].data.pcb_file = Some("board.snxpcb".to_string());

    submit_rename(&mut f.app, &pcb, "board2.snxpcb");

    assert!(f.app.ui_state.rename_dialog.is_none());
    assert!(f.prj.with_file_name("board2.snxpcb").exists());
    assert_eq!(
        f.app.document_state.projects[0].data.pcb_file.as_deref(),
        Some("board2.snxpcb")
    );
    assert!(f.app.document_state.is_document_dirty(&f.prj));
}

#[test]
fn a_project_library_rename_repoints_the_entry_in_memory_and_in_the_saved_project() {
    use signex_types::project::{LibraryEntry, LibraryEntryKind};
    let mut f = fixture();
    let lib = f.prj.with_file_name("parts.snxlib");
    fs::write(&lib, b"library").expect("write lib");
    f.app.document_state.projects[0]
        .data
        .libraries
        .push(LibraryEntry {
            path: PathBuf::from("parts.snxlib"),
            kind: LibraryEntryKind::ProjectLocal,
            library_id: None,
            unknown: Default::default(),
        });
    // The user's last save lists the library.
    signex_types::project::write_project(&f.prj, &f.app.document_state.projects[0].data)
        .expect("write prj");

    submit_rename(&mut f.app, &lib, "other.snxlib");

    // Accepted (#739): the file moves and the entry follows in the same
    // update, in memory and in the saved project, so nothing is left dirty.
    assert!(f.app.ui_state.rename_dialog.is_none());
    assert!(!lib.exists());
    assert!(f.prj.with_file_name("other.snxlib").exists());
    assert!(!f.app.document_state.is_document_dirty(&f.prj));
    let saved = signex_types::project::parse_project(&f.prj).expect("saved project");
    assert_eq!(saved.libraries[0].path, PathBuf::from("other.snxlib"));
    assert_eq!(
        f.app.document_state.projects[0].data.libraries[0].path,
        PathBuf::from("other.snxlib")
    );
}

/// Open the parent tab-less with an unrelated unsaved edit (a different paper
/// size), so it is a dirty engine the rename must follow without writing it.
fn open_dirty_parent(f: &mut Fixture) {
    let text = fs::read_to_string(&f.root).expect("read root");
    let mut sheet = signex_types::format::SnxSchematic::parse(&text)
        .expect("parse root")
        .sheet;
    sheet.paper_size = "A3".to_string();
    let engine = signex_engine::Engine::new_with_path(sheet, Some(f.root.clone())).expect("engine");
    f.app.document_state.engines.insert(f.root.clone(), engine);
    f.app.document_state.mark_document_dirty(&f.root);
}

#[test]
fn save_all_after_renaming_a_child_persists_parent_and_project_references() {
    use signex_app::app::{ProjectCloseChoice, ProjectMsg, WindowMsg};

    let mut f = fixture();
    // Real project file so the save half has something valid to rewrite.
    fs::write(
        &f.prj,
        serde_json::to_vec(&f.app.document_state.projects[0].data).expect("serialise prj"),
    )
    .expect("write prj");
    open_dirty_parent(&mut f);

    submit_rename(&mut f.app, &f.child, "renamed.snxsch");

    let _ = f.app.update(Message::Window(WindowMsg::CloseMainWindow));
    assert!(
        f.app.ui_state.app_quit_confirm.is_some(),
        "dirty parent + project open the quit confirm"
    );
    crate::settle_support::settle(
        &mut f.app,
        Message::Project(ProjectMsg::AppQuitConfirm(ProjectCloseChoice::SaveAll)),
    );

    assert!(
        f.app.document_view.error_notice.is_none(),
        "Save All must not report a failure: {:?}",
        f.app.document_view.error_notice
    );
    assert!(!f.app.document_state.has_dirty_documents());

    let text = fs::read_to_string(&f.root).expect("read root");
    let root = signex_types::format::SnxSchematic::parse(&text)
        .expect("parse saved root")
        .sheet;
    let refs: Vec<&str> = root
        .child_sheets
        .iter()
        .map(|c| c.filename.as_str())
        .collect();
    assert_eq!(refs, vec!["renamed.snxsch"], "parent on disk is re-pointed");
    assert_eq!(
        root.paper_size, "A3",
        "Save All wrote the parent's own edit"
    );

    let prj = signex_types::project::parse_project(&f.prj).expect("parse saved prj");
    assert!(prj.sheets.iter().any(|s| s.filename == "renamed.snxsch"));
    assert!(!prj.sheets.iter().any(|s| s.filename == "child.snxsch"));
}

#[test]
fn renaming_an_unrelated_file_leaves_dirty_paths_empty() {
    let mut f = fixture();
    // A footprint-like file that no project field references.
    let other = f.prj.with_file_name("pad.snxfpt");
    fs::write(&other, b"").expect("write footprint");

    submit_rename(&mut f.app, &other, "pad2.snxfpt");

    assert!(f.app.ui_state.rename_dialog.is_none(), "rename succeeded");
    assert!(f.prj.with_file_name("pad2.snxfpt").exists());
    assert!(
        !f.app.document_state.has_dirty_documents(),
        "an unrelated rename must not dirty the project: {:?}",
        f.app.document_state.dirty_document_paths()
    );
}

#[test]
fn renaming_a_non_sheet_file_with_a_malformed_sheet_sets_no_notice() {
    let mut f = fixture();
    fs::write(&f.root, b"not a schematic").expect("corrupt parent");
    let other = f.prj.with_file_name("pad.snxfpt");
    fs::write(&other, b"").expect("write footprint");

    submit_rename(&mut f.app, &other, "pad2.snxfpt");

    assert!(f.prj.with_file_name("pad2.snxfpt").exists());
    assert!(
        f.app.document_view.error_notice.is_none(),
        "a non-sheet rename never consults the sheets: {:?}",
        f.app.document_view.error_notice
    );
}

#[test]
fn a_malformed_project_sheet_is_reported_in_the_notice_and_the_messages_panel() {
    // A parent that cannot be parsed cannot be planned against, so the
    // rename must say its references were not checked rather than skip it.
    {
        let label = "malformed";
        let mut f = fixture();
        fs::write(&f.root, b"not a schematic").expect("corrupt parent");
        let _ = signex_app::diagnostics::init_logging();
        // Unique per run: the temp directory name is part of the parent path.
        let marker = f
            .root
            .parent()
            .and_then(|d| d.file_name())
            .and_then(|n| n.to_str())
            .expect("temp dir name")
            .to_string();

        submit_rename(&mut f.app, &f.child, "renamed.snxsch");

        assert!(
            f.app.document_view.error_notice.is_some(),
            "{label}: the modal notice is set"
        );
        assert!(
            f.child.with_file_name("renamed.snxsch").exists(),
            "{label}: the file itself still moved"
        );
        assert!(
            !f.app.document_state.engines.contains_key(&f.root),
            "{label}: a parent that failed to load is not registered"
        );
        assert!(
            signex_app::diagnostics::recent_entries().iter().any(|e| {
                e.message.contains("sheet reference not updated") && e.message.contains(&marker)
            }),
            "{label}: the failure must also reach the Messages panel log"
        );
    }
}

#[test]
fn closing_the_project_after_a_rename_keeps_the_prompt_and_strands_no_engine() {
    use signex_app::app::{ProjectCloseChoice, ProjectMsg};

    let mut f = fixture();
    open_dirty_parent(&mut f);
    submit_rename(&mut f.app, &f.child, "renamed.snxsch");
    assert!(
        f.app.document_state.engines.contains_key(&f.root) && f.app.document_state.tabs.is_empty(),
        "precondition: a tab-less dirty parent engine"
    );

    crate::close_support::close_first_project(&mut f.app);
    let modal = f
        .app
        .ui_state
        .project_close_confirm
        .as_ref()
        .expect("the dirty tab-less parent still prompts");
    assert!(modal.dirty_paths.contains(&f.root));
    assert!(
        !modal.dirty_paths.contains(&f.prj),
        "the project entry was committed with the move (#1821)"
    );

    let _ = f.app.update(Message::Project(ProjectMsg::CloseConfirm(
        ProjectCloseChoice::DiscardAll,
    )));
    assert!(f.app.document_state.projects.is_empty());
    assert!(
        f.app.document_state.engines.is_empty(),
        "no engine entry survives the project"
    );
    assert!(!f.app.document_state.has_dirty_documents());
}

/// The extension check is deliberately exact and case-sensitive: the native
/// extensions are lowercase, so a case change (`.SNXSCH`) is refused rather
/// than silently accepted, and only the final extension counts, so a dotted
/// stem (`a.b.snxsch`) is a legal name.
#[test]
fn extension_check_is_case_sensitive_and_ignores_dots_in_the_stem() {
    let mut f = fixture();
    submit_rename(&mut f.app, &f.child, "renamed.SNXSCH");
    assert!(
        f.app
            .ui_state
            .rename_dialog
            .as_ref()
            .and_then(|d| d.error.as_deref())
            .is_some_and(|m| m.contains(".snxsch")),
        "a case-changed extension is refused with the extension named"
    );
    assert!(f.child.exists());

    let mut f = fixture();
    submit_rename(&mut f.app, &f.child, "a.b.snxsch");
    assert!(
        f.app.ui_state.rename_dialog.is_none(),
        "dotted stem is fine"
    );
    assert!(f.child.with_file_name("a.b.snxsch").exists());
    assert_eq!(disk_child_refs(&f.root), vec!["a.b.snxsch"]);
}

/// The worker reads the unopened parent for the rewrite; opening it from the
/// tree meanwhile is refused, so its disk copy can never replace the rewritten
/// engine (which would lose the reference silently).
#[test]
fn opening_an_unopened_rewrite_parent_during_the_rename_is_refused() {
    let _ = signex_app::diagnostics::init_logging();
    let mut f = fixture();
    f.app.ui_state.rename_dialog = Some(Box::new(RenameDialogState {
        project_id: None,
        target_path: f.child.clone(),
        tree_path: vec![0, 1],
        buffer: "renamed.snxsch".to_string(),
        error: None,
        is_project_rename: false,
        placing_symbols: Vec::new(),
        name_clash: None,
        placing_known: true,
    }));
    signex_app::test_adapter::saves_to_disk(&mut f.app);
    let rename = f.app.update(Message::Rename(RenameMsg::Submit));

    let open = f
        .app
        .update(Message::File(signex_app::app::FileMsg::Opened(Some(
            f.root.clone(),
        ))));
    crate::settle_support::settle_task(&mut f.app, open);
    assert!(
        f.app.document_state.tabs.iter().all(|t| t.path != f.root),
        "the parent must not open while its reference is being rewritten"
    );
    assert!(
        signex_app::diagnostics::recent_entries().iter().any(|e| e
            .message
            .contains("root.snxsch cannot be opened while the rename of child.snxsch updates the project's files")),
        "the refusal names its cause"
    );

    crate::settle_support::settle_task(&mut f.app, rename);
    assert_eq!(disk_child_refs(&f.root), ["renamed.snxsch"]);
    assert!(!f.app.document_state.is_document_dirty(&f.root));
}
