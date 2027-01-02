use super::*;
use crate::app::handlers::editing_commands::net_color_driver::add_sheet_with;
use crate::app::{CaseFold, LoadedProject};
use crate::panels::annotations::{NotebookFile, PartIndex, PartPlace, Reference};
use crate::schematic_runtime::notebook_badges::BadgeMark;
use signex_notebook::{AnnotationKind, BadgeTone};
use signex_types::project::{ProjectData, SheetEntry};
use signex_types::schematic::{Point, SchematicSheet, SelectedItem, SelectedKind, Symbol};

pub(super) const DIR: &str = "/w/flags";
const U3: u128 = 0x0001_6503;

pub(super) fn project(id: ProjectId) -> LoadedProject {
    LoadedProject {
        id,
        path: PathBuf::from(DIR).join("p.snxprj"),
        data: ProjectData {
            document_id: None,
            description: None,
            name: "p".into(),
            dir: DIR.into(),
            schematic_root: Some("a.snxsch".into()),
            pcb_file: None,
            sheets: vec![SheetEntry {
                name: "a.snxsch".into(),
                filename: "a.snxsch".into(),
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
            lib_symbols: Default::default(),
            extensions: Default::default(),
            requirements: Default::default(),
            parameters: Default::default(),
            unknown: Default::default(),
        },
        pending_libraries: Default::default(),
        case_fold: CaseFold::from_probe(false),
        case_probed: false,
        case_decided: false,
    }
}

/// The project's sheet `a.snxsch`, open and active, holding U3 at
/// (50, 40); the panel's scan is of this project.
fn app_with_u3() -> (Signex, PathBuf, ProjectId) {
    let (mut app, _boot) = Signex::new();
    let id = app.document_state.mint_project_id();
    app.document_state.projects.push(project(id));
    let path = PathBuf::from(DIR).join("a.snxsch");
    let sheet = SchematicSheet {
        uuid: uuid::Uuid::now_v7(),
        paper_size: "A4".into(),
        symbols: vec![Symbol {
            uuid: uuid::Uuid::from_u128(U3),
            lib_id: "Device:R".into(),
            reference: "U3".into(),
            position: Point::new(50.0, 40.0),
            ..Default::default()
        }],
        ..Default::default()
    };
    add_sheet_with(&mut app, &path, sheet);
    app.ui_state.annotations.target = Some((id, PathBuf::from(DIR)));
    (app, path, id)
}

pub(super) fn settle(app: &mut Signex, msg: AnnotationsMsg) {
    let task = app.handle_annotations_message(msg);
    let mut driver = crate::task_driver::TaskDriver::new();
    let mut queue = std::collections::VecDeque::from([task]);
    let mut steps = 0;
    while let Some(task) = queue.pop_front() {
        for message in driver.outputs(task).expect("the task chain settled") {
            steps += 1;
            assert!(steps < 1_000, "the task chain settles");
            if !matches!(message, Message::DockLayout(_)) {
                queue.push_back(app.update(message));
            }
        }
    }
}

pub(super) fn notebook(text: &str, parts: Option<PartIndex>) -> NotebookScan {
    let (annotations, problems) = signex_notebook::scan(text);
    NotebookScan {
        folder_found: true,
        files: vec![NotebookFile {
            path: PathBuf::from(DIR).join("notebook/bringup.snxnbk"),
            label: "notebook/bringup.snxnbk".into(),
            annotations,
            problems,
            read_error: None,
        }],
        parts,
        ..NotebookScan::default()
    }
}

/// One flag of `kind` on each listed part.
fn badges_of(list: &[(&str, AnnotationKind, BadgeTone, u32)]) -> Arc<NotebookBadges> {
    let mut badges = NotebookBadges::default();
    for &(part, kind, tone, count) in list {
        let flag = BadgeMark { kind, tone, count };
        badges.parts.insert(part.to_string(), vec![flag]);
    }
    Arc::new(badges)
}

/// Mockup row 165: clicking U3 opens its sheet, zooms to it and selects it.
#[test]
fn a_part_chip_zooms_to_the_part_and_selects_it() {
    let (mut app, path, _id) = app_with_u3();
    let mut parts = PartIndex::new();
    parts.insert(
        "U3".into(),
        PartPlace {
            sheet: path.clone(),
            symbol: uuid::Uuid::from_u128(U3),
            placement: None,
        },
    );
    app.ui_state.annotations.scan = Some(Arc::new(notebook("", Some(parts))));
    app.interaction_state.canvas.pending_fit.set(None);
    settle(
        &mut app,
        AnnotationsMsg::ReferenceClicked(Reference::Component("U3".into())),
    );
    assert_eq!(
        app.document_state.active_path.as_deref(),
        Some(path.as_path())
    );
    assert_eq!(
        app.interaction_state.active_canvas().selected,
        vec![SelectedItem::new(
            uuid::Uuid::from_u128(U3),
            SelectedKind::Symbol
        )]
    );
    let fit = app
        .interaction_state
        .canvas
        .pending_fit
        .get()
        .expect("the view zooms to the part");
    assert_eq!(fit.center(), iced::Point::new(50.0, 40.0));
    assert!(
        fit.width <= 16.0 && fit.height <= 16.0,
        "a close zoom: {fit:?}"
    );
}

#[test]
fn a_scan_puts_its_badges_on_the_sheets_and_repaints_them() {
    let (mut app, _path, _id) = app_with_u3();
    let generation = app.ui_state.annotations.generation;
    let before = app.interaction_state.canvas.overlay_cache_clears;
    let scan = notebook(
        "#annotation(kind: \"issue\", status: \"open\")[#component(\"U3\") runs warm]\n\
         #annotation(kind: \"decision\")[Use the LDO for #component(\"U3\")]\n",
        None,
    );
    settle(
        &mut app,
        AnnotationsMsg::Scanned {
            generation,
            result: Arc::new(Ok(scan)),
        },
    );
    assert_eq!(
        (app.ui_state.annotations.badge_marks.parts.get("U3")).map(Vec::as_slice),
        Some(
            &[
                BadgeMark {
                    kind: AnnotationKind::Issue,
                    tone: BadgeTone::OpenIssue,
                    count: 1
                },
                BadgeMark {
                    kind: AnnotationKind::Decision,
                    tone: BadgeTone::Notes,
                    count: 1
                },
            ][..]
        ),
        "one flag per kind, each with its own status (Caner, 2026-12-02)"
    );
    assert_eq!(app.ui_state.annotations.badges.len(), 1);
    assert!(
        app.interaction_state.canvas.overlay_cache_clears > before,
        "the selection layer, where the badges are, redraws"
    );
}

#[test]
fn the_badges_show_only_on_the_sheets_of_the_scanned_project() {
    let (mut app, path, id) = app_with_u3();
    app.ui_state.annotations.badge_marks =
        badges_of(&[("U3", AnnotationKind::Issue, BadgeTone::OpenIssue, 2)]);
    let shown = app.notebook_badge_view(Some(path.as_path()));
    assert!(shown.has_badges(), "the scanned project's sheet");
    assert!(
        app.notebook_badge_view(Some(Path::new("/elsewhere/b.snxsch")))
            .badges
            .is_none(),
        "a sheet of no project"
    );
    assert!(app.notebook_badge_view(None).badges.is_none());
    let other = app.document_state.mint_project_id();
    app.ui_state.annotations.target = Some((other, PathBuf::from("/w/other")));
    assert!(
        app.notebook_badge_view(Some(path.as_path()))
            .badges
            .is_none(),
        "a scan of another project ({other:?}, not {id:?})"
    );
}

/// View ▸ Notebook Badges (B) hides them; they are on by default.
#[test]
fn the_badges_hide_while_switched_off() {
    let (mut app, path, _id) = app_with_u3();
    app.ui_state.annotations.badge_marks =
        badges_of(&[("U3", AnnotationKind::Note, BadgeTone::Notes, 1)]);
    assert!(!app.ui_state.annotations.badges_hidden, "on by default");
    app.ui_state.annotations.badges_hidden = true;
    assert!(
        app.notebook_badge_view(Some(path.as_path()))
            .badges
            .is_none()
    );
}

#[test]
fn no_project_in_view_drops_the_badges() {
    let (mut app, _path, _id) = app_with_u3();
    app.ui_state.annotations.badge_marks =
        badges_of(&[("U3", AnnotationKind::Note, BadgeTone::Notes, 1)]);
    let _ = app.start_annotations_scan(None);
    assert!(app.ui_state.annotations.badge_marks.is_empty());
    assert!(app.ui_state.annotations.badges.is_empty());
}

/// The badges are drawn by default (mockup row 197), so the project in
/// view is read with the Annotations panel closed too.
#[test]
fn the_badges_show_with_the_annotations_panel_closed() {
    let (mut app, path, id) = app_with_u3();
    assert!(!app.is_panel_open(PanelKind::Annotations));
    app.document_state.active_path = Some(path.clone());
    app.ui_state.annotations.target = None;
    let before = app.ui_state.annotations.generation;
    let _ = app.sync_annotations_panel();
    let state = &app.ui_state.annotations;
    assert_eq!(state.generation, before + 1, "a read started");
    assert_eq!(state.target.as_ref().map(|t| t.0), Some(id));
    let generation = state.generation;
    settle(
        &mut app,
        AnnotationsMsg::Scanned {
            generation,
            result: Arc::new(Ok(notebook(
                "#annotation(kind: \"issue\")[#component(\"U3\") runs warm]\n",
                None,
            ))),
        },
    );
    assert!(!app.is_panel_open(PanelKind::Annotations));
    assert!(app.notebook_badge_view(Some(path.as_path())).has_badges());
}

#[test]
fn a_closed_panel_reads_again_only_when_the_project_in_view_changes() {
    let (mut app, path, _id) = app_with_u3();
    assert!(!app.is_panel_open(PanelKind::Annotations));
    app.document_state.active_path = Some(path);
    app.ui_state.annotations.target = None;
    let _ = app.sync_annotations_panel();
    let read = app.ui_state.annotations.generation;
    let _ = app.sync_annotations_panel();
    assert_eq!(app.ui_state.annotations.generation, read, "nothing moved");
    let other = app.document_state.mint_project_id();
    app.ui_state.annotations.target = Some((other, PathBuf::from("/w/other")));
    let _ = app.sync_annotations_panel();
    assert_eq!(
        app.ui_state.annotations.generation,
        read + 1,
        "back on this project after another one's read"
    );
}

/// Close Project resolving its sheets starts no notebook read of the
/// project it closes; once the close resolves, a project still open is
/// read as before.
#[test]
fn a_project_being_closed_is_not_read() {
    let (mut app, path, id) = app_with_u3();
    assert!(!app.is_panel_open(PanelKind::Annotations));
    app.document_state.active_path = Some(path);
    app.ui_state.annotations.target = None;
    app.ui_state.annotations.closing = Some(id);
    let before = app.ui_state.annotations.generation;
    let _ = app.sync_annotations_panel();
    assert_eq!(app.ui_state.annotations.generation, before, "no read");
    app.ui_state.annotations.closing = None;
    let _ = app.sync_annotations_panel();
    assert_eq!(app.ui_state.annotations.generation, before + 1);
}

/// Mockup row 195: one notebook includes chapter files, so a chapter in
/// a subfolder of `notebook/` is read too, labelled by its path there;
/// other files are not.
#[test]
fn the_chapters_in_subfolders_of_the_notebook_are_read() {
    let dir = tempfile::tempdir().unwrap();
    let folder = dir.path().join(NOTEBOOK_DIR);
    std::fs::create_dir_all(folder.join("chapters/deep")).unwrap();
    std::fs::write(folder.join("design.snxnbk"), "#note(id: \"NOTE-001\")[A]\n").unwrap();
    let chapter = "#issue(id: \"ISS-001\")[B]\n";
    std::fs::write(folder.join("chapters/power.snxnbk"), chapter).unwrap();
    std::fs::write(folder.join("chapters/deep/x.snxnbk"), "Plain.\n").unwrap();
    std::fs::write(folder.join("chapters/scope.csv"), "t,v\n").unwrap();
    let scan = read_notebook_files(dir.path(), None).expect("read");
    assert!(scan.folder_found);
    let labels: Vec<&str> = scan.files.iter().map(|f| f.label.as_str()).collect();
    assert_eq!(
        labels,
        [
            "notebook/chapters/deep/x.snxnbk",
            "notebook/chapters/power.snxnbk",
            "notebook/design.snxnbk",
        ]
    );
    let id = scan.files[1].annotations[0].id.as_ref();
    assert_eq!(id.map(ToString::to_string).as_deref(), Some("ISS-001"));
    assert!(scan.unlisted.is_empty());
    assert!(scan.parts.is_none(), "no parts are looked up");
}

/// #3021: the generated design report copies the decisions; its blocks
/// are not read, so `list_annotations` and the badges count each once.
#[test]
fn the_generated_reports_copies_are_not_read_again() {
    let dir = tempfile::tempdir().unwrap();
    let folder = dir.path().join(NOTEBOOK_DIR);
    std::fs::create_dir_all(folder.join("generated")).unwrap();
    let decision = "#decision(id: \"DEC-001\", target: component(\"R7\"))[A]\n";
    std::fs::write(folder.join("design.snxnbk"), decision).unwrap();
    std::fs::write(folder.join("generated/design-report.snxnbk"), decision).unwrap();
    let scan = read_notebook_files(dir.path(), None).expect("read");
    let labels: Vec<&str> = scan.files.iter().map(|f| f.label.as_str()).collect();
    assert_eq!(labels, ["notebook/design.snxnbk"]);
}

#[test]
fn a_project_without_a_notebook_folder_reads_as_none() {
    let dir = tempfile::tempdir().unwrap();
    let scan = read_notebook_files(dir.path(), None).expect("read");
    assert!(!scan.folder_found);
    assert!(scan.files.is_empty());
}

/// #3080: a headless read does not follow a notebook file linked to a
/// file outside the project; the file is listed as unreadable.
#[cfg(unix)]
#[test]
fn a_confined_read_does_not_follow_a_link_out_of_the_project() {
    let dir = tempfile::tempdir().unwrap();
    let outside = tempfile::tempdir().unwrap();
    let secret = outside.path().join("secret.snxnbk");
    std::fs::write(&secret, "#note(id: \"NOTE-009\")[outside]\n").unwrap();
    let folder = dir.path().join(NOTEBOOK_DIR);
    std::fs::create_dir_all(&folder).unwrap();
    std::os::unix::fs::symlink(&secret, folder.join("x.snxnbk")).unwrap();
    let scan = read_notebook_files(dir.path(), Some(dir.path())).expect("read");
    assert_eq!(scan.files.len(), 1);
    assert!(scan.files[0].annotations.is_empty(), "nothing read");
    assert!(scan.files[0].read_error.is_some(), "said why");
    let person = read_notebook_files(dir.path(), None).expect("read");
    assert_eq!(
        person.files[0].annotations.len(),
        1,
        "a person's read follows it"
    );
}

/// The scan of the notebook files of `project_dir` (`list_annotations` and
/// the reference verbs), confined to it, on a thread of its own so a read
/// that hangs fails the test.
fn confined_scan_in_time(project_dir: &Path) -> NotebookScan {
    let project = project_dir.to_path_buf();
    let (answer, answered) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let _gone = answer.send(read_notebook_files(&project, Some(&project)));
    });
    answered
        .recv_timeout(std::time::Duration::from_secs(10))
        .expect("the scan returns, not hangs")
        .expect("read")
}

