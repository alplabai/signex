//! Guards for what Ctrl+S, Save As and the File menu rows do per document
//! kind, in the main window and in an undocked one. They pin today's answers
//! so that routing the save through the `DocumentKey` (#661) is provably
//! behaviour-preserving.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use super::{Kind, fixture, tab};
use crate::app::command::{CommandArgs, is_enabled};
use crate::app::path_ops::settle_task;
use crate::app::state::WindowKind;
use crate::app::{CaseFold, FileMsg, Message, Signex, TabInfo, TabKind};
use crate::keymap::AppCommandId;

const OLD: &[u8] = b"OLD";

fn command(id: &str) -> AppCommandId {
    AppCommandId::new(id).unwrap()
}

pub(super) fn board() -> signex_types::pcb::PcbBoard {
    signex_types::pcb::PcbBoard {
        sketch: None,
        stackup: None,
        rooms: Vec::new(),
        options: Default::default(),
        unknown: Default::default(),
        uuid: uuid::Uuid::nil(),
        version: 1,
        generator: "signex-test".into(),
        thickness: 1.6,
        outline: vec![],
        layers: vec![],
        setup: None,
        nets: vec![],
        footprints: vec![],
        segments: vec![],
        vias: vec![],
        zones: vec![],
        graphics: vec![],
        texts: vec![],
        free: Default::default(),
    }
}

/// The paths a fixture of `kind` keeps its document at, and the project file.
fn doc_path(app: &Signex, t: &TabInfo) -> PathBuf {
    match &t.kind {
        TabKind::Project(_) => app.document_state.projects[0].path.clone(),
        _ => t.path.clone(),
    }
}

/// What the document's file holds before the save. A primitive's file is
/// the one its editor opened (same uuids), so the save merges into it; a
/// different primitive on disk would be another program's change, which the
/// save stops for (#3197).
fn seed_bytes(app: &Signex, tab_path: &Path, kind: Kind) -> Vec<u8> {
    match kind {
        Kind::Symbol => app.document_state.symbol_editors[tab_path]
            .draft
            .file
            .to_toml_string()
            .unwrap()
            .into_bytes(),
        Kind::Footprint => app.document_state.footprint_editors[tab_path]
            .draft
            .file
            .to_toml_string()
            .unwrap()
            .into_bytes(),
        _ => OLD.to_vec(),
    }
}

/// A dirty document of `kind` (with its file holding [`OLD`] unless
/// `missing`), plus the project file, dirty or clean. The document is the
/// main window's active tab.
struct Fx {
    app: Signex,
    tab_path: PathBuf,
    project: PathBuf,
    dir: tempfile::TempDir,
}

fn setup(kind: Kind, project_dirty: bool, missing: bool) -> Fx {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir(dir.path().join("lib.snxlib")).unwrap();
    let (mut app, t) = fixture(dir.path(), kind, true);
    let project = app.document_state.projects[0].path.clone();
    std::fs::write(&project, OLD).unwrap();
    let file = doc_path(&app, &t);
    if !missing && !matches!(kind, Kind::Row) {
        std::fs::write(&file, seed_bytes(&app, &t.path, kind)).unwrap();
    }
    // The editors' dirty drafts differ from the seeded file.
    if let Some(editor) = app.document_state.symbol_editors.get_mut(&t.path) {
        editor.primitive_mut().name = "edited".into();
    }
    if let Some(editor) = app.document_state.footprint_editors.get_mut(&t.path) {
        editor.primitive_mut().name = "edited".into();
    }
    if project_dirty && !matches!(kind, Kind::Project) {
        app.document_state.mark_document_dirty(&project);
    }
    let id = app.document_state.projects[0].id;
    app.document_state.active_project = Some(id);
    app.document_state.active_path = matches!(kind, Kind::Schematic).then(|| t.path.clone());
    let tab_path = t.path.clone();
    if matches!(kind, Kind::Pcb) {
        let engine = signex_engine::pcb::BoardEngine::new(board(), 1);
        app.document_state
            .push_pcb_tab(t.title, t.path, t.project_id, engine)
            .expect("the path holds no board");
    } else {
        app.document_state.tabs.push(t);
    }
    app.document_state.active_tab = 0;
    Fx {
        app,
        tab_path,
        project,
        dir,
    }
}

