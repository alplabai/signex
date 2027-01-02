//! What refuses a placement first when more than one thing would, and in
//! which words (#2704): a canvas click and a command from operands ask in a
//! different order, and each keeps its own.

use std::path::PathBuf;

use signex_engine::{CopiedSelection, Engine};
use signex_i18n::RenderTranslatable;
use signex_types::object_id::SequentialIds;
use signex_types::reuse::ReuseKind;
use signex_types::schematic::{Point, SchematicSheet, SelectedItem, SelectedKind, Wire};
use uuid::Uuid;

use super::part_operand_tests::{Library, library};
use super::{CommandArgs, CommandOutcome};
use crate::app::command::queries::tests::{app_with, path};
use crate::app::compiled_design::channel_view_tests::place_as_repeat;
use crate::app::document_lease::tests::{HELD_REASON, hold, holder_host};
use crate::app::handlers::canvas::blanket_directive;
use crate::app::handlers::canvas::placement_tests::click;
use crate::app::handlers::editing_commands::net_color_driver as fixture;
use crate::app::{Signex, Tool};
use crate::keymap::AppCommandId;
use crate::test_scope::{OwnLines, TestScope};

const CHANNEL: &str = "is a compiled view";
const READ_ONLY: &str = "is read-only";
const NO_PART: &str = "Nothing was placed; see the log for details.";
const BLANKET: Uuid = Uuid::from_u128(0x2704_0055);
const WIRE: Uuid = Uuid::from_u128(0x2704_0056);
/// A free point on the sheet's grid.
const FREE: (f64, f64) = (50.8, 50.8);

/// What stands in the way of an edit of the sheet.
#[derive(Clone, Copy, Debug, Default)]
struct Bars {
    channel: bool,
    leased: bool,
    read_only: bool,
}

const ALL: Bars = Bars {
    channel: true,
    leased: true,
    read_only: true,
};
const LEASED_CHANNEL: Bars = Bars {
    read_only: false,
    ..ALL
};
const LEASED_READ_ONLY: Bars = Bars {
    channel: false,
    ..ALL
};
const ONLY_CHANNEL: Bars = Bars {
    channel: true,
    leased: false,
    read_only: false,
};
const ONLY_READ_ONLY: Bars = Bars {
    channel: false,
    leased: false,
    read_only: true,
};
const ONLY_LEASED: Bars = Bars {
    channel: false,
    leased: true,
    read_only: false,
};
const NO_BARS: Bars = Bars {
    channel: false,
    leased: false,
    read_only: false,
};

/// A wire to put a flag on and a Net Blanket to edit.
fn sheet() -> SchematicSheet {
    SchematicSheet {
        uuid: Uuid::from_u128(0x2704),
        paper_size: "A4".into(),
        wires: vec![Wire {
            uuid: WIRE,
            start: Point::new(25.4, 25.4),
            end: Point::new(50.8, 25.4),
            ..Default::default()
        }],
        directives: vec![blanket_directive(
            BLANKET,
            Point::new(76.2, 76.2),
            Point::new(101.6, 101.6),
            Some("Fast".into()),
            Vec::new(),
        )],
        ..Default::default()
    }
}

/// The sheet `file` in view with nothing in its way, and its lease book.
fn open(file: &str) -> (Signex, impl Fn(&mut Signex, Bars) + use<>) {
    let (host, book) = holder_host();
    let mut app = app_with(&[]).with_extensions(host);
    app.ui_state.first_run_tour_open = false;
    app.ui_state.snap_enabled = true;
    app.ui_state.grid_size_mm = 1.27;
    fixture::add_sheet_with(&mut app, &path(file), sheet());
    app.document_state.mark_document_clean(&path(file));
    let file = file.to_string();
    let bar = move |app: &mut Signex, bars: Bars| {
        if bars.read_only {
            let mut newer = sheet();
            newer.unknown.newer_minor_source = Some("snxsch/9.9".into());
            let engine = Engine::new(newer).expect("engine");
            app.document_state.engines.insert(path(&file), engine);
        }
        if bars.channel {
            place_as_repeat(app, &path(&file));
            app.set_shown_channel(path(&file), Some(1));
        }
        if bars.leased {
            hold(&book, &path(&file));
        }
    };
    (app, bar)
}

fn barred(file: &str, bars: Bars) -> Signex {
    let (mut app, bar) = open(file);
    bar(&mut app, bars);
    app
}

