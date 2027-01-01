//! #2486 — the assembly drawings: as SVG files from Board Print / PDF and
//! `export_assembly_svg`, as SVG text for an agent, and as PDF pages.

use signex_output::{BoardLayerSet, BoardPrintOptions};

use super::tests::{app_with_board, output, run};
use super::{BoardOutputDialog, BoardOutputMsg};
use signex_i18n::RenderTranslatable;

use crate::app::command::{CommandArgs, CommandOutcome};
use crate::app::handlers::menu::export::settle;
use crate::app::handlers::menu::export::tests::reserved_folders;
use crate::app::{Message, Signex};
use crate::ignore::IgnoreResult;
use crate::io_ports::FolderPick;
use crate::keymap::AppCommandId;

fn headless(
    app: &mut Signex,
    id: &str,
    operands: &[&str],
) -> (CommandOutcome, iced::Task<Message>) {
    let command = AppCommandId::new(id).unwrap();
    let args = CommandArgs::parse_operands(&command, operands).expect("operands parse");
    app.run_headless_command_in_test(&command, args)
}

fn answered(outcome: CommandOutcome) -> serde_json::Value {
    match outcome {
        CommandOutcome::Answered(answer) => answer,
        other => panic!("not answered: {other:?}"),
    }
}

fn shown_sets(app: &Signex) -> Option<Vec<BoardLayerSet>> {
    match app.ui_state.board_output.dialog.as_deref()? {
        BoardOutputDialog::Print(state) => Some(state.options.sets.clone()),
        BoardOutputDialog::Reports(_) => None,
    }
}

/// `board_assembly_drawing` on `board` with `side`, typed in the main window.
fn in_window(app: &mut Signex, board: &std::path::Path, side: &str) {
    let document = format!("document={}", board.display());
    let operands = [document.as_str(), side];
    let command = AppCommandId::new("board_assembly_drawing").unwrap();
    let args = CommandArgs::parse_operands(&command, &operands).expect("operands parse");
    let (outcome, task) = app.dispatch_command_reporting(&command, args, None);
    assert_eq!(outcome, CommandOutcome::Ran, "{operands:?}");
    settle(app, task);
}

#[test]
fn the_drawing_command_opens_board_print_on_its_assembly_side_in_a_window() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, board) = app_with_board(dir.path());
    run(&mut app, "board_assembly_drawing");
    assert_eq!(
        shown_sets(&app),
        Some(vec![
            BoardLayerSet::AssemblyTop,
            BoardLayerSet::AssemblyBottom
        ]),
        "no side: both assembly sets"
    );

    for (side, set) in [
        ("side=top", BoardLayerSet::AssemblyTop),
        ("side=bottom", BoardLayerSet::AssemblyBottom),
    ] {
        let _ = output(&mut app, BoardOutputMsg::Closed);
        in_window(&mut app, &board, side);
        assert_eq!(shown_sets(&app), Some(vec![set]), "{side}");
    }
    assert_eq!(
        app.ui_state.board_output.print_options,
        BoardPrintOptions::default(),
        "opening does not change the remembered options"
    );
}

#[test]
fn export_svg_writes_both_drawings_when_no_assembly_set_is_chosen() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, board) = app_with_board(dir.path());
    let task = output(
        &mut app,
        BoardOutputMsg::SvgFolderChosen {
            board,
            options: Box::new(BoardPrintOptions::default()),
            folder: FolderPick::for_test(dir.path()),
            replaced: Vec::new(),
        },
    );
    settle(&mut app, task);
    let top = std::fs::read_to_string(dir.path().join("board-assembly-top.svg")).expect("top");
    let bottom =
        std::fs::read_to_string(dir.path().join("board-assembly-bottom.svg")).expect("bottom");
    assert!(top.contains(">R1</text>") && top.contains(">R2</text>"));
    assert!(!top.contains(">C1</text>"), "C1 is on the bottom");
    assert!(bottom.contains(">C1</text>") && !bottom.contains(">R1</text>"));
}

#[test]
fn export_svg_writes_the_chosen_assembly_sets_only() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, board) = app_with_board(dir.path());
    let options = BoardPrintOptions {
        sets: vec![BoardLayerSet::Top, BoardLayerSet::AssemblyBottom],
        ..BoardPrintOptions::default()
    };
    let task = output(
        &mut app,
        BoardOutputMsg::SvgFolderChosen {
            board,
            options: Box::new(options),
            folder: FolderPick::for_test(dir.path()),
            replaced: Vec::new(),
        },
    );
    settle(&mut app, task);
    assert!(dir.path().join("board-assembly-bottom.svg").exists());
    assert!(!dir.path().join("board-assembly-top.svg").exists());
}