/// #3080: a headless read of the notebook files skips a FIFO named like
/// one (a read of it would block for good) and reads the others. Pins
/// existing behaviour.
#[allow(
    clippy::disallowed_methods,
    reason = "the test makes a FIFO with mkfifo"
)]
#[cfg(unix)]
#[test]
fn a_confined_read_does_not_read_a_fifo() {
    let dir = tempfile::tempdir().unwrap();
    let folder = dir.path().join(NOTEBOOK_DIR);
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(folder.join("design.snxnbk"), "#note(id: \"NOTE-001\")[A]\n").unwrap();
    let made = std::process::Command::new("mkfifo")
        .arg(folder.join("x.snxnbk"))
        .status()
        .expect("mkfifo runs");
    assert!(made.success());
    let scan = confined_scan_in_time(dir.path());
    let labels: Vec<&str> = scan.files.iter().map(|f| f.label.as_str()).collect();
    assert_eq!(labels, ["notebook/design.snxnbk"]);
    assert_eq!(scan.files[0].annotations.len(), 1);
}

/// #3080: a headless read of the notebook files does not read one larger
/// than the headless cap; the file is listed as unreadable and says why.
/// Pins existing behaviour.
#[test]
fn a_confined_read_does_not_read_an_oversized_notebook_file() {
    let dir = tempfile::tempdir().unwrap();
    let folder = dir.path().join(NOTEBOOK_DIR);
    std::fs::create_dir_all(&folder).unwrap();
    let file = std::fs::File::create(folder.join("x.snxnbk")).unwrap();
    file.set_len(crate::headless::MAX_FILE_BYTES + 1).unwrap();
    let scan = confined_scan_in_time(dir.path());
    assert_eq!(scan.files.len(), 1);
    assert!(scan.files[0].annotations.is_empty(), "nothing read");
    assert!(
        matches!(
            &scan.files[0].read_error,
            Some(crate::panels::annotations::FileReadError::Io(why)) if why.contains("larger than")
        ),
        "{:?}",
        scan.files[0].read_error
    );
}

