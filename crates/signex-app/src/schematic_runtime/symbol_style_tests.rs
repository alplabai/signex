//! #4394 - a symbol's library text draws, and is measured, in the bold and
//! italic it stores.

use super::*;
use signex_types::schematic::{Graphic, HAlign, LibGraphic, LibSymbol, VAlign};

const TEXT: &str = "VOLTAGE REFERENCE";

/// A placed symbol whose library body is one text of the given style.
fn text_symbol(bold: bool, italic: bool) -> (LibSymbol, Symbol) {
    let mut lib: LibSymbol =
        serde_json::from_value(serde_json::json!({ "id": "L:Text" })).expect("lib symbol");
    lib.graphics.push(LibGraphic {
        unit: 0,
        body_style: 1,
        graphic: Graphic::Text {
            text: TEXT.into(),
            position: Point::new(0.0, 0.0),
            rotation: 0.0,
            font_size: 1.27,
            bold,
            italic,
            font_family: None,
            justify_h: HAlign::Left,
            justify_v: VAlign::Center,
        },
        authored_fill: None,
    });
    let symbol = Symbol {
        lib_id: lib.id.clone(),
        ..Symbol::default()
    };
    (lib, symbol)
}

fn drawn_texts(lib: &LibSymbol, symbol: &Symbol) -> Vec<TextInput> {
    let primitives = lower_placed_symbol(Some(lib), symbol, &SchematicDefaults::BUILT_IN);
    let theme = Color::from_rgb(0.5, 0.5, 0.5);
    let style = SymbolStyle {
        id: 0,
        stroke: theme,
        fill: theme,
        pin: theme,
        missing: theme,
        scale: 1.0,
        family: None,
        defaults: SchematicDefaults::BUILT_IN,
    };
    let (mut wires, mut arcs, mut polygons, mut texts) =
        (Vec::new(), Vec::new(), Vec::new(), Vec::new());
    let mut sink = SymbolSink {
        wires: &mut wires,
        arcs: &mut arcs,
        polygons: &mut polygons,
        texts: &mut texts,
    };
    push_primitives(&primitives, &style, &mut sink);
    texts
}

#[test]
fn a_bold_italic_body_text_is_drawn_bold_and_italic() {
    let (lib, symbol) = text_symbol(true, true);
    let texts = drawn_texts(&lib, &symbol);
    assert_eq!(texts.len(), 1);
    assert!(texts[0].bold, "bold dropped");
    assert!(texts[0].italic, "italic dropped");
}

#[test]
fn a_plain_body_text_stays_plain() {
    let (lib, symbol) = text_symbol(false, false);
    let texts = drawn_texts(&lib, &symbol);
    assert_eq!(texts.len(), 1);
    assert!(!texts[0].bold && !texts[0].italic);
}

/// #4401: a body text with its own family draws in it; one without follows
/// the sheet's.
#[test]
fn a_body_text_family_is_drawn_and_none_follows_the_sheet() {
    crate::fonts::measure::install_hermetic();
    let (mut lib, symbol) = text_symbol(false, false);
    assert_eq!(drawn_texts(&lib, &symbol)[0].family, None);
    if let Graphic::Text { font_family, .. } = &mut lib.graphics[0].graphic {
        *font_family = Some("Roboto".into());
    }
    assert_eq!(
        drawn_texts(&lib, &symbol)[0].family.as_deref(),
        Some("Roboto")
    );
}

/// #4436: a body text in a family the machine lacks draws in the bundled
/// default, so its box is measured in that face, not under the missing name.
#[test]
fn a_body_text_in_a_missing_family_is_measured_in_the_face_it_draws_in() {
    crate::fonts::measure::install_hermetic();
    let in_family = |own: &str| {
        let (mut lib, symbol) = text_symbol(false, false);
        if let Graphic::Text { font_family, .. } = &mut lib.graphics[0].graphic {
            *font_family = Some(own.into());
        }
        let (_, bbox) = symbol_geometry_of(
            Some(&lib),
            &symbol,
            Some("Roboto"),
            &SchematicDefaults::BUILT_IN,
        );
        let drawn = drawn_texts(&lib, &symbol)[0].family.clone();
        ([bbox.min_x, bbox.min_y, bbox.max_x, bbox.max_y], drawn)
    };
    let (missing, drawn_missing) = in_family("Ghost Sans 4436");
    let (bundled, drawn_bundled) = in_family(signex_types::font::BUNDLED_DEFAULT_FAMILY);
    assert_eq!(
        drawn_missing, drawn_bundled,
        "both draw in the bundled default"
    );
    assert_eq!(missing, bundled, "the box of the face it draws in");
}

/// Bold Roboto is wider than regular: the hit box covers the bold glyphs.
#[test]
fn a_bold_body_text_box_is_measured_in_the_bold_cut() {
    crate::fonts::measure::install_hermetic();
    let width = |bold| {
        let (lib, symbol) = text_symbol(bold, false);
        let (_, bbox) = symbol_geometry_of(
            Some(&lib),
            &symbol,
            Some("Roboto"),
            &SchematicDefaults::BUILT_IN,
        );
        bbox.max_x - bbox.min_x
    };
    let (regular, bold) = (width(false), width(true));
    // The bold capitals of TEXT are about 0.15 mm wider at 1.27 mm.
    assert!(
        bold > regular + 0.05,
        "regular {regular} mm, bold {bold} mm"
    );
}
