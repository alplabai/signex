//! What a Save writes: each test opens its documents first and says what is
//! in view.

use std::path::{Path, PathBuf};

use signex_engine::pcb::BoardEngine;
use signex_library::{Footprint, FootprintFile, Symbol, SymbolFile};

use super::{
    DraftFile, DraftSave, HeldSave, InView, NamedSave, SavePressed, TabSaveStep, named_save,
    plan_draft_save,
};
use crate::app::board_reuse::tests::board;
use crate::app::command::queries::tests::{app_with, path};
use crate::app::core::loaded_project::LoadedProject;
use crate::app::handlers::menu::export::tests::app_workspace;
use crate::app::{FootprintDocument, ProjectId, Signex, SymbolDocument, TabKind};

/// The sheets `a`, in view, and `b`, and the board `board.snxpcb`, which the
/// second of two open projects names.
struct Scene {
    app: Signex,
    in_view: ProjectId,
    naming: ProjectId,
}

const BOARD: &str = "board.snxpcb";

fn scene() -> Scene {
    let mut app = app_with(&[("b.snxsch", 101), ("a.snxsch", 100)]);
    let engine = BoardEngine::new(board(), 1);
    (app.document_state)
        .push_pcb_tab("board".into(), path(BOARD), None, engine)
        .expect("the path holds no board");
    let in_view = add_project(&mut app, "/w", None);
    let folder = path(BOARD);
    let folder = folder.parent().expect("a folder").display().to_string();
    let naming = add_project(&mut app, &folder, Some(BOARD));
    let docs = &app.document_state;
    assert!(docs.engines.contains_key(&path("a.snxsch")));
    assert!(docs.board_engine(&path(BOARD)).is_some());
    assert_eq!(docs.projects.len(), 2);
    Scene {
        app,
        in_view,
        naming,
    }
}

fn add_project(app: &mut Signex, folder: &str, pcb_file: Option<&str>) -> ProjectId {
    let id = app.document_state.mint_project_id();
    let mut made = app_workspace(folder, &[]);
    let mut project: LoadedProject = made.document_state.projects.remove(0);
    project.id = id;
    project.data.pcb_file = pcb_file.map(Into::into);
    app.document_state.projects.push(project);
    id
}

impl Scene {
    fn plan(&self, tab: &TabKind, tab_path: &Path, in_view: InView<'_>) -> Vec<TabSaveStep> {
        (self.app.document_state).plan_tab_save(Some((tab, tab_path)), in_view)
    }
}

#[test]
fn a_board_and_each_of_its_pages_save_the_board_after_the_sheet_in_view() {
    let scene = scene();
    let (sheet, board) = (path("a.snxsch"), path(BOARD));
    let in_view = InView {
        sheet: Some(&sheet),
        project: Some(scene.in_view),
    };
    for tab in [
        TabKind::Pcb,
        TabKind::LayerStack,
        TabKind::PolygonManager,
        TabKind::LengthMatching,
    ] {
        let want = [
            TabSaveStep::Sheet(sheet.clone()),
            TabSaveStep::Board(board.clone()),
            TabSaveStep::Project(scene.in_view),
            TabSaveStep::Project(scene.naming),
        ];
        assert_eq!(scene.plan(&tab, &board, in_view), want, "{tab:?}");
    }
}

#[test]
fn the_project_in_view_is_saved_once_when_it_names_the_board() {
    let scene = scene();
    let in_view = InView {
        sheet: None,
        project: Some(scene.naming),
    };
    let want = [
        TabSaveStep::Board(path(BOARD)),
        TabSaveStep::Project(scene.naming),
    ];
    assert_eq!(scene.plan(&TabKind::Pcb, &path(BOARD), in_view), want);
}

/// A notebook answers Ctrl+S itself; what comes past it saves the project in
/// view, and no file of the notebook's own.
#[test]
fn a_notebook_tab_saves_the_project_in_view() {
    let scene = scene();
    let in_view = InView {
        sheet: None,
        project: Some(scene.in_view),
    };
    let tab = TabKind::Notebook(scene.naming);
    let steps = scene.plan(&tab, &path("design.snxnbk"), in_view);
    assert_eq!(steps, [TabSaveStep::Project(scene.in_view)]);
}