fn document(app: &Signex, file: &str) -> serde_json::Value {
    let engine = &app.document_state.engines[&path(file)];
    serde_json::to_value(engine.document()).expect("a sheet serialises")
}

fn run(app: &mut Signex, id: &str, operands: &[&str]) -> CommandOutcome {
    let command = AppCommandId::new(id).expect("a catalog id");
    let args = CommandArgs::parse_operands(&command, operands).expect("operands");
    app.run_operands_settled(&command, &args).0
}

fn refusal(outcome: CommandOutcome) -> String {
    match outcome {
        CommandOutcome::Disabled { reason } => reason.render_en_us(),
        other => panic!("not refused: {other:?}"),
    }
}

/// The lines `caught` took that name one of the refusals here. Clicks and
/// commands are handled with the app, on the test's thread.
fn said_in(caught: &OwnLines) -> Vec<String> {
    let wanted = [CHANNEL, HELD_REASON, READ_ONLY, "Engine command"];
    (caught.messages().into_iter())
        .filter(|line| wanted.iter().any(|part| line.contains(part)))
        .collect()
}

/// The wire of the sheet as copied content, for the cursor.
fn copied_wire() -> CopiedSelection {
    Engine::new(sheet())
        .expect("engine")
        .copy_selection(
            &[SelectedItem::new(WIRE, SelectedKind::Wire)],
            1.27,
            &mut SequentialIds::default(),
        )
        .expect("a copy")
        .expect("the wire")
}

/// What is armed before the click that places it.
#[derive(Clone, Copy, Debug)]
enum Armed {
    Point(Tool),
    /// The first corner is down.
    Corner(Tool),
    /// A power port is picked.
    Power,
    OnCursor,
}

const CLICKS: [Armed; 8] = [
    Armed::Power,
    Armed::Point(Tool::Text),
    Armed::Point(Tool::NoConnect),
    Armed::Point(Tool::Junction),
    Armed::Point(Tool::NoErcDirective),
    Armed::Point(Tool::DiffPair),
    Armed::Corner(Tool::CompileMask),
    Armed::OnCursor,
];

fn arm(app: &mut Signex, file: &str, armed: Armed) {
    match armed {
        Armed::Point(tool) => app.interaction_state.current_tool = tool,
        Armed::Corner(tool) => {
            app.interaction_state.current_tool = tool;
            click(app, (25.4, 50.8 + 25.4));
        }
        Armed::Power => {
            app.interaction_state.current_tool = Tool::Component;
            app.interaction_state.pending_power = Some(("GND".into(), "power:GND".into()));
        }
        Armed::OnCursor => app.arm_fragment(copied_wire(), &path(file)),
    }
}

/// A click: the channel view, the lease, then the read-only sheet. Messages
/// says the first of them and none behind it.
#[test]
fn a_placing_click_names_the_channel_then_the_lease_then_read_only() {
    let file = "click-order.snxsch";
    for armed in CLICKS {
        for (bars, expected) in [
            (ALL, CHANNEL),
            (LEASED_READ_ONLY, HELD_REASON),
            (ONLY_READ_ONLY, READ_ONLY),
        ] {
            let (mut app, bar) = open(file);
            arm(&mut app, file, armed);
            bar(&mut app, bars);
            let before = document(&app, file);
            let caught = OwnLines::begin();

            click(&mut app, FREE);

            let said = said_in(&caught);
            assert_eq!(said.len(), 1, "{armed:?} {bars:?}: {said:?}");
            assert!(said[0].contains(expected), "{armed:?} {bars:?}: {said:?}");
            assert_eq!(document(&app, file), before, "{armed:?} {bars:?}");
            assert!(!app.document_state.is_document_dirty(&path(file)));
        }
        let (mut app, _) = open(file);
        arm(&mut app, file, armed);
        let before = document(&app, file);
        click(&mut app, FREE);
        assert_ne!(document(&app, file), before, "{armed:?} places when free");
    }
}

/// A power port is two engine commands and a text one; each click is one
/// undo step.
#[test]
fn one_undo_takes_back_a_power_or_a_text_click() {
    let file = "click-undo.snxsch";
    for armed in [Armed::Power, Armed::Point(Tool::Text)] {
        let (mut app, _) = open(file);
        arm(&mut app, file, armed);
        let before = document(&app, file);
        click(&mut app, FREE);
        assert_ne!(document(&app, file), before, "{armed:?}");
        assert!(app.document_state.is_document_dirty(&path(file)));

        assert!(app.undo_active_sheet(), "{armed:?}");

        assert_eq!(document(&app, file), before, "{armed:?}");
        assert!(!app.document_state.is_document_dirty(&path(file)));
    }
}

