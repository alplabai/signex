//! #3665: the layout ERC reads, measured on small sheets.

use std::collections::HashMap;
use std::path::PathBuf;

use signex_erc::{LayoutText, SheetLayout};
use signex_types::schematic::{
    Aabb, FillType, Graphic, HAlign, Label, LabelType, LibGraphic, LibSymbol, Point,
    SchematicSheet, SheetFrameSettings, Symbol, TextProp, VAlign, body_bounds,
};
use uuid::Uuid;

use super::{sheet_layout, sheet_layouts};
use crate::context::{BuiltinTemplates, FrameTemplates};
use crate::template::{FrameSet, Template, TemplateId};

/// `sheet`'s layout on the template it draws with, a built-in or the
/// standard one.
fn drawn(sheet: &SchematicSheet) -> SheetLayout {
    let template = BuiltinTemplates.for_sheet(sheet);
    sheet_layout(sheet, Some(&*template))
}

fn assert_box(got: &Aabb, want: &Aabb, what: &str) {
    let close = |a: f64, b: f64| (a - b).abs() < 1e-4;
    assert!(
        close(got.min_x, want.min_x)
            && close(got.min_y, want.min_y)
            && close(got.max_x, want.max_x)
            && close(got.max_y, want.max_y),
        "{what}: {got:?} is not {want:?}"
    );
}

/// An A4 landscape sheet naming `template`.
fn a4(template: Option<&str>) -> SchematicSheet {
    SchematicSheet {
        paper_size: "A4".into(),
        page_template: template.map(str::to_string),
        ..SchematicSheet::default()
    }
}

/// Width of `chars` glyphs of the bundled default face (Iosevka, monospace,
/// half an em each) at cap height `size_mm`.
fn iosevka_width(chars: usize, size_mm: f64) -> f64 {
    let mm_per_em = f64::from(signex_types::font::mm_per_em(Some("Iosevka")));
    chars as f64 * 0.5 * size_mm / mm_per_em
}

/// The line box a text of cap height `size_mm` is drawn in, in Iosevka.
fn iosevka_line(size_mm: f64) -> f64 {
    signex_types::font::line_box_mm(size_mm, Some("Iosevka"))
}

/// A part whose library body is the rectangle x -5..5, y -2..4 (Y up),
/// placed at (100, 80).
fn boxed_part() -> (LibSymbol, Symbol) {
    let mut lib: LibSymbol =
        serde_json::from_value(serde_json::json!({ "id": "T:Box" })).expect("lib symbol");
    lib.graphics.push(LibGraphic {
        unit: 0,
        body_style: 1,
        graphic: Graphic::Rectangle {
            start: Point::new(-5.0, -2.0),
            end: Point::new(5.0, 4.0),
            width: 0.25,
            fill: FillType::None,
        },
        authored_fill: None,
    });
    let sym = Symbol {
        uuid: Uuid::from_u128(0x3665_0001),
        lib_id: "T:Box".into(),
        reference: "R1".into(),
        value: "10k".into(),
        position: Point::new(100.0, 80.0),
        ..Symbol::default()
    };
    (lib, sym)
}

fn field(at: Point, hidden: bool) -> TextProp {
    TextProp {
        position: at,
        rotation: 0.0,
        font_size: 1.27,
        font_family: None,
        style: Default::default(),
        justify_h: HAlign::Left,
        justify_v: VAlign::Bottom,
        hidden,
    }
}

