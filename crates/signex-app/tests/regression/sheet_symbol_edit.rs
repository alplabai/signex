//! #794 / #876 — editing a placed sheet symbol's Name and File from the
//! Properties panel, and the Place Sheet default stem skipping files that
//! exist on disk. Driven through the real message path (panel messages,
//! Undo / Redo), against real temp directories.

use signex_app::app::{EditMsg, Message, Signex};
use signex_app::dock::DockMessage;
use signex_app::panels::PanelMsg;
use signex_i18n::RenderTranslatable;
use tempfile::TempDir;

use super::place_sheet_tool::{app_with_sheet_tool, drag, sheets};

/// An app with one placed sheet symbol (`sheet1` / `sheet1.snxsch`) in a
/// saved-path parent, plus the sheet's id and the parent's path.
fn app_with_one_sheet(tmp: &TempDir) -> (Signex, uuid::Uuid, std::path::PathBuf) {
    let path = tmp.path().join("root.snxsch");
    let mut app = app_with_sheet_tool(path.clone());
    drag(&mut app, (10.0, 10.0), (50.0, 40.0));
    let id = sheets(&app)[0].uuid;
    app.document_state.mark_documents_clean_where(|_| true);
    (app, id, path)
}

fn panel(app: &mut Signex, msg: PanelMsg) {
    let _ = app.update(Message::Dock(DockMessage::Panel(msg)));
}

fn type_and_commit_name(app: &mut Signex, id: uuid::Uuid, text: &str) {
    panel(app, PanelMsg::ChildSheetNameTyping(id, text.to_string()));
    panel(app, PanelMsg::CommitChildSheetName(id));
}

fn type_and_commit_file(app: &mut Signex, id: uuid::Uuid, text: &str) {
    panel(app, PanelMsg::ChildSheetFileTyping(id, text.to_string()));
    panel(app, PanelMsg::CommitChildSheetFile(id));
}

fn identity(app: &Signex) -> (String, String) {
    let s = &sheets(app)[0];
    (s.name.clone(), s.filename.clone())
}

fn original() -> (String, String) {
    ("sheet1".to_string(), "sheet1.snxsch".to_string())
}

#[test]
fn editing_the_name_is_dirty_undoable_and_redoable() {
    let tmp = TempDir::new().expect("tempdir");
    let (mut app, id, path) = app_with_one_sheet(&tmp);

    type_and_commit_name(&mut app, id, "Power");

    assert_eq!(identity(&app).0, "Power");
    assert_eq!(identity(&app).1, "sheet1.snxsch", "file is untouched");
    assert!(app.document_state.is_document_dirty(&path));
    assert!(app.document_view.error_notice.is_none());

    let _ = app.update(Message::Edit(EditMsg::Undo));
    assert_eq!(identity(&app), original());
    let _ = app.update(Message::Edit(EditMsg::Redo));
    assert_eq!(identity(&app).0, "Power");
}

#[test]
fn editing_the_file_repoints_without_touching_the_disk() {
    let tmp = TempDir::new().expect("tempdir");
    let (mut app, id, path) = app_with_one_sheet(&tmp);

    type_and_commit_file(&mut app, id, "sub/power.snxsch");

    assert_eq!(identity(&app).1, "sub/power.snxsch");
    assert_eq!(identity(&app).0, "sheet1", "name is untouched");
    assert!(app.document_state.is_document_dirty(&path));
    assert!(app.document_view.error_notice.is_none());
    assert!(!tmp.path().join("sub").exists(), "no folder is created");
    assert!(!tmp.path().join("sub/power.snxsch").exists());
    assert!(!tmp.path().join("sheet1.snxsch").exists());

    let _ = app.update(Message::Edit(EditMsg::Undo));
    assert_eq!(identity(&app), original());
    let _ = app.update(Message::Edit(EditMsg::Redo));
    assert_eq!(identity(&app).1, "sub/power.snxsch");
}

