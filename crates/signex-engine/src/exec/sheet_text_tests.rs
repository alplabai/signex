use crate::font_uses::replace_family_commands;
use crate::test_support::test_sheet;
use crate::*;
use signex_types::schematic::{ChildSheet, FillType, Point, SheetPin, SheetTextFont, TextStyle};
use uuid::Uuid;

const CHILD: Uuid = Uuid::from_u128(0x4400_0001);
const PIN: Uuid = Uuid::from_u128(0x4400_0002);
const BOLD: TextStyle = TextStyle {
    bold: true,
    italic: false,
};

fn engine() -> Engine {
    let mut sheet = test_sheet();
    sheet.child_sheets.push(ChildSheet {
        uuid: CHILD,
        name: "Power".into(),
        filename: "power.snxsch".into(),
        position: Point::new(20.0, 20.0),
        size: (30.0, 20.0),
        stroke_width: 0.0,
        fill: FillType::None,
        stroke_color: None,
        fill_color: None,
        fields_autoplaced: false,
        pins: vec![SheetPin {
            uuid: PIN,
            name: "VIN".into(),
            direction: "input".into(),
            position: Point::new(20.0, 25.0),
            rotation: 0.0,
            auto_generated: false,
            user_moved: false,
            font: SheetTextFont::default(),
        }],
        instances: Vec::new(),
        library_sheet: None,
        name_font: SheetTextFont::default(),
        filename_font: SheetTextFont::default(),
    });
    Engine::new(sheet).unwrap()
}

fn targets() -> [TextTarget; 3] {
    [
        TextTarget::SheetName(CHILD),
        TextTarget::SheetFileName(CHILD),
        TextTarget::SheetEntry(PIN),
    ]
}

fn font(engine: &Engine, target: TextTarget) -> SheetTextFont {
    stored_sheet_font(engine.document(), target)
        .cloned()
        .expect("the text is there")
}

#[test]
fn family_style_and_size_each_take_one_undo_step() {
    for target in targets() {
        let mut engine = engine();
        let commands = [
            Command::SetTextFontFamily {
                target,
                font_family: Some("Roboto".into()),
            },
            Command::SetTextStyle {
                target,
                style: BOLD,
            },
            Command::SetSheetTextSize {
                target,
                size: Some(2.0),
            },
        ];
        for command in commands {
            let result = engine.execute(command.clone()).unwrap();
            assert!(result.changed, "{target:?}");
            assert_eq!(
                result.patch_pair.map(|p| p.document),
                Some(DocumentPatch::CHILD_SHEETS)
            );
            let again = engine.execute(command).unwrap();
            assert!(!again.changed, "{target:?}: the same value again");
        }
        let set = SheetTextFont {
            family: Some("Roboto".into()),
            size: Some(2.0),
            style: BOLD,
        };
        assert_eq!(font(&engine, target), set, "{target:?}");
        for _ in 0..3 {
            assert!(engine.undo().unwrap().is_some());
        }
        assert!(!engine.can_undo(), "{target:?}: one step each");
        assert!(font(&engine, target).is_default(), "{target:?}");
    }
}

/// The missing-font walk names each sheet text that has its own family, and
/// Replace rewrites it in one step.
#[test]
fn a_sheet_text_family_is_walked_and_replaced() {
    let mut engine = engine();
    for target in targets() {
        engine
            .execute(Command::SetTextFontFamily {
                target,
                font_family: Some("Ghost Face".into()),
            })
            .unwrap();
    }
    let commands = replace_family_commands(engine.document(), "Ghost Face", "Roboto");
    let renamed: Vec<_> = commands
        .iter()
        .map(|command| match command {
            Command::SetTextFontFamily { target, .. } => *target,
            other => panic!("{other:?}"),
        })
        .collect();
    assert_eq!(renamed, targets());
}

#[test]
fn a_text_change_and_a_size_of_another_text_are_refused() {
    let mut engine = engine();
    for target in targets() {
        let refused = engine.execute(Command::UpdateText {
            target,
            value: "X".into(),
        });
        assert!(refused.is_err(), "{target:?}");
    }
    let refused = engine.execute(Command::SetSheetTextSize {
        target: TextTarget::Label(Uuid::from_u128(1)),
        size: Some(2.0),
    });
    assert!(refused.is_err());
    let refused = engine.execute(Command::SetSheetTextSize {
        target: TextTarget::SheetName(CHILD),
        size: Some(0.0),
    });
    assert!(refused.is_err());
    assert!(!engine.can_undo());
}

/// A size past the largest text a sheet keeps, or not a number, is refused
/// and changes nothing.
#[test]
fn a_size_past_the_text_limit_is_refused() {
    let mut engine = engine();
    let limit = signex_types::format::MAX_TEXT_SIZE_MM;
    for size in [limit + 0.5, 1.0e300, f64::INFINITY, f64::NAN, -1.0] {
        for target in targets() {
            let refused = engine.execute(Command::SetSheetTextSize {
                target,
                size: Some(size),
            });
            assert!(
                matches!(refused, Err(EngineError::InvalidSheetTextSize)),
                "{size} on {target:?}"
            );
            assert_eq!(font(&engine, target).size, None, "{size} on {target:?}");
        }
    }
    assert!(!engine.can_undo());
    engine
        .execute(Command::SetSheetTextSize {
            target: TextTarget::SheetName(CHILD),
            size: Some(limit),
        })
        .expect("the limit itself is a size");
}