/// #3080: a headless read does not list a `notebook` folder linked out of
/// the project, so not even the names in it are read.
#[cfg(unix)]
#[test]
fn a_confined_read_does_not_list_a_notebook_folder_linked_out() {
    let dir = tempfile::tempdir().unwrap();
    let outside = tempfile::tempdir().unwrap();
    std::fs::write(outside.path().join("secret.snxnbk"), "= Outside\n").unwrap();
    std::os::unix::fs::symlink(outside.path(), dir.path().join(NOTEBOOK_DIR)).unwrap();
    let refused = read_notebook_files(dir.path(), Some(dir.path())).expect_err("refused");
    assert!(refused.contains("outside the project folder"), "{refused}");
    let person = read_notebook_files(dir.path(), None).expect("read");
    assert_eq!(person.files.len(), 1, "a person's read follows it");
}

/// #3080: the board notes a headless or agent scan reads come only from a
/// board inside the project; one linked out is not read, and says why.
#[cfg(unix)]
#[test]
fn a_confined_scan_does_not_read_a_board_linked_out_of_the_project() {
    let dir = tempfile::tempdir().unwrap();
    let outside = tempfile::tempdir().unwrap();
    std::fs::write(outside.path().join("b.snxpcb"), "SECRET\n").unwrap();
    let board = dir.path().join("b.snxpcb");
    std::os::unix::fs::symlink(outside.path().join("b.snxpcb"), &board).unwrap();
    let boards = [placed::BoardInput {
        path: board,
        open: None,
    }];
    let confined = placed::read_placed(None, &boards, Some(dir.path()));
    let [(_, why)] = confined.unread.as_slice() else {
        panic!("one board unread: {:?}", confined.unread);
    };
    assert!(why.contains("outside the project folder"), "{why}");
    // A person's scan reads the file (here no board, so it does not parse).
    let person = placed::read_placed(None, &boards, None);
    let [(_, why)] = person.unread.as_slice() else {
        panic!("one board unread: {:?}", person.unread);
    };
    assert!(!why.contains("outside the project folder"), "{why}");
}