#[test]
fn an_invalid_filename_is_refused_with_a_visible_message() {
    let tmp = TempDir::new().expect("tempdir");
    let (mut app, id, path) = app_with_one_sheet(&tmp);

    for bad in ["", "   ", "power.txt", "power", ".snxsch"] {
        app.document_view.error_notice = None;
        type_and_commit_file(&mut app, id, bad);
        let notice = app
            .document_view
            .error_notice
            .as_ref()
            .unwrap_or_else(|| panic!("'{bad}' must raise a visible notice"));
        assert!(!notice.detail.render_en_us().is_empty());
        assert_eq!(identity(&app), original(), "'{bad}' must not apply");
    }
    assert!(!app.document_state.is_document_dirty(&path));
}

#[test]
fn an_empty_or_duplicate_name_is_refused_with_a_visible_message() {
    let tmp = TempDir::new().expect("tempdir");
    let (mut app, id, _) = app_with_one_sheet(&tmp);
    drag(&mut app, (60.0, 10.0), (100.0, 40.0));
    assert_eq!(sheets(&app)[1].name, "sheet2");

    for bad in ["  ", "SHEET2"] {
        app.document_view.error_notice = None;
        type_and_commit_name(&mut app, id, bad);
        assert!(app.document_view.error_notice.is_some(), "'{bad}'");
        assert_eq!(identity(&app), original());
    }
}

#[test]
fn a_path_escaping_the_sheets_folder_is_refused() {
    let tmp = TempDir::new().expect("tempdir");
    let outside = TempDir::new().expect("tempdir");
    let (mut app, id, path) = app_with_one_sheet(&tmp);
    let absolute = outside
        .path()
        .join("x.snxsch")
        .to_string_lossy()
        .into_owned();

    for bad in ["../evil.snxsch", "sub/../../evil.snxsch", absolute.as_str()] {
        app.document_view.error_notice = None;
        type_and_commit_file(&mut app, id, bad);
        let notice = app
            .document_view
            .error_notice
            .as_ref()
            .unwrap_or_else(|| panic!("'{bad}' must raise a visible notice"));
        assert!(
            notice.detail.render_en_us().contains("folder"),
            "{notice:?}"
        );
        assert_eq!(identity(&app), original(), "'{bad}' must not apply");
    }
    assert!(!app.document_state.is_document_dirty(&path));
}

/// #2640: a symbol may not point at the sheet it sits on, typed or picked
/// with Browse…: the edit is refused with a visible notice.
#[test]
fn the_sheet_the_symbol_sits_on_is_refused_typed_or_browsed() {
    use signex_app::panels::SelectionFormMsg;
    let tmp = TempDir::new().expect("tempdir");
    let (mut app, id, path) = app_with_one_sheet(&tmp);

    for typed in ["root.snxsch", "./root.snxsch", "sub/../root.snxsch"] {
        app.document_view.error_notice = None;
        type_and_commit_file(&mut app, id, typed);
        let notice = app
            .document_view
            .error_notice
            .as_ref()
            .unwrap_or_else(|| panic!("'{typed}' must raise a visible notice"));
        assert!(
            notice.detail.render_en_us().contains("placed on"),
            "{notice:?}"
        );
        assert_eq!(identity(&app), original(), "'{typed}' must not apply");
    }

    app.document_view.error_notice = None;
    let browsed = SelectionFormMsg::SheetFileBrowsed {
        sheet: Some(app.document_state.engines[&path].instance_id()),
        symbol: id,
        picked: Some(path.clone()),
    };
    panel(&mut app, PanelMsg::SelectionForm(browsed));
    let notice = app.document_view.error_notice.as_ref();
    assert!(notice.is_some(), "Browse… of the sheet itself is refused");
    assert_eq!(identity(&app), original());
    assert!(!app.document_state.is_document_dirty(&path));
}

/// The person pressed Browse… on `root`, then a copy of that sheet (with a
/// symbol of the same id) came into view while the dialog was open. The app,
/// the symbol, both paths and the opened `root`.
fn browsing_while_a_copy_comes_into_view(
    tmp: &TempDir,
) -> (Signex, uuid::Uuid, [std::path::PathBuf; 2], u64) {
    use signex_app::app::{TabInfo, TabKind};
    let (mut app, id, root) = app_with_one_sheet(tmp);
    let opened = app.document_state.engines[&root].instance_id();
    let copy = tmp.path().join("copy.snxsch");
    let document = app.document_state.engines[&root].document().clone();
    let engine = signex_engine::Engine::new(document).expect("engine");
    app.document_state.engines.insert(copy.clone(), engine);
    app.document_state.tabs.push(TabInfo {
        title: "copy".to_string(),
        path: copy.clone(),
        project_id: None,
        kind: TabKind::Schematic,
    });
    app.document_state.active_tab = 1;
    app.document_state.active_path = Some(copy.clone());
    (app, id, [root, copy], opened)
}

