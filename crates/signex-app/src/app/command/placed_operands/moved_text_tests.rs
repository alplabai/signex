//! What `set_object_text` and `apply_rich_note_edit` do that their move into
//! the core must keep (#2326): which reason comes first, which undo step is
//! whose, and when Messages gets its lines. A designator, which needs the
//! placement the sheet in view shows, is in
//! `runtime/window_placement_tests.rs`.

use serde_json::json;
use signex_engine::{Command, Engine};
use signex_net::join_cases::label_port_join::{LABEL_R3_2, labels_only};
use signex_types::schematic::{SchematicSheet, TextNoteFormat};
use uuid::Uuid;

use super::core_edit_tests::{
    Bars, FILE, NOTE, PART, SHEET, answered, barred, engine, named, refusal, run, sheet, written,
};
use super::moved_edit_tests::{FREE, NO_BOLD, app_of, hermetic_fonts, in_a_project, mono_value};
use crate::app::Signex;
use crate::app::command::queries::tests::path;
use crate::app::document_lease::tests::HELD_REASON;
use crate::app::handlers::editing_commands::net_color_driver::add_sheet_with;
use crate::test_scope::OwnLines;

const TEXT: &str = "set_object_text";
const APPLY: &str = "apply_rich_note_edit";

const ALL: Bars = Bars {
    read_only: true,
    leased: true,
    channel: true,
    locked: true,
};
const LEASED: Bars = Bars {
    read_only: false,
    ..ALL
};
const LOCKED: Bars = Bars {
    leased: false,
    ..LEASED
};
const CHANNEL: Bars = Bars {
    locked: false,
    ..LOCKED
};

/// `app` with the note of [`FILE`] a rich one.
fn typst(mut app: Signex) -> Signex {
    let mut sheet = engine(&mut app, FILE).document().clone();
    sheet.text_notes[0].format = TextNoteFormat::Typst;
    let engine = Engine::new(sheet).expect("engine");
    app.document_state.engines.insert(path(FILE), engine);
    app
}

/// Run `command` behind `bars`, with and without `document`: refused with
/// `expected`, the sheet as it was.
fn refuses(
    make: impl Fn(Bars) -> Signex,
    bars: Bars,
    command: &str,
    operands: &[&str],
    expected: &str,
) {
    for document in [Some(named(FILE)), None] {
        let mut app = make(bars);
        let before = written(&mut app);
        let mut operands = operands.to_vec();
        operands.extend(document.as_deref());

        let reason = refusal(run(&mut app, command, &operands));

        assert!(reason.contains(expected), "{operands:?}: {reason}");
        assert_eq!(written(&mut app), before, "{operands:?}");
        assert!(!engine(&mut app, FILE).can_undo(), "{operands:?}");
        assert!(app.document_state.agent_edits.target.is_none());
    }
}

/// The read-only sheet, the lease, the id, the object, the field, the style,
/// what is set, the lock, then the channel view.
#[test]
fn an_object_text_names_the_sheets_bars_then_the_operands_then_the_lock_then_the_channel() {
    let (part, child) = (format!("id={PART}"), format!("id={SHEET}"));
    let missing = format!("id={}", Uuid::from_u128(9));
    let (part, child) = (part.as_str(), child.as_str());
    let cases: [(Bars, &[&str], &str); 13] = [
        (ALL, &["id=x", "field=value", "value=1"], "is read-only"),
        (LEASED, &["id=x", "field=value", "value=1"], HELD_REASON),
        (
            LOCKED,
            &["id=x", "field=colour"],
            "`id` must be an object id (a uuid), got `x`",
        ),
        (LOCKED, &[&missing, "field=colour"], "no placed object"),
        (
            LOCKED,
            &[part, "field=colour", "bold=true"],
            "`field` is one of designator, value, text, name, file_name, got `colour`",
        ),
        (
            LOCKED,
            &[child, "field=value", "bold=true"],
            "this object has no `value` to set",
        ),
        (
            LOCKED,
            &[part, "field=designator", "bold=true", "font=Roboto"],
            "no stored `designator` text to set bold or italic",
        ),
        (
            LOCKED,
            &[child, "field=name", "value=Supply", "bold=true"],
            "a sheet symbol's texts are written in Properties",
        ),
        (
            LOCKED,
            &[child, "field=name"],
            "name what to set: font, font_size, bold or italic",
        ),
        (
            LOCKED,
            &[part, "field=value", "value=1", "font=Roboto"],
            "`font` and `font_size` are for a sheet symbol's texts",
        ),
        (LOCKED, &[part, "field=value", "value=1"], "is locked"),
        (
            CHANNEL,
            &[part, "field=value", "value=1"],
            "is a compiled view",
        ),
        (
            CHANNEL,
            &[child, "field=name", "bold=true"],
            "is a compiled view",
        ),
    ];
    for (bars, operands, expected) in cases {
        refuses(barred, bars, TEXT, operands, expected);
    }
}

