//! Net parameters (#3482): add, edit and remove are one undo step each, a run
//! of value edits is one, and the list follows its net through a rename or a
//! join in the same step.

use crate::test_support::test_sheet;
use crate::*;
use signex_types::schematic::{Junction, Label, LabelType, Point, SchematicSheet, Wire};
use uuid::Uuid;

fn id(n: u128) -> Uuid {
    Uuid::from_u128(n)
}

/// Two labelled nets: `SW` is two wires meeting at a junction, `VBUS` one
/// wire, 10 mm below.
fn sheet() -> SchematicSheet {
    let mut sheet = test_sheet();
    let wire = |n, a: Point, b: Point| Wire {
        uuid: id(n),
        start: a,
        end: b,
        ..Default::default()
    };
    sheet
        .wires
        .push(wire(1, Point::new(0.0, 0.0), Point::new(10.0, 0.0)));
    sheet
        .wires
        .push(wire(2, Point::new(10.0, 0.0), Point::new(20.0, 0.0)));
    sheet
        .wires
        .push(wire(3, Point::new(0.0, 10.0), Point::new(20.0, 10.0)));
    sheet.junctions.push(Junction {
        uuid: id(4),
        position: Point::new(10.0, 0.0),
        ..Default::default()
    });
    sheet
        .labels
        .push(Label::new("SW", Point::new(0.0, 0.0), LabelType::Net));
    sheet
        .labels
        .push(Label::new("VBUS", Point::new(0.0, 10.0), LabelType::Net));
    sheet
}

fn add(
    engine: &mut Engine,
    net: &str,
    name: &str,
    value: &str,
) -> Result<CommandResult, EngineError> {
    engine.execute(Command::AddNetParameter {
        net: net.to_string(),
        name: name.to_string(),
        value: value.to_string(),
    })
}

fn set_value(engine: &mut Engine, net: &str, name: &str, value: &str) -> CommandResult {
    engine
        .execute(Command::UpdateNetParameter {
            net: net.to_string(),
            name: name.to_string(),
            new_name: None,
            value: Some(value.to_string()),
        })
        .expect("update net parameter")
}

fn remove(engine: &mut Engine, net: &str, name: &str) {
    engine
        .execute(Command::RemoveNetParameter {
            net: net.to_string(),
            name: name.to_string(),
        })
        .expect("remove net parameter");
}

fn rows(engine: &Engine, net: &str) -> Vec<(String, String)> {
    engine
        .document()
        .net_parameters
        .get(net)
        .into_iter()
        .flatten()
        .map(|p| (p.name.clone(), p.value.clone()))
        .collect()
}

fn pair(name: &str, value: &str) -> (String, String) {
    (name.to_string(), value.to_string())
}

fn rename_label(engine: &mut Engine, from: &str, to: &str) {
    let label = engine
        .document()
        .labels
        .iter()
        .find(|l| l.text == from)
        .expect("label")
        .uuid;
    engine
        .execute(Command::UpdateText {
            target: TextTarget::Label(label),
            value: to.to_string(),
        })
        .expect("rename the label");
}