#[test]
fn a_symbol_body_is_its_library_body_where_it_is_placed() {
    let (lib, sym) = boxed_part();
    let orphan = Symbol {
        uuid: Uuid::from_u128(0x3665_0002),
        lib_id: "T:Nowhere".into(),
        ..Symbol::default()
    };
    let mut sheet = a4(None);
    sheet.lib_symbols.insert(lib.id.clone(), lib.clone());
    sheet.symbols = vec![sym.clone(), orphan.clone()];

    let layout = drawn(&sheet);

    let body = layout
        .symbol_bodies
        .get(&sym.uuid)
        .expect("the part's body");
    // Y flips onto the sheet: library y -2..4 is sheet y 76..82.
    assert_box(body, &Aabb::new(95.0, 76.0, 105.0, 82.0), "body");
    assert_eq!(Some(*body), body_bounds(&lib, &sym));
    assert!(
        !layout.symbol_bodies.contains_key(&orphan.uuid),
        "a part with no library body has no body box"
    );
}

#[test]
fn a_label_box_takes_its_size_and_its_rotation() {
    let flat = Label::with_id(
        Uuid::from_u128(0x3665_0010),
        "VCC",
        Point::new(100.0, 50.0),
        LabelType::Net,
    );
    let upright = Label {
        font_size: 2.54,
        rotation: 90.0,
        ..Label::with_id(
            Uuid::from_u128(0x3665_0011),
            "VCC",
            Point::new(150.0, 50.0),
            LabelType::Net,
        )
    };
    let mut sheet = a4(None);
    sheet.labels = vec![flat.clone(), upright.clone()];

    let layout = drawn(&sheet);

    // A net label's text starts at its anchor, its line box ending 0.15 mm
    // above it.
    let flat_box = layout.text_boxes[&(flat.uuid, LayoutText::Label)];
    let (w, h) = (iosevka_width(3, 1.27), iosevka_line(1.27));
    assert_box(
        &flat_box,
        &Aabb::new(100.0, 49.85 - h, 100.0 + w, 49.85),
        "flat label",
    );
    // Twice the size, turned to read bottom to top: twice as long, running
    // up the sheet from 0.15 mm left of the anchor.
    let up_box = layout.text_boxes[&(upright.uuid, LayoutText::Label)];
    let (w2, h2) = (iosevka_width(3, 2.54), iosevka_line(2.54));
    assert!((w2 - 2.0 * w).abs() < 1e-9);
    assert_box(
        &up_box,
        &Aabb::new(149.85 - h2, 50.0 - w2, 149.85, 50.0),
        "upright label",
    );
}

#[test]
fn a_parts_visible_fields_have_text_boxes() {
    let (lib, mut sym) = boxed_part();
    sym.ref_text = Some(field(Point::new(100.0, 70.0), false));
    sym.val_text = Some(field(Point::new(100.0, 90.0), true));
    let mut sheet = a4(None);
    sheet.lib_symbols.insert(lib.id.clone(), lib);
    sheet.symbols = vec![sym.clone()];

    let layout = drawn(&sheet);

    let reference = layout.text_boxes[&(sym.uuid, LayoutText::Reference)];
    let (w, h) = (iosevka_width(2, 1.27), iosevka_line(1.27));
    assert_box(
        &reference,
        &Aabb::new(100.0, 70.0 - h, 100.0 + w, 70.0),
        "reference",
    );
    assert!(
        !layout
            .text_boxes
            .contains_key(&(sym.uuid, LayoutText::Value)),
        "a hidden value draws no text"
    );
}

/// A reference reading one of its part's fields is measured as the page
/// draws it, `R@{Suffix}` as `R_LONG`, not as the stored text.
#[test]
fn a_reference_with_a_part_variable_is_measured_as_drawn() {
    let (lib, mut sym) = boxed_part();
    sym.reference = "R@{Suffix}".into();
    sym.fields.insert("Suffix".into(), "_LONG".into());
    sym.ref_text = Some(field(Point::new(100.0, 70.0), false));
    let mut sheet = a4(None);
    sheet.lib_symbols.insert(lib.id.clone(), lib);
    sheet.symbols = vec![sym.clone()];

    let layout = drawn(&sheet);

    let reference = layout.text_boxes[&(sym.uuid, LayoutText::Reference)];
    let (w, h) = (iosevka_width("R_LONG".len(), 1.27), iosevka_line(1.27));
    assert_box(
        &reference,
        &Aabb::new(100.0, 70.0 - h, 100.0 + w, 70.0),
        "reference",
    );
}