fn bytes(path: &Path) -> Option<Vec<u8>> {
    std::fs::read(path).ok()
}

/// The files that no longer hold [`OLD`] (or exist at all) after `run`.
fn written(f: &mut Fx, run: impl FnOnce(&mut Signex)) -> Vec<String> {
    let files = [
        f.dir.path().join("a.snxsch"),
        f.dir.path().join("b.snxpcb"),
        f.dir.path().join("lib.snxlib").join("s.snxsym"),
        f.dir.path().join("lib.snxlib").join("f.snxfpt"),
        f.project.clone(),
    ];
    let before: BTreeMap<_, _> = files.iter().map(|p| (p.clone(), bytes(p))).collect();
    run(&mut f.app);
    files
        .iter()
        .filter(|p| bytes(p) != before[*p])
        .map(|p| p.file_name().unwrap().to_string_lossy().into_owned())
        .collect()
}

fn ctrl_s(f: &mut Fx) -> Vec<String> {
    crate::test_adapter::saves_to_disk(&mut f.app);
    written(f, |app| {
        let task = app.update(Message::File(FileMsg::Save));
        settle_task(app, task);
    })
}

#[test]
fn ctrl_s_in_the_main_window_writes_the_active_documents_file() {
    for (kind, want) in [
        (Kind::Schematic, vec!["a.snxsch"]),
        (Kind::Pcb, vec!["b.snxpcb"]),
        (Kind::Symbol, vec!["s.snxsym"]),
        (Kind::Footprint, vec!["f.snxfpt"]),
        (Kind::Row, vec![]),
        (Kind::Project, vec!["p.snxprj"]),
    ] {
        let mut f = setup(kind, false, false);
        assert_eq!(ctrl_s(&mut f), want, "{kind:?}");
        assert!(f.app.document_view.error_notice.is_none(), "{kind:?}");
    }
}

/// Every tab but a Project tab also saves the active project when dirty.
#[test]
fn ctrl_s_also_saves_the_dirty_active_project_beside_the_document() {
    for (kind, want) in [
        (Kind::Schematic, vec!["a.snxsch", "p.snxprj"]),
        (Kind::Pcb, vec!["b.snxpcb", "p.snxprj"]),
        (Kind::Symbol, vec!["s.snxsym", "p.snxprj"]),
        (Kind::Footprint, vec!["f.snxfpt", "p.snxprj"]),
        (Kind::Row, vec!["p.snxprj"]),
    ] {
        let mut f = setup(kind, true, false);
        assert_eq!(ctrl_s(&mut f), want, "{kind:?}");
    }
}

/// A Project tab saves its own project, whichever project is the active one.
#[test]
fn ctrl_s_on_a_project_tab_saves_that_project_even_when_none_is_active() {
    let mut f = setup(Kind::Project, false, false);
    f.app.document_state.active_project = None;
    assert_eq!(ctrl_s(&mut f), ["p.snxprj"]);
}

#[test]
fn ctrl_s_on_a_library_browser_tab_saves_only_the_dirty_project() {
    for (dirty, want) in [(false, vec![]), (true, vec!["p.snxprj"])] {
        let mut f = setup(Kind::Row, false, false);
        let lib = f.dir.path().join("lib.snxlib");
        f.app.document_state.tabs[0] = tab(&lib, TabKind::LibraryBrowser(lib.clone()));
        f.app.document_state.active_path = None;
        if dirty {
            f.app.document_state.mark_document_dirty(&f.project);
        }
        assert_eq!(ctrl_s(&mut f), want, "dirty project: {dirty}");
    }
}

