//! #4410: a schematic export draws a text from the project's own font file
//! first, then the bundled faces, then the bundled default as before.

use std::sync::Arc;

use signex_types::image_asset::content_hash;
use signex_types::project::project_font_asset_path;
use signex_types::schematic::{HAlign, Point, SchematicSheet, TextNote, VAlign};

use super::*;
use crate::pdf::{PdfExporter, PdfOptions, PdfOutput};
use crate::svg::{SvgElement, SvgRenderContext};
use crate::test_font::{SIMPLE, cmap_table, composite, font, name_table, respanned, span};
use crate::{Exporter, SheetSnapshot};

/// A TrueType family no bundled face has, with embedding allowed.
const DEJAVU: &[u8] = include_bytes!("../../signex-notebook/fonts/DejaVuSansMono.ttf");
const FAMILY: &str = "DejaVu Sans Mono";

/// A bundled face's file, as a project could list it too.
const ROBOTO: &[u8] = include_bytes!("../../signex-app/assets/fonts/Roboto-Regular.ttf");

type Files = Vec<(Vec<ProjectFace>, Vec<String>)>;

/// The faces of `bytes`, stored under their hash name, the file accepted
/// for `listed`.
fn files_for(bytes: &[u8], listed: &str) -> Files {
    let path = project_font_asset_path(&content_hash(bytes), "ttf");
    let faces = pcb_geom::project_faces(&path, Arc::new(bytes.to_vec()));
    assert!(!faces.is_empty(), "the file gives a face");
    vec![(faces, vec![pcb_geom::listed_family(listed)])]
}

/// Every face of `files` checked, as the font read does when it lands.
fn checks_of(files: &Files) -> FaceChecks {
    (files.iter())
        .flat_map(|(faces, _)| faces.iter())
        .map(|face| (face.face.id().clone(), check_export_face(&face.face)))
        .collect()
}

/// [`ProjectFaces::new`] of `files`, checked, every family used.
fn faces_of(files: Files) -> ProjectFaces {
    let checks = checks_of(&files);
    ProjectFaces::new(files, &checks, |_| true)
}

/// [`ProjectFaces::within`] `max_bytes` of `files`, checked, the families
/// `used` names used.
fn faces_within(files: Files, used: impl Fn(&str) -> bool, max_bytes: usize) -> ProjectFaces {
    let checks = checks_of(&files);
    ProjectFaces::within(files, &checks, used, max_bytes)
}

