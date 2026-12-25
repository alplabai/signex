//! #3935 — the version a Personal-mode library save bumps (#832) reaches
//! every undo and redo step and moves the draft's revision. Before, the
//! bump changed only the current state: Undo brought back the version the
//! library had moved past, and the next save wrote that version again for
//! other content.

use signex_app::app::{
    EditMsg, FileMsg, FootprintDocument, Message, Signex, SymbolDocument, TabInfo, TabKind,
};
use signex_app::library::messages::{
    FootprintEditorMsg, LibraryMessage, PrimitiveEdit, SymbolEditorMsg,
};
use signex_library::adapters::local_git::{LibraryInitOptions, LocalGitAdapter};
use signex_library::library_file::{FORMAT_TOKEN, LibrarySection, SnxlibManifest};
use signex_library::manifest::{LibraryMode, UsersConfig, WorkflowConfig, WorkflowMode};
use signex_library::{Footprint, FootprintFile, StepAttachment, Symbol, SymbolFile};
use signex_sketch::SketchData;
use signex_sketch::entity::{Entity, EntityKind};
use signex_sketch::id::SketchEntityId;
use signex_sketch::plane::{Plane, PlaneId, PlaneKind};
use std::path::{Path, PathBuf};

struct Fixture {
    app: Signex,
    _tmp: tempfile::TempDir,
    symbol_path: PathBuf,
    footprint_path: PathBuf,
}

/// A mounted Personal-mode library holding a symbol file and a footprint
/// file, each open in an editor tab; the symbol tab is active.
fn fixture() -> Fixture {
    signex_library::git_identity::test_identity::install();
    let tmp = tempfile::tempdir().unwrap();
    let library_file = tmp.path().join("Lib").join("Lib.snxlib");
    let manifest = SnxlibManifest {
        format: FORMAT_TOKEN.into(),
        library_id: uuid::Uuid::now_v7(),
        library: LibrarySection {
            name: "Lib".into(),
            description: None,
            ..Default::default()
        },
        mode: LibraryMode::default(),
        workflow: WorkflowConfig {
            mode: WorkflowMode::Personal,
            ..WorkflowConfig::default()
        },
        users: UsersConfig::default(),
        classes: Vec::new(),
    };
    LocalGitAdapter::init(&library_file, manifest, LibraryInitOptions::default()).unwrap();
    let folder = library_file.parent().unwrap();

    let symbol_path = folder.join("symbols").join("one.snxsym");
    std::fs::create_dir_all(symbol_path.parent().unwrap()).unwrap();
    let symbols = SymbolFile::from_symbol(Symbol::empty("A"));
    std::fs::write(&symbol_path, symbols.to_toml_string().unwrap()).unwrap();

    let footprint_path = folder.join("footprints").join("one.snxfpt");
    std::fs::create_dir_all(footprint_path.parent().unwrap()).unwrap();
    let footprints = FootprintFile::from_footprint(Footprint::empty("F"));
    std::fs::write(&footprint_path, footprints.to_toml_string().unwrap()).unwrap();

    let (mut app, _t) = Signex::new();
    app.library.open_library(library_file).unwrap();
    let document = &mut app.document_state;
    document.footprint_editors.insert(
        footprint_path.clone(),
        FootprintDocument::new(footprint_path.clone(), footprints),
    );
    document.symbol_editors.insert(
        symbol_path.clone(),
        SymbolDocument::new(symbol_path.clone(), symbols),
    );
    for (path, kind) in [
        (&symbol_path, TabKind::SymbolEditor(symbol_path.clone())),
        (
            &footprint_path,
            TabKind::FootprintEditor(footprint_path.clone()),
        ),
    ] {
        document.tabs.push(TabInfo {
            title: "one".into(),
            path: path.clone(),
            project_id: None,
            kind,
        });
    }
    document.active_tab = 0;
    Fixture {
        app,
        _tmp: tmp,
        symbol_path,
        footprint_path,
    }
}

fn edit(app: &mut Signex, path: &Path, msg: PrimitiveEdit) {
    let _ = app.update(Message::Library(LibraryMessage::PrimitiveEditorEvent {
        path: path.to_path_buf(),
        msg,
    }));
}

