//! #4410: a schematic export draws a text from the project's own font file
//! first, then the bundled faces, then the bundled default as before.

use std::sync::Arc;

use signex_types::image_asset::content_hash;
use signex_types::project::project_font_asset_path;
use signex_types::schematic::{HAlign, Point, SchematicSheet, TextNote, VAlign};

use super::*;
use crate::pdf::{PdfExporter, PdfOptions, PdfOutput};
use crate::svg::{SvgElement, SvgRenderContext};
use crate::{Exporter, SheetSnapshot};

/// A TrueType family no bundled face has, with embedding allowed.
const DEJAVU: &[u8] = include_bytes!("../../signex-notebook/fonts/DejaVuSansMono.ttf");
const FAMILY: &str = "DejaVu Sans Mono";

/// The faces of `bytes`, stored under their hash name, as the project
/// accepted the file for `listed`.
fn accepted_for(bytes: &[u8], listed: &str) -> ProjectFaces {
    let path = project_font_asset_path(&content_hash(bytes), "ttf");
    let faces = pcb_geom::project_faces(&path, Arc::new(bytes.to_vec()));
    assert!(!faces.is_empty(), "the file gives a face");
    ProjectFaces::new(vec![(faces, vec![pcb_geom::listed_family(listed)])])
}

fn accepted(bytes: &[u8]) -> ProjectFaces {
    accepted_for(bytes, FAMILY)
}

/// `bytes` with its `OS/2.fsType` set to Restricted License embedding.
fn restricted(bytes: &[u8]) -> Vec<u8> {
    let tables = usize::from(u16::from_be_bytes([bytes[4], bytes[5]]));
    let record = (0..tables)
        .map(|i| 12 + 16 * i)
        .find(|&at| &bytes[at..at + 4] == b"OS/2")
        .expect("an OS/2 table");
    let offset = u32::from_be_bytes(bytes[record + 8..record + 12].try_into().unwrap());
    let fs_type = offset as usize + 8;
    let mut out = bytes.to_vec();
    out[fs_type..fs_type + 2].copy_from_slice(&2u16.to_be_bytes());
    out
}

fn note(text: &str, family: &str, y: f64) -> TextNote {
    TextNote {
        uuid: uuid::Uuid::from_u128(y as u128),
        text: text.to_string(),
        position: Point::new(30.0, y),
        rotation: 0.0,
        font_size: 1.27,
        justify_h: HAlign::Left,
        justify_v: VAlign::Bottom,
        font_family: Some(family.to_string()),
        style: Default::default(),
        locked: false,
        format: Default::default(),
        rich: Default::default(),
        fill: None,
        border_color: None,
        text_color: None,
        author: None,
    }
}

fn sheet(notes: Vec<TextNote>) -> SchematicSheet {
    SchematicSheet {
        paper_size: "A4".to_string(),
        text_notes: notes,
        ..Default::default()
    }
}

fn options(faces: &ProjectFaces) -> PdfOptions {
    PdfOptions {
        include_title_block: false,
        project_faces: faces.clone(),
        ..PdfOptions::default()
    }
}

fn page(schematic: &SchematicSheet, faces: &ProjectFaces, px_per_mm: f64) -> SvgRenderContext {
    let snapshot = SheetSnapshot {
        path: "t.snxsch".into(),
        schematic: schematic.clone(),
        sheet_name: "S".to_string(),
        sheet_number: 1,
        sheet_count: 1,
        placement: Default::default(),
    };
    let opts = options(faces);
    let (w_mm, h_mm) = opts.page_size.dimensions_mm(opts.orientation);
    SvgRenderContext::from_sheet(&snapshot, &opts, w_mm, h_mm, px_per_mm, None)
}

/// The alias each text of the SVG element list is drawn in, with its text.
fn text_aliases(schematic: &SchematicSheet, faces: &ProjectFaces) -> Vec<(&'static str, String)> {
    (page(schematic, faces, 72.0 / 25.4).elements.into_iter())
        .filter_map(|element| match element {
            SvgElement::Text {
                font_alias, text, ..
            } => Some((font_alias, text)),
            _ => None,
        })
        .collect()
}

fn pdf(schematic: &SchematicSheet, faces: &ProjectFaces) -> PdfOutput {
    let mut ctx = crate::pdf::tests::sample_ctx(1);
    ctx.sheets[0].schematic = schematic.clone();
    PdfExporter.export(&ctx, &options(faces)).expect("export")
}

fn latin1(bytes: &[u8]) -> String {
    bytes.iter().map(|&b| b as char).collect()
}

#[test]
fn a_note_in_the_project_family_is_drawn_from_its_file() {
    let faces = accepted(DEJAVU);
    let page = sheet(vec![note("HEH", FAMILY, 30.0)]);

    assert_eq!(text_aliases(&page, &faces), [("P1", "HEH".to_string())]);
    let out = pdf(&page, &faces);
    let text = latin1(&out.bytes);
    assert!(
        text.lines()
            .any(|l| l.starts_with("/P1 ") && l.ends_with(" Tf")),
        "the content stream selects the project face"
    );
    assert!(
        text.contains("+DejaVuSansMono"),
        "the PDF embeds the project face under its own name"
    );
    assert!(out.undrawn_fonts.is_empty());
}

#[test]
fn with_no_project_font_the_export_is_as_before() {
    let page = sheet(vec![note("HEH", FAMILY, 30.0)]);
    let none = ProjectFaces::default();

    assert_eq!(text_aliases(&page, &none), [("F3", "HEH".to_string())]);
    // A project file no text is drawn in changes no byte of the PDF.
    let roboto_page = sheet(vec![note("HEH", "Roboto", 30.0)]);
    assert_eq!(
        pdf(&roboto_page, &accepted(DEJAVU)).bytes,
        pdf(&roboto_page, &none).bytes
    );
}

#[test]
fn a_file_the_project_lists_for_another_family_is_not_drawn() {
    let faces = accepted_for(DEJAVU, "Some Other Family");
    let page = sheet(vec![note("HEH", FAMILY, 30.0)]);

    assert_eq!(text_aliases(&page, &faces), [("F3", "HEH".to_string())]);
}

#[test]
fn a_restricted_face_falls_back_and_is_said_once() {
    let faces = accepted(&restricted(DEJAVU));
    assert!(faces.is_empty(), "no face is drawn");
    assert_eq!(faces.undrawn(FAMILY), Some(UndrawnFont::NotEmbeddable));
    let page = sheet(vec![note("ONE", FAMILY, 30.0), note("TWO", FAMILY, 40.0)]);

    let aliases: Vec<&str> = (text_aliases(&page, &faces).into_iter())
        .map(|(alias, _)| alias)
        .collect();
    assert_eq!(aliases, ["F3", "F3"]);
    let out = pdf(&page, &faces);
    assert_eq!(
        out.undrawn_fonts,
        [(pcb_geom::listed_family(FAMILY), UndrawnFont::NotEmbeddable)],
        "one report for the family, not one per text"
    );
    assert!(!latin1(&out.bytes).contains("DejaVuSansMono"));
}

#[test]
fn the_preview_raster_draws_the_project_face() {
    let page_sheet = sheet(vec![note("HEH", FAMILY, 30.0)]);
    let raster = |faces: &ProjectFaces| {
        let page = page(&page_sheet, faces, 8.0);
        let (w, h) = (page.width.ceil() as u32, page.height.ceil() as u32);
        page.rasterize_rgba(w, h).expect("rasterized")
    };

    assert_ne!(
        raster(&accepted(DEJAVU)),
        raster(&ProjectFaces::default()),
        "the note's glyphs come from the project file"
    );
}