#[test]
fn the_cli_writes_the_named_sides_into_the_folder() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, board) = app_with_board(dir.path());
    let document = format!("document={}", board.display());
    let path = format!("path={}", dir.path().display());
    let (outcome, task) = headless(
        &mut app,
        "export_assembly_svg",
        &[&document, &path, "sides=bottom", "mirror_bottom=false"],
    );
    let answer = answered(outcome);
    let files = answer["files"].as_array().expect("files");
    assert_eq!(files.len(), 1);
    assert_eq!(files[0]["side"], "bottom");
    assert_eq!(files[0]["mirrored"], false);
    settle(&mut app, task);
    assert!(dir.path().join("board-assembly-bottom.svg").exists());
    assert!(
        app.ui_state.board_output.dialog.is_none(),
        "no dialog opens"
    );

    let (outcome, _) = headless(
        &mut app,
        "export_assembly_svg",
        &[&document, &path, "sides=inner"],
    );
    assert!(
        matches!(&outcome, CommandOutcome::Disabled { reason } if reason.render_en_us().contains("side")),
        "{outcome:?}"
    );
}

#[test]
fn the_cli_writes_no_drawing_into_a_reserved_place() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, board) = app_with_board(dir.path());
    let document = format!("document={}", board.display());
    for (folder, word) in reserved_folders(dir.path()) {
        let path = format!("path={}", folder.display());
        let (outcome, task) = headless(&mut app, "export_assembly_svg", &[&document, &path]);
        settle(&mut app, task);
        assert!(
            matches!(&outcome, CommandOutcome::Disabled { reason } if reason.render_en_us().contains(word)),
            "{outcome:?}"
        );
        assert!(!folder.exists(), "nothing written");
    }
}

/// A Signex document as the last name of the folder, in any case and
/// whatever comes before it, is refused before anything is made: a design
/// file keeps its bytes and a library folder gains no file.
#[test]
fn the_cli_refuses_a_design_file_as_the_folder_and_keeps_its_bytes() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, board) = app_with_board(dir.path());
    let document = format!("document={}", board.display());
    let climb = dir.path().join("out").join("..");
    for name in [
        "BOARD.SNXPCB",
        "Other.SnxSch",
        "Other.SNXPRJ",
        "parts.snxSym",
    ] {
        let design = dir.path().join(name);
        std::fs::write(&design, b"a design file").unwrap();
        for folder in [design.clone(), climb.join(name)] {
            let path = format!("path={}", folder.display());
            let (outcome, task) = headless(&mut app, "export_assembly_svg", &[&document, &path]);
            settle(&mut app, task);
            assert!(
                matches!(&outcome, CommandOutcome::Disabled { reason } if reason.render_en_us().contains("Signex document")),
                "{}: {outcome:?}",
                folder.display()
            );
            assert_eq!(std::fs::read(&design).unwrap(), b"a design file");
            assert!(!dir.path().join("out").exists(), "nothing made");
        }
    }
    // A library is a folder: nothing is written into it.
    let library = dir.path().join("libs").join("parts.SNXLIB");
    std::fs::create_dir_all(&library).unwrap();
    let inside = library.join("R.snxsym");
    std::fs::write(&inside, b"a symbol").unwrap();
    let path = format!("path={}", library.display());
    let (outcome, task) = headless(&mut app, "export_assembly_svg", &[&document, &path]);
    settle(&mut app, task);
    assert!(
        matches!(&outcome, CommandOutcome::Disabled { reason } if reason.render_en_us().contains("Signex document")),
        "{outcome:?}"
    );
    assert_eq!(std::fs::read(&inside).unwrap(), b"a symbol");
    assert_eq!(
        std::fs::read_dir(&library).unwrap().count(),
        1,
        "no new entry"
    );
}

/// A script is not told of drawings that were never written.
#[test]
fn the_cli_is_refused_when_the_drawings_are_not_written() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, board) = app_with_board(dir.path());
    let document = format!("document={}", board.display());
    let taken = dir.path().join("taken");
    std::fs::write(&taken, "a file").expect("a file where the folder goes");
    let path = format!("path={}", taken.display());

    let (outcome, task) = headless(&mut app, "export_assembly_svg", &[&document, &path]);

    settle(&mut app, task);
    let CommandOutcome::Disabled { reason } = outcome else {
        panic!("not refused: {outcome:?}");
    };
    let reason = reason.render_en_us();
    assert!(reason.contains("could not write SVG"), "{reason}");
}

