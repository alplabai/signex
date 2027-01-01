//! #4435: the "no bold face" notice looks at every sheet of the project, and
//! at the sheet an agent's edit acted on, not only at the sheet in front.

use std::path::Path;

use signex_types::format::SnxSchematic;
use signex_types::schematic::{Label, LabelType, Point, SchematicSheet, TextStyle};

use crate::app::Signex;
use crate::app::command::CommandArgs;
use crate::app::handlers::editing_commands::net_color_driver::add_sheet_with;
use crate::app::handlers::menu::export::tests::current_placement::placed_twice_on_disk;
use crate::keymap::AppCommandId;

/// Bundled with Regular and Medium only: no bold face.
const MONO: &str = "JetBrains Mono";

/// The missing-font checks wait for the installed-font catalog, which a test
/// run never scans: install a hermetic one, and the bundled measurer.
fn hermetic_fonts() {
    crate::fonts::catalog::install(
        crate::fonts::catalog::FontCatalog::from_families::<_, &str>([]),
    );
    crate::fonts::measure::install_hermetic();
}

fn label_in(family: &str, bold: bool) -> Label {
    Label {
        font_family: Some(family.to_string()),
        style: TextStyle {
            bold,
            italic: false,
        },
        ..Label::new("SDA", Point::new(20.0, 20.0), LabelType::Net)
    }
}

/// The Messages lines since `mark` saying that [`MONO`] has no bold face.
fn no_bold_lines(mark: Option<u64>) -> usize {
    (crate::diagnostics::entries_since(mark).entries.into_iter())
        .filter(|entry| entry.message.contains(MONO) && entry.message.contains("no bold face"))
        .count()
}

fn read_sheet(path: &Path) -> SchematicSheet {
    let text = std::fs::read_to_string(path).expect("read sheet");
    SnxSchematic::parse(&text).expect("parse sheet").sheet
}

fn write_sheet(path: &Path, sheet: SchematicSheet) {
    let text = SnxSchematic::new(sheet).write_string().expect("encode");
    std::fs::write(path, text).expect("write sheet");
}

/// The bold text is on a sheet of the project that is not open: the notice
/// comes once the project's sheets are read.
#[test]
fn a_bold_text_on_a_closed_sheet_of_the_project_is_said() {
    hermetic_fonts();
    let dir = tempfile::tempdir().expect("tempdir");
    let (mut app, top, child) = placed_twice_on_disk(&dir);
    let mut sheet = read_sheet(&child);
    sheet.labels.push(label_in(MONO, true));
    write_sheet(&child, sheet);
    assert!(!app.document_state.engines.contains_key(&child), "closed");
    // Opening the project may have scanned it before the bold text was
    // written: start from a project nothing was said in.
    let scope = app.font_scope(&top);
    assert!(
        app.document_state.document_project(&top).is_some(),
        "a project sheet"
    );
    app.document_view.missing_fonts.forget(&scope);
    let _stale = app.document_view.missing_fonts.take_pending_bold();
    let mark = crate::diagnostics::newest_entry_id();

    app.report_missing_fonts(&top);
    assert_eq!(no_bold_lines(mark), 0, "the open sheet has no bold text");
    let mut driver = crate::task_driver::TaskDriver::new();
    let scan = app.start_missing_font_counts();
    driver.settle(&mut app, scan).expect("the scan settled");
    assert_eq!(no_bold_lines(mark), 1);

    // Once per project: the sheet checked again repeats nothing.
    app.report_missing_fonts(&top);
    let scan = app.start_missing_font_counts();
    driver.settle(&mut app, scan).expect("nothing to scan");
    assert_eq!(no_bold_lines(mark), 1);
}

/// r1 review: while the project's own fonts are still being read, a bold
/// face one of them holds is not known yet, so nothing is said; the read
/// landing checks again.
#[test]
fn no_bold_face_is_said_before_the_projects_fonts_are_read() {
    hermetic_fonts();
    let dir = tempfile::tempdir().expect("tempdir");
    let (mut app, top, child) = placed_twice_on_disk(&dir);
    let mut sheet = read_sheet(&child);
    sheet.labels.push(label_in(MONO, true));
    write_sheet(&child, sheet);
    let scope = app.font_scope(&top);
    app.document_view.missing_fonts.forget(&scope);
    let _stale = app.document_view.missing_fonts.take_pending_bold();
    // The project lists a font, and its read has not landed.
    let project = &mut app.document_state.projects[0];
    let fonts = serde_json::json!([{ "family": "Project Slab" }]);
    project.data.restore_project_fonts_raw(Some(fonts));
    let project_dir = project.dir().to_path_buf();
    app.document_state.forget_board_faces(&project_dir);
    let mark = crate::diagnostics::newest_entry_id();
    let mut driver = crate::task_driver::TaskDriver::new();

    app.report_missing_fonts(&top);
    let scan = app.start_missing_font_counts();
    driver.settle(&mut app, scan).expect("nothing to scan");
    assert_eq!(no_bold_lines(mark), 0, "the fonts are still being read");

    app.document_state
        .keep_board_faces(&project_dir, &[], Default::default());
    app.report_missing_fonts(&top);
    let scan = app.start_missing_font_counts();
    driver.settle(&mut app, scan).expect("the scan settled");
    assert_eq!(no_bold_lines(mark), 1, "said once the read landed");
}