#[test]
fn only_a_refused_sheet_ends_the_save() {
    let scene = scene();
    for (step, ends) in [
        (TabSaveStep::Sheet(path("a.snxsch")), true),
        (TabSaveStep::Board(path(BOARD)), false),
        (TabSaveStep::Draft(path("a.snxsym")), false),
        (TabSaveStep::Project(scene.in_view), false),
    ] {
        assert_eq!(step.refusal_ends_the_save(), ends, "{step:?}");
    }
}

/// The project in view is the one saved, also when another owns the file.
#[test]
fn a_symbol_or_footprint_saves_the_project_in_view_beside_it() {
    let scene = scene();
    for file in ["a.snxsym", "a.snxfpt"] {
        let folder = scene.app.document_state.projects[1].dir();
        assert_eq!(path(file).parent(), Some(folder), "the other owns it");

        let plan = plan_draft_save(path(file), DraftFile::OnDisk, Some(scene.in_view));

        let want = vec![
            TabSaveStep::Draft(path(file)),
            TabSaveStep::Project(scene.in_view),
        ];
        assert_eq!(plan, DraftSave::Write(want), "{file}");
    }
}

#[test]
fn a_symbol_with_no_file_is_asked_for_a_name_and_nothing_is_written() {
    let scene = scene();
    let plan = plan_draft_save(path("a.snxsym"), DraftFile::Missing, Some(scene.in_view));
    assert_eq!(plan, DraftSave::AskName(path("a.snxsym")));
}

#[test]
fn save_lands_the_typed_values_of_the_sheet_in_view_whatever_tab_is_in_front() {
    let scene = scene();
    let docs = &scene.app.document_state;
    let board_tab = (docs.tabs.iter())
        .position(|tab| matches!(tab.kind, TabKind::Pcb))
        .expect("the board's tab");
    let sheet = path("a.snxsch");

    let SavePressed { typed_values, tab } = docs.save_pressed(Some(&sheet), board_tab);
    assert_eq!(typed_values, Some(sheet.clone()));
    let (kind, tab_path) = tab.expect("a tab is in front");
    assert!(matches!(kind, TabKind::Pcb));
    assert_eq!(tab_path, path(BOARD));

    let past_the_last = docs.tabs.len();
    let SavePressed { typed_values, tab } = docs.save_pressed(Some(&sheet), past_the_last);
    assert_eq!(typed_values, Some(sheet));
    assert!(tab.is_none());
}

#[test]
fn a_save_by_command_goes_by_what_holds_the_document() {
    let Scene { mut app, .. } = scene();
    let (symbol, footprint) = (path("s.snxsym"), path("f.snxfpt"));
    let file = SymbolFile::from_symbol(Symbol::empty("s"));
    let docs = &mut app.document_state;
    (docs.symbol_editors).insert(symbol.clone(), SymbolDocument::new(symbol.clone(), file));
    let file = FootprintFile::from_footprint(Footprint::empty("f"));
    let editor = FootprintDocument::new(footprint.clone(), file);
    (docs.footprint_editors).insert(footprint.clone(), editor);

    let entries = app.document_state.all_document_entries(&[]);
    let saved_as = |file: PathBuf| {
        let mut named = entries.iter().filter(|e| e.path.as_ref() == Some(&file));
        named_save(named.next().expect("listed"))
    };
    for (file, by) in [
        (path(BOARD), HeldSave::Board),
        (symbol, HeldSave::Primitive),
        (footprint, HeldSave::Primitive),
        (path("a.snxsch"), HeldSave::AtPath),
        (
            app.document_state.projects[0].path.clone(),
            HeldSave::AtPath,
        ),
    ] {
        let want = NamedSave::Held {
            path: file.clone(),
            by,
        };
        assert_eq!(saved_as(file), want);
    }
}

/// A sheet its project lists and nobody opened has nothing to save.
#[test]
fn a_document_nothing_holds_is_not_saved_by_command() {
    let app = app_workspace("/w", &["root.snxsch"]);
    let entries = app.document_state.all_document_entries(&[]);
    let sheet = (entries.iter())
        .find(|entry| (entry.path.as_deref()).is_some_and(|p| p.ends_with("root.snxsch")))
        .expect("the project lists it");
    assert!(sheet.key.is_none(), "it is not open");
    assert_eq!(named_save(sheet), NamedSave::NotLoaded);
}
