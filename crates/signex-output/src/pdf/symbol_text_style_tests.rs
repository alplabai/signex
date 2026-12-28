//! #4394 - a symbol's library text exports in the bold and italic cuts it
//! stores.

use signex_types::schematic::{
    Graphic, HAlign, LibGraphic, LibSymbol, Point, SchematicSheet, Symbol, VAlign,
};

use super::tests::{empty_sheet, sample_ctx};
use super::*;

/// A sheet with one placed symbol whose library body is one text.
pub(crate) fn sheet_with_body_text(bold: bool, italic: bool) -> SchematicSheet {
    let mut lib: LibSymbol =
        serde_json::from_value(serde_json::json!({ "id": "L:Text" })).expect("lib symbol");
    lib.graphics.push(LibGraphic {
        unit: 0,
        body_style: 1,
        graphic: Graphic::Text {
            text: "VREF".into(),
            position: Point::new(0.0, 0.0),
            rotation: 0.0,
            font_size: 1.27,
            bold,
            italic,
            justify_h: HAlign::Left,
            justify_v: VAlign::Center,
        },
        authored_fill: None,
    });
    let mut sheet = empty_sheet();
    sheet.symbols.push(Symbol {
        uuid: uuid::Uuid::from_u128(1),
        lib_id: lib.id.clone(),
        position: Point::new(50.0, 50.0),
        ..Symbol::default()
    });
    sheet.lib_symbols.insert(lib.id.clone(), lib);
    sheet
}

fn export(sheet: SchematicSheet) -> String {
    let mut ctx = sample_ctx(1);
    ctx.sheets[0].schematic = sheet;
    let opts = PdfOptions {
        include_title_block: false,
        ..Default::default()
    };
    let bytes = PdfExporter.export(&ctx, &opts).expect("export").bytes;
    bytes.iter().map(|&b| b as char).collect()
}

#[test]
fn bold_body_text_embeds_and_uses_the_bold_face() {
    let pdf = export(sheet_with_body_text(true, false));
    assert!(pdf.contains("+Roboto-Bold"), "no bold face embedded");
    let plain = export(sheet_with_body_text(false, false));
    assert!(
        !plain.contains("+Roboto-Bold"),
        "plain text took the bold face"
    );
}

#[test]
fn italic_body_text_embeds_an_italic_face() {
    assert!(export(sheet_with_body_text(false, true)).contains("+Iosevka-Italic"));
    assert!(export(sheet_with_body_text(true, true)).contains("+Iosevka-BoldItalic"));
}