fn save(app: &mut Signex) {
    crate::settle_support::settle(app, Message::File(FileMsg::Save));
}

fn undo(app: &mut Signex) {
    let _ = app.update(Message::Edit(EditMsg::Undo));
}

fn redo(app: &mut Signex) {
    let _ = app.update(Message::Edit(EditMsg::Redo));
}

/// Symbol `A` in the editor: (pins, version, dirty).
fn symbol_state(f: &Fixture) -> (usize, String, bool) {
    let editor = &f.app.document_state.symbol_editors[&f.symbol_path];
    let a = &editor.draft.file.symbols[0];
    (a.pins.len(), a.version.clone(), editor.is_dirty())
}

fn symbol_on_disk(f: &Fixture) -> (usize, String) {
    let text = std::fs::read_to_string(&f.symbol_path).unwrap();
    let file = SymbolFile::from_toml_str(&text).unwrap();
    (file.symbols[0].pins.len(), file.symbols[0].version.clone())
}

#[test]
fn undo_after_a_symbol_save_keeps_the_bumped_version_and_the_next_save_moves_on() {
    let mut f = fixture();
    let path = f.symbol_path.clone();
    edit(
        &mut f.app,
        &path,
        PrimitiveEdit::Symbol(SymbolEditorMsg::AddPin { x: 0.0, y: 0.0 }),
    );
    let edited = f.app.document_state.symbol_editors[&path].draft.revision();
    save(&mut f.app);
    assert_eq!(symbol_on_disk(&f), (1, "0.0.2".into()), "the save bumps");
    assert_eq!(symbol_state(&f), (1, "0.0.2".into(), false));
    assert_ne!(
        f.app.document_state.symbol_editors[&path].draft.revision(),
        edited,
        "the bump changed the draft, so its revision moves"
    );

    undo(&mut f.app);
    assert_eq!(
        symbol_state(&f),
        (0, "0.0.2".into(), true),
        "undo takes the pin back, not the version the library moved past"
    );
    redo(&mut f.app);
    assert_eq!(
        symbol_state(&f),
        (1, "0.0.2".into(), false),
        "redo returns to what is on disk, and reads clean"
    );

    undo(&mut f.app);
    save(&mut f.app);
    assert_eq!(
        symbol_on_disk(&f),
        (0, "0.0.3".into()),
        "the undone content is a new version, never 0.0.2 again"
    );
}

/// An edit made while the write runs: the saved depth keeps the bump, so
/// undoing to it reproduces the file and reads clean.
#[test]
fn undo_of_an_edit_made_during_the_symbol_write_reads_clean_at_the_saved_state() {
    let mut f = fixture();
    let path = f.symbol_path.clone();
    edit(
        &mut f.app,
        &path,
        PrimitiveEdit::Symbol(SymbolEditorMsg::AddPin { x: 0.0, y: 0.0 }),
    );
    signex_app::test_adapter::saves_to_disk(&mut f.app);
    let write = f.app.update(Message::File(FileMsg::Save));
    edit(
        &mut f.app,
        &path,
        PrimitiveEdit::Symbol(SymbolEditorMsg::AddPin { x: 5.0, y: 0.0 }),
    );
    crate::settle_support::settle_task(&mut f.app, write);
    assert_eq!(
        symbol_on_disk(&f),
        (1, "0.0.2".into()),
        "the write holds one pin"
    );
    assert_eq!(
        symbol_state(&f),
        (2, "0.0.2".into(), true),
        "the later pin is unsaved, at the bumped version"
    );

    undo(&mut f.app);
    assert_eq!(
        symbol_state(&f),
        (1, "0.0.2".into(), false),
        "undo to the saved depth is the file on disk, so it reads clean"
    );
    assert_eq!(symbol_on_disk(&f), (1, "0.0.2".into()));
    let editor = &f.app.document_state.symbol_editors[&path];
    assert!(
        editor
            .draft
            .file
            .changed_since(&editor.draft.baseline)
            .is_empty(),
        "nothing differs from what the save wrote"
    );

    redo(&mut f.app);
    assert_eq!(symbol_state(&f), (2, "0.0.2".into(), true));
}

