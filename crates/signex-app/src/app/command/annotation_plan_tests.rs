//! `set_image`, `edit_no_erc_rules`, `set_text_note_frame` and
//! `set_text_note_size` on a named sheet (#2326): what refuses each first,
//! the one undo step on that sheet, and an answer that is the sheet as it is
//! after.

use serde_json::{Value, json};
use signex_engine::Engine;
use signex_i18n::RenderTranslatable;
use signex_types::schematic::{
    HAlign, NoErcDirective, Point, RichNoteLayout, SchDrawing, SchImage, SchematicSheet, TextNote,
    TextNoteFormat, VAlign,
};
use uuid::Uuid;

use super::queries::tests::{app_with, path, sheet};
use super::{CommandArgs, CommandOutcome};
use crate::app::Signex;
use crate::app::compiled_design::channel_view_tests::place_as_repeat;
use crate::app::document_lease::tests::{HELD_REASON, hold, holder_host};
use crate::keymap::AppCommandId;

/// The named sheet; another one is in view.
const FILE: &str = "annotation-target.snxsch";
const IN_VIEW: &str = "annotation-in-view.snxsch";
const IMAGE: Uuid = Uuid::from_u128(0x2326_0001);
const NO_ERC: Uuid = Uuid::from_u128(0x2326_0002);
const NOTE: Uuid = Uuid::from_u128(0x2326_0003);

const LOCK: &str = "is locked";
const CHANNEL: &str = "is a compiled view";
const READ_ONLY: &str = "is read-only";

const UNUSED_PIN: &str = "builtin::unused_pin";
const PIN_TYPE: &str = "builtin::pin_type_conflict";

struct Case {
    command: &'static str,
    id: Uuid,
    edit: &'static [&'static str],
    /// The same edit with a value the command refuses, and its refusal.
    bad: &'static [&'static str],
    refusal: &'static str,
    can_be_locked: bool,
}

const CASES: [Case; 4] = [
    Case {
        command: "set_image",
        id: IMAGE,
        edit: &["field=width", "value=20"],
        bad: &["field=colour", "value=red"],
        refusal: "`field` is one of",
        can_be_locked: true,
    },
    Case {
        command: "edit_no_erc_rules",
        id: NO_ERC,
        edit: &["rules=builtin::unused_pin,builtin::pin_type_conflict"],
        bad: &["rules=builtin::nonsense"],
        refusal: "is not an ERC rule id",
        can_be_locked: false,
    },
    Case {
        command: "set_text_note_frame",
        id: NOTE,
        edit: &["frame=border", "border=0.25", "padding=1"],
        bad: &["frame=dotted"],
        refusal: "`frame` is `none`",
        can_be_locked: true,
    },
    Case {
        command: "set_text_note_size",
        id: NOTE,
        edit: &["sizing=fixed_box", "width=60", "height=20"],
        bad: &["sizing=auto"],
        refusal: "`sizing` is `fit_text`",
        can_be_locked: true,
    },
];

/// What stands in the way of an edit of the named sheet.
#[derive(Clone, Copy, Debug)]
struct Bars {
    read_only: bool,
    leased: bool,
    locked: bool,
    channel: bool,
}

const ALL: Bars = Bars {
    read_only: true,
    leased: true,
    locked: true,
    channel: true,
};
const LEASED: Bars = Bars {
    read_only: false,
    ..ALL
};
const LOCKED: Bars = Bars {
    leased: false,
    ..LEASED
};
const ONLY_CHANNEL: Bars = Bars {
    locked: false,
    ..LOCKED
};
const FREE: Bars = Bars {
    channel: false,
    ..ONLY_CHANNEL
};

fn annotated(locked: bool) -> SchematicSheet {
    let at = Point::new(50.8, 50.8);
    let file = "assets/images/plot.png".to_string();
    let image = SchImage {
        locked,
        ..SchImage::new(IMAGE, at, (40.0, 20.0), file, "00".to_string())
    };
    SchematicSheet {
        drawings: vec![SchDrawing::Image(image)],
        no_erc_directives: vec![NoErcDirective::new(NO_ERC, at)],
        text_notes: vec![TextNote {
            uuid: NOTE,
            text: "note".into(),
            position: Point::new(10.16, 20.32),
            rotation: 0.0,
            font_size: 1.27,
            font_family: None,
            style: Default::default(),
            justify_h: HAlign::Left,
            justify_v: VAlign::Top,
            locked,
            format: TextNoteFormat::Typst,
            rich: RichNoteLayout::default(),
            fill: None,
            border_color: None,
            text_color: None,
            author: None,
        }],
        ..sheet(100)
    }
}

/// The two sheets open, the named one annotated and behind `bars`.
fn barred(bars: Bars) -> Signex {
    let (host, book) = holder_host();
    let mut app = app_with(&[(FILE, 100), (IN_VIEW, 101)]).with_extensions(host);
    let mut named = annotated(bars.locked);
    if bars.read_only {
        named.unknown.newer_minor_source = Some("snxsch/9.9".into());
    }
    let engine = Engine::new(named).expect("engine");
    app.document_state.engines.insert(path(FILE), engine);
    if bars.channel {
        place_as_repeat(&mut app, &path(FILE));
        app.set_shown_channel(path(FILE), Some(1));
    }
    if bars.leased {
        hold(&book, &path(FILE));
    }
    app
}

