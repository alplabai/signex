//! A query whose result needs every sheet of its project (2026-12-30, a
//! query that needs a closed sheet, point 4): it reads the closed ones and
//! is refused, by name, over each one it did not read, one a page declares
//! and no sheet symbol places included.

use signex_types::schematic::Symbol;

use super::variant_edits::said_of;
use super::*;

/// The queries this holds for.
pub(super) const WHOLE: [&str; 3] = ["compare_variants", "query_power_tree", "query_rail_budget"];

pub(super) const TOP: &str = "top.snxsch";
pub(super) const CHILD: &str = "child.snxsch";
/// A page the project lists and no sheet symbol places.
pub(super) const PAGE: &str = "page.snxsch";

/// A sheet with the one part `reference` on the rail VIN_12V, `role` being
/// `Supply` or `Load`. The variant Lite does not fit it.
pub(super) fn with_part(reference: &str, role: &str) -> SchematicSheet {
    let fields = [
        (format!("Rail {role} VIN_12V"), "250mA"),
        ("DNP@Lite".into(), "yes"),
    ];
    let part = Symbol {
        uuid: uuid::Uuid::now_v7(),
        lib_id: "Device:U".into(),
        reference: reference.into(),
        value: reference.into(),
        unit: 1,
        fields: (fields.into_iter())
            .map(|(name, value)| (name, value.to_string()))
            .collect(),
        ..Symbol::default()
    };
    SchematicSheet {
        uuid: uuid::Uuid::now_v7(),
        paper_size: "A4".into(),
        symbols: vec![part],
        ..SchematicSheet::default()
    }
}

/// The open root sheet, which places `child.snxsch`.
fn top() -> SchematicSheet {
    SchematicSheet {
        child_sheets: vec![child(CHILD)],
        ..with_part("J1", "Supply")
    }
}

/// A project of an open root sheet and the pages `listed` beside it.
pub(super) fn project(make: fn(&[&str]) -> Scene, listed: &[&str]) -> Scene {
    let pages: Vec<&str> = std::iter::once(TOP).chain(listed.iter().copied()).collect();
    let mut scene = make(&pages);
    let data = &mut scene.app.document_state.projects[0].data;
    data.variant_definitions = vec!["Lite".to_string()];
    scene.save(TOP, top());
    scene.open(TOP, top());
    scene
}

/// What `variant_bom` answers in the call itself: it reads in the window
/// code, so nothing of it waits.
fn bom_at_once(app: &mut Signex) -> CommandOutcome {
    let command = AppCommandId::new("variant_bom").expect("a catalog id");
    let file = app.document_state.projects[0].path.display();
    let operand = format!("document={file}");
    let args = CommandArgs::parse_operands(&command, &[operand.as_str()]).expect("operands");
    let (outcome, _) = app.run_query(&command, &args).expect("a query");
    let waits = matches!(outcome, CommandOutcome::Deferred { .. });
    assert!(!waits, "variant_bom answers at once");
    outcome
}

pub(super) fn outcome(scene: &mut Scene, query: &str, is_agent: bool) -> CommandOutcome {
    if query == "variant_bom" {
        return if is_agent {
            scene
                .app
                .as_asked(Origin::agent(Some(7)), true, bom_at_once)
        } else {
            bom_at_once(&mut scene.app)
        };
    }
    let asked = if is_agent {
        let ask = |app: &mut Signex| ask_for(app, query);
        scene.app.as_asked(Origin::agent(Some(7)), true, ask)
    } else {
        ask_for(&mut scene.app, query)
    };
    scene.settle(asked)
}

/// The refusal of `query`, the same for a person and for an agent.
pub(super) fn refusal_of(scene: &mut Scene, query: &str) -> String {
    let told = refused(outcome(scene, query, false));
    assert_eq!(refused(outcome(scene, query, true)), told, "{query}");
    told
}