#[test]
fn an_agent_reads_a_drawing_as_svg_text_and_nothing_is_written() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, board) = app_with_board(dir.path());
    let document = format!("document={}", board.display());
    let (outcome, task) = headless(
        &mut app,
        "board_assembly_drawing",
        &[&document, "side=bottom"],
    );
    let answer = answered(outcome);
    assert_eq!(task.units(), 0, "no write");
    assert_eq!(answer["side"], "bottom");
    assert_eq!(answer["mirrored"], true, "read from below by default");
    assert_eq!(answer["extent_mm"]["max"], serde_json::json!([50.0, 30.0]));
    let svg = answer["svg"].as_str().expect("svg");
    assert!(svg.starts_with("<?xml") && svg.contains(">C1</text>"));

    let (outcome, _) = headless(&mut app, "board_assembly_drawing", &[&document, "side=up"]);
    assert!(matches!(outcome, CommandOutcome::Disabled { .. }));
}

#[test]
fn the_cli_prints_the_assembly_drawings_as_pdf_pages() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, board) = app_with_board(dir.path());
    let document = format!("document={}", board.display());
    let path = format!("path={}", dir.path().join("assembly.pdf").display());
    let (outcome, task) = headless(
        &mut app,
        "export_board_pdf",
        &[&document, &path, "layers=assembly_top,assembly_bottom"],
    );
    let answer = answered(outcome);
    let pages = answer["pages"].as_array().expect("pages");
    assert_eq!(pages.len(), 2);
    assert_eq!(pages[0]["sets"], serde_json::json!(["assembly_top"]));
    assert_eq!(pages[1]["mirrored"], true);
    settle(&mut app, task);
    let bytes = std::fs::read(dir.path().join("assembly.pdf")).expect("written");
    assert!(bytes.starts_with(b"%PDF-"));
}

#[test]
fn an_export_over_existing_drawings_says_it_replaced_them() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, board) = app_with_board(dir.path());
    let top = dir.path().join("board-assembly-top.svg");
    std::fs::write(&top, "old").unwrap();
    let names = vec![
        "board-assembly-top.svg".to_string(),
        "board-assembly-bottom.svg".to_string(),
    ];
    let replaced = super::assembly::existing_files(dir.path(), &names);
    assert_eq!(
        replaced,
        std::slice::from_ref(&top),
        "only the top file was there"
    );

    crate::diagnostics::init_logging().ignore("the logger may already be installed");
    let since = crate::diagnostics::recent_entries().last().map(|e| e.id);
    let task = output(
        &mut app,
        BoardOutputMsg::SvgFolderChosen {
            board,
            options: Box::new(BoardPrintOptions::default()),
            folder: FolderPick::for_test(dir.path()),
            replaced,
        },
    );
    settle(&mut app, task);
    assert_ne!(std::fs::read_to_string(&top).unwrap(), "old");
    let logged = |needle: String| {
        crate::diagnostics::recent_entries()
            .into_iter()
            .any(|e| Some(e.id) > since && e.message.contains(&needle))
    };
    assert!(logged(format!("Replaced {}", top.display())));
    let bottom = dir.path().join("board-assembly-bottom.svg");
    assert!(logged(format!("Wrote {}", bottom.display())));
}

/// #1416: under the full class codes the assembly drawings, from Outputs and
/// from the agent command, print the designators as shown (signed), as Fab
/// Outputs does.
#[test]
fn the_assembly_drawings_print_the_shown_designators() {
    use signex_output::AssemblySvgOptions;
    use signex_types::designator::DesignatorStandard;
    use signex_types::pcb_layer::BoardSide;
    let dir = tempfile::tempdir().unwrap();
    let (mut app, board) = app_with_board(dir.path());
    app.document_state.projects[0]
        .data
        .set_designator_standard(Some(DesignatorStandard::Iec81346_2Full));
    let shown = app
        .document_state
        .pcb_board_shown(&board)
        .expect("open")
        .footprints
        .iter()
        .map(|f| f.reference.clone())
        .find(|reference| reference.ends_with("C1"))
        .expect("C1");
    assert_ne!(shown, "C1", "the standard signs the designator");
    let label = format!(">{shown}</text>");

    let document = format!("document={}", board.display());
    let (outcome, _) = headless(
        &mut app,
        "board_assembly_drawing",
        &[&document, "side=bottom"],
    );
    let answer = answered(outcome);
    let svg = answer["svg"].as_str().expect("svg");
    assert!(svg.contains(&label), "agent drawing: {svg}");
    assert!(!svg.contains(">C1</text>"), "no unsigned designator");

    let marks = app.printed_not_fitted(&board);
    let files = app
        .assembly_svgs_of(
            &board,
            &[BoardSide::Bottom],
            (AssemblySvgOptions::default(), &marks),
            dir.path(),
        )
        .expect("open board");
    assert!(files[0].svg.contains(&label), "Outputs drawing");
}

/// The SVGs into `folder` as the folder picker answers.
fn picked(app: &mut Signex, board: &std::path::Path, folder: &std::path::Path) {
    let task = output(
        app,
        BoardOutputMsg::SvgFolderChosen {
            board: board.to_path_buf(),
            options: Box::new(BoardPrintOptions::default()),
            folder: FolderPick::for_test(folder),
            replaced: Vec::new(),
        },
    );
    settle(app, task);
}

