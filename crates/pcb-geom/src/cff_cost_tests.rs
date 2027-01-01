//! #4497: a CFF glyph's walk is counted before the face reader walks it,
//! over the bytes it reads and under its stack rules, so a glyph whose
//! subroutines fan out is refused, not followed, and a glyph the reader
//! draws is counted at least step for step. The CFF faces are built here,
//! table by table; the real face is one the notebook already ships.

use std::sync::Arc;

use signex_types::pcb_text_face::GlyphSource;
use ttf_parser::{Face, GlyphId, OutlineBuilder};

use super::*;
use crate::cff_tables::{Cff, CffLayout, MAX_DICT_BYTES, MAX_FD_RANGES};
use crate::glyph_parts::{FaceOutlines, reader_table};
use crate::glyph_parts_tests::{base_tables, cmap_of, font_of};
use crate::{FaceBytes, GlyphFault, draw_glyphs};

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
pub(crate) fn op(args: &[i32], op: u8) -> Vec<u8> {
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
pub(crate) fn cff(glyphs: &[Vec<u8>], gsubrs: &[Vec<u8>], subrs: &[Vec<u8>]) -> Vec<u8> {
    cff_padded(glyphs, gsubrs, subrs, 0)
}

/// `pad` bytes of DICT entries the reader reads and no count needs (a
/// StdHW of 0, two bytes each).
fn dict_padding(pad: usize) -> Vec<u8> {
    assert_eq!(pad % 2, 0);
    [139, 10].repeat(pad / 2)
}

/// A Private DICT of `pad` bytes of padding naming local subroutines
/// right after it.
fn private_dict(pad: usize) -> Vec<u8> {
    [dict_padding(pad), dict_int(pad + 6), vec![19]].concat()
}

/// [`cff`] with its Private DICT `pad` bytes longer.
fn cff_padded(glyphs: &[Vec<u8>], gsubrs: &[Vec<u8>], subrs: &[Vec<u8>], pad: usize) -> Vec<u8> {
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
    let private = private_dict(pad);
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
pub(crate) fn cff_face(table: Vec<u8>, glyphs: usize) -> Vec<u8> {
    let mut tables = base_tables(glyphs);
    tables.insert(0, (*b"CFF ", table));
    tables.insert(1, cmap_of(0x48, 1));
    font_of(&tables)
}

/// An "H" 500 wide and 700 high, drawn from (100, 0) with lines.
pub(crate) fn h_glyph() -> Vec<u8> {
    [op(&[100, 0], 21), h_lines(), vec![14]].concat()
}

/// The lines of [`h_glyph`]: 22 operands and the operator.
fn h_lines() -> Vec<u8> {
    let steps = [
        100, 0, 0, 300, 200, 0, 0, -300, 100, 0, 0, 700, -100, 0, 0, -300, -200, 0, 0, 300, -100, 0,
    ];
    op(&steps, 5)
}

/// [`h_glyph`] with its lines in local subroutine 0 ([`h_subr`]).
fn h_by_subr() -> Vec<u8> {
    [op(&[100, 0], 21), op(&[-107], 10), vec![14]].concat()
}

/// The subroutine [`h_by_subr`] calls.
fn h_subr() -> Vec<u8> {
    [h_lines(), vec![11]].concat()
}

/// A CID-keyed CFF table: `glyphs`' charstrings, the FDSelect
/// `fd_select` (its format byte first), and one Font DICT per entry of
/// `fd_subrs`, each naming a Private DICT of `pad` bytes of padding and
/// then those local subroutines.
fn cid_cff(
    glyphs: &[Vec<u8>],
    fd_select: Vec<u8>,
    fd_subrs: &[Vec<Vec<u8>>],
    pad: usize,
) -> Vec<u8> {
    let (header, name, strings, gsubrs) = (
        vec![1, 0, 4, 4],
        index(&[b"T".to_vec()]),
        index(&[]),
        index(&[]),
    );
    // The Top DICT is 43 bytes, its INDEX 54.
    let char_strings_at = header.len() + name.len() + 54 + strings.len() + gsubrs.len();
    let char_strings = index(glyphs);
    let charset_at = char_strings_at + char_strings.len();
    // Format 0: a CID for each glyph after .notdef.
    let cids = (1..glyphs.len() as u16).flat_map(u16::to_be_bytes);
    let charset: Vec<u8> = std::iter::once(0).chain(cids).collect();
    let fd_select_at = charset_at + charset.len();
    let fd_array_at = fd_select_at + fd_select.len();
    // Each Font DICT is 11 bytes: the Private DICT's size and offset.
    let mut at = fd_array_at + index(&vec![vec![0; 11]; fd_subrs.len()]).len();
    let (mut font_dicts, mut privates) = (Vec::new(), Vec::new());
    for subrs in fd_subrs {
        let private = [private_dict(pad), index(subrs)].concat();
        font_dicts.push([dict_int(pad + 6), dict_int(at), vec![18]].concat());
        at += private.len();
        privates.push(private);
    }
    let top = [
        [dict_int(0), dict_int(0), dict_int(0), vec![12, 30]].concat(),
        [dict_int(charset_at), vec![15]].concat(),
        [dict_int(char_strings_at), vec![17]].concat(),
        [dict_int(fd_array_at), vec![12, 36]].concat(),
        [dict_int(fd_select_at), vec![12, 37]].concat(),
    ]
    .concat();
    let top = index(&[top]);
    assert_eq!(top.len(), 54);
    [
        header,
        name,
        top,
        strings,
        gsubrs,
        char_strings,
        charset,
        fd_select,
        index(&font_dicts),
        privates.concat(),
    ]
    .concat()
}

/// A format 3 FDSelect of `ranges` ranges, all of Font DICT 0: each but
/// the last is empty, and glyph 1 is in the last, read last.
fn fd_select_3(ranges: u16) -> Vec<u8> {
    let mut bytes = vec![3];
    bytes.extend(ranges.to_be_bytes());
    for first in (1..ranges).map(|_| 0u16).chain([1]) {
        bytes.extend(first.to_be_bytes());
        bytes.push(0);
    }
    bytes.extend(2u16.to_be_bytes());
    bytes
}

/// `bytes`' "H" draws one filled area as high as the size: the reader
/// walked it whole.
fn assert_h_drawn(bytes: &[u8]) {
    let drawn = draw_glyphs(bytes, 0, source(2.0)).expect("the CFF face draws");
    assert!(drawn.miss.is_none());
    assert_eq!(drawn.regions.len(), 1, "{drawn:?}");
    let ys = drawn.regions[0].outline.iter().map(|p| p.y);
    let (low, high) = ys.fold((f64::MAX, f64::MIN), |(a, b), y| (a.min(y), b.max(y)));
    assert!((high - low - 2.0).abs() < 1e-6, "ink {low}..{high}");
}

/// The face of `bytes` is refused for its CFF tables' size, when it is
/// read and when a string is drawn from it.
fn assert_refused_as_too_large(bytes: &[u8]) {
    let face = Face::parse(bytes, 0).expect("the built face parses");
    let too_large = Some(GlyphFault::CffTooLarge);
    assert_eq!(FaceOutlines::read(&face).err(), too_large);
    assert_eq!(draw_glyphs(bytes, 0, source(1.0)).err(), too_large);
    let checked = FaceBytes::checked("assets/fonts/x.otf", Arc::new(bytes.to_vec()), 0);
    assert_eq!(checked.err(), too_large);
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

/// The face of `bytes` and where its CFF table's parts are.
fn parts(bytes: &[u8]) -> (Face<'_>, CffLayout) {
    let face = Face::parse(bytes, 0).expect("the built face parses");
    let table = reader_table(&face, b"CFF ").expect("a CFF table");
    (face, CffLayout::parse(table).expect("the CFF table reads"))
}

/// The parts `layout` finds in `face`'s CFF table.
fn view<'a>(face: &Face<'a>, layout: &'a CffLayout) -> Cff<'a> {
    let table = reader_table(face, b"CFF ").expect("a CFF table");
    Cff::view(table, layout).expect("the parts are where they were")
}

/// What walking glyph `id` of the face of `bytes` costs within `budget`.
fn cost_of(bytes: &[u8], id: u16, budget: usize) -> Result<usize, GlyphFault> {
    let (face, layout) = parts(bytes);
    cost(&view(&face, &layout), GlyphId(id), budget)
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
    let (face, layout) = parts(&bytes);
    let cff = view(&face, &layout);
    assert_eq!(cost(&cff, GlyphId(1), usize::MAX), Ok(27));
    assert_eq!(cost(&cff, GlyphId(1), 26), Err(GlyphFault::TooComplex));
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
    let (face, layout) = parts(&bytes);
    let cff = view(&face, &layout);
    // Glyph 3 + 2 + 2 + 1, the local subroutine 7 + 1, the global 3 + 1.
    assert_eq!(cost(&cff, GlyphId(1), usize::MAX), Ok(20));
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
    let (face, layout) = parts(&bytes);
    let cff = view(&face, &layout);
    let too_complex = Err(GlyphFault::TooComplex);
    assert_eq!(cost(&cff, GlyphId(1), usize::MAX), too_complex);
    let drawn = draw_glyphs(&bytes, 0, source(1.0));
    assert_eq!(drawn.err(), Some(GlyphFault::TooComplex));
}

/// A hint mask's bytes are skipped, not read as operators: this one would
/// read as `endchar`.
#[test]
fn a_hint_masks_bytes_are_skipped() {
    let glyph = [op(&[0, 700], 18), vec![19, 14], h_glyph()].concat();
    let bytes = cff_face(cff(&[op(&[], 14), glyph], &[], &[]), 2);
    let (face, layout) = parts(&bytes);
    let cff = view(&face, &layout);
    // The stem 3, the mask 1, the "H" 27.
    assert_eq!(cost(&cff, GlyphId(1), usize::MAX), Ok(31));
    let drawn = draw_glyphs(&bytes, 0, source(1.0)).expect("the CFF face draws");
    assert_eq!(drawn.regions.len(), 1);
}

/// A glyph built from two others (`seac`) is refused, not costed, with
/// its own reason: it is not too large, it is not drawn yet.
#[test]
fn a_glyph_built_from_two_is_refused() {
    let glyph = op(&[0, 0, 65, 66], 14);
    let bytes = cff_face(cff(&[op(&[], 14), glyph], &[], &[]), 2);
    let (face, layout) = parts(&bytes);
    let cff = view(&face, &layout);
    let accented = Err(GlyphFault::AccentedGlyph);
    assert_eq!(cost(&cff, GlyphId(1), usize::MAX), accented);
    let drawn = draw_glyphs(&bytes, 0, source(1.0));
    assert_eq!(drawn.err(), Some(GlyphFault::AccentedGlyph));
    assert_eq!(
        GlyphFault::AccentedGlyph.to_string(),
        "the font builds an accented glyph from two others, which is not drawn yet"
    );
}

/// The reader draws the lines of this glyph and then stops at a number cut
/// short, with an error: what it drew never reaches copper, the string is
/// refused.
#[test]
fn a_glyph_the_reader_stops_in_is_refused() {
    let glyph = [op(&[100, 0], 21), h_lines(), vec![28, 0]].concat();
    let bytes = cff_face(cff(&[op(&[], 14), glyph], &[], &[]), 2);
    let face = Face::parse(&bytes, 0).expect("the built face parses");
    let mut steps = Steps(0);
    let table = face.tables().cff.expect("the reader's CFF table");
    assert!(table.outline(GlyphId(1), &mut steps).is_err());
    assert!(steps.0 > 0, "the reader drew part of it");
    let drawn = draw_glyphs(&bytes, 0, source(1.0));
    assert_eq!(drawn.err(), Some(GlyphFault::MalformedOutline));
}

/// An empty glyph (a space) gives the reader no box: it draws nothing,
/// and that is no fault.
#[test]
fn an_empty_glyph_draws_nothing_and_is_no_fault() {
    let bytes = cff_face(cff(&[op(&[], 14), vec![14]], &[], &[]), 2);
    let drawn = draw_glyphs(&bytes, 0, source(1.0)).expect("the CFF face draws");
    assert!(drawn.miss.is_none(), "{drawn:?}");
    assert!(drawn.regions.is_empty(), "{drawn:?}");
}

/// A CharStrings INDEX with a five-byte offset size does not read: the
/// reader finds no CFF outlines and neither does this one.
#[test]
fn a_malformed_index_is_refused() {
    let mut table = cff(&[op(&[], 14), h_glyph()], &[], &[]);
    let at = table.len() - (index(&[op(&[], 14), h_glyph()]).len() + 6 + 2);
    assert_eq!(table[at + 2], 4, "the CharStrings offset size");
    table[at + 2] = 5;
    assert_eq!(CffLayout::parse(&table).err(), Some(GlyphFault::NoOutlines));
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
    let refused = FaceOutlines::read(&face).err();
    assert_eq!(refused, Some(GlyphFault::Cff2Outlines));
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
    let (face, layout) = parts(LIBERTINUS);
    let cff = view(&face, &layout);
    let table = face.tables().cff.expect("the reader's CFF table");
    for id in 0..face.number_of_glyphs() {
        let mut steps = Steps(0);
        if table.outline(GlyphId(id), &mut steps).is_err() {
            continue;
        }
        let counted = cost(&cff, GlyphId(id), usize::MAX);
        assert!(
            counted.as_ref().is_ok_and(|n| *n >= steps.0),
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

/// A CID-keyed glyph's local subroutines are its Font DICT's, found once
/// with the face. On its first local call the glyph is charged what the
/// reader reads again to find them: the FDSelect entry and that Font and
/// Private DICT (11 and 6 bytes).
#[test]
fn a_cid_keyed_face_with_fd_select_0_is_drawn_and_counted() {
    let glyphs = [op(&[], 14), h_by_subr()];
    let bytes = cff_face(cid_cff(&glyphs, vec![0, 0, 0], &[vec![h_subr()]], 0), 2);
    // The glyph 6, the subroutine 24, the look-up 1 + 11 + 6.
    assert_eq!(cost_of(&bytes, 1, usize::MAX), Ok(48));
    assert_eq!(cost_of(&bytes, 1, 47), Err(GlyphFault::TooComplex));
    assert_h_drawn(&bytes);
}

/// Format 3: glyph 1 is in the second range, of Font DICT 1; Font DICT 0
/// has no subroutines. The ranges read are charged.
#[test]
fn a_cid_keyed_face_with_fd_select_3_is_drawn_and_counted() {
    let glyphs = [op(&[], 14), h_by_subr()];
    let fd_select = vec![3, 0, 2, 0, 0, 0, 0, 1, 1, 0, 2];
    let bytes = cff_face(cid_cff(&glyphs, fd_select, &[vec![], vec![h_subr()]], 0), 2);
    // The glyph 6, the subroutine 24, the look-up 3 + 11 + 6.
    assert_eq!(cost_of(&bytes, 1, usize::MAX), Ok(50));
    assert_h_drawn(&bytes);
}

/// FDSelect ranges are bounded and the ones read charged: at the bound a
/// glyph in the last range is drawn, charged every range; past it the
/// face is refused.
#[test]
fn fd_select_ranges_past_the_bound_are_refused() {
    let glyphs = [op(&[], 14), h_by_subr()];
    let subrs = [vec![h_subr()]];
    let at_bound = cff_face(cid_cff(&glyphs, fd_select_3(MAX_FD_RANGES), &subrs, 0), 2);
    // The glyph 6, the subroutine 24, the ranges 4 097, the DICTs 17.
    assert_eq!(cost_of(&at_bound, 1, usize::MAX), Ok(4_144));
    assert_h_drawn(&at_bound);
    let past = cid_cff(&glyphs, fd_select_3(MAX_FD_RANGES + 1), &subrs, 0);
    assert_refused_as_too_large(&cff_face(past, 2));
}

/// A Private DICT is bounded, name-keyed or CID-keyed: at the bound the
/// face draws, past it it is refused.
#[test]
fn an_oversized_private_dict_is_refused() {
    let glyphs = [op(&[], 14), h_glyph()];
    let at_bound = cff_padded(&glyphs, &[], &[], MAX_DICT_BYTES - 6);
    assert_h_drawn(&cff_face(at_bound, 2));
    let past = cff_padded(&glyphs, &[], &[], MAX_DICT_BYTES - 4);
    assert_refused_as_too_large(&cff_face(past, 2));
    let glyphs = [op(&[], 14), h_by_subr()];
    let subrs = [vec![h_subr()]];
    let at_bound = cid_cff(&glyphs, vec![0, 0, 0], &subrs, MAX_DICT_BYTES - 6);
    assert_h_drawn(&cff_face(at_bound, 2));
    let past = cid_cff(&glyphs, vec![0, 0, 0], &subrs, MAX_DICT_BYTES - 4);
    assert_refused_as_too_large(&cff_face(past, 2));
}

/// Glyph 1 of a face of `glyph` and the local and global subroutines
/// `subrs` and `gsubrs`: what the count gives for it, with the reader
/// stopping in it with an error and the string drawn from it refused.
fn counted_where_the_reader_stops(glyph: Vec<u8>, gsubrs: &[Vec<u8>], subrs: &[Vec<u8>]) -> usize {
    let bytes = cff_face(cff(&[op(&[], 14), glyph], gsubrs, subrs), 2);
    let face = Face::parse(&bytes, 0).expect("the built face parses");
    let table = face.tables().cff.expect("the reader's CFF table");
    assert!(table.outline(GlyphId(1), &mut Steps(0)).is_err());
    let drawn = draw_glyphs(&bytes, 0, source(1.0));
    assert_eq!(drawn.err(), Some(GlyphFault::MalformedOutline));
    cost_of(&bytes, 1, usize::MAX).expect("counted")
}

/// A number cut short ends the walk where it ends the reader's: the move
/// 3, the cut number 1.
#[test]
fn a_number_cut_short_ends_the_walk() {
    for cut in [vec![28, 0], vec![255, 0, 0, 0], vec![247]] {
        let glyph = [op(&[100, 0], 21), cut.clone()].concat();
        let counted = counted_where_the_reader_stops(glyph, &[], &[]);
        assert_eq!(counted, 4, "{cut:?}");
    }
}

/// A call to a subroutine past the last, or below the first, ends the
/// walk, local or global: the move 3, the operand 1, the call 1.
#[test]
fn a_subroutine_that_is_not_there_ends_the_walk() {
    let (gsubrs, subrs) = ([h_subr()], [h_subr()]);
    // One subroutine, biased by 107: 5 is past it, -108 gives -1.
    for (n, call) in [(5 - 107, 29), (-108, 29), (5 - 107, 10), (-108, 10)] {
        let glyph = [op(&[100, 0], 21), op(&[n], call), vec![14]].concat();
        let counted = counted_where_the_reader_stops(glyph, &gsubrs, &subrs);
        assert_eq!(counted, 5, "operand {n}, operator {call}");
    }
}

/// 48 operands are read; a 49th ends the walk, as it ends the reader's.
#[test]
fn a_49th_operand_ends_the_walk() {
    let glyph = [op(&[100, 0], 21), op(&[10; 48], 5), vec![14]].concat();
    let bytes = cff_face(cff(&[op(&[], 14), glyph], &[], &[]), 2);
    // The move 3, the operands 48 and the line 1, the end 1.
    assert_eq!(cost_of(&bytes, 1, usize::MAX), Ok(53));
    assert!(draw_glyphs(&bytes, 0, source(1.0)).is_ok());
    let glyph = [op(&[100, 0], 21), op(&[10; 49], 5), vec![14]].concat();
    // The move 3, the operands 48 and the 49th 1.
    assert_eq!(counted_where_the_reader_stops(glyph, &[], &[]), 52);
}

/// `levels` global subroutines, each calling the next; the last draws the
/// "H"'s lines.
fn nested(levels: i32) -> Vec<Vec<u8>> {
    let call = |level: i32| [op(&[level + 1 - 107], 29), vec![11]].concat();
    let last = levels - 1;
    (0..last).map(call).chain([h_subr()]).collect()
}

/// Calls nest ten deep, as the reader follows them: a glyph whose lines
/// are ten calls down is drawn and counted whole, one eleven down ends the
/// walk at the eleventh call.
#[test]
fn calls_nest_ten_deep_and_no_deeper() {
    let glyph = [op(&[100, 0], 21), op(&[-107], 29), vec![14]].concat();
    let bytes = cff_face(cff(&[op(&[], 14), glyph.clone()], &nested(10), &[]), 2);
    // The glyph 6, nine calling subroutines 3 each, the last 24.
    assert_eq!(cost_of(&bytes, 1, usize::MAX), Ok(57));
    assert_h_drawn(&bytes);
    // The glyph's move and call 5, ten subroutines' operand and call 2
    // each: the tenth's call is the eleventh level.
    assert_eq!(counted_where_the_reader_stops(glyph, &nested(11), &[]), 25);
}

/// A hint mask whose bytes run past the glyph's end ends the walk there,
/// read no further: the stem 3, the mask 1.
#[test]
fn a_hint_mask_past_the_end_ends_the_walk() {
    let glyph = [op(&[0, 700], 18), vec![19]].concat();
    assert_eq!(counted_where_the_reader_stops(glyph, &[], &[]), 4);
}

/// An "H" over the count's bound is not walked for the cap height, though
/// the reader would draw it 7000 high: the height is then the em's share
/// (0.7 of 1000), not the "H"'s top.
#[test]
fn the_cap_height_walks_no_h_the_count_refuses() {
    let climb = op(&[0, 1], 5).repeat(7_000);
    let glyph = [op(&[100, 0], 21), climb, vec![14]].concat();
    let bytes = cff_face(cff(&[op(&[], 14), glyph], &[], &[]), 2);
    let face = Face::parse(&bytes, 0).expect("the built face parses");
    let table = face.tables().cff.expect("the reader's CFF table");
    let top = table.outline(GlyphId(1), &mut Steps(0)).map(|r| r.y_max);
    assert_eq!(top, Ok(7_000), "the reader draws it");
    let too_complex = Err(GlyphFault::TooComplex);
    assert_eq!(cost_of(&bytes, 1, usize::MAX), too_complex);
    let outlines = FaceOutlines::read(&face).expect("CFF outlines");
    assert!((outlines.cap_height - 700.0).abs() < 1e-9, "{outlines:?}");
}
