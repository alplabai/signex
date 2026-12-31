//! #4445: the outputs of a board mark a part on a closed sheet not fitted as
//! the sheet's file says when the output is made, and make nothing when a
//! sheet cannot be read.

use std::path::{Path, PathBuf};

use iced::Task;
use signex_i18n::RenderTranslatable as _;
use signex_output::{BoardLayerSet, BoardPrintOptions};
use signex_types::format::SnxSchematic;
use signex_types::project::VariantPart;
use signex_types::schematic::SchematicSheet;

use super::BoardOutputMsg;
use super::tests::{app_with_board, output};
use crate::app::command::{CommandArgs, CommandOutcome};
use crate::app::handlers::menu::export::settle;
use crate::app::handlers::menu::export::tests::sheet_with_net;
use crate::app::{Message, Signex};
use crate::io_ports::{FolderPick, SavePick};
use crate::keymap::AppCommandId;

/// The not-fitted ink as an SVG colour.
const SVG_CROSS: &str = "#a8301f";

fn pdf_cross() -> String {
    let (r, g, b) = signex_output::AssemblyInk::NotFitted.rgb(false);
    format!("{r} {g} {b} RG")
}

fn write_sheet(path: &Path, sheet: SchematicSheet) {
    let text = SnxSchematic::new(sheet).write_string().expect("encode");
    std::fs::write(path, text).expect("write sheet");
}

/// The closed sheet R1 is on, which the variant Lite fits or not.
fn write_child(dir: &Path, fitted: &str) {
    let mut child = sheet_with_net("R1", "N", &[]);
    child.symbols[0]
        .fields
        .insert("Fitted@Lite".to_string(), fitted.to_string());
    write_sheet(&dir.join("child.snxsch"), child);
}

/// The fixture board in a project whose sheets are all closed. R1 is not
/// fitted in Lite, the active variant.
fn app_with_closed_sheets(dir: &Path) -> (Signex, PathBuf) {
    let (mut app, board) = app_with_board(dir);
    let root = sheet_with_net("X1", "N", &["child.snxsch"]);
    write_sheet(&dir.join("root.snxsch"), root);
    write_child(dir, "no");
    app.document_state.settings.cross_out_not_fitted = true;
    let data = &mut app.document_state.projects[0].data;
    data.schematic_root = Some("root.snxsch".to_string());
    data.variant_definitions = vec!["Lite".to_string()];
    data.active_variant = Some("Lite".to_string());
    (app, board)
}

fn run(app: &mut Signex, id: &str, board: &Path, operands: &[String]) -> CommandOutcome {
    let command = AppCommandId::new(id).unwrap();
    let document = format!("document={}", board.display());
    let mut named = vec![document.as_str()];
    named.extend(operands.iter().map(String::as_str));
    let args = CommandArgs::parse_operands(&command, &named).expect("operands parse");
    let (outcome, task) = app.run_headless_command_in_test(&command, args);
    settle(app, task);
    outcome
}

fn answered(outcome: CommandOutcome) -> serde_json::Value {
    match outcome {
        CommandOutcome::Answered(answer) => answer,
        other => panic!("not answered: {other:?}"),
    }
}

fn refused(outcome: CommandOutcome) -> String {
    match outcome {
        CommandOutcome::Disabled { reason } => reason.render_en_us(),
        other => panic!("not refused: {other:?}"),
    }
}

fn path_operand(path: &Path) -> String {
    format!("path={}", path.display())
}

/// The commands that draw the board, each with the operands that send its
/// files below `out`.
fn drawing_commands(out: &Path) -> Vec<(&'static str, Vec<String>)> {
    let pdf = vec![
        path_operand(&out.join("board.pdf")),
        "layers=assembly_top".to_string(),
    ];
    let files = vec![path_operand(out), "kinds=assembly_svg".to_string()];
    vec![
        ("export_board_pdf", pdf),
        ("export_assembly_svg", vec![path_operand(out)]),
        ("board_assembly_drawing", vec!["side=top".to_string()]),
        ("fabrication_outputs", files),
    ]
}

