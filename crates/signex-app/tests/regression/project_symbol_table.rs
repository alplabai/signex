//! #2212 (DECISIONS 2026-11-27) — a project holds one versioned body per
//! library symbol in its `.snxprj`; its sheets point at it. One Update from
//! library changes every placement on every sheet of the project, open or
//! closed, as one undo group, and a child sheet two sheet symbols reuse is
//! changed once. A project sheet's save leaves its bodies out of the sheet
//! file (`snxsch/1.6`) once the project file holds them.

use std::path::{Path, PathBuf};

use crate::library_place_symbol::{Fixture, app_with_library, doc, fixture, place};
use crate::library_symbol_drift::{add_pin, check_drift, edit_library_symbol, run_task};
use crate::settle_support::settle;
use signex_app::app::{EditMsg, FileMsg, LoadedProject, Message, Signex, TabInfo, TabKind};
use signex_app::dock::DockMessage;
use signex_app::panels::PanelMsg;
use signex_types::format::SnxSchematic;
use signex_types::schematic::{ChildSheet, FillType, Point, SchematicSheet, Wire};
use tempfile::TempDir;
use uuid::Uuid;

/// Sheet symbols on the root: amp.snxsch once, buf.snxsch twice.
const A: Uuid = Uuid::from_u128(0xa);
const B1: Uuid = Uuid::from_u128(0xb1);
const B2: Uuid = Uuid::from_u128(0xb2);

fn child(uuid: Uuid, name: &str, filename: &str, x: f64) -> ChildSheet {
    ChildSheet {
        uuid,
        name: name.to_string(),
        filename: filename.to_string(),
        position: Point::new(x, 150.0),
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
    }
}

struct Rig {
    app: Signex,
    f: Fixture,
    root: PathBuf,
    amp: PathBuf,
    buf: PathBuf,
    project: PathBuf,
    _tmp: TempDir,
}

/// The fixture library's part placed once on each sheet: U1 on the open
/// root, U2 on the open amp.snxsch, U3 on the closed buf.snxsch that the
/// root places twice. Every sheet is on disk in the 1.1 form.
fn rig() -> Rig {
    let _ = signex_app::diagnostics::init_logging();
    let f = fixture();
    let mut template_app = app_with_library(&f);
    place(&mut template_app, &f);
    let template = doc(&template_app).clone();
    let sheet_with = |reference: &str, children: Vec<ChildSheet>| -> SchematicSheet {
        let mut sheet = template.clone();
        sheet.uuid = Uuid::now_v7();
        sheet.symbols[0].uuid = Uuid::now_v7();
        sheet.symbols[0].reference = reference.to_string();
        sheet.child_sheets = children;
        sheet
    };
    let root_sheet = sheet_with(
        "U1",
        vec![
            child(A, "Amp", "amp.snxsch", 0.0),
            child(B1, "Buf1", "buf.snxsch", 40.0),
            child(B2, "Buf2", "buf.snxsch", 80.0),
        ],
    );
    let amp_sheet = sheet_with("U2", Vec::new());
    let buf_sheet = sheet_with("U3", Vec::new());

    let tmp = TempDir::new().unwrap();
    let dir = tmp.path().to_path_buf();
    for (name, sheet) in [
        ("root.snxsch", &root_sheet),
        ("amp.snxsch", &amp_sheet),
        ("buf.snxsch", &buf_sheet),
    ] {
        let text = SnxSchematic::new(sheet.clone()).write_string().unwrap();
        assert!(text.starts_with("format = \"snxsch/1.1\""));
        std::fs::write(dir.join(name), text).unwrap();
    }
    let data: signex_types::project::ProjectData = serde_json::from_value(serde_json::json!({
        "name": "Proj",
        "dir": dir.to_string_lossy(),
        "schematic_root": "root.snxsch",
        "pcb_file": null,
        "sheets": [
            {"name": "root", "filename": "root.snxsch"},
            {"name": "amp", "filename": "amp.snxsch"},
            {"name": "buf", "filename": "buf.snxsch"},
        ],
    }))
    .unwrap();
    let project = dir.join("Proj.snxprj");
    signex_types::project::write_project(&project, &data).unwrap();

    let (mut app, _task) = Signex::new();
    app.ui_state.first_run_tour_open = false;
    app.ui_state.main_window_id = Some(iced::window::Id::unique());
    app.library
        .open_library(f.snxlib.clone())
        .expect("mount library");
    let id = app.document_state.mint_project_id();
    app.document_state.projects.push(LoadedProject {
        id,
        path: project.clone(),
        data,
        pending_libraries: Default::default(),
        case_fold: Default::default(),
        case_probed: false,
        case_decided: false,
    });
    app.document_state.active_project = Some(id);
    let root = dir.join("root.snxsch");
    let amp = dir.join("amp.snxsch");
    for (path, sheet, title) in [(&root, root_sheet, "root"), (&amp, amp_sheet, "amp")] {
        let engine = signex_engine::Engine::new_with_path(sheet, Some(path.clone())).unwrap();
        app.document_state.engines.insert(path.clone(), engine);
        app.document_state.tabs.push(TabInfo {
            title: title.to_string(),
            path: path.clone(),
            project_id: Some(id),
            kind: TabKind::Schematic,
        });
    }
    app.document_state.active_tab = 0;
    app.document_state.active_path = Some(root.clone());
    Rig {
        app,
        f,
        root,
        amp,
        buf: dir.join("buf.snxsch"),
        project,
        _tmp: tmp,
    }
}