/// The sheet is open under two spellings with different edits, so its save is
/// refused: the project it lies in is not written alone.
#[test]
fn a_refused_sheet_stops_the_whole_ctrl_s() {
    let mut f = setup(Kind::Schematic, true, false);
    let other = signex_types::schematic::SchematicSheet {
        paper_size: "A3".into(),
        ..Default::default()
    };
    f.app.document_state.insert_engine(
        f.dir.path().join("A.snxsch"),
        signex_engine::Engine::new(other).unwrap(),
    );
    crate::test_adapter::saves_to_disk(&mut f.app);
    // A volume that folds case, whatever the one the test runs on does.
    let project = &mut f.app.document_state.projects[0];
    project.case_fold = CaseFold::from_probe(true);
    project.case_probed = true;
    project.case_decided = true;

    let wrote = written(&mut f, |app| {
        let task = app.update(Message::File(FileMsg::Save));
        settle_task(app, task);
    });
    assert_eq!(wrote, Vec::<String>::new());
    assert!(f.app.document_state.is_document_dirty(&f.tab_path));
    assert!(f.app.document_state.is_document_dirty(&f.project));
    assert!(f.app.document_view.error_notice.is_some());
}

/// A board that opened read-only is refused and said; the project beside it
/// is still written.
#[test]
fn a_refused_board_is_reported_and_the_project_is_still_saved() {
    let mut f = setup(Kind::Pcb, true, false);
    let _ = f.app.close_tab_now(0);
    let mut read_only = board();
    read_only.unknown.newer_minor_source = Some("snxpcb/1.99".into());
    let engine = signex_engine::pcb::BoardEngine::new(read_only, 1);
    let docs = &mut f.app.document_state;
    docs.push_pcb_tab("b".into(), f.tab_path.clone(), None, engine)
        .expect("the closed board let go of the path");
    docs.active_tab = 0;
    docs.mark_document_dirty(&f.tab_path);
    assert_eq!(ctrl_s(&mut f), ["p.snxprj"]);
    assert!(f.app.document_state.is_document_dirty(&f.tab_path));
    assert!(f.app.document_view.error_notice.is_some());
}

/// A project whose file a branch switch rewrote is refused and said; the
/// document is still written.
#[test]
fn a_refused_project_file_holds_nothing_else_back() {
    for (kind, want) in [(Kind::Schematic, "a.snxsch"), (Kind::Pcb, "b.snxpcb")] {
        let mut f = setup(kind, true, false);
        let docs = &mut f.app.document_state;
        docs.projects_behind_disk.insert(docs.projects[0].id);
        assert_eq!(ctrl_s(&mut f), [want], "{kind:?}");
        assert!(
            f.app.document_state.is_document_dirty(&f.project),
            "{kind:?}"
        );
        assert!(f.app.document_view.error_notice.is_some(), "{kind:?}");
    }
}

/// A New PCB is named by its own project, which need not be the active one:
/// both project files are written with the board.
#[test]
fn ctrl_s_on_a_board_also_saves_the_other_project_that_names_it() {
    let mut f = setup(Kind::Pcb, true, false);
    let elsewhere = tempfile::tempdir().unwrap();
    super::project_at(&mut f.app, elsewhere.path());
    let docs = &mut f.app.document_state;
    docs.projects[0].data.pcb_file = Some("b.snxpcb".into());
    let active = docs.projects[1].path.clone();
    docs.active_project = Some(docs.projects[1].id);
    docs.mark_document_dirty(&active);
    std::fs::write(&active, OLD).unwrap();
    assert_eq!(ctrl_s(&mut f), ["b.snxpcb", "p.snxprj"]);
    assert_ne!(bytes(&active).as_deref(), Some(OLD));
    assert!(!f.app.document_state.is_document_dirty(&active));
}

