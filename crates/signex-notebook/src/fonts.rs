//! The fonts a notebook compiles with, embedded from `fonts/` next to their
//! licences. typst-assets' own font set is not used: it carries
//! NewCM10-Regular, which is GPL-3.0-or-later (#3081). Every font here is
//! under a permissive font licence named by [`BundledFont::licence`].

/// One embedded font file.
pub(crate) struct BundledFont {
    /// The file name in `crates/signex-notebook/fonts/`; a timing diagram
    /// picks its faces by it (`note/svg_drawing.rs`).
    pub(crate) file: &'static str,
    /// The licence text shipped with it, in the same folder.
    #[cfg_attr(not(test), expect(dead_code, reason = "read by the licence test"))]
    pub(crate) licence: &'static str,
    /// The font data.
    pub(crate) data: &'static [u8],
}

const OFL_LIBERTINUS: &str = "OFL-LibertinusSerif.md";
const GUST_NEW_CM: &str = "GUST-NewComputerModern.md";
const BITSTREAM_VERA: &str = "BitstreamVera-DejaVuSansMono.md";

macro_rules! font {
    ($file:literal, $licence:expr) => {
        BundledFont {
            file: $file,
            licence: $licence,
            data: include_bytes!(concat!("../fonts/", $file)),
        }
    };
}

/// Libertinus Serif is the page text, New Computer Modern Math is Typst's
/// default math font, DejaVu Sans Mono is the package's monospace.
pub(crate) const BUNDLED_FONTS: [BundledFont; 13] = [
    font!("LibertinusSerif-Regular.otf", OFL_LIBERTINUS),
    font!("LibertinusSerif-Bold.otf", OFL_LIBERTINUS),
    font!("LibertinusSerif-Italic.otf", OFL_LIBERTINUS),
    font!("LibertinusSerif-BoldItalic.otf", OFL_LIBERTINUS),
    font!("LibertinusSerif-Semibold.otf", OFL_LIBERTINUS),
    font!("LibertinusSerif-SemiboldItalic.otf", OFL_LIBERTINUS),
    // The order typst-assets lists them in, so font selection is unchanged.
    font!("NewCMMath-Bold.otf", GUST_NEW_CM),
    font!("NewCMMath-Book.otf", GUST_NEW_CM),
    font!("NewCMMath-Regular.otf", GUST_NEW_CM),
    font!("DejaVuSansMono-Bold.ttf", BITSTREAM_VERA),
    font!("DejaVuSansMono-BoldOblique.ttf", BITSTREAM_VERA),
    font!("DejaVuSansMono-Oblique.ttf", BITSTREAM_VERA),
    font!("DejaVuSansMono.ttf", BITSTREAM_VERA),
];

/// The file names of the DejaVu Sans Mono faces: every text of a sheet
/// timing diagram is shaped in them (#3522, Q-S9).
pub(crate) const DEJAVU_SANS_MONO_PREFIX: &str = "DejaVuSansMono";

#[cfg(test)]
mod tests {
    use std::path::Path;

    /// Every embedded font ships with its licence text, both in `fonts/`,
    /// and no font comes from outside that folder (#3081).
    #[test]
    fn every_bundled_font_has_its_licence_beside_it() {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("fonts");
        for font in &super::BUNDLED_FONTS {
            assert!(dir.join(font.file).is_file(), "{} is missing", font.file);
            let licence = dir.join(font.licence);
            assert!(licence.is_file(), "{}: no {}", font.file, font.licence);
            assert!(!font.data.is_empty(), "{} is empty", font.file);
        }
    }
}
