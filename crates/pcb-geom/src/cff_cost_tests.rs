//! #4497: a CFF glyph's walk is counted before the face reader walks it,
//! over the bytes it reads and under its stack rules, so a glyph whose
//! subroutines fan out is refused, not followed, and a glyph the reader
//! draws is counted at least step for step. The CFF faces are built here,
//! table by table; the real face is one the notebook already ships.

use signex_types::pcb_text_face::GlyphSource;
use ttf_parser::{Face, GlyphId, OutlineBuilder};

use super::*;
use crate::cff_tables::Cff;
use crate::glyph_parts::{Glyphs, reader_table};
use crate::glyph_parts_tests::{base_tables, cmap_of, font_of};
use crate::{GlyphFault, draw_glyphs};

const LIBERTINUS: &[u8] = include_bytes!("../../signex-notebook/fonts/LibertinusSerif-Regular.otf");

/// A charstring number.
fn num(n: i32) -> Vec<u8> {
    match n {
        -107..=107 => vec![(n + 139) as u8],
        108..=1131 => vec![(247 + (n - 108) / 256) as u8, ((n - 108) % 256) as u8],
        -1131..=-108 => vec![(251 + (-n - 108) / 256) as u8, ((-n - 108) % 256) as u8],
        _ => panic!("{n} is not a short charstring number"),
    }
}

/// `args` as charstring numbers, then operator `op`.
fn op(args: &[i32], op: u8) -> Vec<u8> {
    let mut bytes: Vec<u8> = args.iter().flat_map(|n| num(*n)).collect();
    bytes.push(op);
    bytes
}

/// A DICT integer of five bytes, so a DICT's size does not hang on it.
fn dict_int(n: usize) -> Vec<u8> {
    let mut bytes = vec![29];
    bytes.extend_from_slice(&(n as i32).to_be_bytes());
    bytes
}

/// A CFF INDEX of `items`, with four-byte offsets.
fn index(items: &[Vec<u8>]) -> Vec<u8> {
    let mut bytes = (items.len() as u16).to_be_bytes().to_vec();
    if items.is_empty() {
        return bytes;
    }
    bytes.push(4);
    let mut offset = 1u32;
    bytes.extend_from_slice(&offset.to_be_bytes());
    for item in items {
        offset += item.len() as u32;
        bytes.extend_from_slice(&offset.to_be_bytes());
    }
    items.iter().for_each(|item| bytes.extend_from_slice(item));
    bytes
}

/// A name-keyed CFF table: `glyphs`' charstrings, the global `gsubrs`
/// and the local `subrs`.
fn cff(glyphs: &[Vec<u8>], gsubrs: &[Vec<u8>], subrs: &[Vec<u8>]) -> Vec<u8> {
    let (header, name, strings, gsubrs) = (
        vec![1, 0, 4, 4],
        index(&[b"T".to_vec()]),
        index(&[]),
        index(gsubrs),
    );
    // The Top DICT is 17 bytes, its INDEX 28.
    let char_strings_at = header.len() + name.len() + 28 + strings.len() + gsubrs.len();
    let char_strings = index(glyphs);
    let private_at = char_strings_at + char_strings.len();
    // The Private DICT names the local subroutines right after it.
    let private = [dict_int(6), vec![19]].concat();
    let top = [
        dict_int(char_strings_at),
        vec![17],
        dict_int(private.len()),
        dict_int(private_at),
        vec![18],
    ]
    .concat();
    let top = index(&[top]);
    assert_eq!(top.len(), 28);
    [
        header,
        name,
        top,
        strings,
        gsubrs,
        char_strings,
        private,
        index(subrs),
    ]
    .concat()
}

/// A face whose only outlines are `table` (a CFF one), its 'H' glyph 1.
fn cff_face(table: Vec<u8>, glyphs: usize) -> Vec<u8> {
    let mut tables = base_tables(glyphs);
    tables.insert(0, (*b"CFF ", table));
    tables.insert(1, cmap_of(0x48, 1));
    font_of(&tables)
}

/// An "H" 500 wide and 700 high, drawn from (100, 0) with lines.
fn h_glyph() -> Vec<u8> {
    let steps = [
        100, 0, 0, 300, 200, 0, 0, -300, 100, 0, 0, 700, -100, 0, 0, -300, -200, 0, 0, 300, -100, 0,
    ];
    [op(&[100, 0], 21), op(&steps, 5), vec![14]].concat()
}

