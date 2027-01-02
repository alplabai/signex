//! What the placed-object commands do that their move into the core must keep
//! (#2326): `set_object_position` of a wire, `set_symbol_parameter`,
//! `set_part_text` and `set_sheet_variable`. Which reason comes first, which
//! undo step is whose, and when Messages gets its lines.

use signex_engine::Command;
use signex_types::schematic::{SchematicSheet, TextProp, TextStyle};
use uuid::Uuid;

use super::core_edit_tests::{
    Bars, FILE, PART, SHEET, answered, barred, engine, named, refusal, run, sheet, written,
};
use crate::app::Signex;
use crate::app::command::placed_move_tests::wire;
use crate::app::command::queries::tests::{app_with, path};
use crate::app::document_lease::tests::HELD_REASON;
use crate::app::handlers::editing_commands::net_color_driver::add_sheet_with;
use crate::app::handlers::menu::export::tests::app_workspace;
use crate::test_scope::OwnLines;

/// Bundled with Regular and Medium only: no bold face.
const MONO: &str = "JetBrains Mono";
pub(super) const NO_BOLD: &str = "has no bold face";

pub(super) const FREE: Bars = Bars {
    read_only: false,
    leased: false,
    channel: false,
    locked: false,
};

pub(super) fn app_of(sheet: SchematicSheet) -> Signex {
    let mut app = app_with(&[]);
    add_sheet_with(&mut app, &path(FILE), sheet);
    app
}

/// `app` with [`FILE`] in an open project, which the command client's socket
/// asks for.
pub(super) fn in_a_project(mut app: Signex) -> Signex {
    let folder = path(FILE).with_file_name("");
    let listing = app_workspace(&folder.to_string_lossy(), &[FILE]);
    app.document_state.projects = listing.document_state.projects;
    app
}

/// The read-only sheet, the lease, the operands' own reasons, the lock, then
/// the channel view.
#[test]
fn a_part_edit_names_the_sheets_bars_then_the_operands_then_the_lock_then_the_channel() {
    let all = Bars {
        read_only: true,
        leased: true,
        channel: true,
        locked: true,
    };
    let leased = Bars {
        read_only: false,
        ..all
    };
    let locked = Bars {
        leased: false,
        ..leased
    };
    let channel = Bars {
        locked: false,
        ..locked
    };
    let (part, sheet) = (format!("id={PART}"), format!("id={SHEET}"));
    let (part, sheet) = (part.as_str(), sheet.as_str());
    let parameter = "set_symbol_parameter";
    let text = "set_part_text";
    let cases: [(Bars, &str, &[&str], &str); 17] = [
        (all, parameter, &["id=x", "name=value"], "is read-only"),
        (leased, parameter, &["id=x", "name=value"], HELD_REASON),
        (
            locked,
            parameter,
            &["id=x", "name=value"],
            "`id` must be an object id (a uuid), got `x`",
        ),
        (
            locked,
            parameter,
            &[sheet, "name=value"],
            "only a placed part has parameters",
        ),
        (
            locked,
            parameter,
            &[part, "name=footprint"],
            "`footprint` has its own row and command; it is not a parameter",
        ),
        (
            locked,
            parameter,
            &[part, "name=Power", "value=1"],
            "is locked",
        ),
        (
            channel,
            parameter,
            &[part, "name=Power", "value=1"],
            "is a compiled view",
        ),
        (all, text, &["id=x", "text=value"], "is read-only"),
        (leased, text, &["id=x", "text=value"], HELD_REASON),
        // The words are read before the object's kind is looked at.
        (
            locked,
            text,
            &[sheet, "text=value", "justify_h=middle"],
            "`justify_h` is `left`, `center` or `right`, got `middle`",
        ),
        (
            locked,
            text,
            &[sheet, "text=value", "shown=false"],
            "only a placed part has these texts",
        ),
        (locked, text, &[part, "text=value"], "name what to set"),
        (
            locked,
            text,
            &[part, "text=value", "shown=false"],
            "is locked",
        ),
        (
            channel,
            text,
            &[part, "text=value", "shown=false"],
            "is a compiled view",
        ),
        (
            leased,
            "set_sheet_variable",
            &["name=2bad", "value=1"],
            HELD_REASON,
        ),
        (
            channel,
            "set_sheet_variable",
            &["name=2bad", "value=1"],
            "is not a variable name",
        ),
        (
            channel,
            "set_sheet_variable",
            &["name=GAIN", "value=1"],
            "is a compiled view",
        ),
    ];
    for (bars, command, operands, expected) in cases {
        for document in [Some(named(FILE)), None] {
            let mut app = barred(bars);
            let before = written(&mut app);
            let mut operands = operands.to_vec();
            operands.extend(document.as_deref());

            let reason = refusal(run(&mut app, command, &operands));

            assert!(
                reason.contains(expected),
                "{command} {operands:?}: {reason}"
            );
            assert_eq!(written(&mut app), before, "{command} {operands:?}");
            assert!(!engine(&mut app, FILE).can_undo(), "{command} {operands:?}");
            assert!(app.document_state.agent_edits.target.is_none());
        }
    }
}

