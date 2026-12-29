//! #4394 - a net label's, a port's and a note's bold and italic export in the
//! bundled cut that draws them, the port's flag is sized to that cut, and a
//! plain text keeps the face it had.

use super::*;
use crate::SheetSnapshot;
use crate::pdf::PdfOptions;
use signex_types::schematic::{
    HAlign, Label, LabelType, Point, SchematicSheet, TextNote, TextStyle, VAlign,
};
use std::path::PathBuf;

const BOLD: TextStyle = TextStyle {
    bold: true,
    italic: false,
};
const ITALIC: TextStyle = TextStyle {
    bold: false,
    italic: true,
};

fn sheet(style: TextStyle) -> SchematicSheet {
    let mut net = Label::new("SDA", Point::new(40.0, 40.0), LabelType::Net);
    net.style = style;
    let mut port = Label::new(
        "VOLTAGE REFERENCE",
        Point::new(80.0, 80.0),
        LabelType::Global,
    );
    port.font_family = Some("Roboto".into());
    port.style = style;
    let note = TextNote {
        uuid: uuid::Uuid::from_u128(7),
        text: "NOTE".into(),
        position: Point::new(60.0, 120.0),
        rotation: 0.0,
        font_size: signex_types::schematic::SCHEMATIC_TEXT_MM,
        font_family: None,
        style,
        justify_h: HAlign::Left,
        justify_v: VAlign::Top,
        locked: false,
        format: Default::default(),
        rich: Default::default(),
        fill: None,
        border_color: None,
        text_color: None,
        author: None,
    };
    SchematicSheet {
        labels: vec![net, port],
        text_notes: vec![note],
        ..Default::default()
    }
}

fn render(style: TextStyle) -> SvgRenderContext {
    render_sheet(sheet(style))
}

fn render_sheet(schematic: SchematicSheet) -> SvgRenderContext {
    let sheet = SheetSnapshot {
        path: PathBuf::from("t.snxsch"),
        schematic,
        sheet_name: "S".to_string(),
        sheet_number: 1,
        sheet_count: 1,
        placement: Default::default(),
    };
    let opts = PdfOptions {
        include_title_block: false,
        ..PdfOptions::default()
    };
    let (w_mm, h_mm) = opts.page_size.dimensions_mm(opts.orientation);
    SvgRenderContext::from_sheet(&sheet, &opts, w_mm, h_mm, 4.0, None)
}

const TEXTS: [&str; 3] = ["SDA", "VOLTAGE REFERENCE", "NOTE"];

/// The bundled face the element drawing `text` names.
fn face_of(style: TextStyle, text: &str) -> &'static str {
    render(style)
        .elements
        .iter()
        .find_map(|e| match e {
            SvgElement::Text {
                text: drawn,
                font_alias,
                ..
            } if drawn == text => Some(*font_alias),
            _ => None,
        })
        .unwrap_or_else(|| panic!("no text {text}"))
}

/// A plain text names a regular cut: Roboto (F1) for the port that names
/// it, a regular bundled cut (F1 or F3) for the others.
#[test]
fn plain_texts_keep_their_regular_face() {
    assert_eq!(face_of(TextStyle::default(), "VOLTAGE REFERENCE"), "F1");
    for text in TEXTS {
        let face = face_of(TextStyle::default(), text);
        assert!(matches!(face, "F1" | "F3"), "{text}: {face}");
    }
}

/// A bold text names the bold cut of its regular face: F2 for Roboto, F4
/// for Iosevka.
#[test]
fn bold_texts_name_a_bold_face() {
    assert_eq!(face_of(BOLD, "VOLTAGE REFERENCE"), "F2");
    for text in TEXTS {
        let want = match face_of(TextStyle::default(), text) {
            "F1" => "F2",
            _ => "F4",
        };
        assert_eq!(face_of(BOLD, text), want, "{text}");
    }
}

/// An italic text names the italic cut (F5), bold italic F6: the bundled
/// italic is Iosevka's for every family.
#[test]
fn italic_texts_name_an_italic_face() {
    let both = TextStyle {
        bold: true,
        italic: true,
    };
    for text in TEXTS {
        assert_eq!(face_of(ITALIC, text), "F5", "{text}");
        assert_eq!(face_of(both, text), "F6", "{text}");
    }
}

/// The box the page prints a port's name in (ERC's layout check) is measured
/// in the cut it prints in: bold Roboto, from the bundled face's own widths,
/// is wider than regular.
#[test]
fn a_bold_ports_name_box_is_measured_in_the_bold_cut() {
    let width = |style: TextStyle| {
        let sheet = sheet(style);
        let b = crate::svg::label_box(&sheet, &sheet.labels[1]);
        b.max_x - b.min_x
    };
    let (regular, bold) = (width(TextStyle::default()), width(BOLD));
    assert!(
        bold > regular + 0.05,
        "regular {regular} mm, bold {bold} mm"
    );
}

/// #4403 review: a filled note's box is measured in the face the page prints
/// its text in, so a bold note's fill is as wide as its bold text and wider
/// than the same note plain. The note is in Roboto: the default Iosevka is
/// monospaced and its bold cut keeps the regular advance, so there bold and
/// plain boxes are the same width. Roboto Bold draws "frill rill lily" about
/// 7% wider than Roboto Regular.
#[test]
fn a_bold_notes_fill_box_is_as_wide_as_its_bold_text() {
    // The box as the page prints it: planned by `plan_notes`, drawn by
    // `push_plain_note_boxes`, read back from the rendered fill path.
    let width = |style: TextStyle| {
        let mut sheet = sheet(style);
        let note = &mut sheet.text_notes[0];
        note.text = "frill rill lily".into();
        note.font_family = Some("Roboto".into());
        note.fill = Some(signex_types::theme::Color::new(255, 255, 150, 255));
        let near = |a: f32, b: f32| (a - b).abs() < 0.01;
        let filled = |fill: &Option<(f32, f32, f32)>| {
            fill.is_some_and(|(r, g, b)| near(r, 1.0) && near(g, 1.0) && near(b, 150.0 / 255.0))
        };
        let boxes: Vec<f32> = (render_sheet(sheet).elements.iter())
            .filter_map(|e| match e {
                SvgElement::Path { commands, style } if filled(&style.fill_rgb) => {
                    match commands.as_slice() {
                        [SvgPathCommand::MoveTo(a), SvgPathCommand::LineTo(b), ..] => {
                            Some(b.x - a.x)
                        }
                        _ => None,
                    }
                }
                _ => None,
            })
            .collect();
        assert_eq!(boxes.len(), 1, "{boxes:?}");
        f64::from(boxes[0])
    };
    let (regular, bold) = (width(TextStyle::default()), width(BOLD));
    assert!(
        bold > regular * 1.02,
        "regular {regular}, bold {bold} (page units)"
    );
}