fn run(app: &mut Signex, case: &Case, operands: &[&str]) -> CommandOutcome {
    let command = AppCommandId::new(case.command).expect("a catalog id");
    let document = format!("document={}", path(FILE).display());
    let id = format!("id={}", case.id);
    let mut all = vec![document.as_str(), id.as_str()];
    all.extend_from_slice(operands);
    let args = CommandArgs::parse_operands(&command, &all).expect("operands parse");
    app.run_operands_settled(&command, &args).0
}

fn refusal(app: &mut Signex, case: &Case, operands: &[&str]) -> String {
    match run(app, case, operands) {
        CommandOutcome::Disabled { reason } => reason.render_en_us(),
        other => panic!("{} was not refused: {other:?}", case.command),
    }
}

fn answer(app: &mut Signex, case: &Case) -> Value {
    match run(app, case, case.edit) {
        CommandOutcome::Answered(value) => value,
        other => panic!("{} was not answered: {other:?}", case.command),
    }
}

fn document(app: &Signex) -> Value {
    let engine = &app.document_state.engines[&path(FILE)];
    serde_json::to_value(engine.document()).expect("a sheet serialises")
}

#[test]
fn an_annotation_edit_names_read_only_then_the_lease_then_the_lock_then_the_channel() {
    for case in &CASES {
        let locked = if case.can_be_locked { LOCK } else { CHANNEL };
        for (bars, expected) in [
            (ALL, READ_ONLY),
            (LEASED, HELD_REASON),
            (LOCKED, locked),
            (ONLY_CHANNEL, CHANNEL),
        ] {
            let mut app = barred(bars);
            let before = document(&app);

            let reason = refusal(&mut app, case, case.edit);

            let name = case.command;
            assert!(reason.contains(expected), "{name} {bars:?}: {reason}");
            assert_eq!(document(&app), before, "{name} {bars:?}");
        }
    }
}

/// A value the command does not take is said after the read-only sheet and
/// the lease, and before the lock and the channel view.
#[test]
fn an_annotation_edit_refuses_a_bad_value_only_where_the_sheet_takes_an_edit() {
    for case in &CASES {
        for (bars, expected) in [
            (ALL, READ_ONLY),
            (LEASED, HELD_REASON),
            (LOCKED, case.refusal),
        ] {
            let reason = refusal(&mut barred(bars), case, case.bad);
            let name = case.command;
            assert!(reason.contains(expected), "{name} {bars:?}: {reason}");
        }
    }
}

#[test]
fn an_annotation_edit_is_one_undo_step_on_the_named_sheet_alone() {
    for case in &CASES {
        let name = case.command;
        let mut app = barred(FREE);
        let before = document(&app);
        let at = app.document_state.engines[&path(FILE)].undo_position();
        let in_view = app.document_state.engines[&path(IN_VIEW)].revision();

        answer(&mut app, case);

        assert_ne!(document(&app), before, "{name}");
        assert!(app.document_state.is_document_dirty(&path(FILE)), "{name}");
        assert!(app.document_state.agent_edits.target.is_none(), "{name}");
        let shown = &app.document_state.engines[&path(IN_VIEW)];
        assert_eq!(shown.revision(), in_view, "{name}: the sheet in view");

        // Given again it changes nothing and answers the same.
        let again = answer(&mut app, case);
        assert_eq!(answer(&mut app, case), again, "{name}");
        let engine = app.document_state.engines.get_mut(&path(FILE));
        let engine = engine.expect("the named sheet");
        assert_eq!(engine.undo_position(), at + 1, "{name}");
        assert!(engine.undo().expect("it undoes").is_some(), "{name}");
        assert_eq!(document(&app), before, "{name} undone");
    }
}

/// The answers are made before the run; they are the sheet as it is after.
#[test]
fn an_annotation_edit_answers_what_the_sheet_holds_after() {
    let [image, no_erc, frame, size] = &CASES;
    let mut app = barred(FREE);

    let answered = answer(&mut app, image);
    assert_eq!(answered["size"], json!([20.0, 10.0]));
    let engine = &app.document_state.engines[&path(FILE)];
    let SchDrawing::Image(stored) = &engine.document().drawings[0] else {
        panic!("the drawing is no image");
    };
    assert_eq!((stored.width, stored.height), (20.0, 10.0));

    let answered = answer(&mut app, no_erc);
    let engine = &app.document_state.engines[&path(FILE)];
    let stored = &engine.document().no_erc_directives[0];
    assert_eq!(stored.rules, [PIN_TYPE, UNUSED_PIN], "stored sorted");
    let stored = serde_json::to_value(stored).expect("a directive serialises");
    let expected = json!({"id": NO_ERC.to_string(), "kind": "no_erc", "directive": stored});
    assert_eq!(answered, expected);

    answer(&mut app, frame);
    let answered = answer(&mut app, size);
    let expected = json!({
        "id": NOTE.to_string(),
        "kind": "text",
        "position": [10.16, 20.32],
        "frame": "border",
        "border_mm": 0.25,
        "padding_mm": 1.0,
        "sizing": "fixed_box",
        "width_mm": 60.0,
        "height_mm": 20.0,
    });
    assert_eq!(answered, expected);
}