/// Ctrl+S on a symbol or footprint writes the project in view beside it, not
/// the project whose folder holds the file: that one stays unsaved.
#[test]
fn ctrl_s_on_a_library_file_saves_the_project_in_view_and_not_its_owner() {
    for (kind, want) in [(Kind::Symbol, "s.snxsym"), (Kind::Footprint, "f.snxfpt")] {
        let mut f = setup(kind, true, false);
        let elsewhere = tempfile::tempdir().unwrap();
        super::project_at(&mut f.app, elsewhere.path());
        let docs = &mut f.app.document_state;
        assert!(f.tab_path.starts_with(docs.projects[0].dir()), "the owner");
        let in_view = docs.projects[1].path.clone();
        docs.active_project = Some(docs.projects[1].id);
        docs.mark_document_dirty(&in_view);
        std::fs::write(&in_view, OLD).unwrap();

        assert_eq!(ctrl_s(&mut f), [want], "{kind:?}");
        assert_ne!(bytes(&in_view).as_deref(), Some(OLD), "{kind:?}");
        let docs = &f.app.document_state;
        assert!(!docs.is_document_dirty(&in_view), "{kind:?}");
        assert!(docs.is_document_dirty(&f.project), "{kind:?}");
    }
}

/// #4387: a board of Q opening in front of P's sheet makes Q the active
/// project, so Ctrl+S writes Q's project file and leaves P's unsaved.
#[test]
fn ctrl_s_on_a_board_just_opened_saves_its_project_and_not_the_last_active_one() {
    let mut f = setup(Kind::Schematic, true, false);
    let elsewhere = tempfile::tempdir().unwrap();
    super::project_at(&mut f.app, elsewhere.path());
    let docs = &mut f.app.document_state;
    docs.projects[1].data.pcb_file = Some("q.snxpcb".into());
    let of_q = docs.projects[1].path.clone();
    docs.mark_document_dirty(&of_q);
    let path = elsewhere.path().join("q.snxpcb");
    for file in [&of_q, &path] {
        std::fs::write(file, OLD).unwrap();
    }
    f.app.open_pcb_tab(path.clone(), "q".into(), board());
    f.app.document_state.mark_document_dirty(&path);

    assert_eq!(ctrl_s(&mut f), Vec::<String>::new(), "nothing of P");
    assert!(f.app.document_state.is_document_dirty(&f.project));
    for file in [&of_q, &path] {
        assert_ne!(bytes(file).as_deref(), Some(OLD), "{file:?}");
        assert!(!f.app.document_state.is_document_dirty(file), "{file:?}");
    }
}

/// A new symbol or footprint with no file yet asks where to save (a dialog
/// task) and writes nothing; its dirty marker stays.
#[test]
fn ctrl_s_on_an_unwritten_primitive_opens_a_dialog_and_writes_nothing() {
    for kind in [Kind::Symbol, Kind::Footprint] {
        let mut f = setup(kind, true, true);
        let mut dialog = false;
        let wrote = written(&mut f, |app| {
            let task = app.save_active_document().expect("starts");
            dialog = iced_runtime::task::into_stream(task).is_some();
        });
        assert_eq!(wrote, Vec::<String>::new(), "{kind:?}");
        assert!(dialog, "{kind:?}: the save-as dialog task");
        // Saving the missing file instead would start a write job for it.
        assert!(f.app.document_view.error_notice.is_none(), "{kind:?}");
        let saving = f.app.document_state.document_saves.is_saving(&f.tab_path);
        assert!(!saving, "{kind:?}: no write was started");
        assert!(
            f.app.document_state.is_document_dirty(&f.tab_path),
            "{kind:?}"
        );
    }
}

fn enabled(f: &Fx, id: &str, window: Option<iced::window::Id>) -> bool {
    is_enabled(&command(id), &f.app.command_context(window))
}

