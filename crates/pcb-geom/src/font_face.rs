//! Opening a face of a font file nobody vetted (#4383): a project's font
//! may come with someone else's project, so its header is checked before
//! the font parser reads it.

/// Whether every face offset a collection header counts lies in `bytes`:
/// the `numFonts` (a big-endian u32 at offset 8 of a `ttcf` file) times four
/// bytes fit after the 12-byte header. Bytes that are not a collection pass.
/// The font parser reads the whole offset array before it picks one face,
/// and a count past the file breaks its range checks.
pub fn collection_offsets_fit(bytes: &[u8]) -> bool {
    if !bytes.starts_with(b"ttcf") {
        return true;
    }
    let Some(&[a, b, c, d]) = bytes.get(8..12) else {
        return false;
    };
    let count = u64::from(u32::from_be_bytes([a, b, c, d]));
    let room = (bytes.len() as u64).saturating_sub(12);
    count.saturating_mul(4) <= room
}

/// Face `index` of `bytes`; `None` for bytes that are no font, and for a
/// collection whose header counts more faces than the file holds.
pub(crate) fn parse_face(bytes: &[u8], index: u32) -> Option<ttf_parser::Face<'_>> {
    if !collection_offsets_fit(bytes) {
        return None;
    }
    ttf_parser::Face::parse(bytes, index).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A `ttcf` header counting u32::MAX faces in a 12-byte file.
    const CRAFTED: [u8; 12] = [
        0x74, 0x74, 0x63, 0x66, 0x00, 0x01, 0x00, 0x00, 0xFF, 0xFF, 0xFF, 0xFF,
    ];

    #[test]
    fn a_collection_counting_more_faces_than_it_holds_is_not_parsed() {
        assert!(!collection_offsets_fit(&CRAFTED));
        assert!(parse_face(&CRAFTED, 0).is_none());
        assert!(parse_face(&CRAFTED, 1).is_none());
        // Cut short before the count: no count, no faces.
        assert!(!collection_offsets_fit(&CRAFTED[..10]));
    }

    #[test]
    fn a_count_the_file_holds_and_plain_bytes_pass() {
        let mut two = CRAFTED.to_vec();
        two[8..12].copy_from_slice(&2u32.to_be_bytes());
        assert!(!collection_offsets_fit(&two), "no room for the offsets yet");
        two.extend_from_slice(&[0; 8]);
        assert!(collection_offsets_fit(&two));
        assert!(collection_offsets_fit(b"not a collection"));
        assert!(collection_offsets_fit(&[]));
    }
}
