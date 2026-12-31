//! The face and size a sheet symbol or sheet entry text is exported in
//! (#4400). An unset font keeps the face and size the text always had.

use signex_types::schematic::SheetTextFont;

use super::family::project_alias_for_family;
use super::labels::label_size_pt;
use crate::pdf::PdfOptions;
use crate::pdf::layout::PageTransform;

/// The alias of `font`: `default_alias` while it names no family and no
/// style, else the face the text takes on a sheet whose default is
/// `document_family`: a project face of `opts` (#4410), else a bundled one.
pub(super) fn sheet_text_alias(
    font: &SheetTextFont,
    document_family: Option<&str>,
    default_alias: &'static str,
    opts: &PdfOptions,
) -> &'static str {
    if !font.names_a_face() {
        return default_alias;
    }
    project_alias_for_family(
        &opts.project_faces,
        (font.family.as_deref(), document_family),
        default_alias,
        font.style.face(),
    )
}

/// The em size of `font` drawn in `alias`; `default_size` while it has no
/// size of its own.
pub(super) fn sheet_text_size(
    font: &SheetTextFont,
    default_size: f32,
    alias: &str,
    xform: &PageTransform,
    opts: &PdfOptions,
) -> f32 {
    match font.size {
        Some(mm) => label_size_pt(mm, xform.mm_to_unit, opts, alias),
        None => default_size,
    }
}