#[test]
fn add_edit_and_remove_are_one_undo_step_each() {
    let mut engine = Engine::new(sheet()).expect("engine");
    let added = add(&mut engine, "SW", "Voltage", "3.3 V").expect("add");
    assert_eq!(
        added.patch_pair.expect("patch").document,
        DocumentPatch::NET_PARAMETERS
    );
    add(&mut engine, "SW", "Current", "1 A").expect("add");
    assert!(set_value(&mut engine, "SW", "Voltage", "5 V").changed);
    assert!(!set_value(&mut engine, "SW", "Voltage", "5 V").changed);
    engine
        .execute(Command::UpdateNetParameter {
            net: "SW".into(),
            name: "Current".into(),
            new_name: Some("Max current".into()),
            value: None,
        })
        .expect("rename");
    assert_eq!(
        rows(&engine, "SW"),
        [pair("Voltage", "5 V"), pair("Max current", "1 A")]
    );

    remove(&mut engine, "SW", "Voltage");
    remove(&mut engine, "SW", "Max current");
    assert!(
        !engine.document().net_parameters.contains_key("SW"),
        "the last parameter takes its entry"
    );

    engine.undo().expect("undo the last remove");
    assert_eq!(rows(&engine, "SW"), [pair("Max current", "1 A")]);
    engine.undo().expect("undo the first remove");
    assert_eq!(
        rows(&engine, "SW"),
        [pair("Voltage", "5 V"), pair("Max current", "1 A")]
    );
    engine.undo().expect("undo the rename");
    assert_eq!(
        rows(&engine, "SW"),
        [pair("Voltage", "5 V"), pair("Current", "1 A")]
    );
    engine.undo().expect("undo the value");
    assert_eq!(
        rows(&engine, "SW"),
        [pair("Voltage", "3.3 V"), pair("Current", "1 A")]
    );
    engine.undo().expect("undo the second add");
    engine.undo().expect("undo the first add");
    assert!(engine.document().net_parameters.is_empty());
}

#[test]
fn a_bad_or_repeated_name_is_refused_and_changes_nothing() {
    let mut engine = Engine::new(sheet()).expect("engine");
    add(&mut engine, "SW", "Voltage", "3.3 V").expect("add");
    for bad in ["", " ", " V", "V ", "a\tb"] {
        assert!(
            matches!(
                add(&mut engine, "SW", bad, ""),
                Err(EngineError::InvalidNetParameter)
            ),
            "{bad:?}"
        );
    }
    assert!(matches!(
        add(&mut engine, "SW", "Voltage", "5"),
        Err(EngineError::NetParameterExists { .. })
    ));
    assert!(matches!(
        add(&mut engine, "SW", "Ok", "line\nbreak"),
        Err(EngineError::InvalidNetParameter)
    ));
    let result = engine.execute(Command::RemoveNetParameter {
        net: "SW".into(),
        name: "Nope".into(),
    });
    assert!(matches!(
        result,
        Err(EngineError::NetParameterNotFound { .. })
    ));
    assert_eq!(rows(&engine, "SW"), [pair("Voltage", "3.3 V")]);
    assert_eq!(engine.document().net_parameters.len(), 1);
}

/// Typing a value is one undo step, whatever its length.
#[test]
fn a_run_of_value_edits_is_one_undo_step() {
    let mut engine = Engine::new(sheet()).expect("engine");
    add(&mut engine, "SW", "Voltage", "").expect("add");
    for typed in ["3", "3.", "3.3", "3.3 V"] {
        assert!(set_value(&mut engine, "SW", "Voltage", typed).changed);
    }
    assert_eq!(rows(&engine, "SW"), [pair("Voltage", "3.3 V")]);
    engine.undo().expect("undo the run");
    assert_eq!(rows(&engine, "SW"), [pair("Voltage", "")]);
    engine.undo().expect("undo the add");
    assert!(engine.document().net_parameters.is_empty());
}

/// Renaming the net's label moves its list to the new name in the same step;
/// one undo puts both back.
#[test]
fn the_list_follows_a_renamed_net_in_the_same_step() {
    let mut engine = Engine::new(sheet()).expect("engine");
    add(&mut engine, "SW", "Voltage", "3.3 V").expect("add");
    add(&mut engine, "VBUS", "Voltage", "5 V").expect("add");

    rename_label(&mut engine, "SW", "SW2");
    assert_eq!(rows(&engine, "SW2"), [pair("Voltage", "3.3 V")]);
    assert!(rows(&engine, "SW").is_empty());
    assert_eq!(rows(&engine, "VBUS"), [pair("Voltage", "5 V")]);

    engine.undo().expect("undo the rename");
    assert_eq!(rows(&engine, "SW"), [pair("Voltage", "3.3 V")]);
    assert!(rows(&engine, "SW2").is_empty());
    engine.redo().expect("redo the rename");
    assert_eq!(rows(&engine, "SW2"), [pair("Voltage", "3.3 V")]);
}