/// `sheet` of the project as a refusal names it, with `reason`.
pub(super) fn named(scene: &Scene, sheet: &str, reason: &str) -> String {
    format!("`{}` ({reason})", scene.folder.join(sheet).display())
}

#[test]
fn closed_sheets_are_read_through_the_store_and_answered() {
    for query in WHOLE {
        let mut scene = project(scene, &[PAGE]);
        scene.save(CHILD, with_part("U1", "Load"));
        scene.save(PAGE, with_part("U2", "Load"));

        let answer = answered(outcome(&mut scene, query, true)).to_string();

        assert!(answer.contains("\"U1\""), "{query}: {answer}");
        assert!(answer.contains("\"U2\""), "{query}: {answer}");
        let mut read = scene.read();
        read.sort();
        assert_eq!(read, [CHILD, PAGE], "{query}");
    }
}

/// Every sheet not read is in the one refusal, each with its own reason, and
/// one that was read is not.
#[test]
fn every_sheet_that_was_not_read_is_named_in_the_refusal() {
    for query in WHOLE {
        let mut scene = project(scene, &[PAGE, "bad.snxsch", "good.snxsch"]);
        std::fs::create_dir(scene.folder.join("bad.snxsch")).expect("a folder in its place");
        scene.save("good.snxsch", with_part("U3", "Load"));

        let told = refusal_of(&mut scene, query);

        for (sheet, reason) in [
            (CHILD, "missing"),
            (PAGE, "missing"),
            ("bad.snxsch", "refused: not a regular file"),
        ] {
            let named = named(&scene, sheet, reason);
            assert!(told.contains(&named), "{query}: {named} in {told}");
        }
        assert!(!told.contains("good.snxsch"), "{query}: {told}");
        assert!(!told.contains(TOP), "{query}: {told}");
    }
}

/// The hierarchy is whole: only a page of the project is missing.
#[test]
fn a_declared_page_no_sheet_symbol_places_counts() {
    for query in WHOLE {
        let mut scene = project(scene, &[PAGE]);
        scene.save(CHILD, with_part("U1", "Load"));

        let told = refusal_of(&mut scene, query);

        let named = named(&scene, PAGE, "missing");
        assert!(told.contains(&named), "{query}: {told}");
        assert!(!told.contains(CHILD), "{query}: {told}");
    }
}

#[test]
fn a_page_outside_the_folder_refuses_the_query() {
    for query in WHOLE {
        let mut scene = project(scene, &["../far.snxsch"]);
        scene.save(CHILD, with_part("U1", "Load"));
        save(scene.base.path(), "far.snxsch", with_part("U9", "Load"));

        let told = refusal_of(&mut scene, query);

        assert!(
            told.contains("far.snxsch` (refused: outside the project folder)"),
            "{query}: {told}"
        );
        assert!(!scene.read().contains(&"far.snxsch".to_string()), "{query}");
    }
}

/// Only a query that needs a closed file is refused over the folder.
#[test]
fn an_unbound_project_answers_while_every_sheet_is_open() {
    for query in WHOLE {
        let mut scene = project(unbound_scene, &[]);
        scene.save(CHILD, with_part("U1", "Load"));

        let told = refusal_of(&mut scene, query);

        assert!(told.contains("was not bound"), "{query}: {told}");
        assert!(told.contains(CHILD), "{query}: {told}");
        scene.open(CHILD, with_part("U1", "Load"));
        answered(outcome(&mut scene, query, true));
        assert_eq!(scene.read(), Vec::<String>::new(), "{query}");
    }
}

/// The rail budget of a project with every sheet open and the board `file`
/// beside them, not open.
fn rail_budget_with_board(make: fn(&[&str]) -> Scene, file: &str) -> (Scene, CommandOutcome) {
    let mut scene = project(make, &[]);
    scene.open(CHILD, with_part("U1", "Load"));
    scene.app.document_state.projects[0].data.pcb_file = Some(file.to_string());
    let board = signex_types::project::SetupProfile::Standard.pcb(2);
    let text = signex_types::format::SnxPcb::new(board.new_board());
    let text = text.write_string().expect("encode");
    std::fs::write(scene.folder.join(file), text).expect("write the board");
    let outcome = outcome(&mut scene, "query_rail_budget", true);
    (scene, outcome)
}