#[test]
fn the_save_rows_enable_by_the_active_documents_kind() {
    // (kind, save, save as) with the project clean, then dirty.
    for (kind, clean, dirty) in [
        (Kind::Schematic, (true, true), (true, true)),
        // A board with unsaved changes saves whatever the project holds
        // (Caner, #2271).
        (Kind::Pcb, (true, false), (true, false)),
        (Kind::Symbol, (true, true), (true, true)),
        (Kind::Footprint, (true, true), (true, true)),
        (Kind::Row, (false, false), (true, false)),
        (Kind::Project, (false, false), (true, false)),
    ] {
        for (project_dirty, want) in [(false, clean), (true, dirty)] {
            let f = setup(kind, project_dirty, false);
            let got = (
                enabled(&f, "save_document", None),
                enabled(&f, "save_document_as", None),
            );
            // A dirty Project tab is dirty by its own flag.
            let want = if matches!(kind, Kind::Project) && !project_dirty {
                (true, false)
            } else {
                want
            };
            assert_eq!(got, want, "{kind:?} project dirty: {project_dirty}");
        }
    }
}

fn save_as_dialog_opens(f: &mut Fx) -> bool {
    let task = f.app.save_as_dialog_for_active_tab();
    iced_runtime::task::into_stream(task).is_some()
}

#[test]
fn save_as_opens_a_dialog_for_a_sheet_a_symbol_and_a_footprint_only() {
    for (kind, want) in [
        (Kind::Schematic, true),
        (Kind::Symbol, true),
        (Kind::Footprint, true),
        (Kind::Pcb, false),
        (Kind::Row, false),
        (Kind::Project, false),
    ] {
        let mut f = setup(kind, false, false);
        assert_eq!(save_as_dialog_opens(&mut f), want, "{kind:?}");
    }
}

/// An undocked window of `kind`'s tab beside a dirty sheet in the main
/// window; Ctrl+S typed there writes only the window's own document.
fn undocked(kind: Kind) -> Fx {
    let mut f = setup(kind, false, false);
    let sheet = f.dir.path().join("main.snxsch");
    std::fs::write(&sheet, OLD).unwrap();
    f.app.document_state.insert_engine(
        sheet.clone(),
        signex_engine::Engine::new(Default::default()).unwrap(),
    );
    f.app.document_state.mark_document_dirty(&sheet);
    f.app
        .document_state
        .tabs
        .insert(0, tab(&sheet, TabKind::Schematic));
    f.app.document_state.active_tab = 0;
    f.app.document_state.active_path = Some(sheet);
    f
}

fn ctrl_s_in_window(f: &mut Fx) -> (Vec<String>, Vec<u8>) {
    let window = iced::window::Id::unique();
    f.app.ui_state.windows.insert(
        window,
        WindowKind::UndockedTab {
            path: f.tab_path.clone(),
            title: "t".into(),
        },
    );
    f.app
        .interaction_state
        .canvases
        .insert(window, crate::canvas::CanvasSlot::new());
    let main = f.dir.path().join("main.snxsch");
    crate::test_adapter::saves_to_disk(&mut f.app);
    let wrote = written(f, |app| {
        let task =
            app.dispatch_command(&command("save_document"), CommandArgs::none(), Some(window));
        settle_task(app, task);
    });
    (wrote, std::fs::read(main).unwrap())
}

#[test]
fn ctrl_s_in_an_undocked_window_writes_that_windows_document_not_the_main_one() {
    for (kind, want) in [
        (Kind::Schematic, vec!["a.snxsch"]),
        (Kind::Pcb, vec!["b.snxpcb"]),
        (Kind::Symbol, vec!["s.snxsym"]),
        (Kind::Footprint, vec!["f.snxfpt"]),
        (Kind::Project, vec!["p.snxprj"]),
    ] {
        let mut f = undocked(kind);
        let (wrote, main) = ctrl_s_in_window(&mut f);
        assert_eq!(wrote, want, "{kind:?}");
        assert_eq!(main, OLD, "{kind:?}: the main window's sheet is untouched");
        assert_eq!(f.app.document_state.active_tab, 0, "{kind:?}");
    }
}
