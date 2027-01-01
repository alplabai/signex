//! What refuses a placed object's move or turn first when more than one thing
//! would (#2704): the reason a person reads in Messages, and the one a command
//! client is answered. The Properties Rotation row and the commands from
//! operands ask in a different order, and each keeps its own.

use signex_engine::Engine;
use signex_i18n::RenderTranslatable;
use signex_types::schematic::{SelectedItem, SelectedKind};
use uuid::Uuid;

use super::placed_move_tests::{blocked_resistor, resistor_with, wire};
use super::placed_operands::PlacedRefusal;
use super::placed_rotation_tests::pick_rotation;
use super::{CommandArgs, CommandOutcome};
use crate::app::Signex;
use crate::app::command::queries::tests::{app_with, path};
use crate::app::compiled_design::channel_view_tests::place_as_repeat;
use crate::app::document_lease::tests::{HELD_REASON, hold, holder_host};
use crate::app::handlers::editing_commands::net_color_driver as fixture;
use crate::keymap::AppCommandId;
use crate::test_scope::OwnLines;

const LOCK: &str = "is locked";
const CHANNEL: &str = "is a compiled view";
const READ_ONLY: &str = "is read-only";

/// What stands in the way of an edit of the sheet.
#[derive(Clone, Copy, Debug, Default)]
struct Bars {
    locked: bool,
    channel: bool,
    leased: bool,
    read_only: bool,
}

const ALL: Bars = Bars {
    locked: true,
    channel: true,
    leased: true,
    read_only: true,
};

/// The sheet `file` in view with a wired part named `reference`, behind
/// `bars`.
fn barred(file: &str, reference: &str, bars: Bars) -> (Signex, Uuid) {
    let (mut sheet, part) = resistor_with(vec![wire((30.0, 50.0), (45.0, 50.0))]);
    sheet.symbols[0].reference = reference.to_string();
    sheet.symbols[0].locked = bars.locked;
    let (host, book) = holder_host();
    let mut app = app_with(&[]).with_extensions(host);
    fixture::add_sheet_with(&mut app, &path(file), sheet.clone());
    app.document_state.mark_document_clean(&path(file));
    if bars.read_only {
        sheet.unknown.newer_minor_source = Some("snxsch/9.9".into());
        let engine = Engine::new(sheet).expect("engine");
        app.document_state.engines.insert(path(file), engine);
    }
    if bars.channel {
        place_as_repeat(&mut app, &path(file));
        app.set_shown_channel(path(file), Some(1));
    }
    if bars.leased {
        hold(&book, &path(file));
    }
    (app, part)
}

fn document(app: &Signex, file: &str) -> serde_json::Value {
    let engine = &app.document_state.engines[&path(file)];
    serde_json::to_value(engine.document()).expect("a sheet serialises")
}

/// The reason `id` with `operand` is refused with for `part`.
fn operand_refusal(app: &mut Signex, id: &str, part: Uuid, operand: &str) -> String {
    match run(app, id, &[&format!("id={part}"), operand]) {
        CommandOutcome::Disabled { reason } => reason.render_en_us(),
        other => panic!("not refused: {other:?}"),
    }
}

fn run(app: &mut Signex, id: &str, operands: &[&str]) -> CommandOutcome {
    let command = AppCommandId::new(id).expect("a catalog id");
    let args = CommandArgs::parse_operands(&command, operands).expect("operands");
    app.run_operands_settled(&command, &args).0
}

/// The Rotation row: the lock, the channel view, the lease, then the
/// read-only sheet. Only the lock's reason is left for the row to log.
#[test]
fn the_rotation_row_names_the_lock_then_the_channel_then_the_lease_then_read_only() {
    let cases = [
        (ALL, LOCK),
        (
            Bars {
                locked: true,
                read_only: true,
                ..Bars::default()
            },
            LOCK,
        ),
        (
            Bars {
                locked: true,
                leased: true,
                ..Bars::default()
            },
            LOCK,
        ),
        (
            Bars {
                locked: false,
                ..ALL
            },
            CHANNEL,
        ),
        (
            Bars {
                leased: true,
                read_only: true,
                ..Bars::default()
            },
            HELD_REASON,
        ),
        (
            Bars {
                read_only: true,
                ..Bars::default()
            },
            READ_ONLY,
        ),
    ];
    for (bars, expected) in cases {
        let (mut app, part) = barred("row-order.snxsch", "R2704", bars);
        let before = document(&app, "row-order.snxsch");
        let item = SelectedItem::new(part, SelectedKind::Symbol);

        let PlacedRefusal { reason, logged } = app
            .set_placed_rotation(item, 90.0, true)
            .expect_err("refused");

        assert!(reason.contains(expected), "{bars:?}: {reason}");
        assert_eq!(logged, expected != LOCK, "{bars:?}: {reason}");
        assert_eq!(document(&app, "row-order.snxsch"), before, "{bars:?}");
        assert!(
            !app.document_state
                .is_document_dirty(&path("row-order.snxsch"))
        );
    }
}