/// Whether a command leaves the selection fields of Properties as they are.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Fields {
    Kept,
    Refreshed,
}

/// The commands on the sheet of these tests, and what each does to the
/// selection fields.
fn commands() -> Vec<(&'static str, Vec<String>, Fields)> {
    use Fields::{Kept, Refreshed};
    let given = |operands: &[&str]| operands.iter().map(|o| (*o).to_string()).collect();
    vec![
        (
            "place_power_symbol",
            given(&["at=50.8,50.8", "net_name=GND", "lib_id=power:GND"]),
            Kept,
        ),
        (
            "place_net_label",
            given(&["at=50.8,50.8", "text=CLK"]),
            Kept,
        ),
        ("place_no_connect", given(&["at=50.8,50.8"]), Kept),
        ("place_junction", given(&["at=50.8,50.8"]), Kept),
        ("place_no_erc", given(&["at=50.8,50.8"]), Kept),
        ("place_text", given(&["at=50.8,50.8", "text=Note"]), Kept),
        (
            "draw_line",
            given(&["start=25.4,50.8", "end=50.8,76.2"]),
            Kept,
        ),
        (
            "draw_rectangle",
            given(&["start=25.4,50.8", "end=50.8,76.2"]),
            Kept,
        ),
        ("place_diff_pair", given(&["at=50.8,50.8"]), Refreshed),
        (
            "place_compile_mask",
            given(&["start=25.4,50.8", "end=50.8,76.2"]),
            Refreshed,
        ),
        ("place_parameter_set", given(&["at=38.1,25.4"]), Refreshed),
        (
            "edit_blanket",
            given(&[&format!("id={BLANKET}"), "class=Slow"]),
            Refreshed,
        ),
        ("place_timing_diagram", given(&["at=50.8,50.8"]), Refreshed),
        (
            "draw_ellipse",
            given(&["center=50.8,50.8", "radius_x=5", "radius_y=3"]),
            Kept,
        ),
        (
            "place_linear_dimension",
            given(&["start=25.4,50.8", "end=50.8,50.8", "at=50.8,76.2"]),
            Kept,
        ),
    ]
}

/// The bars a command from operands meets in order, and what each says; the
/// answer on a channel view is the command's own.
fn answers(on_channel: &'static str) -> [(Bars, &'static str, &'static str); 3] {
    [
        (ALL, READ_ONLY, READ_ONLY),
        (LEASED_CHANNEL, HELD_REASON, HELD_REASON),
        (ONLY_CHANNEL, on_channel, CHANNEL),
    ]
}

/// A command: the read-only sheet, the lease, then the channel view.
#[test]
fn a_placing_command_names_read_only_then_the_lease_then_the_channel() {
    let file = "operand-order.snxsch";
    for (id, operands, _) in commands() {
        let operands: Vec<&str> = operands.iter().map(String::as_str).collect();
        for (bars, answer, line) in answers(CHANNEL) {
            let mut app = barred(file, bars);
            let before = document(&app, file);
            let caught = OwnLines::begin();

            let reason = refusal(run(&mut app, id, &operands));

            assert!(reason.contains(answer), "{id} {bars:?}: {reason}");
            let said = said_in(&caught);
            assert_eq!(said.len(), 1, "{id} {bars:?}: {said:?}");
            assert!(said[0].contains(line), "{id} {bars:?}: {said:?}");
            assert_eq!(document(&app, file), before, "{id} {bars:?}");
        }
        let mut app = barred(file, NO_BARS);
        let before = document(&app, file);
        run(&mut app, id, &operands);
        assert_ne!(document(&app, file), before, "{id} places when free");
    }
}

/// What an operand is refused for comes after the lease and before the
/// channel view.
#[test]
fn a_wrong_operand_is_named_after_the_lease_and_before_the_channel() {
    let file = "operand-first.snxsch";
    for (id, operands) in [
        ("place_junction", vec!["at=50.9,50.8"]),
        ("place_text", vec!["at=50.9,50.8", "text=Note"]),
        ("place_diff_pair", vec!["at=50.9,50.8"]),
        ("place_timing_diagram", vec!["at=50.9,50.8"]),
        (
            "draw_ellipse",
            vec!["center=50.9,50.8", "radius_x=5", "radius_y=3"],
        ),
        (
            "place_linear_dimension",
            vec!["start=50.9,50.8", "end=76.2,50.8", "at=76.2,76.2"],
        ),
    ] {
        let mut app = barred(file, LEASED_CHANNEL);
        let reason = refusal(run(&mut app, id, &operands));
        assert!(reason.contains(HELD_REASON), "{id}: {reason}");

        let mut app = barred(file, ONLY_CHANNEL);
        let caught = OwnLines::begin();
        let reason = refusal(run(&mut app, id, &operands));
        assert!(reason.contains("not where a click lands"), "{id}: {reason}");
        assert!(said_in(&caught).is_empty(), "{id}");
    }
}