fn source(size_mm: f64) -> GlyphSource {
    GlyphSource {
        content: "H".into(),
        family: "Built".into(),
        bold: false,
        italic: false,
        size_mm,
    }
}

fn parts(bytes: &[u8]) -> (Face<'_>, Cff<'_>) {
    let face = Face::parse(bytes, 0).expect("the built face parses");
    let cff = reader_table(&face, b"CFF ").and_then(Cff::parse);
    (face, cff.expect("the CFF table reads"))
}

/// A CFF-only "H" draws filled areas, one per outline, from the baseline
/// to the cap height (the top of its "H", there being no OS/2 table):
/// the ink is as high as the size.
#[test]
fn a_cff_only_face_draws_an_h_at_its_cap_height() {
    let bytes = cff_face(cff(&[op(&[], 14), h_glyph()], &[], &[]), 2);
    let drawn = draw_glyphs(&bytes, 0, source(2.0)).expect("the CFF face draws");
    assert!(drawn.miss.is_none());
    assert_eq!(drawn.regions.len(), 1, "{drawn:?}");
    let ys = drawn.regions[0].outline.iter().map(|p| p.y);
    let (low, high) = ys.fold((f64::MAX, f64::MIN), |(a, b), y| (a.min(y), b.max(y)));
    assert!((high - low - 2.0).abs() < 1e-6, "ink {low}..{high}");
}

/// Every operator and operand is counted: 2 + 1 for the move, 22 + 1
/// for the lines, 1 for the end.
#[test]
fn every_step_of_a_glyph_is_counted() {
    let bytes = cff_face(cff(&[op(&[], 14), h_glyph()], &[], &[]), 2);
    let (_, cff) = parts(&bytes);
    assert_eq!(cost(&cff, GlyphId(1), usize::MAX), Some(27));
    assert_eq!(cost(&cff, GlyphId(1), 26), None);
}

/// A glyph drawn through a local and a global subroutine: the calls'
/// steps are counted with the glyph's, with the subroutine bias (107 for
/// fewer than 1240 subroutines).
#[test]
fn a_subroutine_is_counted_where_it_is_called() {
    let lines = [op(&[100, 0, 0, 700, -100, 0], 5), vec![11]].concat();
    let glyph = [op(&[0, 0], 21), op(&[-107], 10), op(&[-107], 29), vec![14]].concat();
    let gsubr = [op(&[0, -700], 5), vec![11]].concat();
    let bytes = cff_face(cff(&[op(&[], 14), glyph], &[gsubr], &[lines]), 2);
    let (face, cff) = parts(&bytes);
    // Glyph 3 + 2 + 2 + 1, the local subroutine 7 + 1, the global 3 + 1.
    assert_eq!(cost(&cff, GlyphId(1), usize::MAX), Some(20));
    let mut steps = Steps(0);
    assert!(
        face.tables()
            .cff
            .unwrap()
            .outline(GlyphId(1), &mut steps)
            .is_ok()
    );
    assert!(steps.0 > 0);
}

/// Subroutines that call the next one eight times, nine deep, would take
/// the reader 8^9 steps: the count stops at its bound and the glyph is
/// refused before the reader walks it.
#[test]
fn subroutines_that_fan_out_are_refused() {
    let gsubrs: Vec<Vec<u8>> = (0..10)
        .map(|level| {
            let call = op(&[level + 1 - 107], 29);
            let calls = if level < 9 {
                call.repeat(8)
            } else {
                Vec::new()
            };
            [calls, vec![11]].concat()
        })
        .collect();
    let glyph = [op(&[-107], 29), vec![14]].concat();
    let bytes = cff_face(cff(&[op(&[], 14), glyph], &gsubrs, &[]), 2);
    let (_, cff) = parts(&bytes);
    assert_eq!(cost(&cff, GlyphId(1), usize::MAX), None);
    let drawn = draw_glyphs(&bytes, 0, source(1.0));
    assert_eq!(drawn.err(), Some(GlyphFault::TooComplex));
}