fn browsed(app: &mut Signex, sheet: u64, symbol: uuid::Uuid, picked: std::path::PathBuf) {
    let message = signex_app::panels::SelectionFormMsg::SheetFileBrowsed {
        sheet: Some(sheet),
        symbol,
        picked: Some(picked),
    };
    panel(app, PanelMsg::SelectionForm(message));
}

fn file_on(app: &Signex, sheet: &std::path::Path) -> String {
    let document = app.document_state.engines[sheet].document();
    document.child_sheets[0].filename.clone()
}

/// A file picked with Browse… goes to the sheet it was picked for, not to
/// the one that came into view meanwhile, and is that sheet's undo step.
#[test]
fn a_browsed_file_goes_to_the_sheet_it_was_picked_for() {
    let tmp = TempDir::new().expect("tempdir");
    let (mut app, id, [root, copy], opened) = browsing_while_a_copy_comes_into_view(&tmp);

    browsed(&mut app, opened, id, tmp.path().join("picked.snxsch"));

    assert_eq!(file_on(&app, &root), "picked.snxsch");
    assert_eq!(file_on(&app, &copy), "sheet1.snxsch", "the sheet in view");
    assert!(app.document_state.is_document_dirty(&root));
    assert!(!app.document_state.is_document_dirty(&copy));
    assert_eq!(app.document_state.active_path, Some(copy));
    assert_eq!(app.document_state.active_tab, 1);

    app.document_state.active_tab = 0;
    app.document_state.active_path = Some(root.clone());
    let _ = app.update(Message::Edit(EditMsg::Undo));
    assert_eq!(file_on(&app, &root), "sheet1.snxsch");
    let _ = app.update(Message::Edit(EditMsg::Redo));
    assert_eq!(file_on(&app, &root), "picked.snxsch");
}

/// Refused by the sheet it was picked for: a notice, and no sheet changes.
#[test]
fn a_browsed_file_outside_the_folder_changes_no_sheet() {
    let (tmp, outside) = (
        TempDir::new().expect("tempdir"),
        TempDir::new().expect("tempdir"),
    );
    let (mut app, id, [root, copy], opened) = browsing_while_a_copy_comes_into_view(&tmp);

    browsed(&mut app, opened, id, outside.path().join("x.snxsch"));

    assert!(app.document_view.error_notice.is_some());
    assert_eq!(file_on(&app, &root), "sheet1.snxsch");
    assert_eq!(file_on(&app, &copy), "sheet1.snxsch");
    assert!(!app.document_state.is_document_dirty(&root));
}

/// The sheet was closed or read again while the dialog was open: nothing
/// changes, and Messages says why.
#[test]
fn a_browsed_file_is_dropped_when_its_sheet_was_closed_or_reloaded() {
    let _ = signex_app::diagnostics::init_logging();
    for reloads in [false, true] {
        let tmp = TempDir::new().expect("tempdir");
        let (mut app, id, [root, copy], opened) = browsing_while_a_copy_comes_into_view(&tmp);
        let closed = app.document_state.engines.remove(&root).expect("root");
        if reloads {
            let engine = signex_engine::Engine::new(closed.document().clone()).expect("engine");
            app.document_state.engines.insert(root.clone(), engine);
        }

        browsed(&mut app, opened, id, tmp.path().join("picked.snxsch"));

        assert_eq!(file_on(&app, &copy), "sheet1.snxsch", "{reloads}");
        if reloads {
            assert_eq!(file_on(&app, &root), "sheet1.snxsch");
        }
        let said = signex_app::diagnostics::recent_entries();
        let reason = "was closed or reloaded meanwhile";
        assert!(said.iter().any(|entry| entry.message.contains(reason)));
    }
}