/// The answer and every file of `out` as one text.
fn made(answer: &serde_json::Value, out: &Path) -> String {
    let mut all = answer.to_string();
    for entry in std::fs::read_dir(out).unwrap() {
        let bytes = std::fs::read(entry.unwrap().path()).unwrap();
        all.push_str(&String::from_utf8_lossy(&bytes));
    }
    all
}

fn is_crossed(made: &str) -> bool {
    made.contains(SVG_CROSS) || made.contains(&pdf_cross())
}

/// Each command follows the file of the closed sheet at the time it runs, with
/// no read of an earlier output kept.
#[test]
fn each_command_marks_a_part_as_its_closed_sheet_says_now() {
    for index in 0..drawing_commands(Path::new("")).len() {
        let dir = tempfile::tempdir().unwrap();
        let (mut app, board) = app_with_closed_sheets(dir.path());
        let out = tempfile::tempdir().unwrap();
        let (id, operands) = drawing_commands(out.path()).swap_remove(index);
        let answer = answered(run(&mut app, id, &board, &operands));
        assert!(
            is_crossed(&made(&answer, out.path())),
            "{id}: R1 is left out"
        );

        write_child(dir.path(), "yes");
        let out = tempfile::tempdir().unwrap();
        let (id, operands) = drawing_commands(out.path()).swap_remove(index);
        let answer = answered(run(&mut app, id, &board, &operands));
        assert!(
            !is_crossed(&made(&answer, out.path())),
            "{id}: R1 is fitted"
        );
    }
}

#[test]
fn each_command_is_refused_when_a_closed_sheet_cannot_be_read() {
    for index in 0..drawing_commands(Path::new("")).len() {
        let dir = tempfile::tempdir().unwrap();
        let (mut app, board) = app_with_closed_sheets(dir.path());
        std::fs::remove_file(dir.path().join("child.snxsch")).unwrap();
        let out = tempfile::tempdir().unwrap();
        let (id, operands) = drawing_commands(out.path()).swap_remove(index);
        let why = refused(run(&mut app, id, &board, &operands));
        assert!(why.contains("child.snxsch"), "{id}: {why}");
        let files = std::fs::read_dir(out.path()).unwrap().count();
        assert_eq!(files, 0, "{id}: nothing written");
    }
}

/// The project leaves out each part of the board in Lite by its own setting,
/// except the footprint `but`.
fn leave_out_by_setting(app: &mut Signex, board: &Path, but: Option<&str>) {
    let pcb = app.document_state.pcb_board(board).expect("the board");
    let parts = (pcb.footprints.iter())
        .filter(|footprint| Some(footprint.reference.as_str()) != but)
        .map(|footprint| VariantPart {
            variant: "Lite".into(),
            designator: footprint.reference.clone(),
            fitted: Some(false),
            ..VariantPart::default()
        })
        .collect();
    app.document_state.projects[0].data.variant_settings.parts = parts;
}

/// The setting counts before the closed sheet, so that sheet is not needed.
#[test]
fn parts_a_setting_decides_are_drawn_without_their_closed_sheet() {
    for index in 0..drawing_commands(Path::new("")).len() {
        let dir = tempfile::tempdir().unwrap();
        let (mut app, board) = app_with_closed_sheets(dir.path());
        leave_out_by_setting(&mut app, &board, None);
        std::fs::remove_file(dir.path().join("child.snxsch")).unwrap();
        let out = tempfile::tempdir().unwrap();
        let (id, operands) = drawing_commands(out.path()).swap_remove(index);

        let answer = answered(run(&mut app, id, &board, &operands));

        assert!(is_crossed(&made(&answer, out.path())), "{id}");
    }
}

/// The standoff MH1 is on no sheet, but only the closed sheets can tell.
#[test]
fn a_footprint_without_a_part_needs_the_closed_sheets() {
    for index in 0..drawing_commands(Path::new("")).len() {
        let dir = tempfile::tempdir().unwrap();
        let (mut app, board) = app_with_closed_sheets(dir.path());
        leave_out_by_setting(&mut app, &board, Some("MH1"));
        std::fs::remove_file(dir.path().join("child.snxsch")).unwrap();
        let out = tempfile::tempdir().unwrap();
        let (id, operands) = drawing_commands(out.path()).swap_remove(index);

        let why = refused(run(&mut app, id, &board, &operands));

        assert!(why.contains("child.snxsch"), "{id}: {why}");
    }
}

