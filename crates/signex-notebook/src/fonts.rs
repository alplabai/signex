//! The fonts a notebook compiles with, embedded from `fonts/` next to their
//! licences. typst-assets' own font set is not used: it carries
//! NewCM10-Regular, which is GPL-3.0-or-later (#3081). Every font here is
//! under a permissive font licence named by [`BundledFont::licence`].

/// One embedded font file.
pub(crate) struct BundledFont {
    /// The file name in `crates/signex-notebook/fonts/`.
    pub(crate) file: &'static str,
    /// The licence text shipped with it, in the same folder.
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
