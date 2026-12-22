//! #1116 (mockup row 204): the project's image assets on the headless path
//! (`list_image_assets`) and the GUI path (the scan behind the Projects
//! tree and the status bar count), the missing-image ERC check's file
//! reads, and the bytes a PDF export embeds.

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;

use signex_types::image_asset::content_hash;
use signex_types::schematic::{Point, SchDrawing, SchImage, SchematicSheet};
use uuid::Uuid;

use super::tests::{app_in, empty_sheet, land_image_messages, png, write};
use crate::app::command::{CommandArgs, CommandOutcome};
use crate::keymap::AppCommandId;

/// A sheet whose images name `present.png` (on disk) and `gone.png` (not).
fn sheet(present_hash: &str) -> SchematicSheet {
    let mut sheet = empty_sheet();
    for (i, (file, hash)) in [("present.png", present_hash), ("gone.png", "ab")]
        .into_iter()
        .enumerate()
    {
        sheet.drawings.push(SchDrawing::Image(SchImage::new(
            Uuid::from_u128(i as u128 + 1),
            Point::new(10.16 + 30.0 * i as f64, 10.16),
            (20.0, 10.0),
            format!("assets/images/{file}"),
            hash.to_string(),
        )));
    }
    sheet
}

#[test]
fn list_image_assets_answers_every_file_with_its_uses_and_the_missing_count() {
    let dir = tempfile::tempdir().unwrap();
    let bytes = png(40, 20);
    write(&dir.path().join("assets/images/present.png"), &bytes);
    write(&dir.path().join("assets/images/unused.png"), &png(8, 8));
    let (mut app, path) = app_in(dir.path(), sheet(&content_hash(&bytes)));
    let id = AppCommandId::new("list_image_assets").expect("a catalog id");
    let document = format!("document={}", path.display());
    let args = CommandArgs::parse_operands(&id, &[&document]).expect("operands parse");

    let outcome = match app.run_query(&id, &args).expect("a query") {
        (CommandOutcome::Deferred { ticket }, task) => app.settle_deferred(ticket, task).0,
        (outcome, _) => outcome,
    };

    let CommandOutcome::Answered(answer) = outcome else {
        panic!("not answered: {outcome:?}");
    };
    assert_eq!(answer["folder"], "assets/images");
    assert_eq!(answer["missing"], 1);
    let assets = answer["assets"].as_array().expect("a list");
    let by_file: HashMap<&str, &serde_json::Value> = assets
        .iter()
        .map(|a| (a["file"].as_str().unwrap(), a))
        .collect();
    assert_eq!(by_file["assets/images/present.png"]["uses"], 1);
    assert_eq!(by_file["assets/images/present.png"]["format"], "png");
    assert_eq!(by_file["assets/images/present.png"]["width_px"], 40);
    assert_eq!(by_file["assets/images/gone.png"]["missing"], true);
    assert_eq!(by_file["assets/images/unused.png"]["uses"], 0);
    assert_eq!(by_file["assets/images/unused.png"]["missing"], false);
}

/// The files `list_image_assets` on `sheet` answers.
fn listed_files(app: &mut crate::app::Signex, sheet: &std::path::Path) -> Vec<String> {
    let id = AppCommandId::new("list_image_assets").expect("a catalog id");
    let document = format!("document={}", sheet.display());
    let args = CommandArgs::parse_operands(&id, &[&document]).expect("operands parse");
    let outcome = match app.run_query(&id, &args).expect("a query") {
        (CommandOutcome::Deferred { ticket }, task) => app.settle_deferred(ticket, task).0,
        (outcome, _) => outcome,
    };
    let CommandOutcome::Answered(answer) = outcome else {
        panic!("not answered: {outcome:?}");
    };
    let assets = answer["assets"].as_array().expect("a list");
    (assets.iter())
        .filter_map(|asset| asset["file"].as_str().map(str::to_string))
        .collect()
}