/// The faces of `bytes`, stored under their hash name, as the project
/// accepted the file for `listed`.
fn accepted_for(bytes: &[u8], listed: &str) -> ProjectFaces {
    faces_of(files_for(bytes, listed))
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

/// A `name` table registering `family`. It carries a PostScript name too:
/// the font system registers no face without one, so neither do project
/// faces (#4473).
fn family_names(family: &str) -> (ttf_parser::Tag, Vec<u8>) {
    let postscript: String = family.chars().filter(|c| !c.is_whitespace()).collect();
    name_table(&[
        (ttf_parser::name_id::FAMILY, family),
        (PS, postscript.as_str()),
    ])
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

/// `bytes` with an `OS/2` table of version 2, the first whose `fsType`
/// bits 8 and 9 the reader takes, and `fs_type`. DejaVu's table is of
/// version 1, 86 bytes; the record is stretched over the 96 bytes version
/// 2 has.
fn with_fs_type(bytes: &[u8], fs_type: u16) -> Vec<u8> {
    let (offset, _) = span(bytes, b"OS/2");
    let mut out = respanned(bytes, b"OS/2", offset, 96);
    let at = offset as usize;
    out[at..at + 2].copy_from_slice(&2u16.to_be_bytes());
    out[at + 8..at + 10].copy_from_slice(&fs_type.to_be_bytes());
    out
}

/// `faces` draw no face, say `why` for the family, and an export of a page
/// in it succeeds in the bundled face with one report.
fn falls_back(faces: &ProjectFaces, why: UndrawnFont) {
    assert!(faces.is_empty(), "no face is drawn");
    assert_eq!(faces.undrawn(FAMILY), Some(why));
    let page = sheet(vec![note("ONE", FAMILY, 30.0), note("TWO", FAMILY, 40.0)]);
    let aliases: Vec<&str> = (text_aliases(&page, faces).into_iter())
        .map(|(alias, _)| alias)
        .collect();
    assert_eq!(aliases, ["F3", "F3"]);
    let out = pdf(&page, faces);
    assert_eq!(
        out.undrawn_fonts,
        [(pcb_geom::listed_family(FAMILY), why)],
        "one report for the family"
    );
    assert!(!latin1(&out.bytes).contains("DejaVuSansMono"));
}

#[test]
fn a_face_that_forbids_subsetting_falls_back() {
    let control = accepted(&with_fs_type(DEJAVU, 0));
    assert!(!control.is_empty(), "control: version 2, installable");
    falls_back(
        &accepted(&with_fs_type(DEJAVU, 0x0100)),
        UndrawnFont::NoSubsetting,
    );
}

#[test]
fn a_face_that_allows_only_bitmaps_falls_back() {
    falls_back(
        &accepted(&with_fs_type(DEJAVU, 0x0200)),
        UndrawnFont::BitmapOnly,
    );
}

/// The reader takes a `loca` shorter than the glyph count, so the face
/// parses; its subset does not build, and the export falls back rather
/// than fail.
#[test]
fn a_face_with_a_truncated_loca_falls_back() {
    let (offset, length) = span(DEJAVU, b"loca");
    let truncated = respanned(DEJAVU, b"loca", offset, length / 2);
    assert!(Face::parse(&truncated, 0).is_ok(), "the face still parses");
    falls_back(&accepted(&truncated), UndrawnFont::Damaged);
}

/// A table record spanning the whole file makes the copied tables larger
/// than the file: refused, not embedded.
#[test]
fn a_face_whose_tables_overlap_past_its_size_falls_back() {
    let whole = u32::try_from(DEJAVU.len()).expect("a length");
    let spanning = respanned(DEJAVU, b"prep", 0, whole);
    falls_back(&accepted(&spanning), UndrawnFont::Damaged);
}

#[test]
fn faces_past_the_export_font_data_ceiling_fall_back() {
    let size = |files: &Files| whole_subset_bytes(&files[0].0[0].face).expect("a sound face");
    let all = |_: &str| true;
    let dejavu = files_for(DEJAVU, FAMILY);
    let one = size(&dejavu);
    assert!(
        !faces_within(dejavu.clone(), all, one).is_empty(),
        "it fits"
    );
    falls_back(
        &faces_within(dejavu.clone(), all, one - 1),
        UndrawnFont::TooMuchFontData,
    );

    // Of two used faces, the one that no longer fits falls back and is said.
    let roboto = files_for(ROBOTO, "Roboto");
    let both: Files = dejavu.iter().chain(&roboto).cloned().collect();
    let faces = faces_within(both.clone(), all, one.max(size(&roboto)));
    let undrawn = [FAMILY, "Roboto"].map(|family| faces.undrawn(family));
    assert_eq!(faces.drawn().count(), 1, "{undrawn:?}");
    assert!(
        undrawn.contains(&Some(UndrawnFont::TooMuchFontData)) && undrawn.contains(&None),
        "{undrawn:?}"
    );
    let roomy = faces_within(both, all, one + size(&roboto));
    assert_eq!(roomy.drawn().count(), 2, "both fit");
}

/// A face no exported text is in takes the room only after the used ones,
/// whatever their order by file: an unused Roboto never pushes out the
/// DejaVu the page is in.
#[test]
fn an_unused_face_does_not_use_up_the_font_data_budget() {
    let size = |files: &Files| whole_subset_bytes(&files[0].0[0].face).expect("a sound face");
    let dejavu = files_for(DEJAVU, FAMILY);
    let roboto = files_for(ROBOTO, "Roboto");
    let budget = size(&dejavu);
    let used = |family: &str| family == pcb_geom::listed_family(FAMILY);
    for files in [
        dejavu.iter().chain(&roboto).cloned().collect::<Files>(),
        roboto.iter().chain(&dejavu).cloned().collect::<Files>(),
    ] {
        let faces = faces_within(files, used, budget);
        assert_eq!(faces.undrawn(FAMILY), None, "the used face is drawn");
        assert_eq!(faces.alias_of(FAMILY, FaceStyle::default()), Some("P1"));
        assert_eq!(faces.undrawn("Roboto"), Some(UndrawnFont::TooMuchFontData));
    }
}

/// `ProjectFaces::new` trusts the stored check and subsets nothing: a
/// damaged face whose check (made up here) passed is drawn, and a face
/// with no check yet is neither drawn nor said.
#[test]
fn project_faces_take_the_stored_check_and_subset_nothing() {
    let (offset, length) = span(DEJAVU, b"loca");
    let damaged = respanned(DEJAVU, b"loca", offset, length / 2);
    let files = files_for(&damaged, FAMILY);
    assert_eq!(
        check_export_face(&files[0].0[0].face),
        Err(UndrawnFont::Damaged),
        "control: its own check fails"
    );
    let passed: FaceChecks = (files[0].0.iter())
        .map(|face| (face.face.id().clone(), Ok(1)))
        .collect();
    let trusted = ProjectFaces::new(files.clone(), &passed, |_| true);
    assert!(!trusted.is_empty(), "drawn as the stored check says");

    let unread = ProjectFaces::new(files, &FaceChecks::new(), |_| true);
    assert!(unread.is_empty(), "no check yet: not drawn");
    assert_eq!(unread.undrawn(FAMILY), None, "nor said");
}

/// Two characters drawn with one glyph keep a CID each, each with its own
/// `/ToUnicode` entry; the subset carries the glyph once and the
/// `/CIDToGIDMap` takes both CIDs to it.
#[test]
fn characters_sharing_a_glyph_keep_their_own_text() {
    let family = "Shared Glyph";
    let tables = vec![cmap_table(&[('A', 1), ('B', 1)]), family_names(family)];
    let bytes = font(&[&[], &SIMPLE], tables);
    let page = sheet(vec![note("AB", family, 30.0)]);
    let text = latin1(&pdf(&page, &accepted_for(&bytes, family)).bytes);

    assert!(text.contains("<0001> <0041>"), "A keeps its CID");
    assert!(text.contains("<0002> <0042>"), "B keeps its own");
    assert!(text.contains("<00010002> Tj"), "drawn as two CIDs");
    let map = text
        .match_indices("/CIDToGIDMap ")
        .find_map(|(at, key)| {
            let rest = &text[at + key.len()..];
            let digits: String = rest.chars().take_while(char::is_ascii_digit).collect();
            digits.parse::<u32>().ok()
        })
        .expect("a CIDToGIDMap stream");
    let start = text
        .find(&format!("\n{map} 0 obj"))
        .expect("the map object");
    let body = &text[start..start + text[start..].find("endobj").expect("endobj")];
    assert!(
        body.contains("stream\n\u{0}\u{0}\u{0}\u{1}\u{0}\u{1}\nendstream"),
        "CID 0 to glyph 0, CIDs 1 and 2 to glyph 1: {body:?}"
    );
}

/// Faces that are not drawn change no byte of a bundled-only export; nor
/// does a project face no text is in.
#[test]
fn a_bundled_only_export_is_the_same_whatever_project_faces_it_has() {
    let styled = |text: &str, family: &str, y: f64, bold: bool, italic: bool| {
        let mut styled = note(text, family, y);
        styled.style.bold = bold;
        styled.style.italic = italic;
        styled
    };
    let page = sheet(vec![
        styled("Roboto", "Roboto", 30.0, false, false),
        styled("Roboto bold", "Roboto", 40.0, true, false),
        styled("Iosevka", "Iosevka", 50.0, false, false),
        styled("Iosevka bold", "Iosevka", 60.0, true, false),
        styled("Iosevka italic", "Iosevka", 70.0, false, true),
        styled("Iosevka both", "Iosevka", 80.0, true, true),
    ]);
    let (offset, length) = span(DEJAVU, b"loca");
    let damaged = respanned(DEJAVU, b"loca", offset, length / 2);
    let mut files = files_for(DEJAVU, FAMILY);
    files.extend(files_for(&damaged, "Damaged Family"));
    files.extend(files_for(&restricted(DEJAVU), "Restricted Family"));
    let present = faces_of(files);
    assert!(!present.is_empty(), "control: a face is drawn");

    let bundled = pdf(&page, &ProjectFaces::default());
    assert_eq!(pdf(&page, &present).bytes, bundled.bytes);
    assert!(!latin1(&bundled.bytes).contains("/P1 "));
}

/// A glyph past the outline bounds (65 parts) is blank in the preview, so
/// the PDF draws it as `.notdef` and says so, rather than embed it.
#[test]
fn a_glyph_past_the_outline_bounds_is_uncovered_in_the_pdf() {
    let family = "Bounds Test";
    let heavy = composite(&[1; 65]);
    let tables = vec![cmap_table(&[('A', 2), ('B', 1)]), family_names(family)];
    let bytes = font(&[&[], &SIMPLE, &heavy], tables);
    let faces = accepted_for(&bytes, family);
    assert!(!faces.is_empty(), "the face is drawn");
    let page = sheet(vec![note("AB", family, 30.0)]);

    assert_eq!(text_aliases(&page, &faces), [("P1", "AB".to_string())]);
    let out = pdf(&page, &faces);
    assert!(
        latin1(&out.bytes)
            .lines()
            .any(|l| l.starts_with("/P1 ") && l.ends_with(" Tf"))
    );
    assert!(
        out.uncovered_chars.contains(&'A'),
        "{:?}",
        out.uncovered_chars
    );
    assert!(
        !out.uncovered_chars.contains(&'B'),
        "{:?}",
        out.uncovered_chars
    );
}

const PS: u16 = ttf_parser::name_id::POST_SCRIPT_NAME;

/// The name a PDF names a face with `records` by, under alias `P3`.
fn ps_name(records: &[(u16, &str)]) -> String {
    let bytes = font(&[&[], &SIMPLE], vec![name_table(records)]);
    let face = Face::parse(&bytes, 0).expect("a face");
    postscript_name(&face, &fallback_postscript_name("P3"))
}

#[test]
fn a_postscript_name_keeps_letters_digits_and_hyphens_up_to_48() {
    assert_eq!(
        ps_name(&[(PS, "My Font_Name-Bold 2!é")]),
        "MyFontName-Bold2"
    );
    let long = "A".repeat(100);
    assert_eq!(ps_name(&[(PS, long.as_str())]), "A".repeat(48));
    assert_eq!(ps_name(&[(PS, "!?")]), "Project-P3", "nothing kept");
}

#[test]
fn a_postscript_name_record_past_256_bytes_is_not_read() {
    let (fits, over) = ("B".repeat(128), "B".repeat(129));
    assert_eq!(ps_name(&[(PS, fits.as_str())]), "B".repeat(48), "256 bytes");
    assert_eq!(ps_name(&[(PS, over.as_str())]), "Project-P3", "258 bytes");
}

#[test]
fn at_most_16_postscript_name_records_are_read() {
    let records = |bad: usize| {
        let mut records = vec![(PS, "!?"); bad];
        records.push((PS, "Good"));
        records
    };
    assert_eq!(ps_name(&records(15)), "Good", "the 16th is read");
    assert_eq!(ps_name(&records(16)), "Project-P3", "the 17th is not");
    let mut others = vec![(ttf_parser::name_id::FAMILY, "X"); 20];
    others.push((PS, "Good"));
    assert_eq!(ps_name(&others), "Good", "only PostScript records count");
}

#[test]
fn a_face_without_a_postscript_name_is_named_by_its_alias() {
    assert_eq!(fallback_postscript_name("P2"), "Project-P2");
    assert_eq!(ps_name(&[]), "Project-P3");
}

/// The variable Exo 2 subset `signex-gfx` tests with: `wght` 100 to 900,
/// default 400.
const EXO2: &[u8] = include_bytes!("../../signex-gfx/tests/fonts/Exo2-wght-subset.ttf");

/// From the review of #4481 (its own copy of `EXO2` dropped for the
/// module's).
#[test]
fn a_bold_text_in_a_variable_font_is_not_printed_plain_unsaid() {
    let faces = accepted_for(EXO2, "Exo 2");
    let sheet_with = |bold: bool| {
        let mut text = note("VOLTAGE REFERENCE", "Exo 2", 30.0);
        text.style.bold = bold;
        sheet(vec![text])
    };
    let raster = |bold: bool| {
        let page = page(&sheet_with(bold), &faces, 8.0);
        let (w, h) = (page.width.ceil() as u32, page.height.ceil() as u32);
        page.rasterize_rgba(w, h).expect("rasterized")
    };
    let said = !pdf(&sheet_with(true), &faces).undrawn_fonts.is_empty();
    assert!(
        said || raster(true) != raster(false),
        "bold prints as plain and nothing says so"
    );
}

/// From the review of #4481.
#[test]
fn a_face_that_states_no_cap_height_is_sized_by_its_h_as_the_canvas_does() {
    let faces = accepted(DEJAVU);
    let face = faces.parsed("P1").expect("the face");
    let h = face.glyph_index('H').expect("an H");
    let top = face.glyph_bounding_box(h).expect("its box").y_max;
    let canvas = f32::from(top) / f32::from(face.units_per_em());
    let export = faces.mm_per_em("P1").expect("a ratio");
    assert!(
        (canvas - export).abs() < 0.01,
        "canvas {canvas}, export {export}"
    );
}

/// DejaVu Sans Mono states no cap height: the canvas sizes it by its `H`,
/// 0.729 of its em, and so does the export, not by its ascender (0.928).
#[test]
fn dejavu_sans_mono_is_sized_at_0_729_of_its_em() {
    let faces = accepted(DEJAVU);
    assert_eq!(faces.parsed("P1").expect("the face").capital_height(), None);
    let export = faces.mm_per_em("P1").expect("a ratio");
    assert!((export - 0.729).abs() < 0.001, "{export}");
}

/// Plain text in a variable face whose default instance is regular is drawn
/// from the file, unsaid; bold text, which the canvas draws at 700, prints
/// in the bundled bold cut and says why.
#[test]
fn a_variable_face_draws_only_the_cut_of_its_default_weight() {
    let faces = accepted_for(EXO2, "Exo 2");
    let styled = |text: &str, y: f64, bold: bool| {
        let mut styled = note(text, "Exo 2", y);
        styled.style.bold = bold;
        styled
    };
    let plain = sheet(vec![styled("VOLTAGE", 30.0, false)]);
    assert_eq!(
        text_aliases(&plain, &faces),
        [("P1", "VOLTAGE".to_string())]
    );
    assert!(pdf(&plain, &faces).undrawn_fonts.is_empty());

    let bold = sheet(vec![styled("VOLTAGE", 30.0, true)]);
    assert_eq!(text_aliases(&bold, &faces), [("F4", "VOLTAGE".to_string())]);
    let why = UndrawnFont::VariableWeight {
        weight: 700,
        default: 400,
    };
    assert_eq!(
        pdf(&bold, &faces).undrawn_fonts,
        [("exo 2".to_string(), why)]
    );
}

/// `bytes`, a variable font, with the default of its first axis at `value`.
fn with_axis_default(bytes: &[u8], value: u16) -> Vec<u8> {
    let (offset, _) = span(bytes, b"fvar");
    let at = offset as usize;
    let axes = usize::from(u16::from_be_bytes([bytes[at + 4], bytes[at + 5]]));
    // An axis record: tag, then min, default and max as 16.16 numbers.
    let default = at + axes + 8;
    let mut out = bytes.to_vec();
    out[default..default + 4].copy_from_slice(&(u32::from(value) << 16).to_be_bytes());
    out
}

/// A file whose default instance is thin (Exo, Saira and Victor Mono ship
/// such files): the canvas draws plain text in it at 400, so the export does
/// not print it thin, and says so.
#[test]
fn plain_text_in_a_thin_default_variable_face_is_not_printed_thin() {
    let thin = with_axis_default(EXO2, 100);
    let parsed = Face::parse(&thin, 0).expect("a face");
    let axis = parsed.variation_axes().into_iter().next().expect("an axis");
    assert_eq!(axis.def_value, 100.0, "control: the default moved");
    let faces = accepted_for(&thin, "Exo 2");
    let plain = sheet(vec![note("VOLTAGE", "Exo 2", 30.0)]);

    assert_eq!(
        text_aliases(&plain, &faces),
        [("F3", "VOLTAGE".to_string())]
    );
    let why = UndrawnFont::VariableWeight {
        weight: 400,
        default: 100,
    };
    assert_eq!(
        pdf(&plain, &faces).undrawn_fonts,
        [("exo 2".to_string(), why)]
    );
}

/// A family the project gives only a regular file for: bold text is drawn
/// in that face, as the canvas draws it, and the export says it is not
/// bold.
#[test]
fn bold_text_in_a_family_with_only_a_regular_file_is_said() {
    let faces = accepted(DEJAVU);
    let mut bold = note("HEH", FAMILY, 30.0);
    bold.style.bold = true;
    let page = sheet(vec![bold, note("HEH", FAMILY, 40.0)]);

    let aliases: Vec<&str> = (text_aliases(&page, &faces).into_iter())
        .map(|(alias, _)| alias)
        .collect();
    assert_eq!(aliases, ["P1", "P1"]);
    let said = pdf(&page, &faces).undrawn_fonts;
    assert_eq!(
        said,
        [(
            pcb_geom::listed_family(FAMILY),
            UndrawnFont::NoBoldFace { weight: 400 }
        )],
        "once, for the bold text only"
    );
}

/// `bytes` with its `OS/2` weight class at `weight`.
fn with_weight_class(bytes: &[u8], weight: u16) -> Vec<u8> {
    let (offset, _) = span(bytes, b"OS/2");
    let at = offset as usize + 4;
    let mut out = bytes.to_vec();
    out[at..at + 2].copy_from_slice(&weight.to_be_bytes());
    out
}

/// A static face of weight `weight` the project lists for Exo 2: DejaVu's
/// outlines, its weight class changed and its faces registering Exo 2 too.
fn static_exo2(weight: u16) -> Files {
    let mut files = files_for(&with_weight_class(DEJAVU, weight), "Exo 2");
    for face in &mut files[0].0 {
        face.families.push(pcb_geom::listed_family("Exo 2"));
    }
    files
}

/// The alias the text `text` of `page` is drawn in.
fn alias_of_text(page: &SchematicSheet, faces: &ProjectFaces, text: &str) -> &'static str {
    (text_aliases(page, faces).into_iter())
        .find(|(_, own)| own == text)
        .map(|(alias, _)| alias)
        .expect("the text is drawn")
}

/// A variable roman (`wght` 100 to 900) and a static SemiBold: the canvas
/// draws bold from the variable face at 700, the weight nearest bold the
/// family holds. The export cannot, so it does not print the SemiBold
/// unsaid: the bundled bold cut, and why.
#[test]
fn bold_the_canvas_draws_from_a_variable_face_is_not_printed_semibold() {
    let mut files = files_for(EXO2, "Exo 2");
    files.extend(static_exo2(600));
    let faces = faces_of(files);
    assert_eq!(faces.drawn().count(), 2, "control: both faces are drawn");
    let mut bold = note("VOLT", "Exo 2", 30.0);
    bold.style.bold = true;
    let page = sheet(vec![bold, note("AGE", "Exo 2", 40.0)]);

    assert_eq!(alias_of_text(&page, &faces, "VOLT"), "F4");
    let plain = alias_of_text(&page, &faces, "AGE");
    assert_eq!(faces.face(plain).map(|face| face.bytes()), Some(EXO2));
    let why = UndrawnFont::VariableWeight {
        weight: 700,
        default: 400,
    };
    assert_eq!(
        pdf(&page, &faces).undrawn_fonts,
        [("exo 2".to_string(), why)]
    );
}

/// A variable face whose default is thin and a static Light: the canvas
/// draws plain text from the variable face at 400. The export prints
/// neither the Light nor the thin instance unsaid.
#[test]
fn plain_text_the_canvas_draws_from_a_thin_default_face_is_not_printed_light() {
    let thin = with_weight_class(&with_axis_default(EXO2, 100), 100);
    let mut files = files_for(&thin, "Exo 2");
    files.extend(static_exo2(300));
    let faces = faces_of(files);
    assert_eq!(faces.drawn().count(), 2, "control: both faces are drawn");
    let page = sheet(vec![note("VOLTAGE", "Exo 2", 30.0)]);

    assert_eq!(alias_of_text(&page, &faces, "VOLTAGE"), "F3");
    let why = UndrawnFont::VariableWeight {
        weight: 400,
        default: 100,
    };
    assert_eq!(
        pdf(&page, &faces).undrawn_fonts,
        [("exo 2".to_string(), why)]
    );
}

/// The export says only what it prints: a hidden bold field in a variable
/// family, which the no-bold notice's walk counts, gives no warning.
#[test]
fn a_hidden_bold_field_in_a_variable_family_is_not_said() {
    use signex_types::schematic::{Symbol, SymbolFieldText, TextProp, TextStyle};
    let faces = accepted_for(EXO2, "Exo 2");
    let bold = TextStyle {
        bold: true,
        italic: false,
    };
    let hidden = SymbolFieldText {
        uuid: uuid::Uuid::from_u128(1),
        name: "MPN".to_string(),
        show_name: false,
        text: TextProp {
            position: Point::new(30.0, 30.0),
            rotation: 0.0,
            font_size: 1.27,
            font_family: Some("Exo 2".to_string()),
            style: bold,
            justify_h: HAlign::Left,
            justify_v: VAlign::Bottom,
            hidden: true,
        },
    };
    let mut page = sheet(Vec::new());
    page.symbols.push(Symbol {
        field_texts: vec![hidden],
        ..Symbol::default()
    });
    let counted = signex_types::schematic::text_asks(&page);
    assert!(
        counted.iter().any(|ask| ask.bold),
        "control: the notice counts it"
    );
    let said = faces.undrawn_in([&page]);
    assert!(said.is_empty(), "{said:?}");

    // Control: a bold note the export prints in the family is said.
    let mut note_bold = note("VOLTAGE", "Exo 2", 40.0);
    note_bold.style = bold;
    page.text_notes.push(note_bold);
    assert_eq!(faces.undrawn_in([&page]).len(), 1);
}

/// A face that states no cap height and has no `H` is sized at the
/// canvas's fallback, not measured as a bundled face.
#[test]
fn a_face_with_no_cap_height_and_no_h_takes_the_canvas_fallback() {
    let family = "No H";
    let tables = vec![cmap_table(&[('A', 1)]), family_names(family)];
    let bytes = font(&[&[], &SIMPLE], tables);
    let faces = accepted_for(&bytes, family);
    let face = faces.parsed("P1").expect("the face is drawn");
    assert_eq!(face.capital_height(), None);
    assert_eq!(face.glyph_index('H'), None);
    assert_eq!(
        faces.mm_per_em("P1"),
        Some(signex_types::font::FALLBACK_MM_PER_EM)
    );
}

/// The outline points `text` costs in DejaVu Sans Mono, glyph by glyph as
/// the preview charges a page (#4480).
fn dejavu_cost(text: &str) -> usize {
    let face = ttf_parser::Face::parse(DEJAVU, 0).expect("DejaVu parses");
    (text.chars())
        .filter_map(|ch| face.glyph_index(ch))
        .filter_map(|id| pcb_geom::glyph_cost_within_bounds(&face, id))
        .sum()
}

/// The page of `schematic` drawn with its texts in project faces walking
/// at most `points` outline points when given: its pixels, and how many
/// texts it drew in the bundled default past them.
fn raster_within(
    schematic: &SchematicSheet,
    faces: &ProjectFaces,
    points: Option<usize>,
) -> (Vec<u8>, usize) {
    let page = page(schematic, faces, 8.0);
    let (w, h) = (page.width.ceil() as u32, page.height.ceil() as u32);
    let colour = crate::pdf::ColourMode::Colour;
    page.rasterize_within(w, h, colour, points)
        .expect("rasterized")
}

fn three_notes(texts: [&str; 3]) -> SchematicSheet {
    let notes = (texts.iter().zip([30.0, 60.0, 90.0]))
        .map(|(text, y)| note(text, FAMILY, y))
        .collect();
    sheet(notes)
}

/// #4480: texts in project faces that fit the page's points are all drawn
/// from their file, as with no budget.
#[test]
fn texts_within_the_page_points_are_all_drawn_from_their_file() {
    let page = three_notes(["HEH", "HEH", "HEH"]);
    let faces = accepted(DEJAVU);
    let cost = dejavu_cost("HEH");
    assert!(cost > 0, "the glyphs cost points");

    let (unbounded, none) = raster_within(&page, &faces, None);
    let (within, past) = raster_within(&page, &faces, Some(3 * cost));

    assert_eq!((none, past), (0, 0));
    assert!(within == unbounded, "the same pixels as with no budget");
}

/// #4480: the first text past the page's points and every later one draw
/// in the bundled default, and are counted. A text is charged before its
/// glyphs are walked, so one point short draws as if the text were not
/// there to charge.
#[test]
fn texts_past_the_page_points_fall_back_and_are_counted() {
    let page = three_notes(["HEH", "HEH", "HEH"]);
    let faces = accepted(DEJAVU);
    let cost = dejavu_cost("HEH");

    let (unbounded, _) = raster_within(&page, &faces, None);
    let (two, past_two) = raster_within(&page, &faces, Some(2 * cost));
    let (one, past_one) = raster_within(&page, &faces, Some(cost));
    let (short, past_short) = raster_within(&page, &faces, Some(2 * cost - 1));

    assert_eq!((past_two, past_one, past_short), (1, 2, 2));
    assert!(two != unbounded, "the third text is drawn in another face");
    assert!(one != two, "the second text falls back too");
    assert!(
        short == one,
        "a text one point short is not drawn from its file"
    );
}

/// #4480: once a text is past the points, a later text that would fit what
/// is left still falls back: the page's texts keep their order.
#[test]
fn a_later_text_that_would_fit_still_falls_back() {
    let page = three_notes(["HEH", "HEHHEH", "H"]);
    let faces = accepted(DEJAVU);
    let points = dejavu_cost("HEH") + dejavu_cost("H");

    let (_, past) = raster_within(&page, &faces, Some(points));

    assert_eq!(past, 2, "the second and the third text fall back");
}

/// #4480: a glyph past the per-glyph bounds is not drawn but is charged
/// the whole per-glyph bound, so a long text of such glyphs uses up the
/// page's points instead of being costed for free, character by character.
#[test]
fn glyphs_past_their_bounds_use_up_the_page_points() {
    let family = "Bounds Test";
    let heavy = composite(&[1; 65]);
    let tables = vec![cmap_table(&[('A', 2), ('B', 1)]), family_names(family)];
    let bytes = font(&[&[], &SIMPLE, &heavy], tables);
    let faces = accepted_for(&bytes, family);
    let page = sheet(vec![note("AAAA", family, 30.0), note("B", family, 60.0)]);
    let four = 4 * pcb_geom::MAX_GLYPH_POINTS;

    let (_, past_short) = raster_within(&page, &faces, Some(four - 1));
    let (_, past_fits) = raster_within(&page, &faces, Some(four + 1_000));

    assert_eq!(past_short, 2, "the refused glyphs spend the points");
    assert_eq!(past_fits, 0, "both texts fit what they are charged");
}

/// #4480: a page with no text in a project face is charged nothing: its
/// pixels are the same under any budget, none at all included.
#[test]
fn a_page_without_project_text_is_the_same_under_any_budget() {
    let page = three_notes(["HEH", "HEH", "HEH"]);
    let bundled = ProjectFaces::default();
    let (unbounded, _) = raster_within(&page, &bundled, None);
    let (spent, past) = raster_within(&page, &bundled, Some(0));
    assert_eq!(past, 0);
    assert!(spent == unbounded, "a bundled page is not changed");

    let other = sheet(vec![note("HEH", "Not Listed", 30.0)]);
    let faces = accepted(DEJAVU);
    let (unbounded, _) = raster_within(&other, &faces, None);
    let (spent, past) = raster_within(&other, &faces, Some(0));
    assert_eq!(past, 0);
    assert!(
        spent == unbounded,
        "text in no project family is not charged"
    );
}

/// #4480: the print preview of a page without project text is the page
/// the raster draws, and says nothing past the budget.
#[test]
fn the_print_preview_of_a_normal_page_is_as_before() {
    let ctx = crate::pdf::tests::sample_ctx(1);
    let opts = crate::PreviewOptions {
        dpi: 20.0,
        ..Default::default()
    };
    let plain = crate::PreviewRasterizer.rasterize_pages(&ctx, &opts, &[0]);
    let preview = crate::PreviewRasterizer.rasterize_preview_pages(&ctx, &opts, &[0]);
    assert_eq!(plain.len(), 1);
    assert_eq!(preview.len(), 1);
    assert_eq!(preview[0].1.texts_past_budget, 0);
    assert!(preview[0].1.rgba == plain[0].1.rgba, "the same pixels");
}