/// A wire's start: the wiring word is read before the ends are looked at, and
/// a start on the wire's own end is refused.
#[test]
fn a_wires_start_on_its_end_is_refused_after_the_operands() {
    let mut app = app_of(SchematicSheet {
        wires: vec![wire((10.0, 100.0), (30.0, 100.0))],
        ..sheet(1)
    });
    let id = format!("id={}", engine(&mut app, FILE).document().wires[0].uuid);
    for (operands, expected) in [
        (
            vec![id.as_str(), "at=30,100", "wiring=curly"],
            "`wiring` is auto",
        ),
        (vec![id.as_str(), "at=30,100"], "the two ends would meet"),
    ] {
        let reason = refusal(run(&mut app, "set_object_position", &operands));
        assert!(reason.contains(expected), "{operands:?}: {reason}");
    }
    assert!(!engine(&mut app, FILE).can_undo());
}

/// A wire along one axis, and after it one whose start goes to its end: the
/// engine folds the second into the first.
fn two_wires() -> (Signex, [String; 2]) {
    let mut app = app_of(SchematicSheet {
        wires: vec![
            wire((0.0, 100.0), (10.0, 100.0)),
            wire((20.0, 105.0), (30.0, 100.0)),
        ],
        ..sheet(1)
    });
    let id = format!("id={}", engine(&mut app, FILE).document().wires[1].uuid);
    (app, [id, "at=10,100".to_string()])
}

/// The wire the edit folds away has no answer: the command is refused with
/// that reason. Outside the command client's socket the edit stays, as one
/// undo step.
#[test]
fn a_wire_its_own_edit_folds_away_is_refused_and_the_edit_stays() {
    let (mut app, [id, at]) = two_wires();

    let reason = refusal(run(&mut app, "set_object_position", &[&id, &at]));

    assert_eq!(reason, "the object is no longer on this sheet");
    let sheet = engine(&mut app, FILE);
    assert_eq!(sheet.document().wires.len(), 1, "folded");
    assert!(sheet.undo().expect("it undoes").is_some());
    assert_eq!(sheet.document().wires.len(), 2);
    assert!(!sheet.can_undo(), "one step");
}

/// On the socket the same refusal takes the edit back.
#[test]
fn a_command_clients_wire_its_own_edit_folds_away_leaves_the_sheet_as_it_was() {
    let (app, [id, at]) = two_wires();
    let mut app = in_a_project(app);
    let before = written(&mut app);
    let own = OwnLines::begin();

    app.agent.serving = true;
    let outcome = run(&mut app, "set_object_position", &[&id, &at, &named(FILE)]);
    app.agent.serving = false;

    assert_eq!(refusal(outcome), "the object is no longer on this sheet");
    assert_eq!(written(&mut app), before);
    let sheet = engine(&mut app, FILE);
    assert!(!sheet.can_undo() && !sheet.in_transaction());
    assert_eq!(own.count("undo group"), 0, "no step landed");
    assert!(app.document_state.agent_edits.target.is_none());
}