/// A headless run's `list_image_assets` reads no sheet of the project
/// outside the run's folders: the image only the closed sheet `b` places is
/// not listed while `b` is outside them, and is once it is inside.
#[test]
fn list_image_assets_reads_no_sheet_outside_the_run_folders() {
    use crate::app::handlers::menu::export::tests::{app_workspace, open_with};
    use signex_types::format::SnxSchematic;
    let dir = tempfile::tempdir().unwrap();
    let mut b = empty_sheet();
    b.drawings.push(SchDrawing::Image(SchImage::new(
        Uuid::from_u128(9),
        Point::new(10.16, 10.16),
        (20.0, 10.0),
        "assets/images/only-b.png".to_string(),
        "cd".to_string(),
    )));
    let text = SnxSchematic::new(b).write_string().expect("encode");
    write(&dir.path().join("b.snxsch"), text.as_bytes());
    let folder = dir.path().to_string_lossy();
    let mut app = app_workspace(&folder, &["a.snxsch", "b.snxsch"]);
    let a = dir.path().join("a.snxsch");
    open_with(&mut app.document_state, &a, empty_sheet());

    app.limit_reads_to_run_folders(|path| !path.ends_with("b.snxsch"));
    let files = listed_files(&mut app, &a);
    assert!(!files.iter().any(|f| f.contains("only-b")), "{files:?}");

    app.limit_reads_to_run_folders(|_| true);
    let files = listed_files(&mut app, &a);
    assert!(files.iter().any(|f| f.contains("only-b")), "{files:?}");
}

#[test]
fn the_scan_marks_the_status_bar_count_and_the_panel_facts() {
    let dir = tempfile::tempdir().unwrap();
    let bytes = png(40, 20);
    write(&dir.path().join("assets/images/present.png"), &bytes);
    let (mut app, path) = app_in(dir.path(), sheet(&content_hash(&bytes)));
    assert_eq!(app.missing_asset_count(), 0, "nothing is scanned yet");

    let task = app.request_image_loads();
    land_image_messages(&mut app, task);

    assert_eq!(app.missing_asset_count(), 1);
    let root = app.image_root(&path);
    let report = app
        .ui_state
        .image_cache
        .assets
        .report(&root)
        .expect("a report");
    assert!(report.is_missing("assets/images/gone.png"));
    assert!(!report.is_missing("assets/images/present.png"));
    // A second look with nothing changed scans nothing.
    assert_eq!(app.request_asset_scan().units(), 0);
}

#[test]
fn a_root_with_no_image_is_not_scanned_until_asked() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, _path) = app_in(dir.path(), empty_sheet());
    assert_eq!(app.request_asset_scan().units(), 0);
    assert!(
        app.scan_active_assets(true).units() > 0,
        "Place ▸ Graphic… scans"
    );
}

#[test]
fn the_erc_run_names_the_missing_and_changed_files_but_not_a_pick_waiting() {
    let dir = tempfile::tempdir().unwrap();
    let bytes = png(40, 20);
    write(&dir.path().join("assets/images/present.png"), &bytes);
    let path = dir.path().join("main.snxsch");
    let mut sheets = HashMap::new();
    let mut with_changed = sheet(&content_hash(&bytes));
    with_changed.drawings.push(SchDrawing::Image(SchImage::new(
        Uuid::from_u128(9),
        Point::new(80.0, 10.16),
        (20.0, 10.0),
        "assets/images/present.png".into(),
        "stale".into(),
    )));
    sheets.insert(path.clone(), with_changed);

    let project: HashSet<PathBuf> = [path.clone()].into_iter().collect();
    let none = super::ErcImages::default();
    let missing = super::missing_images_by_sheet(Some(dir.path()), &project, &sheets, &none);
    let on_sheet = &missing[&path];
    assert!(on_sheet.contains(&key("assets/images/gone.png", "ab")));
    assert!(on_sheet.contains(&key("assets/images/present.png", "stale")));
    // #3249: the image whose file holds its content is not reported.
    assert!(!on_sheet.contains(&key("assets/images/present.png", &content_hash(&bytes))));

    let waiting = super::ErcImages {
        pending: vec![(
            dir.path().to_path_buf(),
            "assets/images/gone.png".to_string(),
            "ab".to_string(),
        )],
        ..Default::default()
    };
    let mut only_gone = HashMap::new();
    only_gone.insert(path, sheet(&content_hash(&bytes)));
    let missing = super::missing_images_by_sheet(Some(dir.path()), &project, &only_gone, &waiting);
    assert!(missing.is_empty(), "{missing:?}");
}

