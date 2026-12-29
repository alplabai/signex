//! Body text font family (#4401): a symbol body text with a family writes
//! `snxsch/1.17` on a sheet and `snxprj/1.9` in a project table; without one
//! both keep their token and bytes.

use super::tests::empty_sheet;
use super::*;
use crate::project::{ProjectData, SNXPRJ_FORMAT_BODY_TEXT_FAMILY, snxprj_token};
use crate::schematic::{Graphic, LibGraphic, LibSymbol, Point, SchematicSheet};

fn body(font_family: Option<&str>) -> LibSymbol {
    LibSymbol {
        id: "lib:note".into(),
        reference: "U".into(),
        value: String::new(),
        footprint: String::new(),
        datasheet: String::new(),
        description: String::new(),
        keywords: String::new(),
        fp_filters: String::new(),
        in_bom: true,
        on_board: true,
        in_pos_files: true,
        duplicate_pin_numbers_are_jumpers: false,
        graphics: vec![LibGraphic {
            unit: 1,
            body_style: 1,
            graphic: Graphic::Text {
                text: "VREF".into(),
                position: Point::new(0.0, 0.0),
                rotation: 0.0,
                font_size: 1.27,
                bold: false,
                italic: false,
                font_family: font_family.map(str::to_owned),
                justify_h: Default::default(),
                justify_v: Default::default(),
            },
            authored_fill: None,
        }],
        pins: Vec::new(),
        show_pin_numbers: true,
        show_pin_names: true,
        pin_name_offset: 0.508,
    }
}

fn sheet(font_family: Option<&str>) -> SchematicSheet {
    let mut sheet = empty_sheet();
    sheet
        .lib_symbols
        .insert("lib:note".into(), body(font_family));
    sheet
}

fn save(sheet: &SchematicSheet) -> String {
    SnxSchematic::new(sheet.clone()).write_string().unwrap()
}

#[test]
fn a_body_text_family_writes_1_17_and_round_trips_byte_for_byte() {
    let text = save(&sheet(Some("Roboto")));
    assert!(text.contains("format = \"snxsch/1.17\""), "{text}");
    assert!(text.contains("font_family"), "{text}");
    let back = SnxSchematic::parse(&text).unwrap().sheet;
    assert_eq!(back.lib_symbols["lib:note"], body(Some("Roboto")));
    assert_eq!(save(&back), text);
}

#[test]
fn a_sheet_without_a_family_keeps_its_token_and_writes_no_key() {
    let text = save(&sheet(None));
    assert!(!text.contains("snxsch/1.17"), "{text}");
    assert!(!text.contains("font_family"), "{text}");
    assert_eq!(snxsch_token(&sheet(None)), snxsch_token(&empty_sheet()));
}

#[test]
fn the_project_token_follows_the_table_bodies() {
    let mut data: ProjectData = serde_json::from_value(serde_json::json!({
        "name": "P", "dir": "", "schematic_root": null, "pcb_file": null
    }))
    .unwrap();
    let before = snxprj_token(&data);
    data.lib_symbols.adopt(body(None)).unwrap();
    assert_ne!(snxprj_token(&data), SNXPRJ_FORMAT_BODY_TEXT_FAMILY);
    data.lib_symbols.adopt(body(Some("Roboto"))).unwrap();
    assert_eq!(snxprj_token(&data), SNXPRJ_FORMAT_BODY_TEXT_FAMILY);
    data.lib_symbols = Default::default();
    assert_eq!(snxprj_token(&data), before);
}