/// A call without `source` is refused before anything is looked at; then the
/// sheet, the id, the kind of the note, the lock and the channel view.
#[test]
fn a_note_source_names_the_missing_source_then_the_sheets_bars_then_the_note() {
    let (part, note) = (format!("id={PART}"), format!("id={NOTE}"));
    let (part, note) = (part.as_str(), note.as_str());
    let plain = "only a rich text note has a Typst source; set its format to `typst` first";
    for (bars, operands, expected) in [
        (ALL, vec!["id=x"], "needs the operand `source`"),
        (ALL, vec!["id=x", "source=a"], "is read-only"),
        (LEASED, vec!["id=x", "source=a"], HELD_REASON),
        (
            LOCKED,
            vec!["id=x", "source=a"],
            "`id` must be an object id (a uuid), got `x`",
        ),
        (LOCKED, vec![part, "source=a"], plain),
        (LOCKED, vec![note, "source=a"], "is locked"),
        (CHANNEL, vec![note, "source=a"], "is a compiled view"),
    ] {
        let rich = |bars| typst(barred(bars));
        refuses(rich, bars, APPLY, &operands, expected);
    }
    refuses(barred, LOCKED, APPLY, &[note, "source=a"], plain);
}

/// The sheet of #4046 with one label of its GND net named `X` and locked.
fn locked_x_label() -> SchematicSheet {
    let mut sheet = labels_only();
    let label = (sheet.labels.iter_mut())
        .find(|label| label.uuid == LABEL_R3_2)
        .expect("the fixture label");
    label.text = "X".into();
    label.locked = true;
    sheet
}

/// The nets are worked out on the sheet as the rename leaves it, and a locked
/// label takes none: the lock is the reason, whatever the rename would join.
#[test]
fn a_locked_label_is_refused_for_its_lock_whatever_its_rename_would_join() {
    let mut app = app_of(locked_x_label());
    let id = format!("id={LABEL_R3_2}");
    let rename = [id.as_str(), "field=text", "value=GND"];

    let reason = refusal(run(&mut app, TEXT, &rename));
    assert!(reason.contains("is locked"), "{reason}");

    let [id, field, value] = rename;
    let allowed = [id, field, value, "allow_merge=true"];
    let reason = refusal(run(&mut app, TEXT, &allowed));
    assert!(reason.contains("is locked"), "{reason}");
    assert!(!engine(&mut app, FILE).can_undo());
}

/// What is typed in the part's `Power` cell, one key at a time.
fn type_power(app: &mut Signex, value: &str) {
    let typed = Command::SetSymbolField {
        symbol_id: PART,
        key: "Power".into(),
        value: value.into(),
    };
    let done = engine(app, FILE).execute(typed);
    assert!(done.expect("it runs").changed);
}

/// A value that is there already leaves no step and still ends the person's
/// typing run: what is typed next is a step of its own.
#[test]
fn a_value_already_there_leaves_no_step_and_ends_the_typing_run() {
    let mut valued = sheet(1);
    valued.symbols[0].value = "10k".into();
    let mut app = app_of(valued);
    type_power(&mut app, "1");

    let id = format!("id={PART}");
    let answer = answered(run(&mut app, TEXT, &[&id, "field=value", "value=10k"]));
    assert_eq!(answer["text"], json!({ "field": "value", "value": "10k" }));
    type_power(&mut app, "12");

    let sheet = engine(&mut app, FILE);
    for left in [Some("1"), None] {
        assert!(sheet.undo().expect("it undoes").is_some());
        let power = sheet.document().symbols[0].fields.get("Power");
        assert_eq!(power.map(String::as_str), left);
    }
    assert!(!sheet.can_undo(), "two steps");
}

/// A call that is refused, or finds the text there already, ends the typing
/// run too, as every command on a sheet does (the 2026-12-29 row on placing
/// and drawing).
#[test]
fn a_text_call_without_an_effect_still_ends_the_typing_run() {
    let (part, note) = (format!("id={PART}"), format!("id={NOTE}"));
    for (command, operands, refused) in [
        (TEXT, vec![part.as_str(), "field=text", "value=x"], true),
        (APPLY, vec![note.as_str()], true),
        (APPLY, vec![note.as_str(), "source=a note"], false),
    ] {
        let mut app = typst(barred(FREE));
        type_power(&mut app, "1");

        let outcome = run(&mut app, command, &operands);
        if refused {
            refusal(outcome);
        } else {
            answered(outcome);
        }
        type_power(&mut app, "12");

        let sheet = engine(&mut app, FILE);
        for left in [Some("1"), None] {
            assert!(sheet.undo().expect("it undoes").is_some(), "{operands:?}");
            let power = sheet.document().symbols[0].fields.get("Power");
            assert_eq!(power.map(String::as_str), left, "{operands:?}");
        }
        assert!(!sheet.can_undo(), "{operands:?}: two steps");
    }
}