/// A parameter set by the command neither joins the person's typing in the
/// same cell nor is joined by it.
#[test]
fn a_parameter_edit_is_a_step_beside_the_persons_typing() {
    let mut app = app_of(sheet(1));
    let type_power = |app: &mut Signex, value: &str| {
        let typed = Command::SetSymbolField {
            symbol_id: PART,
            key: "Power".into(),
            value: value.into(),
        };
        let done = engine(app, FILE).execute(typed);
        assert!(done.expect("it runs").changed);
    };
    type_power(&mut app, "1");
    type_power(&mut app, "12");
    let id = format!("id={PART}");
    let answer = answered(run(
        &mut app,
        "set_symbol_parameter",
        &[&id, "name= Power ", "value= 1W "],
    ));
    assert_eq!(
        answer["parameter"],
        serde_json::json!({ "name": "Power", "value": " 1W " }),
        "the name trimmed, the value as given"
    );
    type_power(&mut app, "2");
    type_power(&mut app, "2W");

    let sheet = engine(&mut app, FILE);
    for left in [Some(" 1W "), Some("12"), None] {
        assert!(sheet.undo().expect("it undoes").is_some());
        let power = sheet.document().symbols[0].fields.get("Power");
        assert_eq!(power.map(String::as_str), left);
    }
    assert!(!sheet.can_undo());
}

/// A call that is refused, or that sets the value already there, ends the
/// typing run too: the text typed before it stays, as a step of its own.
#[test]
fn a_parameter_call_without_an_effect_still_ends_the_typing_run() {
    let id = format!("id={PART}");
    for (operands, refused) in [
        (["name=footprint", "value=1"], true),
        (["name=Power", "value=1"], false),
    ] {
        let mut app = app_of(sheet(1));
        let type_power = |app: &mut Signex, value: &str| {
            let typed = Command::SetSymbolField {
                symbol_id: PART,
                key: "Power".into(),
                value: value.into(),
            };
            let done = engine(app, FILE).execute(typed);
            assert!(done.expect("it runs").changed);
        };
        type_power(&mut app, "1");
        let [name, value] = operands;
        let outcome = run(&mut app, "set_symbol_parameter", &[&id, name, value]);
        if refused {
            refusal(outcome);
        } else {
            answered(outcome);
        }
        type_power(&mut app, "12");

        let sheet = engine(&mut app, FILE);
        let power = |sheet: &SchematicSheet| sheet.symbols[0].fields.get("Power").cloned();
        assert_eq!(power(sheet.document()).as_deref(), Some("12"), "{name}");
        for left in [Some("1"), None] {
            assert!(sheet.undo().expect("it undoes").is_some(), "{name}");
            assert_eq!(power(sheet.document()).as_deref(), left, "{name}");
        }
        assert!(!sheet.can_undo(), "{name}: two steps");
    }
}

/// Without `value` the parameter is emptied, and the answer says so; the same
/// value again leaves no step.
#[test]
fn a_parameter_without_a_value_is_empty_and_the_same_again_is_no_step() {
    let mut app = app_of(sheet(1));
    let id = format!("id={PART}");
    for _ in 0..2 {
        let answer = answered(run(&mut app, "set_symbol_parameter", &[&id, "name=Power"]));
        assert_eq!(answer["parameter"]["value"], "");
        assert_eq!(answer["kind"], "symbol");
    }
    let sheet = engine(&mut app, FILE);
    assert_eq!(sheet.document().symbols[0].fields["Power"], "");
    assert!(sheet.undo().expect("it undoes").is_some());
    assert!(!sheet.can_undo(), "one step");
}

/// The missing-font checks wait for the installed-font catalog, which a test
/// run never scans: install a hermetic one, and the bundled measurer.
pub(super) fn hermetic_fonts() {
    crate::fonts::catalog::install(
        crate::fonts::catalog::FontCatalog::from_families::<_, &str>([]),
    );
    crate::fonts::measure::install_hermetic();
}