/// The same row as a person picks it: one Messages line, the first reason's,
/// and none of the reasons behind it.
#[test]
fn a_refused_rotation_pick_says_one_line() {
    let cases = [
        (
            "locked-ro",
            "R27041",
            Bars {
                locked: true,
                read_only: true,
                ..Bars::default()
            },
            "Properties: R27041 is locked",
        ),
        (
            "locked-leased",
            "R27042",
            Bars {
                locked: true,
                leased: true,
                ..Bars::default()
            },
            "Properties: R27042 is locked",
        ),
        (
            "leased-ro",
            "R27043",
            Bars {
                leased: true,
                read_only: true,
                ..Bars::default()
            },
            "leased-ro.snxsch cannot be edited now",
        ),
        (
            "only-ro",
            "R27044",
            Bars {
                read_only: true,
                ..Bars::default()
            },
            "only-ro.snxsch is read-only",
        ),
    ];
    for (name, reference, bars, line) in cases {
        let file = format!("{name}.snxsch");
        let (mut app, part) = barred(&file, reference, bars);
        // The pick is handled in `update`, on this thread.
        let caught = OwnLines::begin();
        let all = || caught.count(&file) + caught.count(reference);

        pick_rotation(&mut app, part);

        assert_eq!(caught.count(line), 1, "{name}");
        assert_eq!(all(), 1, "{name}: no other line");
        if name == "only-ro" {
            pick_rotation(&mut app, part);
            assert_eq!(all(), 1, "said once for an opened sheet");
        }
    }
}

/// The commands from operands: the read-only sheet, the lease, the lock, then
/// the channel view.
#[test]
fn a_move_or_turn_from_operands_names_read_only_then_the_lease_then_the_lock() {
    let cases = [
        (ALL, READ_ONLY),
        (
            Bars {
                read_only: false,
                ..ALL
            },
            HELD_REASON,
        ),
        (
            Bars {
                locked: true,
                channel: true,
                ..Bars::default()
            },
            LOCK,
        ),
        (
            Bars {
                channel: true,
                ..Bars::default()
            },
            CHANNEL,
        ),
    ];
    for (id, operand) in [
        ("set_object_position", "at=50,60"),
        ("set_object_rotation", "rotation=90"),
    ] {
        for (bars, expected) in cases {
            let (mut app, part) = barred("operand-order.snxsch", "R2704", bars);
            let before = document(&app, "operand-order.snxsch");

            let reason = operand_refusal(&mut app, id, part, operand);

            assert!(reason.contains(expected), "{id} {bars:?}: {reason}");
            assert_eq!(document(&app, "operand-order.snxsch"), before, "{id}");
        }
    }
}

/// A move on a named sheet that is not in view: the answer names the contact
/// it could not keep, Messages says it once, and it is one undo step there.
#[test]
fn a_move_on_a_named_sheet_answers_its_fallbacks_and_is_one_undo_step() {
    let (mut sheet, part) = blocked_resistor();
    sheet.symbols[0].reference = "R27048".to_string();
    let mut app = app_with(&[("seen.snxsch", 100)]);
    fixture::add_sheet_with(&mut app, &path("named.snxsch"), sheet);
    app.document_state
        .mark_document_clean(&path("named.snxsch"));
    fixture::activate(&mut app, &path("seen.snxsch"));
    let before = document(&app, "named.snxsch");
    let seen = document(&app, "seen.snxsch");
    // The command runs with the app, on this thread.
    let caught = OwnLines::begin();

    let document_operand = format!("document={}", path("named.snxsch").display());
    let id = format!("id={part}");
    let answer = match run(
        &mut app,
        "set_object_position",
        &[&id, "at=50,60", &document_operand],
    ) {
        CommandOutcome::Answered(answer) => answer,
        other => panic!("not answered: {other:?}"),
    };

    assert_eq!(answer["position"], serde_json::json!([50.0, 60.0]));
    let fallbacks = answer["fallbacks"].as_array().expect("a list");
    assert_eq!(fallbacks.len(), 1, "{answer}");
    assert_eq!(fallbacks[0]["kind"], "pins_not_kept");
    assert_eq!(fallbacks[0]["names"], serde_json::json!(["R27048 pin 1"]));
    assert_eq!(caught.count("R27048 pin 1"), 1, "said once");
    assert_eq!(document(&app, "seen.snxsch"), seen);
    assert!(app.document_state.is_document_dirty(&path("named.snxsch")));
    assert!(app.document_state.agent_edits.target.is_none());

    let named = (app.document_state.engines.get_mut(&path("named.snxsch"))).expect("open");
    assert!(named.undo().expect("it undoes").is_some());
    assert!(!named.can_undo(), "one step");
    assert_eq!(document(&app, "named.snxsch"), before);
}