fn with_library(app: &mut Signex, lib: &Library) {
    app.library
        .open_library(lib.snxlib.clone())
        .expect("mount library");
}

/// The file `name` of the test's folder, holding `text`.
fn file_of(name: &str, text: &str) -> PathBuf {
    let file = path(name);
    std::fs::create_dir_all(file.parent().expect("a folder")).expect("the folder");
    std::fs::write(&file, text).expect("the file is written");
    file
}

/// A design block's file: the sheet of these tests.
fn block_file() -> PathBuf {
    let text = signex_types::format::SnxSchematic::new(sheet())
        .write_string()
        .expect("the block encodes");
    file_of("block.snxsch", &text)
}

/// A file's content placed on a sheet named by `document` meets the bars of
/// that sheet, never those of the sheet in view.
#[test]
fn a_file_placed_on_a_named_sheet_meets_that_sheets_bars_alone() {
    let (in_view, named) = ("in-view.snxsch", "named.snxsch");
    let dxf = "0\nSECTION\n2\nENTITIES\n0\nLINE\n10\n0\n20\n0\n11\n10.16\n21\n0\n\
               0\nENDSEC\n0\nEOF\n";
    let on_named = format!("document={}", path(named).display());
    for (id, file) in [
        ("place_design_block", block_file()),
        ("import_graphics", file_of("line.dxf", dxf)),
    ] {
        let from = format!("path={}", file.display());
        let operands = [on_named.as_str(), from.as_str(), "at=50.8,50.8"];
        for (bars, answer) in [(ONLY_READ_ONLY, READ_ONLY), (ONLY_LEASED, HELD_REASON)] {
            for (barred, free) in [(named, in_view), (in_view, named)] {
                let (mut app, bar) = open(barred);
                let other = SchematicSheet {
                    uuid: Uuid::from_u128(0x2705),
                    ..sheet()
                };
                fixture::add_sheet_with(&mut app, &path(free), other);
                fixture::activate(&mut app, &path(in_view));
                bar(&mut app, bars);
                let before = [document(&app, in_view), document(&app, named)];

                let outcome = run(&mut app, id, &operands);

                assert_eq!(document(&app, in_view), before[0], "{id} {bars:?}");
                if barred == named {
                    let reason = refusal(outcome);
                    assert!(reason.contains(answer), "{id} {bars:?}: {reason}");
                    assert_eq!(document(&app, named), before[1], "{id} {bars:?}");
                } else {
                    assert_ne!(document(&app, named), before[1], "{id}: {outcome:?}");
                }
            }
        }
    }
}

/// A part keeps the words of its placement.
#[test]
fn a_part_from_operands_keeps_the_order_and_its_own_words() {
    let lib = library();
    let file = "part-order.snxsch";
    let from_library = format!("library={}", lib.id);
    let operands = [from_library.as_str(), "part=SNX-TWO", "at=50.8,50.8"];
    for (bars, answer, line) in answers(NO_PART) {
        let mut app = barred(file, bars);
        with_library(&mut app, &lib);
        let before = document(&app, file);
        let caught = OwnLines::begin();

        let reason = refusal(run(&mut app, "place_component", &operands));

        assert!(reason.contains(answer), "{bars:?}: {reason}");
        let said = said_in(&caught);
        assert_eq!(said.len(), 1, "{bars:?}: {said:?}");
        assert!(said[0].contains(line), "{bars:?}: {said:?}");
        assert_eq!(document(&app, file), before, "{bars:?}");
    }
}