/// #3249: a pick waiting for its copy into one project is missing in
/// another project that names the same file and content.
#[test]
fn a_pick_waiting_in_another_root_does_not_hide_a_missing_file() {
    let dir = tempfile::tempdir().unwrap();
    let other = tempfile::tempdir().unwrap();
    let path = dir.path().join("main.snxsch");
    let mut sheets = HashMap::new();
    sheets.insert(path.clone(), sheet("unused"));
    let project: HashSet<PathBuf> = [path.clone()].into_iter().collect();
    let waiting_elsewhere = super::ErcImages {
        pending: vec![(
            other.path().to_path_buf(),
            "assets/images/gone.png".to_string(),
            "ab".to_string(),
        )],
        ..Default::default()
    };

    let missing =
        super::missing_images_by_sheet(Some(dir.path()), &project, &sheets, &waiting_elsewhere);

    assert!(missing[&path].contains(&key("assets/images/gone.png", "ab")));
}

/// #3249: an open sheet reads its images from the root the canvas uses,
/// its project's folder, even from a subfolder outside the run's project.
#[test]
fn an_open_sheet_in_a_subfolder_reads_its_images_from_its_project_root() {
    let other_project = tempfile::tempdir().unwrap();
    let run_project = tempfile::tempdir().unwrap();
    let bytes = png(40, 20);
    write(
        &other_project.path().join("assets/images/present.png"),
        &bytes,
    );
    let nested = other_project.path().join("sub/nested.snxsch");
    let mut sheets = HashMap::new();
    sheets.insert(nested.clone(), sheet(&content_hash(&bytes)));
    let images = super::ErcImages {
        roots: [(nested.clone(), other_project.path().to_path_buf())]
            .into_iter()
            .collect(),
        ..Default::default()
    };

    let missing =
        super::missing_images_by_sheet(Some(run_project.path()), &HashSet::new(), &sheets, &images);

    let on_sheet = &missing[&nested];
    assert!(!on_sheet.contains(&key("assets/images/present.png", &content_hash(&bytes))));
    assert!(on_sheet.contains(&key("assets/images/gone.png", "ab")));
}

fn key(file: &str, hash: &str) -> (String, String) {
    (file.to_string(), hash.to_string())
}

/// #3249: a loose sheet of another folder, checked in a project's run,
/// reads its images from its own folder, not the project's.
#[test]
fn a_loose_sheet_in_a_project_run_reads_its_images_from_its_own_folder() {
    let project = tempfile::tempdir().unwrap();
    let elsewhere = tempfile::tempdir().unwrap();
    let bytes = png(40, 20);
    write(&elsewhere.path().join("assets/images/present.png"), &bytes);
    let loose = elsewhere.path().join("loose.snxsch");
    let mut sheets = HashMap::new();
    sheets.insert(loose.clone(), sheet(&content_hash(&bytes)));

    let none = super::ErcImages::default();
    let missing =
        super::missing_images_by_sheet(Some(project.path()), &HashSet::new(), &sheets, &none);

    let on_sheet = &missing[&loose];
    assert!(!on_sheet.contains(&key("assets/images/present.png", &content_hash(&bytes))));
    assert!(on_sheet.contains(&key("assets/images/gone.png", "ab")));
}

#[test]
fn a_pdf_export_reads_the_placed_files_and_takes_a_waiting_pick_from_memory() {
    let dir = tempfile::tempdir().unwrap();
    let bytes = png(40, 20);
    write(&dir.path().join("assets/images/present.png"), &bytes);
    let (mut app, path) = app_in(dir.path(), sheet(&content_hash(&bytes)));
    app.document_state
        .image_copies
        .push(signex_types::image_asset::PendingImageCopy {
            root: dir.path().to_path_buf(),
            file: "assets/images/gone.png".into(),
            hash: "ab".into(),
            bytes: std::sync::Arc::from(&b"picked"[..]),
        });
    let schematic = app
        .document_state
        .active_engine()
        .unwrap()
        .document()
        .clone();
    let ctx = signex_output::ExportContext {
        sheets: vec![signex_output::SheetSnapshot {
            path,
            schematic,
            sheet_name: "main".into(),
            sheet_number: 1,
            sheet_count: 1,
            placement: Default::default(),
        }],
        metadata: Default::default(),
        netlist: None,
        netlist_sheets: Vec::new(),
        current_sheet: None,
        netlist_placements: Vec::new(),
    };

    let reads = app.export_image_reads(&ctx);
    assert_eq!(
        reads.counts(),
        (1, 1),
        "one file to read, one pick in memory"
    );
    let (options, warnings) = reads.into_options(signex_output::PdfOptions::default());

    assert_eq!(options.images.len(), 2);
    assert!(warnings.is_empty(), "{warnings:?}");
}