/// #3682: a list saved under VCC belongs to the net labelled `" VCC "` (one
/// join key). Renaming that net moves the list, leaving no orphan behind.
#[test]
fn a_list_saved_under_the_trimmed_name_follows_a_padded_net_on_rename() {
    let mut padded = sheet();
    padded.labels[1].text = " VCC ".into();
    padded.net_parameters.insert(
        "VCC".into(),
        vec![signex_types::schematic::NetParameter {
            name: "Voltage".into(),
            value: "5 V".into(),
        }],
    );
    let mut engine = Engine::new(padded).expect("engine");

    rename_label(&mut engine, " VCC ", "VDD");
    assert_eq!(rows(&engine, "VDD"), [pair("Voltage", "5 V")]);
    let keys: Vec<&String> = engine.document().net_parameters.keys().collect();
    assert_eq!(keys, ["VDD"], "no list left under the old name");
}

/// Naming one net like another joins them: the list of the name that went
/// merges into the one that stays, whose own values win.
#[test]
fn the_list_of_a_joined_net_merges_into_the_survivor() {
    let mut engine = Engine::new(sheet()).expect("engine");
    add(&mut engine, "SW", "Voltage", "3.3 V").expect("add");
    add(&mut engine, "VBUS", "Voltage", "5 V").expect("add");
    add(&mut engine, "VBUS", "Source", "USB").expect("add");

    rename_label(&mut engine, "VBUS", "SW");
    assert_eq!(
        rows(&engine, "SW"),
        [pair("Voltage", "3.3 V"), pair("Source", "USB")]
    );
    assert!(rows(&engine, "VBUS").is_empty());

    engine.undo().expect("undo the join");
    assert_eq!(rows(&engine, "SW"), [pair("Voltage", "3.3 V")]);
    assert_eq!(
        rows(&engine, "VBUS"),
        [pair("Voltage", "5 V"), pair("Source", "USB")]
    );
}

/// An entry whose net is not on the sheet stays: nothing prunes it.
#[test]
fn an_entry_for_a_net_not_on_the_sheet_is_kept() {
    let mut engine = Engine::new(sheet()).expect("engine");
    add(&mut engine, "ELSEWHERE", "Voltage", "1.8 V").expect("add");
    rename_label(&mut engine, "SW", "SW2");
    assert_eq!(rows(&engine, "ELSEWHERE"), [pair("Voltage", "1.8 V")]);
}

/// #3529 item 1: an unlabelled net's auto name `N$k` renumbers as wiring
/// changes, so no list is kept under it; a label that literally reads `N$3`
/// is a name of the user's and takes one.
#[test]
fn an_auto_net_name_is_refused_unless_a_label_gives_it() {
    let mut unlabelled = sheet();
    unlabelled.wires.push(Wire {
        uuid: id(9),
        start: Point::new(0.0, 30.0),
        end: Point::new(20.0, 30.0),
        ..Default::default()
    });
    let mut engine = Engine::new(unlabelled).expect("engine");
    for auto in ["N$1", "N$2", "N$9"] {
        assert!(
            matches!(
                add(&mut engine, auto, "Voltage", "3.3"),
                Err(EngineError::UnnamedNet { ref net }) if net == auto
            ),
            "{auto}"
        );
    }
    assert!(engine.document().net_parameters.is_empty());
    assert!(!engine.can_undo(), "a refusal records no step");

    let mut literal = sheet();
    literal.labels[0].text = "N$3".to_string();
    let mut engine = Engine::new(literal).expect("engine");
    add(&mut engine, "N$3", "Voltage", "3.3").expect("a label's own name");
    assert_eq!(rows(&engine, "N$3"), [pair("Voltage", "3.3")]);
}