#[test]
fn committing_without_typing_changes_nothing() {
    let tmp = TempDir::new().expect("tempdir");
    let (mut app, id, path) = app_with_one_sheet(&tmp);

    panel(&mut app, PanelMsg::CommitChildSheetName(id));
    panel(&mut app, PanelMsg::CommitChildSheetFile(id));

    assert_eq!(identity(&app), original());
    assert!(app.document_view.error_notice.is_none());
    assert!(!app.document_state.is_document_dirty(&path));
}

#[test]
fn the_default_stem_skips_an_unlisted_sheet_already_on_disk() {
    let tmp = TempDir::new().expect("tempdir");
    // Sits in the folder but is listed nowhere (no project, no placed symbol).
    std::fs::write(tmp.path().join("sheet1.snxsch"), "stale").expect("write");
    let mut app = app_with_sheet_tool(tmp.path().join("root.snxsch"));

    drag(&mut app, (10.0, 10.0), (50.0, 40.0));

    let placed = sheets(&app);
    assert_eq!(placed[0].name, "sheet2");
    assert_eq!(placed[0].filename, "sheet2.snxsch");
    assert_eq!(
        std::fs::read_to_string(tmp.path().join("sheet1.snxsch")).expect("read"),
        "stale",
        "the existing file must be left alone"
    );
}

#[test]
fn a_file_another_sheet_of_the_project_references_is_refused() {
    use signex_app::app::{LoadedProject, TabInfo, TabKind};
    use signex_types::project::{ProjectData, SheetEntry};

    let tmp = TempDir::new().expect("tempdir");
    let (mut app, _first, _) = app_with_one_sheet(&tmp);
    // The root sheet references sheet1.snxsch. A second open sheet of the same project
    // places its own symbol (default sheet2.snxsch).
    let other = tmp.path().join("other.snxsch");
    app.document_state.engines.insert(
        other.clone(),
        signex_engine::Engine::new(super::place_sheet_tool::empty_sheet()).expect("engine"),
    );
    app.document_state.tabs.push(TabInfo {
        title: "other".to_string(),
        path: other.clone(),
        project_id: None,
        kind: TabKind::Schematic,
    });
    let project = app.document_state.mint_project_id();
    app.document_state.projects.push(LoadedProject {
        id: project,
        path: tmp.path().join("P.snxprj"),
        data: ProjectData {
            document_id: None,
            description: None,
            name: "P".to_string(),
            dir: tmp.path().to_string_lossy().into_owned(),
            schematic_root: Some("root.snxsch".to_string()),
            pcb_file: None,
            sheets: ["root.snxsch", "other.snxsch"]
                .iter()
                .map(|f| SheetEntry {
                    name: (*f).to_string(),
                    filename: (*f).to_string(),
                    symbols_count: 0,
                    wires_count: 0,
                    labels_count: 0,
                    unknown: Default::default(),
                })
                .collect(),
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
        pending_libraries: Default::default(),
        case_fold: Default::default(),
        case_probed: false,
        case_decided: false,
    });
    app.document_state.active_tab = 1;
    app.document_state.active_path = Some(other.clone());
    let _ = app.update(Message::Tool(signex_app::toolbar::ToolMessage::SelectTool(
        signex_app::app::Tool::Sheet,
    )));
    drag(&mut app, (10.0, 10.0), (50.0, 40.0));
    let id = sheets(&app)[0].uuid;
    let before = identity(&app);
    app.document_state.mark_documents_clean_where(|_| true);
    app.document_view.error_notice = None;

    type_and_commit_file(&mut app, id, "sheet1.snxsch");

    let notice = app
        .document_view
        .error_notice
        .as_ref()
        .expect("a file used by another sheet must raise a notice");
    assert!(
        notice.detail.render_en_us().contains("already references"),
        "{notice:?}"
    );
    assert_eq!(identity(&app), before, "the edit must not apply");
    assert!(!app.document_state.is_document_dirty(&other));

    // A free file name is still accepted.
    app.document_view.error_notice = None;
    type_and_commit_file(&mut app, id, "free.snxsch");
    assert!(app.document_view.error_notice.is_none());
    assert_eq!(identity(&app).1, "free.snxsch");

    // A name the root sheet's symbol holds is refused in any case.
    type_and_commit_name(&mut app, id, "SHEET1");
    let notice = app.document_view.error_notice.as_ref();
    assert!(notice.is_some(), "a name used by another sheet is refused");
    assert_eq!(identity(&app).0, before.0);
}