/// The value and its style are one step, answered as they are stored.
#[test]
fn a_value_and_its_style_are_answered_as_stored_and_are_one_step() {
    let mut app = app_of(mono_value(false));
    let id = format!("id={PART}");

    let answer = answered(run(
        &mut app,
        TEXT,
        &[&id, "field=value", "value=4k7", "italic=true"],
    ));

    assert_eq!(answer["kind"], "symbol");
    assert_eq!(
        answer["text"],
        json!({
            "field": "value",
            "value": "4k7",
            "style": { "bold": false, "italic": true },
        })
    );
    let sheet = engine(&mut app, FILE);
    assert!(sheet.undo().expect("it undoes").is_some());
    assert_eq!(sheet.document().symbols[0].value, "");
    assert!(!sheet.can_undo(), "one step");
}

/// A missing bold face is said for the sheet named and not the one in view,
/// also when the text was bold before. An edit that names no face, or is
/// refused, does not look.
#[test]
fn an_object_text_says_a_missing_bold_face_for_the_sheet_it_edits() {
    hermetic_fonts();
    let mut app = app_of(mono_value(true));
    add_sheet_with(&mut app, &path("seen.snxsch"), sheet(2));
    // Opening the sheet may have said it.
    let scope = app.font_scope(&path(FILE));
    app.document_view.missing_fonts.forget(&scope);
    let (id, document) = (format!("id={PART}"), named(FILE));
    let own = OwnLines::begin();

    answered(run(
        &mut app,
        TEXT,
        &[&id, "field=value", "value=4k7", &document],
    ));
    refusal(run(
        &mut app,
        TEXT,
        &[&id, "field=value", "bold=true", "font=Roboto", &document],
    ));
    assert_eq!(own.count(NO_BOLD), 0);

    answered(run(
        &mut app,
        TEXT,
        &[&id, "field=value", "bold=true", &document],
    ));
    assert_eq!(own.count(NO_BOLD), 1);
    let sheet = engine(&mut app, FILE);
    assert!(sheet.undo().expect("it undoes").is_some());
    assert!(!sheet.can_undo(), "the bold left no step");
}

/// A sheet symbol's text: its size alone asks for no face.
#[test]
fn a_sheet_text_says_a_missing_bold_face_but_not_for_its_size() {
    hermetic_fonts();
    let mut app = app_of(sheet(1));
    let id = format!("id={SHEET}");
    let own = OwnLines::begin();

    answered(run(&mut app, TEXT, &[&id, "field=name", "font_size=2"]));
    assert_eq!(own.count(NO_BOLD), 0);

    let answer = answered(run(
        &mut app,
        TEXT,
        &[&id, "field=name", "font=JetBrains Mono", "bold=true"],
    ));
    assert_eq!(own.count(NO_BOLD), 1);
    assert_eq!(
        answer["text"],
        json!({
            "field": "name",
            "font": "JetBrains Mono",
            "font_size": 2.0,
            "bold": true,
            "italic": false,
        })
    );
}

/// On the socket the line of the missing face comes before the step's own
/// line, and the edit is one grouped step.
#[test]
fn a_command_clients_text_says_its_face_before_its_steps_line() {
    hermetic_fonts();
    let mut app = in_a_project(app_of(mono_value(false)));
    let (id, document) = (format!("id={PART}"), named(FILE));
    let own = OwnLines::begin();

    app.agent.serving = true;
    let operands = [
        id.as_str(),
        "field=value",
        "value=4k7",
        "bold=true",
        &document,
    ];
    answered(run(&mut app, TEXT, &operands));
    app.agent.serving = false;

    let lines = own.messages();
    let at = |text: &str| lines.iter().position(|line| line.contains(text));
    let (face, step) = (at(NO_BOLD), at("undo group"));
    assert!(face.is_some() && face < step, "{lines:?}");
    let sheet = engine(&mut app, FILE);
    assert!(sheet.next_undo_group().is_some());
    assert!(sheet.undo().expect("it undoes").is_some());
    assert!(!sheet.can_undo(), "one step");
}

/// On the socket a note's source is one grouped step on the sheet named, and
/// a call without one leaves none.
#[test]
fn a_command_clients_note_source_is_one_grouped_step() {
    let mut app = in_a_project(typst(barred(FREE)));
    let (id, document) = (format!("id={NOTE}"), named(FILE));

    app.agent.serving = true;
    let missing = run(&mut app, APPLY, &[&id, &document]);
    let applied = run(&mut app, APPLY, &[&id, "source=*new*", &document]);
    app.agent.serving = false;

    let reason = refusal(missing);
    assert!(reason.contains("needs the operand `source`"), "{reason}");
    let answer = answered(applied);
    assert_eq!(answer["id"], NOTE.to_string());
    assert_eq!(answer["kind"], "text");
    assert_eq!(answer["text"], "*new*");
    assert_eq!(answer["applied"], true);
    let sheet = engine(&mut app, FILE);
    assert!(sheet.next_undo_group().is_some());
    assert!(sheet.undo().expect("it undoes").is_some());
    assert_eq!(sheet.document().text_notes[0].text, "a note");
    assert!(!sheet.can_undo(), "one step");
}