/// The commands on sheet symbols and those that place or relink a file: the
/// read-only sheet, the lease, then what the operand is refused for, also on
/// a channel view.
#[test]
fn a_sheet_symbol_command_names_read_only_then_the_lease_then_its_operand() {
    let file = "sheet-symbol-order.snxsch";
    let child = format!("path={}", path("order-child.snxsch").display());
    let dxf = format!("path={}", path("order.dxf").display());
    let off_grid = "not where a click lands";
    for (id, operands, own) in [
        (
            "place_sheet_symbol",
            vec![
                "start=50.9,50.8",
                "end=76.2,76.2",
                "name=A",
                "file=a.snxsch",
            ],
            off_grid,
        ),
        (
            "create_sheet_symbol_from_sheet",
            vec![child.as_str(), "at=50.9,50.8"],
            off_grid,
        ),
        (
            "sync_sheet_entries",
            vec!["symbol=A", "direction=both"],
            "to_symbol or to_sheet",
        ),
        (
            "import_graphics",
            vec![dxf.as_str(), "at=50.9,50.8"],
            off_grid,
        ),
        (
            "place_design_block",
            vec![child.as_str(), "at=50.9,50.8"],
            off_grid,
        ),
        (
            "place_graphic",
            vec![child.as_str(), "at=50.9,50.8"],
            off_grid,
        ),
        (
            "place_snippet",
            vec!["name=../up", "at=50.8,50.8"],
            "cannot name a snippet",
        ),
        ("relink_image", vec![child.as_str()], "needs `file`"),
    ] {
        for (bars, answer) in [
            (ALL, READ_ONLY),
            (LEASED_CHANNEL, HELD_REASON),
            (ONLY_CHANNEL, own),
            (NO_BARS, own),
        ] {
            let mut app = barred(file, bars);
            let before = document(&app, file);

            let reason = refusal(run(&mut app, id, &operands));

            assert!(reason.contains(answer), "{id} {bars:?}: {reason}");
            assert_eq!(document(&app, file), before, "{id} {bars:?}");
        }
    }
}

/// With operands that hold, a channel view refuses them and nothing lands.
#[test]
fn a_sheet_symbol_command_is_refused_on_a_channel_view() {
    let scope = TestScope::begin();
    let file = "sheet-symbol-channel.snxsch";
    let block = block_file();
    let snippet = ReuseKind::Snippet.entry_path(&scope.config_root().join("library"), "ldo");
    std::fs::create_dir_all(snippet.parent().expect("a folder")).expect("the folder");
    std::fs::copy(&block, &snippet).expect("the snippet is written");
    let child = format!("path={}", block.display());
    let dxf = "0\nSECTION\n2\nENTITIES\n0\nLINE\n10\n0\n20\n0\n11\n10.16\n21\n0\n\
               0\nENDSEC\n0\nEOF\n";
    let dxf = format!("path={}", file_of("channel-line.dxf", dxf).display());
    for (id, operands) in [
        (
            "place_sheet_symbol",
            vec![
                "start=50.8,50.8",
                "end=76.2,76.2",
                "name=A",
                "file=a.snxsch",
            ],
        ),
        (
            "create_sheet_symbol_from_sheet",
            vec![child.as_str(), "at=50.8,50.8"],
        ),
        ("import_graphics", vec![dxf.as_str(), "at=50.8,50.8"]),
        ("place_design_block", vec![child.as_str(), "at=50.8,50.8"]),
        (
            "place_snippet",
            vec!["name=ldo", "scope=library", "at=50.8,50.8"],
        ),
    ] {
        let mut app = barred(file, ONLY_CHANNEL);
        let before = document(&app, file);
        let caught = OwnLines::begin();

        let reason = refusal(run(&mut app, id, &operands));

        assert!(reason.contains(CHANNEL), "{id}: {reason}");
        let said = said_in(&caught);
        assert_eq!(said.len(), 1, "{id}: {said:?}");
        assert!(said[0].contains(CHANNEL), "{id}: {said:?}");
        assert_eq!(document(&app, file), before, "{id}");
    }
}

/// A picture a channel view refuses leaves the sheet as it was, and no copy
/// of it waits for the next save.
#[test]
fn a_picture_refused_on_a_channel_view_waits_for_no_save() {
    let file = "picture-channel.snxsch";
    let svg = r#"<svg xmlns="http://www.w3.org/2000/svg" width="40" height="20"/>"#;
    let outside = tempfile::tempdir().expect("tempdir");
    let picture = outside.path().join("mark.svg");
    std::fs::write(&picture, svg).expect("the picture is written");
    let from = format!("path={}", picture.display());
    let mut app = barred(file, ONLY_CHANNEL);
    let before = document(&app, file);

    let reason = refusal(run(&mut app, "place_graphic", &[&from, "at=50.8,50.8"]));

    assert!(reason.contains(CHANNEL), "{reason}");
    assert_eq!(document(&app, file), before);
    assert!(app.document_state.image_copies.is_empty());
}