/// The font list of `app`'s project as it is now.
fn listed_now(app: &Signex) -> crate::app::core::board_faces::ListedFonts {
    let fonts = app.document_state.projects[0].data.project_fonts();
    crate::app::core::board_faces::listed_fonts(&fonts.unwrap_or_default())
}

/// #4546: after the project's fonts were read once, a file joins its list.
/// Until the read of the new list lands, a bold face the file may hold is
/// not known, so nothing is said: not by a bold scan landing meanwhile,
/// nor by a check in the update that changed the list or a later one. The
/// read landing with the face still not held says it once.
#[test]
fn no_bold_face_is_said_while_a_changed_font_list_is_read_again() {
    hermetic_fonts();
    let dir = tempfile::tempdir().expect("tempdir");
    let (mut app, top, child) = placed_twice_on_disk(&dir);
    let mut sheet = read_sheet(&child);
    sheet.labels.push(label_in(MONO, true));
    write_sheet(&child, sheet);
    let scope = app.font_scope(&top);
    app.document_view.missing_fonts.forget(&scope);
    let _stale = app.document_view.missing_fonts.take_pending_bold();
    // The project's fonts were read for its list as it is.
    let project = &app.document_state.projects[0];
    let (project_dir, project_id) = (project.dir().to_path_buf(), project.id);
    let read_for = listed_now(&app);
    let state = &mut app.document_state;
    state.keep_board_faces(&project_dir, &[], Default::default());
    state.note_board_fonts_read_for(&project_dir, project_id, read_for);
    state.note_board_font_lists();
    let mark = crate::diagnostics::newest_entry_id();
    let mut driver = crate::task_driver::TaskDriver::new();

    // A bold scan starts; a file joins the list before the scan lands.
    app.report_missing_fonts(&top);
    let scan = app.start_missing_font_counts();
    let fonts = serde_json::json!([{
        "family": "Project Slab",
        "files": [{"path": "assets/fonts/slab-bold.ttf", "embedding": "installable"}]
    }]);
    let project = &mut app.document_state.projects[0];
    project.data.restore_project_fonts_raw(Some(fonts));
    driver.settle(&mut app, scan).expect("the scan settled");
    assert_eq!(no_bold_lines(mark), 0, "the scan landed during the read");

    // A check in the update that changed the list, then after the update
    // noted it.
    app.report_missing_fonts(&top);
    assert_eq!(no_bold_lines(mark), 0, "the list just changed");
    app.document_state.note_board_font_lists();
    app.report_missing_fonts(&top);
    let scan = app.start_missing_font_counts();
    driver.settle(&mut app, scan).expect("nothing to scan");
    assert_eq!(no_bold_lines(mark), 0, "the new list is still being read");

    // The read of the new list lands; the file held no bold face of it.
    let read_for = listed_now(&app);
    let state = &mut app.document_state;
    state.note_board_fonts_read_for(&project_dir, project_id, read_for);
    app.report_missing_fonts(&top);
    let scan = app.start_missing_font_counts();
    driver.settle(&mut app, scan).expect("the scan settled");
    assert_eq!(no_bold_lines(mark), 1, "said once the read landed");
}