/// The body ref the one part of the sheet at `path` draws with, if open.
fn body_ref(app: &Signex, path: &Path) -> Option<String> {
    app.document_state
        .engines
        .get(path)
        .map(|engine| engine.document().symbols[0].body_ref.clone())
}

fn pins(app: &Signex, path: &Path) -> usize {
    let sheet = app.document_state.engines[path].document();
    sheet.body_of(&sheet.symbols[0]).expect("body").pins.len()
}

/// Edit the library symbol and click Update from library on the root's U1;
/// the worker's completions, not yet given to `update`.
fn read_update(rig: &mut Rig) -> Vec<Message> {
    edit_library_symbol(&rig.f, add_pin);
    let id = doc(&rig.app).symbols[0].uuid;
    check_drift(&mut rig.app);
    let task = rig.app.update(Message::Dock(DockMessage::Panel(
        PanelMsg::UpdateSymbolFromLibrary(id),
    )));
    run_task(task)
}

/// Give the worker's completions to `update`, and the completion of the
/// closed sheets' second stat that each returns.
fn apply(app: &mut Signex, completions: Vec<Message>) {
    for message in completions {
        let task = app.update(message);
        for message in run_task(task) {
            let _ = app.update(message);
        }
    }
}

/// Edit the library symbol and click Update from library on the root's U1.
fn update_from_library(rig: &mut Rig) {
    let completions = read_update(rig);
    apply(&mut rig.app, completions);
}

fn files(rig: &Rig) -> Vec<Vec<u8>> {
    [&rig.root, &rig.amp, &rig.buf, &rig.project]
        .iter()
        .map(|p| std::fs::read(p).unwrap())
        .collect()
}

#[test]
fn one_update_changes_every_placement_on_every_sheet_as_one_undo_group() {
    let mut rig = rig();
    let old = body_ref(&rig.app, &rig.root).unwrap();
    let old_pins = pins(&rig.app, &rig.root);
    let on_disk = files(&rig);

    update_from_library(&mut rig);

    let new = body_ref(&rig.app, &rig.root).unwrap();
    assert_ne!(new, old, "the root moved to the library's body");
    assert_eq!(pins(&rig.app, &rig.root), old_pins + 1);
    assert_eq!(body_ref(&rig.app, &rig.amp).as_deref(), Some(new.as_str()));
    assert_eq!(
        body_ref(&rig.app, &rig.buf).as_deref(),
        Some(new.as_str()),
        "the closed child is loaded and moved"
    );
    let lib_id = doc(&rig.app).symbols[0].lib_id.clone();
    let table = &rig.app.document_state.projects[0].data.lib_symbols;
    assert_eq!(table.current_ref(&lib_id), Some(new.as_str()));
    assert!(table.get(&new).is_some());
    assert_eq!(files(&rig), on_disk, "nothing is written until a save");
    let unsaved = rig.app.document_state.dirty_document_paths();
    for path in [&rig.root, &rig.amp, &rig.buf] {
        assert!(unsaved.contains(path), "{} is unsaved", path.display());
    }

    settle(&mut rig.app, Message::Edit(EditMsg::Undo));
    assert_eq!(body_ref(&rig.app, &rig.root).as_deref(), Some(old.as_str()));
    assert_eq!(body_ref(&rig.app, &rig.amp).as_deref(), Some(old.as_str()));
    let buf = body_ref(&rig.app, &rig.buf);
    assert!(
        buf.is_none() || buf.as_deref() == Some(old.as_str()),
        "the closed child is back as read: {buf:?}"
    );
}