/// #3080: the reference verbs a headless or agent run answers read the
/// design's sheets only inside the project: with a page linked out the
/// design is not read whole, so no part is looked up, where a person's scan
/// reads it.
#[cfg(unix)]
#[test]
fn a_confined_scan_does_not_read_a_sheet_linked_out_of_the_project() {
    use signex_types::format::SnxSchematic;
    let dir = tempfile::tempdir().unwrap();
    let outside = tempfile::tempdir().unwrap();
    let text = SnxSchematic::new(SchematicSheet::default())
        .write_string()
        .expect("encode");
    std::fs::write(dir.path().join("top.snxsch"), &text).unwrap();
    std::fs::write(outside.path().join("child.snxsch"), &text).unwrap();
    std::os::unix::fs::symlink(
        outside.path().join("child.snxsch"),
        dir.path().join("child.snxsch"),
    )
    .unwrap();
    let workspace = dir.path().to_string_lossy();
    let mut app = crate::app::handlers::menu::export::tests::app_workspace(
        &workspace,
        &["top.snxsch", "child.snxsch"],
    );
    let id = app.document_state.projects[0].id;
    let person = scan_notebooks(&app.capture_annotation_inputs(id, dir.path())).expect("scan");
    assert!(person.parts.is_some(), "a person's scan reads the design");
    app.agent.serving = true;
    let inputs = app.capture_annotation_inputs(id, dir.path());
    let confined = scan_notebooks(&inputs).expect("scan");
    assert!(confined.parts.is_none(), "the linked page is not read");
}

/// A confined scan asks for a sheet's name too: with a page under another
/// extension the design is not read whole, so no part is looked up.
#[test]
fn a_confined_scan_does_not_read_a_page_without_a_sheets_name() {
    let text = signex_types::format::SnxSchematic::new(SchematicSheet::default())
        .write_string()
        .expect("encode");
    for (page, is_read) in [("child.snxsch", true), ("child.txt", false)] {
        let dir = tempfile::tempdir().unwrap();
        for name in ["top.snxsch", page] {
            std::fs::write(dir.path().join(name), &text).unwrap();
        }
        let workspace = dir.path().to_string_lossy();
        let listed = ["top.snxsch", page];
        let mut app = crate::app::handlers::menu::export::tests::app_workspace(&workspace, &listed);
        let id = app.document_state.projects[0].id;
        app.agent.serving = true;

        let scan = scan_notebooks(&app.capture_annotation_inputs(id, dir.path())).expect("scan");

        assert_eq!(scan.parts.is_some(), is_read, "{page}");
    }
}
