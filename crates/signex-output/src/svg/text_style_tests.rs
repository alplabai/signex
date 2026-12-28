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
    };
    SchematicSheet {
        labels: vec![net, port],
        text_notes: vec![note],
        ..Default::default()
    }
}

fn render(style: TextStyle) -> SvgRenderContext {
    let sheet = SheetSnapshot {
        path: PathBuf::from("t.snxsch"),
        schematic: sheet(style),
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

fn line_of(svg: &str, text: &str) -> String {
    let needle = format!(">{text}</text>");
    svg.lines()
        .find(|l| l.contains(&needle))
        .unwrap_or_else(|| panic!("no text {text}"))
        .to_string()
}

#[test]
fn bold_texts_name_a_bold_face() {
    let svg = render(BOLD).svg_document();
    for text in ["SDA", "VOLTAGE REFERENCE", "NOTE"] {
        let line = line_of(&svg, text);
        assert!(line.contains("font-weight=\"bold\""), "{text}: {line}");
        assert!(!line.contains("font-style"), "{text}: {line}");
    }
}

#[test]
fn italic_texts_name_an_italic_face() {
    let svg = render(ITALIC).svg_document();
    for text in ["SDA", "VOLTAGE REFERENCE", "NOTE"] {
        let line = line_of(&svg, text);
        assert!(line.contains("font-style=\"italic\""), "{text}: {line}");
    }
}

#[test]
fn plain_texts_keep_their_regular_face() {
    let svg = render(TextStyle::default()).svg_document();
    for text in ["SDA", "VOLTAGE REFERENCE", "NOTE"] {
        let line = line_of(&svg, text);
        assert!(
            !line.contains("font-weight") && !line.contains("font-style"),
            "{text}: {line}"
        );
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