/// R1's value in [`MONO`], bold or not.
pub(super) fn mono_value(bold: bool) -> SchematicSheet {
    let mut sheet = sheet(1);
    let symbol = &mut sheet.symbols[0];
    symbol.val_text = Some(TextProp {
        position: symbol.position,
        rotation: 0.0,
        font_size: 1.27,
        font_family: Some(MONO.into()),
        style: TextStyle {
            bold,
            italic: false,
        },
        justify_h: Default::default(),
        justify_v: Default::default(),
        hidden: false,
    });
    sheet
}

/// A part text made bold in a family without a bold face: said once, for the
/// sheet named and not the one in view, and not by an edit that names no face
/// or is refused.
#[test]
fn a_part_text_says_a_missing_bold_face_for_the_sheet_it_edits() {
    hermetic_fonts();
    let mut app = app_of(mono_value(false));
    add_sheet_with(&mut app, &path("seen.snxsch"), sheet(2));
    let (id, document) = (format!("id={PART}"), named(FILE));
    let own = OwnLines::begin();

    answered(run(
        &mut app,
        "set_part_text",
        &[&id, "text=value", "font_size=2", &document],
    ));
    refusal(run(
        &mut app,
        "set_part_text",
        &[&id, "text=value", "show_name=true", "bold=true", &document],
    ));
    assert_eq!(own.count(NO_BOLD), 0);

    answered(run(
        &mut app,
        "set_part_text",
        &[&id, "text=value", "bold=true", &document],
    ));
    assert_eq!(own.count(NO_BOLD), 1);
}

/// The check runs also when the text already was bold, and no undo step is
/// left.
#[test]
fn a_part_text_already_bold_is_checked_for_its_face_too() {
    hermetic_fonts();
    let mut app = app_of(mono_value(true));
    // Opening the sheet may have said it.
    let scope = app.font_scope(&path(FILE));
    app.document_view.missing_fonts.forget(&scope);
    let own = OwnLines::begin();
    let id = format!("id={PART}");

    answered(run(
        &mut app,
        "set_part_text",
        &[&id, "text=value", "bold=true"],
    ));

    assert_eq!(own.count(NO_BOLD), 1);
    assert!(!engine(&mut app, FILE).can_undo());
}

/// On the socket the lines of an edit come before its step's own line.
#[test]
fn a_command_clients_lines_come_before_its_steps_line() {
    hermetic_fonts();
    let id = format!("id={PART}");
    let document = named(FILE);
    let face: (&str, &[&str], &str) = (
        "set_part_text",
        &[&id, "text=value", "bold=true", &document],
        NO_BOLD,
    );
    let variable: (&str, &[&str], &str) = (
        "set_sheet_variable",
        &["name=GAIN", "value== NOWHERE * 2", &document],
        "Sheet variable 'GAIN'",
    );
    for (command, operands, said) in [face, variable] {
        let mut app = in_a_project(app_of(mono_value(false)));
        let own = OwnLines::begin();

        app.agent.serving = true;
        answered(run(&mut app, command, operands));
        app.agent.serving = false;

        let lines = own.messages();
        let at = |text: &str| lines.iter().position(|line| line.contains(text));
        let (line, step) = (at(said), at("undo group"));
        assert!(line.is_some() && line < step, "{command}: {lines:?}");
        let sheet = engine(&mut app, FILE);
        assert!(sheet.next_undo_group().is_some());
        assert!(sheet.undo().expect("it undoes").is_some());
        assert!(!sheet.can_undo(), "one step");
    }
}

/// The first text of a parameter takes an id of its own in each call.
#[test]
fn a_parameters_first_text_takes_a_new_id() {
    let mut app = barred(FREE);
    let id = format!("id={PART}");
    for name in ["Power", "Tolerance"] {
        let set = format!("name={name}");
        answered(run(
            &mut app,
            "set_symbol_parameter",
            &[&id, &set, "value=1"],
        ));
        let text = format!("text={name}");
        answered(run(&mut app, "set_part_text", &[&id, &text, "shown=true"]));
    }
    let texts = &engine(&mut app, FILE).document().symbols[0].field_texts;
    assert_eq!(texts.len(), 2);
    assert_ne!(texts[0].uuid, texts[1].uuid);
    assert!(texts.iter().all(|text| text.uuid != Uuid::nil()));
}