/// `VCC1` {Voltage 3.3, Imax 1A} on the top wire, `VCC` {Voltage 5} on the
/// bottom one; the id of the `VCC1` label.
fn vcc_engine() -> (Engine, Uuid) {
    let mut sheet = sheet();
    sheet.labels[0].text = "VCC1".to_string();
    sheet.labels[1].text = "VCC".to_string();
    let label = sheet.labels[0].uuid;
    let mut engine = Engine::new(sheet).expect("engine");
    add(&mut engine, "VCC1", "Voltage", "3.3").expect("add");
    add(&mut engine, "VCC1", "Imax", "1A").expect("add");
    add(&mut engine, "VCC", "Voltage", "5").expect("add");
    (engine, label)
}

/// Send `text` as the label's Properties field does, marked `mark`.
fn field_edit(engine: &mut Engine, mark: TextMark, text: &str) -> CommandResult {
    engine.mark_text_edit(Some(mark));
    engine
        .execute(Command::UpdateText {
            target: mark.target(),
            value: text.to_string(),
        })
        .expect("edit the label")
}

/// Type `text` into the label's field: one typed keystroke.
fn type_label(engine: &mut Engine, label: Uuid, text: &str) {
    field_edit(engine, TextMark::Typed(TextTarget::Label(label)), text);
}

/// Enter in, or leaving, the label's field: the rename is committed with
/// the text the field holds.
fn commit_label(engine: &mut Engine, label: Uuid) -> CommandResult {
    let text = (engine.document().labels.iter())
        .find(|l| l.uuid == label)
        .expect("label")
        .text
        .clone();
    field_edit(engine, TextMark::Committed(TextTarget::Label(label)), &text)
}

/// The parameters as `vcc_engine` gives them.
fn assert_run_start(engine: &Engine) {
    assert_eq!(
        rows(engine, "VCC1"),
        [pair("Voltage", "3.3"), pair("Imax", "1A")]
    );
    assert_eq!(rows(engine, "VCC"), [pair("Voltage", "5")]);
    assert_eq!(engine.document().net_parameters.len(), 2);
}

/// #3529 (a), Caner 2026-12-04: a rename moves the net parameters only when
/// it is committed (this test followed the replaced run-start rule before,
/// and was changed to this one with his authorisation). `VCC1` typed key by
/// key into `VCC2` passes through `VCC`, another net's name: nothing moves
/// while typing. The commit moves `VCC1`'s rows to `VCC2` once, `VCC` keeps
/// its own, and typing and commit undo as one step.
#[test]
fn a_rename_typed_through_a_taken_name_moves_parameters_only_on_commit() {
    let (mut engine, label) = vcc_engine();
    type_label(&mut engine, label, "VCC");
    assert_run_start(&engine);
    type_label(&mut engine, label, "VCC2");
    assert_run_start(&engine);

    let committed = commit_label(&mut engine, label);
    assert!(committed.changed);
    let patch = committed.patch_pair.expect("patch").document;
    assert!(patch.contains(DocumentPatch::NET_PARAMETERS), "{patch:?}");
    assert_eq!(
        rows(&engine, "VCC2"),
        [pair("Voltage", "3.3"), pair("Imax", "1A")]
    );
    assert_eq!(rows(&engine, "VCC"), [pair("Voltage", "5")]);
    assert!(rows(&engine, "VCC1").is_empty());
    assert_eq!(engine.document().net_parameters.len(), 2);

    engine.undo().expect("undo the typed rename and its commit");
    assert_eq!(engine.document().labels[0].text, "VCC1");
    assert_run_start(&engine);
}

/// #3529 (b), Caner 2026-12-04 (changed with his authorisation from the
/// run-start rule): the whole name selected and retyped, through the empty
/// text. Nothing moves while typing; the commit takes the rows to the new
/// name and leaves nothing behind.
#[test]
fn a_name_retyped_through_the_empty_text_keeps_its_rows() {
    let (mut engine, label) = vcc_engine();
    for typed in ["", "N", "NE", "NEW"] {
        type_label(&mut engine, label, typed);
        assert_run_start(&engine);
    }
    commit_label(&mut engine, label);
    assert_eq!(
        rows(&engine, "NEW"),
        [pair("Voltage", "3.3"), pair("Imax", "1A")]
    );
    assert_eq!(rows(&engine, "VCC"), [pair("Voltage", "5")]);
    assert_eq!(engine.document().net_parameters.len(), 2);

    engine.undo().expect("undo the typed rename");
    assert_eq!(engine.document().labels[0].text, "VCC1");
    assert_run_start(&engine);
}

