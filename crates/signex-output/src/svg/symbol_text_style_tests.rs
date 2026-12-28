//! #4394 - a symbol's library text exports in the bold and italic cuts it
//! stores, and the SVG names them.

use super::*;
use crate::SheetSnapshot;
use crate::pdf::PdfOptions;
use crate::pdf::symbol_text_style_tests::sheet_with_body_text;
use std::path::PathBuf;

fn render(bold: bool, italic: bool) -> SvgRenderContext {
    let sheet = SheetSnapshot {
        path: PathBuf::from("t.snxsch"),
        schematic: sheet_with_body_text(bold, italic),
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

fn body_text_line(bold: bool, italic: bool) -> String {
    render(bold, italic)
        .svg_document()
        .lines()
        .find(|l| l.contains(">VREF</text>"))
        .expect("the body text")
        .to_string()
}

#[test]
fn bold_body_text_names_a_bold_face() {
    let line = body_text_line(true, false);
    assert!(line.contains("font-weight=\"bold\""), "{line}");
    assert!(!line.contains("font-style"), "{line}");
}

#[test]
fn italic_body_text_names_an_italic_face() {
    let line = body_text_line(false, true);
    assert!(line.contains("font-style=\"italic\""), "{line}");
    let both = body_text_line(true, true);
    assert!(both.contains("font-weight=\"bold\"") && both.contains("font-style=\"italic\""));
}

#[test]
fn plain_body_text_keeps_its_regular_face() {
    let line = body_text_line(false, false);
    assert!(
        !line.contains("font-weight") && !line.contains("font-style"),
        "{line}"
    );
}

#[test]
fn bold_cuts_are_picked_per_family_and_italic_falls_to_iosevka() {
    use signex_types::font::FaceStyle;
    let bold = FaceStyle {
        bold: true,
        italic: false,
    };
    let italic = FaceStyle {
        bold: false,
        italic: true,
    };
    assert_eq!(styled_alias("F1", FaceStyle::REGULAR), "F1");
    assert_eq!(styled_alias("F1", bold), "F2");
    assert_eq!(styled_alias("F3", bold), "F4");
    assert_eq!(styled_alias("F1", italic), "F5");
    assert_eq!(
        styled_alias(
            "F3",
            FaceStyle {
                bold: true,
                italic: true
            }
        ),
        "F6"
    );
}

/// The raster draws the bold cut: the same text inks more pixels.
#[test]
fn bold_body_text_rasterizes_heavier() {
    let ink = |bold| {
        let ctx = render(bold, false);
        let (w, h) = (ctx.width as u32, ctx.height as u32);
        let rgba = ctx.rasterize_rgba(w, h).expect("raster");
        rgba.chunks(4).filter(|px| px[0] < 128).count()
    };
    let (regular, bold) = (ink(false), ink(true));
    assert!(bold > regular, "regular {regular} px, bold {bold} px");
}