/// The dot is already there: the click and the command have nothing to do,
/// so a channel view does not refuse them.
#[test]
fn a_junction_that_is_already_there_is_not_refused_on_a_channel_view() {
    let file = "dot-there.snxsch";
    let (mut app, bar) = open(file);
    arm(&mut app, file, Armed::Point(Tool::Junction));
    click(&mut app, FREE);
    bar(&mut app, ONLY_CHANNEL);
    let before = document(&app, file);
    let caught = OwnLines::begin();

    click(&mut app, FREE);
    let outcome = run(&mut app, "place_junction", &["at=50.8,50.8"]);

    // The answer names the dot that is there and that nothing was added (#4059).
    let CommandOutcome::Answered(answer) = outcome else {
        panic!("not answered: {outcome:?}");
    };
    assert_eq!(answer["added"], false, "{answer}");
    assert_eq!(answer["changed"], false, "{answer}");
    assert_eq!(answer["kind"], "junction", "{answer}");
    assert!(answer["id"].is_string(), "{answer}");
    assert_eq!(document(&app, file), before);
    assert_eq!(said_in(&caught), Vec::<String>::new());
}

/// The engine refuses a flat region: one line in the words of a single edit,
/// by click and by command, and the command answers the engine's reason.
#[test]
fn a_region_the_engine_refuses_is_logged_in_the_words_of_one_edit() {
    let file = "flat-region.snxsch";
    let words = "Engine command failed: ";
    let (mut app, _) = open(file);
    arm(&mut app, file, Armed::Corner(Tool::CompileMask));
    let before = document(&app, file);
    let caught = OwnLines::begin();
    click(&mut app, (25.4, 50.8));
    let said = said_in(&caught);
    assert_eq!(said.len(), 1, "{said:?}");
    assert!(said[0].starts_with(words), "{said:?}");

    let caught = OwnLines::begin();
    let id = format!("id={BLANKET}");
    let reason = refusal(run(&mut app, "edit_blanket", &[&id, "end=76.2,101.6"]));
    let said = said_in(&caught);
    assert_eq!(said, [format!("{words}{reason}")]);
    assert_eq!(document(&app, file), before);
}

#[test]
fn a_blanket_edited_to_what_it_is_answers_so() {
    let (mut app, _) = open("same-blanket.snxsch");
    let id = format!("id={BLANKET}");
    let reason = refusal(run(&mut app, "edit_blanket", &[&id, "class=Fast"]));
    assert_eq!(reason, "the directive is already as given");
}

/// On a channel view the view is the reason, also when nothing would change.
#[test]
fn a_blanket_edited_to_what_it_is_on_a_channel_view_names_the_view() {
    let mut app = barred("same-blanket-channel.snxsch", ONLY_CHANNEL);
    let id = format!("id={BLANKET}");
    let reason = refusal(run(&mut app, "edit_blanket", &[&id, "class=Fast"]));
    assert!(reason.contains(CHANNEL), "{reason}");
}

/// Whether a placement refreshes the selection fields of Properties: a
/// directive and a timing diagram do; a point or what is on the cursor
/// leaves them, with what is typed there, as they are.
#[test]
fn a_placement_leaves_or_refreshes_the_selection_fields_as_its_kind_does() {
    let file = "selection-fields.snxsch";
    let shown = |app: &Signex| {
        let info = &app.document_view.panel_ctx.selection_info;
        info.iter().any(|(name, _)| name == "2704")
    };
    let mark = |app: &mut Signex| {
        let info = &mut app.document_view.panel_ctx.selection_info;
        info.push(("2704".into(), "kept".into()));
    };
    for armed in CLICKS {
        let (mut app, _) = open(file);
        arm(&mut app, file, armed);
        mark(&mut app);
        click(&mut app, FREE);
        let kept = !matches!(
            armed,
            Armed::Point(Tool::DiffPair) | Armed::Corner(Tool::CompileMask)
        );
        assert_eq!(shown(&app), kept, "{armed:?}");
    }
    for (id, operands, fields) in commands() {
        let operands: Vec<&str> = operands.iter().map(String::as_str).collect();
        let mut app = barred(file, NO_BARS);
        mark(&mut app);
        run(&mut app, id, &operands);
        assert_eq!(shown(&app), fields == Fields::Kept, "{id}");
    }
}
