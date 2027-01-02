//! Every way to name the file of a child sheet refuses another kind's
//! extension before anything changes (decided on 2027-01-01). Rename, Save As
//! and New Schematic are tested beside their handlers.

use std::path::{Path, PathBuf};

use serde_json::json;
use signex_i18n::RenderTranslatable;
use signex_types::format::SnxSchematic;
use signex_types::schematic::{Point, SchematicSheet};
use uuid::Uuid;

use super::OLD;
use crate::app::command::{CommandArgs, CommandOutcome};
use crate::app::handlers::menu::export::tests::app_workspace;
use crate::app::sheet_in_view::opened_sheet_in_view;
use crate::app::state::document_kinds::{
    in_reverse_order, names_of_other_kinds, refuse_other_kinds_name,
};
use crate::app::{Message, Signex, TabInfo, TabKind};
use crate::dock::DockMessage;
use crate::keymap::AppCommandId;
use crate::panels::{PanelMsg, SelectionFormMsg};

/// A project of `top.snxsch`, open and in view, with one sheet symbol for
/// `sheet1.snxsch`, which has no file.
fn project_with_symbol(dir: &Path) -> (Signex, PathBuf, Uuid) {
    let mut app = app_workspace(&dir.to_string_lossy(), &["top.snxsch"]);
    app.ui_state.snap_enabled = true;
    app.ui_state.grid_size_mm = 1.27;
    let top = dir.join("top.snxsch");
    let symbol = signex_engine::child_sheet_from_corners(
        Point::new(100.0, 50.0),
        Point::new(130.0, 80.0),
        "sheet1",
        &mut signex_types::object_id::UuidV7Ids,
    )
    .expect("big enough");
    let id = symbol.uuid;
    let sheet = SchematicSheet {
        // The first command gives a sheet without an id one.
        uuid: Uuid::now_v7(),
        child_sheets: vec![symbol],
        ..SchematicSheet::default()
    };
    std::fs::write(&top, "parent").expect("parent on disk");
    let engine = signex_engine::Engine::new_with_path(sheet, Some(top.clone())).expect("engine");
    app.document_state.engines.insert(top.clone(), engine);
    app.document_state.tabs.push(TabInfo {
        title: "top".into(),
        path: top.clone(),
        project_id: None,
        kind: TabKind::Schematic,
    });
    app.document_state.active_tab = app.document_state.tabs.len() - 1;
    app.document_state.active_path = Some(top.clone());
    (app, top, id)
}

/// Everything a refused request leaves as it was.
#[derive(Debug, PartialEq)]
struct Kept {
    files: Vec<(String, Vec<u8>)>,
    /// The parent, with its links.
    parent: String,
    undo_position: usize,
    is_parent_unsaved: bool,
    listed: Vec<String>,
}

fn kept(app: &Signex, dir: &Path, top: &Path) -> Kept {
    let mut files: Vec<(String, Vec<u8>)> = std::fs::read_dir(dir)
        .expect("the project folder")
        .map(|entry| {
            let entry = entry.expect("an entry");
            let bytes = std::fs::read(entry.path()).expect("a file");
            (entry.file_name().to_string_lossy().into_owned(), bytes)
        })
        .collect();
    files.sort();
    let engine = &app.document_state.engines[top];
    let sheets = &app.document_state.projects[0].data.sheets;
    Kept {
        files,
        parent: SnxSchematic::new(engine.document().clone())
            .write_string()
            .expect("encode"),
        undo_position: engine.undo_position(),
        is_parent_unsaved: app.document_state.is_document_dirty(top),
        listed: sheets.iter().map(|sheet| sheet.filename.clone()).collect(),
    }
}