/// #3249: a file the export cannot read is said in Messages, not dropped
/// silently.
#[test]
fn a_pdf_export_says_which_image_file_it_left_out() {
    let dir = tempfile::tempdir().unwrap();
    let bytes = png(40, 20);
    write(&dir.path().join("assets/images/present.png"), &bytes);
    let (app, path) = app_in(dir.path(), sheet(&content_hash(&bytes)));
    let schematic = app
        .document_state
        .active_engine()
        .unwrap()
        .document()
        .clone();
    let ctx = signex_output::ExportContext {
        sheets: vec![signex_output::SheetSnapshot {
            path,
            schematic,
            sheet_name: "main".into(),
            sheet_number: 1,
            sheet_count: 1,
            placement: Default::default(),
        }],
        metadata: Default::default(),
        netlist: None,
        netlist_sheets: Vec::new(),
        current_sheet: None,
        netlist_placements: Vec::new(),
    };

    let read = app.export_image_reads(&ctx).read();

    assert_eq!(read.images.len(), 1);
    assert_eq!(read.warnings.len(), 1, "{:?}", read.warnings);
    assert!(
        read.warnings[0].contains("assets/images/gone.png"),
        "{:?}",
        read.warnings
    );
}

/// #3650: an absent file is the fixed reason "the file is not there" in the
/// PDF dialog's line, not the OS error text, and the export still goes on.
#[test]
fn a_pdf_export_says_an_absent_image_file_is_not_there() {
    let dir = tempfile::tempdir().unwrap();
    let bytes = png(40, 20);
    write(&dir.path().join("assets/images/present.png"), &bytes);
    let (app, path) = app_in(dir.path(), sheet(&content_hash(&bytes)));
    let schematic = app
        .document_state
        .active_engine()
        .unwrap()
        .document()
        .clone();
    let ctx = signex_output::ExportContext {
        sheets: vec![signex_output::SheetSnapshot {
            path,
            schematic,
            sheet_name: "main".into(),
            sheet_number: 1,
            sheet_count: 1,
            placement: Default::default(),
        }],
        metadata: Default::default(),
        netlist: None,
        netlist_sheets: Vec::new(),
        current_sheet: None,
        netlist_placements: Vec::new(),
    };

    let read = app.export_image_reads(&ctx).read();

    assert_eq!(read.warnings.len(), 1, "{:?}", read.warnings);
    let line = &read.warnings[0];
    assert!(line.contains("gone.png"), "{line}");
    assert!(line.contains("(the file is not there)"), "{line}");
    assert_eq!(read.images.len(), 1, "the export still has its images");
}

#[test]
fn a_blank_picture_in_the_pdf_is_one_warning_naming_the_files() {
    let files = vec![
        "assets/images/a.gif".to_string(),
        "assets/images/b.jpg".to_string(),
    ];
    let warning = super::export::blank_images_warning(&files).expect("a warning");
    assert!(
        warning.contains("assets/images/a.gif, assets/images/b.jpg"),
        "{warning}"
    );
    assert_eq!(super::export::blank_images_warning(&[]), None);
}

/// How many ownership stamps the first asset scan of `sheets` open sheets
/// with images, all in one folder, computes.
fn ownership_stamps_of_a_first_scan(sheets: usize) -> usize {
    use crate::app::handlers::editing_commands::net_color_driver::add_sheet_with;
    use crate::app::state::ownership_index::OWNERSHIP_STAMPS;
    let dir = tempfile::tempdir().unwrap();
    let (mut app, _path) = app_in(dir.path(), sheet("ab"));
    for i in 1..sheets {
        add_sheet_with(
            &mut app,
            &dir.path().join(format!("s{i}.snxsch")),
            sheet("ab"),
        );
    }
    let before = OWNERSHIP_STAMPS.with(std::cell::Cell::get);

    let task = app.request_asset_scan();

    assert!(task.units() > 0, "a root with images is scanned");
    OWNERSHIP_STAMPS.with(std::cell::Cell::get) - before
}

#[test]
fn an_asset_scan_reads_the_ownership_index_a_fixed_number_of_times() {
    // #3749 (app-tabs-2-3): one read per open sheet made every update
    // O(sheets²).
    assert_eq!(
        ownership_stamps_of_a_first_scan(2),
        ownership_stamps_of_a_first_scan(12)
    );
}