/// A closed sheet whose file changes after the worker read it (another
/// in-app write, another tool) is never installed from the stale copy: the
/// whole Update is refused and nothing moves, so a later Save All cannot
/// write the old copy over the newer file.
#[test]
fn a_closed_sheet_changed_after_the_read_refuses_the_whole_update() {
    let mut rig = rig();
    let old = body_ref(&rig.app, &rig.root).unwrap();
    let completions = read_update(&mut rig);
    let mut newer = std::fs::read_to_string(&rig.buf).unwrap();
    newer.push_str("\n# written elsewhere while the update read the library\n");
    std::fs::write(&rig.buf, &newer).unwrap();

    apply(&mut rig.app, completions);

    assert_eq!(body_ref(&rig.app, &rig.root).as_deref(), Some(old.as_str()));
    assert_eq!(body_ref(&rig.app, &rig.amp).as_deref(), Some(old.as_str()));
    assert!(
        body_ref(&rig.app, &rig.buf).is_none(),
        "the stale copy of the closed sheet is not loaded"
    );
    let unsaved = rig.app.document_state.dirty_document_paths();
    for path in [&rig.root, &rig.amp, &rig.buf] {
        assert!(!unsaved.contains(path), "{} changed", path.display());
    }
    assert_eq!(std::fs::read_to_string(&rig.buf).unwrap(), newer);
}

/// The child sheet the root places twice is one file: its part is moved once
/// and one engine holds it.
#[test]
fn a_child_sheet_placed_twice_is_updated_once() {
    let mut rig = rig();
    update_from_library(&mut rig);
    let held: Vec<&PathBuf> = rig
        .app
        .document_state
        .engines
        .keys()
        .filter(|p| p.file_name() == rig.buf.file_name())
        .collect();
    assert_eq!(held, [&rig.buf], "one engine for the file");
    let buf = rig.app.document_state.engines[&rig.buf].document();
    assert_eq!(buf.symbols.len(), 1);
    assert_eq!(buf.lib_symbols.len(), 1, "the old body is gone from it");
}

fn logged(needle: &str) -> usize {
    signex_app::diagnostics::recent_entries()
        .iter()
        .filter(|e| {
            e.message
                .replace(['\u{2068}', '\u{2069}'], "")
                .contains(needle)
        })
        .count()
}