/// `ask` for each name another kind claims, in both letter cases, first with
/// no such file and then with one: refused with the file and the kind named,
/// and nothing changed.
fn assert_refused(ask: impl Fn(&mut Signex, &Path, Uuid, &str) -> String) {
    for has_file in [false, true] {
        let dir = tempfile::tempdir().expect("tempdir");
        let (mut app, top, symbol) = project_with_symbol(dir.path());
        for (name, noun) in names_of_other_kinds("sub") {
            if has_file {
                std::fs::write(dir.path().join(&name), OLD).expect("an existing file");
            }
            let before = kept(&app, dir.path(), &top);
            let why = ask(&mut app, dir.path(), symbol, &name);
            assert!(why.contains(&name), "{name}: {why}");
            assert!(why.contains(&format!("({noun})")), "{name}: {why}");
            assert_eq!(kept(&app, dir.path(), &top), before, "{name}");
        }
    }
}

fn run(app: &mut Signex, id: &str, operands: &[String]) -> CommandOutcome {
    let id = AppCommandId::new(id).expect("a catalog id");
    let refs: Vec<&str> = operands.iter().map(String::as_str).collect();
    let args = CommandArgs::parse_operands(&id, &refs).expect("operands");
    app.run_operands_settled(&id, &args).0
}

fn refusal(outcome: CommandOutcome) -> String {
    match outcome {
        CommandOutcome::Disabled { reason } => reason.render_en_us(),
        other => panic!("not refused: {other:?}"),
    }
}

/// The records of the kinds decide, whatever their order: every extension
/// but a sheet's own is refused, and one no kind claims is left to each way.
#[test]
fn a_sheet_file_takes_no_extension_another_kind_claims() {
    let check = || {
        let refused = names_of_other_kinds("sub");
        assert_eq!(refused.len(), 14, "seven extensions in two letter cases");
        for (name, noun) in refused {
            let why = refuse_other_kinds_name(Path::new(&name)).expect_err(&name);
            assert!(why.contains(&name) && why.contains(noun), "{name}: {why}");
        }
        for name in [
            "sub.snxsch",
            "SUB.SNXSCH",
            "sub.standard_sch",
            "Sub.Standard_Sch",
            "sub.sch",
            "sub.v1.2",
            "sub",
            "",
        ] {
            assert_eq!(refuse_other_kinds_name(Path::new(name)), Ok(()), "{name}");
        }
    };
    check();
    in_reverse_order(check);
}

/// Create in the Create Sheet dialog, which then does not offer the file that
/// is there; asked all the same, "Use existing file" links nothing. The
/// missing rows of the tree and the Navigator open the same dialog.
#[test]
fn the_create_sheet_dialog_refuses_another_kinds_name() {
    assert_refused(|app, _dir, symbol, name| {
        app.ui_state.create_child_sheet_confirm = None;
        app.open_create_child_sheet_dialog(symbol, false);
        let _ = app.handle_create_child_sheet_path_changed(name.to_owned());
        let _ = app.handle_create_child_sheet_answered(true);
        let dialog = app.ui_state.create_child_sheet_confirm.clone();
        let dialog = dialog.expect("the dialog stays open");
        assert!(!dialog.exists, "{name}: not offered");
        let _ = app.handle_create_child_sheet_open_existing();
        dialog.error.expect("the dialog says why").render_en_us()
    });
}

/// The File field of a sheet symbol in Properties, typed and picked.
#[test]
fn the_file_field_of_a_sheet_symbol_refuses_another_kinds_name() {
    let panel = |app: &mut Signex, message: PanelMsg| {
        let _ = app.update(Message::Dock(DockMessage::Panel(message)));
    };
    let said = |app: &mut Signex| {
        let card = app.document_view.error_notice.take();
        card.expect("a card says why").detail_line_en_us()
    };
    assert_refused(|app, _dir, symbol, name| {
        panel(app, PanelMsg::ChildSheetFileTyping(symbol, name.to_owned()));
        panel(app, PanelMsg::CommitChildSheetFile(symbol));
        said(app)
    });
    assert_refused(|app, dir, symbol, name| {
        let browsed = SelectionFormMsg::SheetFileBrowsed {
            sheet: opened_sheet_in_view(app),
            symbol,
            picked: Some(dir.join(name)),
        };
        panel(app, PanelMsg::SelectionForm(browsed));
        said(app)
    });
}

