use crate::test_support::test_sheet;
use crate::*;
use signex_types::schematic::{
    HAlign, Label, LabelType, Point, Symbol, TextNote, TextProp, TextStyle, VAlign,
};
use uuid::Uuid;

const BOLD: TextStyle = TextStyle {
    bold: true,
    italic: false,
};
const BOTH: TextStyle = TextStyle {
    bold: true,
    italic: true,
};

fn prop() -> TextProp {
    TextProp {
        position: Point { x: 0.0, y: 0.0 },
        rotation: 0.0,
        font_size: 1.27,
        font_family: None,
        style: TextStyle::default(),
        justify_h: HAlign::Left,
        justify_v: VAlign::Bottom,
        hidden: false,
    }
}

fn note(id: Uuid) -> TextNote {
    TextNote {
        uuid: id,
        text: "n".into(),
        position: Point { x: 5.0, y: 5.0 },
        rotation: 0.0,
        font_size: 1.27,
        font_family: None,
        style: TextStyle::default(),
        justify_h: HAlign::Left,
        justify_v: VAlign::Top,
        locked: false,
        format: Default::default(),
        rich: Default::default(),
        fill: None,
        border_color: None,
        text_color: None,
        author: None,
    }
}

/// A sheet with a label, a note and a part that has a designator text but
/// no value text.
fn engine() -> (Engine, Uuid, Uuid, Uuid) {
    let (label, text, part) = (Uuid::now_v7(), Uuid::now_v7(), Uuid::now_v7());
    let mut sheet = test_sheet();
    sheet.labels.push(Label {
        uuid: label,
        ..Label::new("VIN", Point { x: 1.0, y: 1.0 }, LabelType::Net)
    });
    sheet.text_notes.push(note(text));
    sheet.symbols.push(Symbol {
        uuid: part,
        ref_text: Some(prop()),
        ..Default::default()
    });
    (Engine::new(sheet).unwrap(), label, text, part)
}

fn set(engine: &mut Engine, target: TextTarget, style: TextStyle) -> CommandResult {
    engine
        .execute(Command::SetTextStyle { target, style })
        .unwrap()
}

#[test]
fn each_kind_takes_a_style_with_one_undo_step() {
    let (mut engine, label, text, part) = engine();
    let cases = [
        (TextTarget::Label(label), DocumentPatch::LABELS),
        (TextTarget::TextNote(text), DocumentPatch::TEXT_NOTES),
        (TextTarget::SymbolReference(part), DocumentPatch::SYMBOLS),
    ];
    for (target, layer) in cases {
        let result = set(&mut engine, target, BOTH);
        assert!(result.changed, "{target:?}");
        assert_eq!(result.patch_pair.unwrap().document, layer, "{target:?}");
        assert_eq!(
            stored_text_style(engine.document(), target),
            Some(BOTH),
            "{target:?}"
        );
        engine.undo().unwrap();
        assert_eq!(
            stored_text_style(engine.document(), target),
            Some(TextStyle::default()),
            "undo gives back plain: {target:?}"
        );
        engine.redo().unwrap();
        assert_eq!(stored_text_style(engine.document(), target), Some(BOTH));
    }
}

#[test]
fn the_same_style_again_changes_nothing_and_records_no_history() {
    let (mut engine, label, _, _) = engine();
    assert!(!set(&mut engine, TextTarget::Label(label), TextStyle::default()).changed);
    assert!(!engine.can_undo());
    assert!(set(&mut engine, TextTarget::Label(label), BOLD).changed);
    assert!(!set(&mut engine, TextTarget::Label(label), BOLD).changed);
}

#[test]
fn setting_plain_again_clears_the_style() {
    let (mut engine, _, text, _) = engine();
    let target = TextTarget::TextNote(text);
    set(&mut engine, target, BOTH);
    assert!(set(&mut engine, target, TextStyle::default()).changed);
    assert_eq!(engine.document().text_notes[0].style, TextStyle::default());
}

#[test]
fn a_missing_target_changes_nothing() {
    let (mut engine, _, _, _) = engine();
    assert!(!set(&mut engine, TextTarget::Label(Uuid::now_v7()), BOLD).changed);
    assert!(!engine.can_undo());
    assert_eq!(
        stored_text_style(engine.document(), TextTarget::Label(Uuid::now_v7())),
        None
    );
}

/// A part with no stored value text has nowhere to keep a style: refused,
/// with nothing recorded.
#[test]
fn a_part_without_its_value_text_is_refused() {
    let (mut engine, _, _, part) = engine();
    let refused = engine.execute(Command::SetTextStyle {
        target: TextTarget::SymbolValue(part),
        style: BOLD,
    });
    assert!(matches!(
        refused,
        Err(EngineError::NoTextForBoldItalic("value"))
    ));
    assert!(!engine.can_undo());
    assert_eq!(
        stored_text_style(engine.document(), TextTarget::SymbolValue(part)),
        None
    );
}

/// The style is one of the properties a lock leaves open, as the family is.
#[test]
fn a_locked_label_still_takes_a_style() {
    let (mut engine, label, _, _) = engine();
    let command = Command::SetTextStyle {
        target: TextTarget::Label(label),
        style: BOLD,
    };
    let mut sheet = engine.document().clone();
    sheet.labels[0].locked = true;
    let engine_locked = Engine::new(sheet).unwrap();
    assert_eq!(engine_locked.lock_refusal(&command), None);
    assert!(engine.execute(command).unwrap().changed);
}
