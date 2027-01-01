//! #3376: Board Print / PDF, the assembly drawings (PDF pages, SVG files,
//! the agent's SVG text) and Generate's assembly documents mark the
//! footprints the board view crosses out: the ones the project's active
//! variant leaves out, while "Cross out not-fitted parts" is on.

use std::collections::HashSet;
use std::path::Path;

use signex_output::{AssemblySvgOptions, BoardLayerSet, BoardPrintOptions};
use signex_types::pcb_layer::BoardSide;
use signex_types::project::{VariantPart, VariantSettings};
use uuid::Uuid;

use super::tests::app_with_board;
use crate::app::Signex;

/// The not-fitted ink as an SVG colour and as a PDF stroke colour.
const SVG_CROSS: &str = "#a8301f";

fn pdf_cross() -> String {
    let (r, g, b) = signex_output::AssemblyInk::NotFitted.rgb(false);
    format!("{r} {g} {b} RG")
}

/// The variant Lite leaves R1 out and is active.
fn lite_leaves_out_r1(app: &mut Signex) {
    app.document_state.settings.cross_out_not_fitted = true;
    let data = &mut app.document_state.projects[0].data;
    data.variant_definitions = vec!["Lite".to_string()];
    data.active_variant = Some("Lite".to_string());
    data.variant_settings = VariantSettings {
        parts: vec![VariantPart {
            variant: "Lite".into(),
            designator: "R1".into(),
            fitted: Some(false),
            ..VariantPart::default()
        }],
        ..VariantSettings::default()
    };
}

fn uuid_of(app: &Signex, board: &Path, reference: &str) -> Uuid {
    let pcb = app.document_state.pcb_board(board).expect("the board");
    pcb.footprints
        .iter()
        .find(|fp| fp.reference == reference)
        .map(|fp| fp.uuid)
        .expect("the footprint")
}

#[test]
fn a_print_marks_what_the_board_view_crosses_out() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, board) = app_with_board(dir.path());
    lite_leaves_out_r1(&mut app);
    let r1 = uuid_of(&app, &board, "R1");
    assert_eq!(app.printed_not_fitted(&board), HashSet::from([r1]));

    app.document_state.settings.cross_out_not_fitted = false;
    assert!(app.printed_not_fitted(&board).is_empty(), "preference off");

    app.document_state.settings.cross_out_not_fitted = true;
    app.document_state.projects[0].data.active_variant = None;
    assert!(app.printed_not_fitted(&board).is_empty(), "Base fits R1");
}

#[test]
fn board_print_crosses_out_the_part_on_its_side_page_and_drawing() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, board) = app_with_board(dir.path());
    let options = BoardPrintOptions {
        sets: vec![BoardLayerSet::Top, BoardLayerSet::AssemblyTop],
        ..BoardPrintOptions::default()
    };
    let crosses = |app: &Signex| {
        let marks = app.printed_not_fitted(&board);
        let pdf = app.board_pdf_of(&board, &options, &marks).expect("the PDF");
        String::from_utf8_lossy(&pdf.bytes)
            .matches(&pdf_cross())
            .count()
    };
    assert_eq!(crosses(&app), 0, "every part fitted");
    lite_leaves_out_r1(&mut app);
    assert_eq!(crosses(&app), 2, "the Top Side page and the top drawing");
}

#[test]
fn the_assembly_svg_and_the_agents_drawing_cross_out_the_part() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, board) = app_with_board(dir.path());
    lite_leaves_out_r1(&mut app);
    let marks = app.printed_not_fitted(&board);
    let files = app
        .assembly_svgs_of(
            &board,
            &[BoardSide::Top, BoardSide::Bottom],
            (AssemblySvgOptions::default(), &marks),
            dir.path(),
        )
        .expect("open board");
    assert!(files[0].svg.contains(SVG_CROSS), "top: {}", files[0].svg);
    assert!(!files[1].svg.contains(SVG_CROSS), "R1 is a top part");

    let command = crate::keymap::AppCommandId::new("board_assembly_drawing").unwrap();
    let document = format!("document={}", board.display());
    let operands = [document.as_str(), "side=top"];
    let args = crate::app::command::CommandArgs::parse_operands(&command, &operands)
        .expect("operands parse");
    let (outcome, _) = app.run_headless_command_in_test(&command, args);
    let answer = match outcome {
        crate::app::command::CommandOutcome::Answered(answer) => answer,
        other => panic!("not answered: {other:?}"),
    };
    let svg = answer["svg"].as_str().expect("svg");
    assert!(svg.contains(SVG_CROSS), "agent drawing: {svg}");
}

/// #4201: an Export Job's board work (`output_job/board_work.rs`
/// `job_not_fitted`) takes the board view's set through `printed_not_fitted`,
/// so today it follows the preference, and it is empty for a variant other
/// than the active one. A move of the preference keeps these results.
#[test]
fn an_output_job_crosses_out_the_board_views_set_for_the_active_variant_only() {
    use signex_types::output_job::{GerberSettings, OutputKind, PlannedOutput};
    use signex_types::project::BASE_VARIANT;

    use crate::app::handlers::menu::export::job_outputs::JobWork;

    let dir = tempfile::tempdir().unwrap();
    let (mut app, board) = app_with_board(dir.path());
    lite_leaves_out_r1(&mut app);
    let r1 = uuid_of(&app, &board, "R1");
    // A kind that lists no parts, so the writer takes any variant name; the
    // set is decided for every board output the same way.
    let output = PlannedOutput {
        name: "Gerbers".to_string(),
        kind: OutputKind::Gerber,
        file: "board".to_string(),
        dpi: 0,
        odb_folder: false,
        gerber: GerberSettings::default(),
    };
    let crossed = |app: &Signex, variant: &str| -> HashSet<Uuid> {
        match app.board_job_work(&board, &output, variant) {
            Ok(JobWork::Board { job, .. }) => job.documents.not_fitted.clone(),
            Ok(_) => panic!("a board output makes board work"),
            Err(why) => panic!("{why}"),
        }
    };

    assert_eq!(crossed(&app, "Lite"), HashSet::from([r1]), "the active one");
    assert!(crossed(&app, BASE_VARIANT).is_empty(), "another variant");
    app.document_state.settings.cross_out_not_fitted = false;
    assert!(crossed(&app, "Lite").is_empty(), "preference off");
}