#[test]
fn a_built_in_template_gives_the_border_and_title_block_it_draws() {
    let layout = drawn(&a4(Some("iso_a4_landscape")));

    // A 10 mm margin, and the 110 x 28 mm standard block in the drawing
    // area's bottom-right corner.
    assert_eq!(
        layout.inner_border,
        Some(Aabb::new(10.0, 10.0, 287.0, 200.0))
    );
    assert_eq!(
        layout.title_block,
        Some(Aabb::new(177.0, 172.0, 287.0, 200.0))
    );
}

/// A sheet that names no template draws the standard frame, so it is checked
/// against the standard frame's border and title block (#3665).
#[test]
fn a_sheet_that_names_no_template_gets_the_standard_frame_it_draws() {
    let layout = drawn(&a4(None));

    assert_eq!(
        layout.inner_border,
        Some(Aabb::new(10.0, 10.0, 287.0, 200.0))
    );
    assert_eq!(
        layout.title_block,
        Some(Aabb::new(177.0, 172.0, 287.0, 200.0))
    );
}

/// No template to read the frame on (one a headless run cannot read): no
/// border or title block, and the bodies and text boxes all the same.
#[test]
fn without_a_frame_template_only_the_frame_is_left_out() {
    let (lib, mut sym) = boxed_part();
    sym.ref_text = Some(field(Point::new(100.0, 70.0), false));
    let mut sheet = a4(Some("a_library_frame"));
    sheet.lib_symbols.insert(lib.id.clone(), lib);
    sheet.symbols = vec![sym.clone()];

    let layout = sheet_layout(&sheet, None);

    assert_eq!(layout.inner_border, None);
    assert_eq!(layout.title_block, None);
    assert!(layout.symbol_bodies.contains_key(&sym.uuid));
    let reference = (sym.uuid, LayoutText::Reference);
    assert!(layout.text_boxes.contains_key(&reference));
}

#[test]
fn the_sheets_frame_settings_turn_the_border_and_title_block_off() {
    let mut no_border = a4(None);
    no_border.frame = SheetFrameSettings {
        show_border: false,
        ..SheetFrameSettings::default()
    };
    let mut no_block = a4(Some("iso_a4_landscape"));
    no_block.frame = SheetFrameSettings {
        show_title_block: false,
        ..SheetFrameSettings::default()
    };

    let without_border = drawn(&no_border);
    let without_block = drawn(&no_block);

    assert_eq!(without_border.inner_border, None);
    assert!(without_border.title_block.is_some());
    assert!(without_block.inner_border.is_some());
    assert_eq!(without_block.title_block, None);
}

#[test]
fn a_user_template_sets_the_margin_for_every_sheet_by_path() {
    let mut wide = Template::standard();
    wide.id = TemplateId::from("acme_wide");
    wide.frame.border_margin_mm = 40.0;
    let mut frames = FrameSet::default();
    frames.add(wide).expect("a new id");
    let sheets = HashMap::from([
        (PathBuf::from("/p/a.snxsch"), a4(Some("acme_wide"))),
        (PathBuf::from("/p/b.snxsch"), a4(None)),
    ]);

    let known = |sheet: &SchematicSheet| frames.known_for_sheet(sheet);
    let layouts = sheet_layouts(&sheets, &known);

    assert_eq!(layouts.len(), 2);
    assert_eq!(
        layouts[&PathBuf::from("/p/a.snxsch")].inner_border,
        Some(Aabb::new(40.0, 40.0, 257.0, 170.0))
    );
    assert_eq!(
        layouts[&PathBuf::from("/p/b.snxsch")].inner_border,
        Some(Aabb::new(10.0, 10.0, 287.0, 200.0)),
        "no template: the standard frame"
    );
}
