//! #2696: the Projects page reads each project's sheet and board counts,
//! and the project hint reads the project's recent documents, both off the
//! UI thread.

use std::path::{Path, PathBuf};

use crate::app::path_ops::settle;
use crate::app::{FileMsg, Message, Signex, TabKind};
use crate::recent_projects::RecentProjects;
use crate::start_screen::{
    ProjectCounts, RecentDocument, RecentDocumentKind, StartPage, StartScreenMsg, message,
    newest_documents, project_documents, read_modified, read_project_counts,
};

fn project_file(dir: &Path, name: &str, body: &str) -> PathBuf {
    let path = dir.join(name);
    std::fs::write(&path, body).expect("project file");
    RecentProjects::spelling_of(&path)
}

fn counts(sheets: usize, boards: usize) -> Option<ProjectCounts> {
    Some(ProjectCounts { sheets, boards })
}

const SIX_AND_ONE: &str = r#"{"name":"six","dir":"","schematic_root":"a.snxsch",
    "pcb_file":"six.snxpcb","sheets":[
    {"name":"a","filename":"a.snxsch"},{"name":"b","filename":"b.snxsch"},
    {"name":"c","filename":"c.snxsch"},{"name":"d","filename":"d.snxsch"},
    {"name":"e","filename":"e.snxsch"},{"name":"f","filename":"f.snxsch"}]}"#;
const ROOT_ONLY: &str = r#"{"name":"root","dir":"","schematic_root":"root.snxsch",
    "pcb_file":null}"#;

#[test]
fn the_counts_are_the_listed_sheets_and_the_board() {
    let dir = tempfile::tempdir().expect("tempdir");
    let six = project_file(dir.path(), "six.snxprj", SIX_AND_ONE);
    let root = project_file(dir.path(), "root.snxprj", ROOT_ONLY);
    let bad = project_file(dir.path(), "bad.snxprj", "{ broken");
    let gone = dir.path().join("gone.snxprj");
    let paths = vec![six.clone(), root.clone(), bad.clone(), gone.clone()];
    let read = read_project_counts(paths);
    assert_eq!(
        read,
        [
            (six, counts(6, 1)),
            (root, counts(1, 0)),
            (bad, None),
            (gone, None),
        ]
    );
}

#[test]
fn the_counts_read_in_the_project_panels_words() {
    let i18n = signex_i18n::I18n::en_us();
    let plain = |sheets, boards| {
        let read = ProjectCounts { sheets, boards };
        let label = crate::start_screen::counts_label(&i18n, read);
        label.replace(['\u{2068}', '\u{2069}'], "")
    };
    assert_eq!(plain(6, 1), "6 sheets · 1 board");
    assert_eq!(plain(1, 0), "1 sheet");
    assert_eq!(plain(0, 0), "");
}

/// Opening the Projects page reads the counts of every listed project; a
/// read an earlier opening started is dropped when it lands late.
#[test]
fn the_projects_page_reads_the_counts_when_it_opens_and_drops_a_late_read() {
    let dir = tempfile::tempdir().expect("tempdir");
    let six = project_file(dir.path(), "six.snxprj", SIX_AND_ONE);
    let (mut app, _task) = Signex::new();
    app.ui_state.recent_projects = RecentProjects::from_paths([six.clone()]);
    let page = StartScreenMsg::PageSelected(StartPage::Projects);
    settle(&mut app, message(page));
    let read = &app.ui_state.start_screen.project_counts;
    assert_eq!(read.get(&six), Some(&counts(6, 1)));

    let late = app.ui_state.start_screen.project_counts_generation - 1;
    let _task = app.update(message(StartScreenMsg::ProjectCountsRead {
        generation: late,
        result: Ok(vec![(six.clone(), None)]),
    }));
    let read = &app.ui_state.start_screen.project_counts;
    assert_eq!(read.get(&six), Some(&counts(6, 1)));
}

#[test]
fn the_documents_of_a_project_are_its_root_sheets_and_board_once_each() {
    let data: signex_types::project::ProjectData =
        serde_json::from_str(SIX_AND_ONE).expect("project");
    let documents = project_documents(Path::new("/work/six/six.snxprj"), &data);
    let names: Vec<String> = documents
        .iter()
        .map(|p| p.file_name().unwrap().to_string_lossy().into_owned())
        .collect();
    let sheets = ["a", "b", "c", "d", "e", "f"].map(|s| format!("{s}.snxsch"));
    assert_eq!(names[..6], sheets);
    assert_eq!(names[6..], ["six.snxpcb".to_string()]);
    assert!(documents.iter().all(|p| p.starts_with("/work/six")));
}

#[test]
fn the_newest_three_documents_are_listed_newest_first() {
    let doc = |name: &str, modified| RecentDocument {
        kind: RecentDocumentKind::of(Path::new(name)),
        path: PathBuf::from(name),
        modified,
    };
    let newest = newest_documents(vec![
        doc("old.snxsch", 10),
        doc("board.snxpcb", 40),
        doc("mid.snxsch", 20),
        doc("new.snxsch", 30),
    ]);
    let names: Vec<_> = newest.iter().map(|d| d.path.to_str().unwrap()).collect();
    assert_eq!(names, ["board.snxpcb", "new.snxsch", "mid.snxsch"]);
    assert_eq!(newest[0].kind, RecentDocumentKind::Pcb);
    assert_eq!(newest[1].kind, RecentDocumentKind::Schematic);
}

#[test]
fn a_document_not_on_disk_is_not_listed() {
    let dir = tempfile::tempdir().expect("tempdir");
    let here = dir.path().join("here.snxsch");
    std::fs::write(&here, b"").expect("sheet");
    let read = read_modified(vec![here.clone(), dir.path().join("gone.snxsch")]);
    assert_eq!(read.len(), 1);
    assert_eq!(read[0].path, here);
}

/// A new project at `dir`, made through File ▸ New Project: its `.snxprj`
/// and the schematic it was written with.
fn new_project(dir: &Path) -> (PathBuf, PathBuf) {
    let (mut maker, _boot) = Signex::new();
    let picked = dir.join("Recent.snxprj");
    settle(&mut maker, Message::File(FileMsg::NewProject(Some(picked))));
    let sheet = maker
        .document_state
        .tabs
        .iter()
        .find(|t| matches!(t.kind, TabKind::Schematic))
        .expect("New Project opens its schematic")
        .path
        .clone();
    (maker.document_state.projects[0].path.clone(), sheet)
}

/// Mockup row 2: a project opened with no document reads its recent
/// documents; opening a document drops them, so the next showing reads the
/// files again.
#[test]
fn the_hint_reads_the_projects_recent_documents_each_time_it_shows() {
    let dir = tempfile::tempdir().expect("tempdir");
    let (project, sheet) = new_project(dir.path());

    let (mut app, _boot) = Signex::new();
    settle(&mut app, Message::File(FileMsg::Opened(Some(project))));
    assert!(app.document_state.tabs.is_empty());
    let recent = app.hint_recent().expect("the read landed");
    assert_eq!(recent.project_name, "Recent");
    let names: Vec<_> = recent
        .documents
        .iter()
        .map(|d| d.path.file_name())
        .collect();
    assert!(names.contains(&sheet.file_name()), "{names:?}");

    settle(&mut app, Message::File(FileMsg::Opened(Some(sheet))));
    assert!(!app.document_state.tabs.is_empty());
    assert!(app.ui_state.start_screen.recent_documents.is_none());
    assert!(app.hint_recent().is_none());
}