/// #4287: the folder picker refuses what the command refuses, before
/// anything is written: a library folder, a folder below a document's name,
/// one inside `.git`, and an open library's folder; the library's file
/// keeps its bytes and no entry appears.
#[test]
fn the_picker_refuses_a_folder_no_export_writes_into() {
    use crate::app::handlers::menu::export::tests::{document_folders, names_in, open_library_in};
    let dir = tempfile::tempdir().unwrap();
    let (mut app, board) = app_with_board(dir.path());
    let library = dir.path().join("parts.SNXLIB");
    let mut folders = document_folders(dir.path());
    folders.extend(reserved_folders(dir.path()));
    let open = dir.path().join("Lib");
    open_library_in(&mut app, &open);
    folders.push((open.clone(), "a place of the library"));
    folders.push((open.join("symbols"), "a place of the library"));
    folders.push((
        open.join("assets").join("datasheets"),
        "a place of the library",
    ));
    let library_names = names_in(&library);
    let open_names = names_in(&open);
    for (folder, why) in folders {
        picked(&mut app, &board, &folder);
        assert_eq!(
            std::fs::read(library.join("R.snxsym")).unwrap(),
            b"a symbol"
        );
        assert_eq!(names_in(&library), library_names, "{why}");
        assert_eq!(names_in(&open), open_names, "{why}");
        assert!(
            !folder.join("board-assembly-top.svg").exists(),
            "{why}: {}",
            folder.display()
        );
    }
    assert!(!dir.path().join("board.snxpcb").join("out").exists());
}

/// #4287: the rule refuses only a library's own places and documents'
/// names: a project's `Outputs/` beside an open project library
/// (`P/Lib.snxlib`), that project folder itself and a path that climbs out
/// of a document's name (`old.snxpcb/../out`, read as `out`) are written.
/// A name that only starts with `snx` (`out.snx_backup`) is refused by the
/// command, by the #4254 rule (Caner, #4313).
#[test]
fn folders_beside_a_library_are_written_and_a_snx_named_one_is_refused() {
    use crate::app::handlers::menu::export::tests::open_library_in;
    let dir = tempfile::tempdir().unwrap();
    let (mut app, board) = app_with_board(dir.path());
    let document = format!("document={}", board.display());
    let project = dir.path().join("P");
    open_library_in(&mut app, &project);
    // A folder named like a document, so the system can climb out of it.
    let named = dir.path().join("old.snxpcb");
    std::fs::create_dir(&named).unwrap();
    let climbed = named.join("..").join("out");

    let backup = dir.path().join("out.snx_backup");
    let path = format!("path={}", backup.display());
    let (outcome, task) = headless(&mut app, "export_assembly_svg", &[&document, &path]);
    settle(&mut app, task);
    let CommandOutcome::Disabled { reason } = &outcome else {
        panic!("{}: {outcome:?}", backup.display());
    };
    let said = reason.render_en_us();
    assert!(said.contains("Signex document"), "{said}");
    assert!(!backup.exists(), "nothing made");

    let cases = [
        (project.join("Outputs"), project.join("Outputs")),
        (project.clone(), project.clone()),
        (climbed, dir.path().join("out")),
    ];
    for (folder, lands) in cases {
        let path = format!("path={}", folder.display());
        let (outcome, task) = headless(&mut app, "export_assembly_svg", &[&document, &path]);
        settle(&mut app, task);
        assert!(
            matches!(outcome, CommandOutcome::Answered(_)),
            "{}: {outcome:?}",
            folder.display()
        );
        assert!(
            lands.join("board-assembly-top.svg").exists(),
            "{}",
            lands.display()
        );
    }
}

/// #4287: the command refuses a folder below a document's name, not only
/// one named as a document, and an open library's folder.
#[test]
fn the_cli_refuses_a_folder_below_a_document_or_in_an_open_library() {
    use crate::app::handlers::menu::export::tests::{document_folders, open_library_in};
    let dir = tempfile::tempdir().unwrap();
    let (mut app, board) = app_with_board(dir.path());
    let document = format!("document={}", board.display());
    let open = dir.path().join("Lib");
    open_library_in(&mut app, &open);
    let mut folders = document_folders(dir.path());
    folders.push((open.clone(), "a place of the library"));
    for (folder, why) in folders {
        let path = format!("path={}", folder.display());
        let (outcome, task) = headless(&mut app, "export_assembly_svg", &[&document, &path]);
        settle(&mut app, task);
        let CommandOutcome::Disabled { reason } = &outcome else {
            panic!("{why}: {outcome:?}");
        };
        let said = reason.render_en_us();
        assert!(said.contains(why), "{why}: {said}");
        assert!(!folder.join("board-assembly-top.svg").exists(), "{why}");
    }
}