/// A hint mask's bytes are skipped, not read as operators: this one would
/// read as `endchar`.
#[test]
fn a_hint_masks_bytes_are_skipped() {
    let glyph = [op(&[0, 700], 18), vec![19, 14], h_glyph()].concat();
    let bytes = cff_face(cff(&[op(&[], 14), glyph], &[], &[]), 2);
    let (_, cff) = parts(&bytes);
    // The stem 3, the mask 1, the "H" 27.
    assert_eq!(cost(&cff, GlyphId(1), usize::MAX), Some(31));
    let drawn = draw_glyphs(&bytes, 0, source(1.0)).expect("the CFF face draws");
    assert_eq!(drawn.regions.len(), 1);
}

/// A glyph built from two others (`seac`) is refused, not costed.
#[test]
fn a_glyph_built_from_two_is_refused() {
    let glyph = op(&[0, 0, 65, 66], 14);
    let bytes = cff_face(cff(&[op(&[], 14), glyph], &[], &[]), 2);
    let (_, cff) = parts(&bytes);
    assert_eq!(cost(&cff, GlyphId(1), usize::MAX), None);
}

/// A CharStrings INDEX with a five-byte offset size does not read: the
/// reader finds no CFF outlines and neither does this one.
#[test]
fn a_malformed_index_is_refused() {
    let mut table = cff(&[op(&[], 14), h_glyph()], &[], &[]);
    let at = table.len() - (index(&[op(&[], 14), h_glyph()]).len() + 6 + 2);
    assert_eq!(table[at + 2], 4, "the CharStrings offset size");
    table[at + 2] = 5;
    assert!(Cff::parse(&table).is_none());
    let bytes = cff_face(table, 2);
    assert_eq!(
        draw_glyphs(&bytes, 0, source(1.0)).err(),
        Some(GlyphFault::NoOutlines)
    );
}

/// A face whose outlines are CFF2 ones is refused with its own reason.
#[test]
fn a_cff2_face_is_refused_as_such() {
    let mut tables = base_tables(1);
    tables.insert(0, (*b"CFF2", vec![2, 0, 5, 0, 0]));
    let bytes = font_of(&tables);
    let face = Face::parse(&bytes, 0).expect("the built face parses");
    assert_eq!(Glyphs::read(&face).err(), Some(GlyphFault::Cff2Outlines));
}

/// Outline steps the reader gives, counted.
struct Steps(usize);

impl OutlineBuilder for Steps {
    fn move_to(&mut self, _: f32, _: f32) {
        self.0 += 1;
    }
    fn line_to(&mut self, _: f32, _: f32) {
        self.0 += 1;
    }
    fn quad_to(&mut self, _: f32, _: f32, _: f32, _: f32) {
        self.0 += 1;
    }
    fn curve_to(&mut self, _: f32, _: f32, _: f32, _: f32, _: f32, _: f32) {
        self.0 += 1;
    }
    fn close(&mut self) {}
}

/// Over every glyph of a real CFF face, no glyph the reader draws is
/// refused, and the count is never below the steps the reader gives
/// (each step takes at least one operand), so the walk did not stop first.
#[test]
fn a_real_faces_glyphs_are_counted_at_least_step_for_step() {
    let (face, cff) = parts(LIBERTINUS);
    let table = face.tables().cff.expect("the reader's CFF table");
    for id in 0..face.number_of_glyphs() {
        let mut steps = Steps(0);
        if table.outline(GlyphId(id), &mut steps).is_err() {
            continue;
        }
        let counted = cost(&cff, GlyphId(id), usize::MAX);
        assert!(
            counted.is_some_and(|n| n >= steps.0),
            "glyph {id}: {counted:?} < {}",
            steps.0
        );
    }
}

/// The real face's "H" is drawn at its cap height, with no note.
#[test]
fn a_real_cff_faces_h_is_drawn() {
    let drawn = draw_glyphs(LIBERTINUS, 0, source(2.0)).expect("the CFF face draws");
    assert!(drawn.miss.is_none());
    assert!(!drawn.regions.is_empty());
    let ys = drawn
        .regions
        .iter()
        .flat_map(|r| r.outline.iter().map(|p| p.y));
    let (low, high) = ys.fold((f64::MAX, f64::MIN), |(a, b), y| (a.min(y), b.max(y)));
    assert!((high - low - 2.0).abs() < 0.05, "ink {low}..{high}");
}