#[test]
fn undo_after_a_footprint_save_keeps_the_bumped_version() {
    let mut f = fixture();
    f.app.document_state.active_tab = 1;
    let path = f.footprint_path.clone();
    edit(
        &mut f.app,
        &path,
        PrimitiveEdit::Footprint(FootprintEditorMsg::SetName("F-edited".into())),
    );
    let edited = f.app.document_state.footprint_editors[&path]
        .draft
        .revision();
    save(&mut f.app);
    let state = |f: &Fixture| {
        let editor = &f.app.document_state.footprint_editors[&path];
        let footprint = &editor.draft.file.footprints[0];
        (
            footprint.name.clone(),
            footprint.version.clone(),
            editor.is_dirty(),
        )
    };
    assert_eq!(state(&f), ("F-edited".into(), "0.0.2".into(), false));
    assert_ne!(
        f.app.document_state.footprint_editors[&path]
            .draft
            .revision(),
        edited,
        "the bump changed the draft, so its revision moves"
    );

    undo(&mut f.app);
    assert_eq!(state(&f), ("F".into(), "0.0.2".into(), true));
    redo(&mut f.app);
    assert_eq!(state(&f), ("F-edited".into(), "0.0.2".into(), false));
}

/// `footprint` replaces `F`, on disk and in its editor, attaching a STEP
/// model the library keeps only in `step/`, so a save embeds it (#3107).
/// Returns its hash.
fn attach_step_model(f: &mut Fixture, mut footprint: Footprint) -> String {
    let step = b"ISO-10303-21;\nDATA;\nENDSEC;\nEND-ISO-10303-21;\n".to_vec();
    let hash = signex_library::step_model_hash(&step);
    let library_dir = f.footprint_path.parent().unwrap().parent().unwrap();
    let step_file = library_dir.join("step").join(format!("{hash}.step"));
    std::fs::create_dir_all(step_file.parent().unwrap()).unwrap();
    std::fs::write(&step_file, &step).unwrap();
    footprint.step_attachment = Some(StepAttachment {
        content_hash: hash.clone(),
        filename: "m.step".into(),
        offset_xyz: [0.0; 3],
        rotation_xyz: [0.0; 3],
    });
    let file = FootprintFile::from_footprint(footprint);
    std::fs::write(&f.footprint_path, file.to_toml_string().unwrap()).unwrap();
    let path = f.footprint_path.clone();
    f.app
        .document_state
        .footprint_editors
        .insert(path.clone(), FootprintDocument::new(path, file));
    hash
}

fn footprint_on_disk(f: &Fixture) -> FootprintFile {
    FootprintFile::from_bytes(&std::fs::read(&f.footprint_path).unwrap()).unwrap()
}

/// An edit made while a footprint write runs: the saved depth keeps the
/// bump and the models the write embedded, so undoing to it reproduces the
/// file, reads clean, and a Save As from it would not drop the models.
#[test]
fn undo_of_an_edit_made_during_the_footprint_write_reads_clean_at_the_saved_state() {
    let mut f = fixture();
    f.app.document_state.active_tab = 1;
    let hash = attach_step_model(&mut f, Footprint::empty("F"));
    let path = f.footprint_path.clone();
    edit(
        &mut f.app,
        &path,
        PrimitiveEdit::Footprint(FootprintEditorMsg::SetName("F-edited".into())),
    );
    signex_app::test_adapter::saves_to_disk(&mut f.app);
    let write = f.app.update(Message::File(FileMsg::Save));
    edit(
        &mut f.app,
        &path,
        PrimitiveEdit::Footprint(FootprintEditorMsg::AddPad {
            x_mm: 0.0,
            y_mm: 0.0,
        }),
    );
    crate::settle_support::settle_task(&mut f.app, write);
    let disk = footprint_on_disk(&f);
    assert!(
        disk.models.get(&hash).is_some(),
        "the write embeds the model"
    );
    assert_eq!(disk.footprints[0].name, "F-edited");
    assert_eq!(disk.footprints[0].version, "0.0.2");
    assert!(
        f.app.document_state.footprint_editors[&path].is_dirty(),
        "the pad placed during the write is unsaved"
    );

    undo(&mut f.app);
    let editor = &f.app.document_state.footprint_editors[&path];
    assert!(
        !editor.is_dirty(),
        "undo to the saved depth is the file on disk, so it reads clean"
    );
    assert!(
        editor
            .draft
            .file
            .changed_since(&editor.draft.baseline)
            .is_empty(),
        "nothing differs from what the save wrote"
    );
    assert_eq!(editor.draft.file.footprints[0].version, "0.0.2");
    assert_eq!(
        editor.draft.file.models, disk.models,
        "the saved step holds the models the file on disk holds"
    );

    redo(&mut f.app);
    assert!(f.app.document_state.footprint_editors[&path].is_dirty());
}

