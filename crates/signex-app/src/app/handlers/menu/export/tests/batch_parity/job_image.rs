//! The `JobImage` fixture: the flat project with one placed image whose file
//! is there, built from the flat sheet so no second copy of it is kept.

use std::sync::OnceLock;

use signex_types::image_asset::content_hash;

/// Where the image is, below the project folder.
pub(super) const LOGO_FILE: &str = "assets/images/logo.svg";

/// The placed image: a small SVG.
pub(super) const LOGO: &[u8] =
    br##"<svg xmlns="http://www.w3.org/2000/svg" width="10" height="10"><rect width="10" height="10" fill="#cc0000"/></svg>"##;

const FLAT_SHEET: &[u8] = include_bytes!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../signex-batch/tests/fixtures/flat/main.snxsch"
));

/// The first table that follows the sheet's title block in the flat sheet;
/// the image goes in front of it.
const BEFORE: &str = "[extras.sheet.lib_symbols.\"Connector:Conn_01x02#b6181923\"]";

/// The flat sheet with one image placed from [`LOGO_FILE`].
pub(super) fn sheet() -> &'static [u8] {
    static SHEET: OnceLock<Vec<u8>> = OnceLock::new();
    SHEET.get_or_init(|| {
        let text = String::from_utf8(FLAT_SHEET.to_vec()).expect("the flat sheet is UTF-8");
        let image = format!(
            "[[extras.sheet.images]]\nuuid = \"e3641000-0000-4000-8000-000000000002\"\n\
             width = 20.0\nheight = 10.0\nfile = \"{LOGO_FILE}\"\nhash = \"{}\"\n\n\
             [extras.sheet.images.position]\nx = 25.4\ny = 25.4\n\n",
            content_hash(LOGO)
        );
        assert!(text.contains(BEFORE), "the flat sheet changed");
        text.replacen(BEFORE, &format!("{image}{BEFORE}"), 1)
            .into_bytes()
    })
}
