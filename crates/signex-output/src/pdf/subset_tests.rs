//! #4410: the bounds the subsetter keeps to, since a project font file is
//! untrusted. The fonts are built here (`crate::test_font`).

use super::*;
use crate::test_font::{SIMPLE, composite, font, respanned, span};

/// The subset of `keep` from `data`, and what `keep` grew to.
fn subset(data: &[u8], keep: &[u16]) -> (Result<Vec<u8>, String>, Vec<u16>) {
    let mut keep = keep.to_vec();
    let made = subset_truetype(data, &mut keep);
    (made, keep)
}

#[test]
fn a_glyph_naming_itself_is_kept_once() {
    let me = composite(&[1]);
    let data = font(&[&[], &me], Vec::new());

    let (made, keep) = subset(&data, &[0, 1]);
    assert!(made.is_ok(), "{made:?}");
    assert_eq!(keep, [0, 1], "the kept set stops the loop");
}

#[test]
fn two_glyphs_naming_each_other_are_kept_once_each() {
    let (one, two) = (composite(&[2]), composite(&[1]));
    let data = font(&[&[], &one, &two], Vec::new());

    let (made, keep) = subset(&data, &[0, 1]);
    assert!(made.is_ok(), "{made:?}");
    assert_eq!(keep, [0, 1, 2], "the component is added once, then stops");
}

/// The glyph data read may be twice the font's own, not more: glyph 1 is
/// all of it, so keeping it twice reads twice the data and three times
/// is refused.
#[test]
fn reading_past_twice_the_glyph_data_is_refused() {
    let data = font(&[&[], &SIMPLE], Vec::new());

    assert!(subset(&data, &[0, 1, 1]).0.is_ok(), "twice the data");
    let (made, _) = subset(&data, &[0, 1, 1, 1]);
    assert_eq!(
        made,
        Err("glyph data larger than the font's own".to_string())
    );
}

/// A table record may span the whole file; the tables besides the glyph
/// data then hold more bytes than the file and the font is refused.
#[test]
fn tables_overlapping_past_the_file_size_are_refused() {
    let prep = (Tag::from_bytes(b"prep"), vec![0u8; 8]);
    let data = font(&[&[], &SIMPLE], vec![prep]);
    assert!(subset(&data, &[0, 1]).0.is_ok(), "control: the sound font");

    let whole = u32::try_from(data.len()).expect("a length");
    let spanning = respanned(&data, b"prep", 0, whole);
    assert_eq!(span(&spanning, b"prep"), (0, whole));
    let (made, _) = subset(&spanning, &[0, 1]);
    assert_eq!(
        made,
        Err("font tables larger than the font file".to_string())
    );
}