/// Footprint `F` with a sketch holding one free Point at the origin, the
/// Point returned.
fn one_point_footprint() -> (Footprint, SketchEntityId) {
    let (plane, point) = (PlaneId::new(), SketchEntityId::new());
    let mut footprint = Footprint::empty("F");
    footprint.sketch = Some(SketchData {
        planes: vec![Plane {
            id: plane,
            kind: PlaneKind::BoardTop,
        }],
        entities: vec![Entity::new(
            point,
            plane,
            EntityKind::Point { x: 0.0, y: 0.0 },
        )],
        ..SketchData::default()
    });
    (footprint, point)
}

/// A sketch drag ticks while the footprint write runs, and its solve lands
/// after the write: the step the accepted solve keeps for the drag is the
/// saved state, so it carries the bumped version and the embedded model,
/// and Undo to it reads clean as the file on disk.
#[test]
fn undo_of_a_drag_whose_solve_lands_after_the_footprint_write_reads_clean_at_the_saved_state() {
    let mut f = fixture();
    f.app.document_state.active_tab = 1;
    let (footprint, point) = one_point_footprint();
    let hash = attach_step_model(&mut f, footprint);
    let path = f.footprint_path.clone();
    edit(
        &mut f.app,
        &path,
        PrimitiveEdit::Footprint(FootprintEditorMsg::SetName("F-edited".into())),
    );
    signex_app::test_adapter::saves_to_disk(&mut f.app);
    let write = f.app.update(Message::File(FileMsg::Save));
    let solve = f
        .app
        .update(Message::Library(LibraryMessage::PrimitiveEditorEvent {
            path: path.clone(),
            msg: PrimitiveEdit::Footprint(FootprintEditorMsg::SketchMovePoint {
                id: point,
                dx: 1.0,
                dy: 0.0,
            }),
        }));
    assert!(
        f.app.document_state.footprint_editors[&path]
            .draft
            .content
            .sketch_solve
            .is_solve_owed(),
        "the drag's solve is still out"
    );
    crate::settle_support::settle_task(&mut f.app, write);
    assert!(
        f.app.document_state.footprint_editors[&path]
            .draft
            .content
            .sketch_solve
            .is_solve_owed(),
        "the write left the drag's solve out"
    );
    let disk = footprint_on_disk(&f);
    assert!(
        disk.models.get(&hash).is_some(),
        "the write embeds the model"
    );
    assert_eq!(disk.footprints[0].version, "0.0.2");
    crate::settle_support::settle_task(&mut f.app, solve);
    let editor = &f.app.document_state.footprint_editors[&path];
    assert!(!editor.draft.content.sketch_solve.is_solve_owed());
    assert!(editor.is_dirty(), "the drag is unsaved");

    undo(&mut f.app);
    let editor = &f.app.document_state.footprint_editors[&path];
    let saved = &editor.draft.file;
    assert_eq!(saved.footprints[0].name, "F-edited");
    assert_eq!(
        saved.footprints[0].version, "0.0.2",
        "the drag's kept step is the saved state, at the bumped version"
    );
    assert_eq!(
        saved.models, disk.models,
        "and it holds the model the file on disk holds"
    );
    assert!(!editor.is_dirty(), "so it reads clean");
    assert!(saved.changed_since(&editor.draft.baseline).is_empty());

    redo(&mut f.app);
    assert!(f.app.document_state.footprint_editors[&path].is_dirty());
}