/// Only C1, on the bottom, needs the closed sheets, one of which is gone: a
/// top drawing does not read them. A copper page does, since the pads of a
/// through-hole part are on it from either side.
#[test]
fn a_drawing_reads_the_closed_sheets_only_for_the_side_it_draws() {
    let drawings = [
        ("board_assembly_drawing", "side=top", "side=bottom"),
        ("export_assembly_svg", "sides=top", "sides=top,bottom"),
        (
            "export_board_pdf",
            "layers=assembly_top",
            "layers=assembly_bottom",
        ),
        ("export_board_pdf", "layers=assembly_top", "layers=top"),
    ];
    for (id, top_only, needs_sheets) in drawings {
        let dir = tempfile::tempdir().unwrap();
        let (mut app, board) = app_with_closed_sheets(dir.path());
        leave_out_by_setting(&mut app, &board, Some("C1"));
        std::fs::remove_file(dir.path().join("child.snxsch")).unwrap();
        let out = tempfile::tempdir().unwrap();
        let target = match id {
            "export_board_pdf" => vec![path_operand(&out.path().join("board.pdf"))],
            "export_assembly_svg" => vec![path_operand(out.path())],
            _ => Vec::new(),
        };
        let with = |named: &str| [target.clone(), vec![named.to_string()]].concat();

        let why = refused(run(&mut app, id, &board, &with(needs_sheets)));
        assert!(why.contains("child.snxsch"), "{id} {needs_sheets}: {why}");

        let answer = answered(run(&mut app, id, &board, &with(top_only)));
        assert!(
            is_crossed(&made(&answer, out.path())),
            "{id} {top_only}: R1 is left out"
        );
    }
}

/// The answers of the window's two dialogs, writing into `out`.
fn window_exports(app: &mut Signex, board: &Path, out: &Path) -> Vec<Task<Message>> {
    let options = BoardPrintOptions {
        sets: vec![BoardLayerSet::AssemblyTop],
        ..BoardPrintOptions::default()
    };
    let pdf = BoardOutputMsg::PdfPathChosen {
        board: board.to_path_buf(),
        options: Box::new(options.clone()),
        path: SavePick::for_test(out.join("board.pdf")),
    };
    let svg = BoardOutputMsg::SvgFolderChosen {
        board: board.to_path_buf(),
        options: Box::new(options),
        folder: FolderPick::for_test(out),
        replaced: Vec::new(),
    };
    vec![output(app, pdf), output(app, svg)]
}

#[test]
fn the_window_exports_mark_a_part_as_its_closed_sheet_says() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, board) = app_with_closed_sheets(dir.path());
    let out = tempfile::tempdir().unwrap();
    let tasks = window_exports(&mut app, &board, out.path());
    settle(&mut app, Task::batch(tasks));
    let pdf = std::fs::read(out.path().join("board.pdf")).expect("the PDF");
    assert!(String::from_utf8_lossy(&pdf).contains(&pdf_cross()));
    let svg = std::fs::read_to_string(out.path().join("board-assembly-top.svg"));
    assert!(svg.expect("the drawing").contains(SVG_CROSS));
}

#[test]
fn the_window_exports_write_nothing_when_a_closed_sheet_cannot_be_read() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, board) = app_with_closed_sheets(dir.path());
    std::fs::remove_file(dir.path().join("child.snxsch")).unwrap();
    let out = tempfile::tempdir().unwrap();
    let tasks = window_exports(&mut app, &board, out.path());
    settle(&mut app, Task::batch(tasks));
    assert_eq!(std::fs::read_dir(out.path()).unwrap().count(), 0);
    let notice = app.document_view.error_notice.as_ref().expect("refused");
    let why = notice.detail.render_en_us();
    assert!(why.contains("child.snxsch"), "{why}");
}