/// A save in the middle of the typing writes the rows under the name before
/// it: the sheet on disk never holds a list under a half-typed name.
#[test]
fn a_save_mid_typing_keeps_the_old_nets_rows() {
    let (mut engine, label) = vcc_engine();
    type_label(&mut engine, label, "VCC");
    type_label(&mut engine, label, "VCC2");
    // What a save writes, and the save point it leaves.
    let text = engine.serialize().expect("the bytes a save writes");
    engine.mark_saved();
    let saved = signex_types::format::SnxSchematic::parse(&text)
        .expect("parse")
        .sheet;
    assert_eq!(saved.labels[0].text, "VCC2");
    assert_eq!(
        saved.net_parameters,
        vcc_engine().0.document().net_parameters
    );
    assert!(engine.is_at_save_point());

    commit_label(&mut engine, label);
    assert_eq!(
        rows(&engine, "VCC2"),
        [pair("Voltage", "3.3"), pair("Imax", "1A")]
    );
    assert!(!engine.is_at_save_point(), "the commit is past the save");
}

/// A commit with nothing typed (the field left as it was) changes nothing
/// and records no step.
#[test]
fn a_commit_with_nothing_typed_changes_nothing() {
    let (mut engine, label) = vcc_engine();
    let steps = engine.undo_position();
    assert!(!commit_label(&mut engine, label).changed);
    assert_eq!(engine.undo_position(), steps);
    assert_run_start(&engine);
}

/// A step between the keystrokes and the commit ends the typing run, not
/// the rename: the commit still moves the rows from the name before the
/// typing, in the step of the keystrokes after that step.
#[test]
fn a_commit_after_another_step_moves_from_the_name_before_typing() {
    let (mut engine, label) = vcc_engine();
    type_label(&mut engine, label, "A");
    add(&mut engine, "VCC", "Source", "USB").expect("add");
    type_label(&mut engine, label, "B");
    assert_eq!(
        rows(&engine, "VCC1"),
        [pair("Voltage", "3.3"), pair("Imax", "1A")]
    );
    commit_label(&mut engine, label);
    assert_eq!(
        rows(&engine, "B"),
        [pair("Voltage", "3.3"), pair("Imax", "1A")]
    );
    assert!(rows(&engine, "VCC1").is_empty());
    engine
        .undo()
        .expect("undo the second keystrokes and the commit");
    assert_eq!(engine.document().labels[0].text, "A");
    assert_eq!(
        rows(&engine, "VCC1"),
        [pair("Voltage", "3.3"), pair("Imax", "1A")]
    );
    assert_eq!(
        rows(&engine, "VCC"),
        [pair("Voltage", "5"), pair("Source", "USB")]
    );
}

/// An `UpdateText` not marked (find and replace, a canvas edit) is a step
/// of its own and moves the parameters at once, and a mark lasts one
/// command only.
#[test]
fn an_untyped_text_edit_is_its_own_step() {
    let (mut engine, label) = vcc_engine();
    type_label(&mut engine, label, "VCC3");
    commit_label(&mut engine, label);
    rename_label(&mut engine, "VCC3", "VCC4");
    assert_eq!(
        rows(&engine, "VCC4"),
        [pair("Voltage", "3.3"), pair("Imax", "1A")]
    );
    engine.undo().expect("undo the plain rename");
    assert_eq!(engine.document().labels[0].text, "VCC3");
    assert_eq!(
        rows(&engine, "VCC3"),
        [pair("Voltage", "3.3"), pair("Imax", "1A")]
    );
}

