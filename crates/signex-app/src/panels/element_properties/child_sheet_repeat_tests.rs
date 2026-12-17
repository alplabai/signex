//! #2800, DECISIONS 2026-11-20: the sheet symbol's Properties illustration
//! is the stacked symbol when the sheet repeats.

use signex_types::schematic::ChannelRepeat;
use signex_widgets::property_illustration::{Illustration, Primitive};

use super::child_sheet_repeat::sheet_drawing;
use crate::panels::compiled_design::SheetSymbolRepeatView;

fn drawing(designator: &str) -> Illustration {
    let view = SheetSymbolRepeatView {
        designator: designator.into(),
        repeat: ChannelRepeat::parse(designator),
        file: "buck_channel.snxsch".into(),
        size_mm: (40.0, 30.0),
        ..Default::default()
    };
    sheet_drawing(signex_i18n::I18n::en_us_ref(), &view)
}

/// The top-left corners of the drawn sheet outlines.
fn outline_corners(ill: &Illustration) -> Vec<(f32, f32)> {
    ill.visible_parts()
        .filter_map(|part| match &part.primitive {
            Primitive::Rect { rect } => Some((rect.x, rect.y)),
            _ => None,
        })
        .collect()
}

fn labels(ill: &Illustration) -> Vec<String> {
    ill.visible_parts()
        .filter_map(|part| match &part.primitive {
            Primitive::Label(label) => Some(label.text.as_str().to_owned()),
            _ => None,
        })
        .collect()
}

#[test]
fn a_repeated_sheet_draws_a_stack_of_three_outlines_and_a_count_badge() {
    let ill = drawing("Repeat(CH, 1, 4)");
    let corners = outline_corners(&ill);
    assert_eq!(corners.len(), 3, "{corners:?}");
    let (x0, y0) = corners[2];
    for (i, (x, y)) in corners.iter().enumerate() {
        let step = (2 - i) as f32 * 6.0;
        assert_eq!((*x, *y), (x0 + step, y0 + step), "{corners:?}");
    }
    assert!(labels(&ill).iter().any(|l| l == "×4"), "{:?}", labels(&ill));
}

#[test]
fn a_sheet_repeated_twice_draws_one_outline_behind_it() {
    let ill = drawing("Repeat(CH, 1, 2)");
    assert_eq!(outline_corners(&ill).len(), 2);
    assert!(labels(&ill).iter().any(|l| l == "×2"), "{:?}", labels(&ill));
}

#[test]
fn a_single_sheet_draws_one_outline_and_no_badge() {
    let ill = drawing("Power");
    assert_eq!(outline_corners(&ill).len(), 1);
    assert!(
        !labels(&ill).iter().any(|l| l.starts_with('×')),
        "{:?}",
        labels(&ill)
    );
}