#[test]
fn a_command_that_names_a_child_sheet_file_refuses_another_kinds_name() {
    assert_refused(|app, _dir, _symbol, name| {
        let operands = [
            "start=25.4,25.4".to_string(),
            "end=50.8,50.8".to_string(),
            "name=Sub".to_string(),
            format!("file={name}"),
        ];
        refusal(run(app, "place_sheet_symbol", &operands))
    });
    // The Create Sheet Symbol From Sheet dialog makes the same check.
    assert_refused(|app, dir, _symbol, name| {
        let operands = [format!("path={}", dir.join(name).display())];
        refusal(run(app, "create_sheet_symbol_from_sheet", &operands))
    });
}

/// One such name takes back the edit before it and stops the one after it.
#[test]
fn a_list_of_edits_with_another_kinds_name_changes_nothing() {
    assert_refused(|app, dir, _symbol, name| {
        let top = dir.join("top.snxsch");
        let edits = json!([
            {"id": "place_junction", "args": {"at": [10.16, 10.16]}},
            {"id": "place_sheet_symbol", "args": {
                "start": [25.4, 25.4], "end": [50.8, 50.8], "name": "Sub", "file": name,
            }},
            {"id": "place_junction", "args": {"at": [12.7, 12.7]}},
        ]);
        let operands = [
            format!("document={}", top.display()),
            format!(
                "expect_revision={}",
                app.document_state.engines[&top].revision()
            ),
            format!("edits={edits}"),
        ];
        refusal(run(app, "apply_edits", &operands))
    });
}

/// A project that already has such a sheet: it does not open (`listed_names`),
/// and a save of one that is held writes every edit to the file and leaves it
/// saved. What follows a save is in
/// `document_files/save_misnamed_sheet_tests.rs`.
#[test]
fn a_sheet_that_already_has_another_kinds_name_is_not_opened_and_a_held_one_is_written() {
    for name in ["sub.snxsym", "SUB.SNXFPT"] {
        let dir = tempfile::tempdir().expect("tempdir");
        let mut app = app_workspace(&dir.path().to_string_lossy(), &["top.snxsch", name]);
        crate::test_adapter::saves_to_disk(&mut app);
        let path = dir.path().join(name);
        let text = SnxSchematic::new(SchematicSheet::default())
            .write_string()
            .expect("encode");
        std::fs::write(&path, &text).expect("a sheet's text");
        let _ = app.open_or_focus_sheet_path(path.clone());
        assert!(app.document_state.tabs.is_empty(), "{name}: not opened");
        assert!(!app.document_state.engines.contains_key(&path), "{name}");
        let on_disk = std::fs::read_to_string(&path).expect("read");
        assert_eq!(on_disk, text, "{name}: untouched");

        let engine =
            signex_engine::Engine::new_with_path(SchematicSheet::default(), Some(path.clone()))
                .expect("engine");
        app.document_state.engines.insert(path.clone(), engine);
        app.record_disk_baseline(&path, crate::persist::ContentHash::of(text.as_bytes()));
        app.document_state.tabs.push(TabInfo {
            title: "sub".into(),
            path: path.clone(),
            project_id: None,
            kind: TabKind::Schematic,
        });
        app.document_state.active_path = Some(path.clone());

        let junction = signex_types::schematic::Junction {
            uuid: Uuid::now_v7(),
            position: Point::new(10.16, 10.16),
            ..Default::default()
        };
        let engine = app.document_state.engines.get_mut(&path).expect("held");
        engine
            .execute(signex_engine::Command::PlaceJunction { junction })
            .expect("placed");
        app.document_state.mark_document_dirty(&path);
        let asked_by = app.window_subject();
        let task =
            crate::app::handlers::document_files::begin_sheet_path_save(&mut app, &path, asked_by)
                .expect("the save starts");
        crate::app::path_ops::settle_task(&mut app, task);

        let written = std::fs::read_to_string(&path).expect("read");
        let written = SnxSchematic::parse(&written).expect("a sheet");
        assert_eq!(written.sheet.junctions.len(), 1, "{name}: the edit");
        assert!(!app.document_state.is_document_dirty(&path), "{name}");
        let held = app.document_state.engines[&path].document();
        assert_eq!(held.junctions.len(), 1, "{name}: still held");
    }
}