/// The typing mark lasts one `execute` even when that command is refused
/// before it runs (here: an edit of a locked label). The next, unmarked
/// edit is a plain step, so a marked keystroke after it starts a run of its
/// own instead of joining one.
#[test]
fn a_typing_mark_ends_with_a_command_refused_early() {
    let mut locked = sheet();
    locked.labels[1].locked = true;
    let typed = locked.labels[0].uuid;
    let refused = locked.labels[1].uuid;
    let mut engine = Engine::new(locked).expect("engine");

    engine.mark_text_edit(Some(TextMark::Typed(TextTarget::Label(typed))));
    let edit_locked = engine.execute(Command::UpdateText {
        target: TextTarget::Label(refused),
        value: "NOPE".to_string(),
    });
    assert!(
        matches!(edit_locked, Err(EngineError::ItemLocked { .. })),
        "{edit_locked:?}"
    );

    rename_label(&mut engine, "SW", "X");
    type_label(&mut engine, typed, "Y");
    engine.undo().expect("undo the typed keystroke");
    assert_eq!(
        engine.document().labels[0].text,
        "X",
        "the plain edit before it is a step of its own"
    );
    engine.undo().expect("undo the plain edit");
    assert_eq!(engine.document().labels[0].text, "SW");
}

/// #3529 (3), Caner 2026-12-04: a document put in whole is held to the load
/// rule. A repeated or invalid row is dropped and said; the first stays.
#[test]
fn a_replacing_document_drops_repeated_and_invalid_rows_and_says_so() {
    let (mut engine, _) = vcc_engine();
    let _ = engine.take_notices();
    let mut document = engine.document().clone();
    let vcc1 = document.net_parameters.get_mut("VCC1").expect("VCC1");
    vcc1.push(signex_types::schematic::NetParameter {
        name: "Voltage".into(),
        value: "12".into(),
    });
    vcc1.push(signex_types::schematic::NetParameter {
        name: " Pad".into(),
        value: "x".into(),
    });
    engine
        .execute(Command::ReplaceDocument {
            document: Box::new(document),
        })
        .expect("installed");
    assert_run_start(&engine);
    assert_eq!(
        engine.take_notices(),
        [
            EngineNotice::NetParameterDropped {
                net: "VCC1".into(),
                name: "Voltage".into(),
                value: "12".into(),
                repeated: true,
            },
            EngineNotice::NetParameterDropped {
                net: "VCC1".into(),
                name: " Pad".into(),
                value: "x".into(),
                repeated: false,
            },
        ]
    );
}

/// #3529 (3): a replacing document cannot add a row under an auto name
/// (`N$k`) none of its labels or power ports gives: refused, nothing
/// changes. A row of that kind the sheet already held stays, and is said.
#[test]
fn a_replacing_document_cannot_add_rows_under_an_auto_name() {
    let mut held = sheet();
    held.net_parameters.insert(
        "N$9".into(),
        vec![signex_types::schematic::NetParameter {
            name: "Voltage".into(),
            value: "3.3".into(),
        }],
    );
    let mut engine = Engine::new(held).expect("engine");
    let mut adding = engine.document().clone();
    adding.net_parameters.get_mut("N$9").expect("N$9").push(
        signex_types::schematic::NetParameter {
            name: "Imax".into(),
            value: "1A".into(),
        },
    );
    let refused = engine.execute(Command::ReplaceDocument {
        document: Box::new(adding),
    });
    assert!(
        matches!(&refused, Err(EngineError::UnnamedNet { net }) if net == "N$9"),
        "{refused:?}"
    );
    assert_eq!(engine.document().net_parameters["N$9"].len(), 1);
    assert!(!engine.can_undo(), "a refusal records no step");

    let mut kept = engine.document().clone();
    kept.paper_size = "A3".into();
    engine
        .execute(Command::ReplaceDocument {
            document: Box::new(kept),
        })
        .expect("a row already held stays");
    assert_eq!(engine.document().paper_size, "A3");
    assert_eq!(rows(&engine, "N$9"), [pair("Voltage", "3.3")]);
    assert_eq!(
        engine.take_notices(),
        [EngineNotice::NetParameterUnnamed {
            net: "N$9".into(),
            name: "Voltage".into(),
        }]
    );
}