/// #3301: an open read-only sheet behind the library is left as it was with
/// a Messages line, as a closed one is; when it is the only other sheet
/// behind, the Update is still the project's, not reported as one sheet's.
#[test]
fn an_open_read_only_sheet_is_reported_and_the_update_stays_the_projects() {
    let mut rig = rig();
    // buf no longer places the part: amp is the only other sheet behind.
    let empty = SnxSchematic::new(SchematicSheet::default())
        .write_string()
        .unwrap();
    std::fs::write(&rig.buf, empty).unwrap();
    let engine = rig.app.document_state.engines.get_mut(&rig.amp).unwrap();
    let mut read_only = engine.document().clone();
    read_only.unknown.newer_minor_source = Some("snxsch/1.99".into());
    engine.set_document(read_only);
    let old = body_ref(&rig.app, &rig.amp).unwrap();
    let left = format!("left {} as it was: it is read-only", rig.amp.display());
    let done = "changed on 1 sheet of the project";
    let (left_before, done_before) = (logged(&left), logged(done));

    update_from_library(&mut rig);

    assert_ne!(body_ref(&rig.app, &rig.root).unwrap(), old, "root moved");
    assert_eq!(body_ref(&rig.app, &rig.amp).as_deref(), Some(old.as_str()));
    assert_eq!(
        logged(&left),
        left_before + 1,
        "the read-only sheet is named"
    );
    assert!(
        logged(done) > done_before,
        "reported as the project's Update"
    );
    let lib_id = doc(&rig.app).symbols[0].lib_id.clone();
    let new = body_ref(&rig.app, &rig.root).unwrap();
    let table = &rig.app.document_state.projects[0].data.lib_symbols;
    assert_eq!(table.current_ref(&lib_id), Some(new.as_str()));
}

/// The existing out-of-order rule: a sheet edited after the Update holds the
/// grouped undo back, and nothing moves.
#[test]
fn a_sheet_edited_after_the_update_refuses_the_grouped_undo() {
    let mut rig = rig();
    update_from_library(&mut rig);
    let new = body_ref(&rig.app, &rig.root).unwrap();
    rig.app
        .document_state
        .engines
        .get_mut(&rig.amp)
        .unwrap()
        .execute(signex_engine::Command::PlaceWireSegment {
            wire: Wire {
                start: Point::new(0.0, 0.0),
                end: Point::new(10.0, 0.0),
                ..Default::default()
            },
        })
        .unwrap();

    settle(&mut rig.app, Message::Edit(EditMsg::Undo));
    assert_eq!(body_ref(&rig.app, &rig.root).as_deref(), Some(new.as_str()));
    assert_eq!(body_ref(&rig.app, &rig.amp).as_deref(), Some(new.as_str()));
    assert_eq!(body_ref(&rig.app, &rig.buf).as_deref(), Some(new.as_str()));
    let amp = rig.app.document_state.engines[&rig.amp].document();
    assert_eq!(amp.wires.len(), 1, "the later edit stays");
}

/// The first save embeds (the project file does not hold the body yet) and
/// writes the table into the project file; the next writes refs only, and
/// the sheet read back takes its body from the project file.
#[test]
fn a_project_sheet_writes_refs_only_once_the_project_file_holds_its_bodies() {
    let mut rig = rig();
    let key = body_ref(&rig.app, &rig.root).unwrap();
    settle(&mut rig.app, Message::File(FileMsg::Save));
    let first = std::fs::read_to_string(&rig.root).unwrap();
    assert!(first.starts_with("format = \"snxsch/1.1\""), "{first}");
    let saved: serde_json::Value =
        serde_json::from_slice(&std::fs::read(&rig.project).unwrap()).unwrap();
    assert_eq!(saved["format"], serde_json::json!("snxprj/1.3"));
    assert!(
        saved["lib_symbols"]["bodies"].get(&key).is_some(),
        "{saved}"
    );

    settle(&mut rig.app, Message::File(FileMsg::Save));
    let second = std::fs::read_to_string(&rig.root).unwrap();
    assert!(second.starts_with("format = \"snxsch/1.6\""), "{second}");
    assert!(second.contains("body_table = \"Proj.snxprj\""), "{second}");
    // No body is written: the empty `[extras.sheet.lib_symbols]` table a
    // sheet with child sheets always carries holds no entry (#2212).
    assert!(!second.contains("[extras.sheet.lib_symbols."), "{second}");

    let mut back = SnxSchematic::parse(&second).unwrap().sheet;
    assert!(back.lib_symbols.is_empty(), "the file holds no body");
    assert!(back.is_read_only(), "no bodies until its project is read");
    let table = signex_types::project::parse_project(&rig.project)
        .unwrap()
        .lib_symbols;
    table.hydrate(&mut back);
    let live = rig.app.document_state.engines[&rig.root].document();
    assert_eq!(
        back.body_of(&back.symbols[0]),
        live.body_of(&live.symbols[0])
    );
}