#[test]
fn a_closed_board_is_read_through_the_store() {
    let (scene, outcome) = rail_budget_with_board(scene, "board.snxpcb");

    assert_eq!(answered(outcome)["warnings"], json!([]));
    assert_eq!(scene.read(), ["board.snxpcb"]);
}

/// A board only leaves parts out of the BOM, so one that was not read is a
/// warning; the sheets are all there.
#[test]
fn a_board_outside_the_folder_is_a_warning() {
    let (scene, outcome) = rail_budget_with_board(scene, "../far.snxpcb");

    let warnings = answered(outcome)["warnings"].to_string();
    assert!(
        warnings.contains("far.snxpcb could not be read (refused: outside the project folder)"),
        "{warnings}"
    );
    assert_eq!(scene.read(), Vec::<String>::new());
}

/// The warning gives the board and a word a program can match on. What the
/// parser said stays on this machine, in Messages and the log, and is not
/// among the lines a command client's reply carries.
#[test]
fn the_parsers_text_about_a_board_goes_to_messages_and_not_into_the_answer() {
    for is_agent in [false, true] {
        let mut scene = project(scene, &[]);
        scene.open(CHILD, with_part("U1", "Load"));
        scene.app.document_state.projects[0].data.pcb_file = Some("bad.snxpcb".to_string());
        let board = scene.folder.join("bad.snxpcb");
        std::fs::write(&board, "not a board").expect("the file");
        let error = signex_types::format::SnxPcb::parse("not a board");
        let error = error.expect_err("no board").to_string();
        let text = error.split_whitespace().collect::<Vec<_>>().join(" ");
        let mark = crate::diagnostics::newest_entry_id();
        let reply = crate::diagnostics::Capture::begin();

        let answer = answered(outcome(&mut scene, "query_rail_budget", is_agent));

        let warning = answer["warnings"][0].as_str().expect("a warning");
        let named = format!("{} could not be read (not_a_board)", board.display());
        assert!(warning.contains(&named), "{warning}");
        let line_of_it = error.lines().next().expect("a line");
        assert!(!answer.to_string().contains(line_of_it), "{answer}");
        let line = format!("{} was not read (not_a_board): {text}", board.display());
        assert_eq!(said_of(&board, mark), [line]);
        let in_reply = reply.finish();
        assert!(!in_reply.iter().any(|entry| entry.message.contains(&text)));
    }
}

#[test]
fn an_unbound_project_with_its_board_closed_is_refused() {
    let (scene, outcome) = rail_budget_with_board(unbound_scene, "board.snxpcb");

    let told = refused(outcome);
    assert!(told.contains("board.snxpcb"), "{told}");
    assert!(told.contains("was not bound"), "{told}");
    assert_eq!(scene.read(), Vec::<String>::new());
}

/// `variant_bom` is a BOM as well. It still reads the sheets itself, so it is
/// not one of [`WHOLE`].
#[test]
fn a_variant_bom_names_every_sheet_that_was_not_read() {
    let mut scene = project(scene, &[PAGE, "good.snxsch"]);
    scene.save("good.snxsch", with_part("U3", "Load"));

    let told = refusal_of(&mut scene, "variant_bom");

    for sheet in [CHILD, PAGE] {
        let named = named(&scene, sheet, "missing");
        assert!(told.contains(&named), "{named} in {told}");
    }
    assert!(!told.contains("good.snxsch"), "{told}");

    scene.save(CHILD, with_part("U1", "Load"));
    scene.save(PAGE, with_part("U2", "Load"));
    let answer = answered(outcome(&mut scene, "variant_bom", true));
    assert_eq!(answer["parts"], 4, "{answer}");
}