/// #4475 review: a project's fonts read landing scans its closed sheets
/// again, so what a face added or taken away changes there is said then,
/// without opening the sheet. Here the closed sheet gains its bold text
/// after the first scan, and only the landing looks at it again.
#[test]
fn a_project_font_read_landing_scans_the_closed_sheets_again() {
    hermetic_fonts();
    let dir = tempfile::tempdir().expect("tempdir");
    let (mut app, top, child) = placed_twice_on_disk(&dir);
    let scope = app.font_scope(&top);
    app.document_view.missing_fonts.forget(&scope);
    let _stale = app.document_view.missing_fonts.take_pending_bold();
    let mark = crate::diagnostics::newest_entry_id();
    let mut driver = crate::task_driver::TaskDriver::new();
    app.report_missing_fonts(&top);
    let scan = app.start_missing_font_counts();
    driver
        .settle(&mut app, scan)
        .expect("the first scan settled");
    assert_eq!(no_bold_lines(mark), 0, "no bold text yet");

    let mut sheet = read_sheet(&child);
    sheet.labels.push(label_in(MONO, true));
    write_sheet(&child, sheet);
    assert!(!app.document_state.engines.contains_key(&child), "closed");
    app.report_missing_fonts(&top);
    let scan = app.start_missing_font_counts();
    driver.settle(&mut app, scan).expect("nothing to scan");
    assert_eq!(
        no_bold_lines(mark),
        0,
        "scanned once, until the fonts change"
    );

    let project_id = app.document_state.projects[0].id;
    let landed = crate::app::Message::Project(crate::app::ProjectMsg::Tab(
        crate::app::ProjectTabMsg::Fonts {
            project_id,
            msg: crate::app::project_tab::ProjectFontsMsg::FontsRead(std::sync::Arc::default()),
        },
    ));
    let task = app.update(landed);
    driver.settle(&mut app, task).expect("the landing settled");
    let scan = app.start_missing_font_counts();
    driver.settle(&mut app, scan).expect("the scan settled");
    assert_eq!(no_bold_lines(mark), 1, "said when the read landed");
    assert!(
        !app.document_state.engines.contains_key(&child),
        "still closed"
    );
}

/// #4475 review: a bold scan whose worker died leaves the project to the
/// next check, and so does one that could not read a sheet.
#[test]
fn a_bold_scan_that_missed_sheets_leaves_the_project_to_scan_again() {
    use std::collections::BTreeSet;

    use super::BoldScan;
    hermetic_fonts();
    let dir = tempfile::tempdir().expect("tempdir");
    let (mut app, top, _child) = placed_twice_on_disk(&dir);
    let scope = app.font_scope(&top);
    let reporter = &mut app.document_view.missing_fonts;
    reporter.forget(&scope);
    let _stale = reporter.take_pending_bold();
    let queued = |app: &mut Signex| {
        let reporter = &mut app.document_view.missing_fonts;
        reporter.queue_bold_scan(&scope, &top);
        reporter.take_pending_bold().len()
    };
    assert_eq!(queued(&mut app), 1, "the first scan");
    let read_all = BoldScan {
        asks: BTreeSet::new(),
        all_read: true,
    };
    app.bold_scanned(&top, Ok(read_all.clone()));
    assert_eq!(queued(&mut app), 0, "a full scan is not repeated");

    app.document_view.missing_fonts.rescan_bold(&scope);
    assert_eq!(queued(&mut app), 1);
    let missed = BoldScan {
        all_read: false,
        ..read_all
    };
    app.bold_scanned(&top, Ok(missed));
    assert_eq!(queued(&mut app), 1, "a sheet was not read");
    app.bold_scanned(&top, Err("the worker died".into()));
    assert_eq!(queued(&mut app), 1, "the worker died");
}

/// `set_object_text document=B` with sheet A in front: the notice is about
/// B, where the text was made bold.
#[test]
fn bold_set_on_a_named_sheet_behind_the_active_one_is_said() {
    hermetic_fonts();
    let dir = tempfile::tempdir().expect("tempdir");
    let (mut app, _task) = Signex::new();
    let behind = dir.path().join("b.snxsch");
    let label = label_in(MONO, false);
    let target = label.uuid;
    let sheet_b = SchematicSheet {
        labels: vec![label],
        ..Default::default()
    };
    add_sheet_with(&mut app, &behind, sheet_b);
    add_sheet_with(
        &mut app,
        &dir.path().join("a.snxsch"),
        SchematicSheet::default(),
    );
    assert_ne!(
        app.document_state.active_path.as_deref(),
        Some(behind.as_path())
    );
    let mark = crate::diagnostics::newest_entry_id();

    let command = AppCommandId::new("set_object_text").expect("a catalog id");
    let operands = [
        format!("document={}", behind.display()),
        format!("id={target}"),
        "field=text".to_string(),
        "bold=true".to_string(),
    ];
    let refs: Vec<&str> = operands.iter().map(String::as_str).collect();
    let args = CommandArgs::parse_operands(&command, &refs).expect("operands");
    let _ = app.run_operands_settled(&command, &args);

    let engine = &app.document_state.engines[&behind];
    assert!(engine.document().labels[0].style.bold, "made bold");
    assert_eq!(no_bold_lines(mark), 1);
}
