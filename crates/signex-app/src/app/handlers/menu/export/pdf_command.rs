//! The page, layer and variant operands of `export_schematic_pdf` (#2610,
//! #2787), read with the Export PDF dialog's own rules: `pages` as the Pages
//! field takes it, `layers` as the PDF Layers list, `variant` as the variant
//! picker. The command itself is `pdf_operands::export_schematic_pdf`.

use std::collections::BTreeSet;
use std::path::Path;

use signex_i18n::{Translatable, ids};
use signex_output::context::{UnknownVariant, printed_variant_name};
use signex_output::{PageRange, PdfLayer, PdfLayerVisibility, parse_page_range};

use crate::app::Signex;

/// The page range `pages` names: `all`, `current`, or sheet numbers and
/// ranges as the Pages box takes them (`1-2, 4`, mockup row 111).
pub(crate) fn page_range_operand(pages: &str) -> Result<PageRange, Translatable> {
    parse_page_range(pages)
        .map_err(|list| Translatable::new(ids::PDF_PREVIEW_COMMAND_BAD_PAGES).arg("value", list))
}

/// The PDF layers `layers` names: `all`, or the ids (`PdfLayer::id`) of the
/// groups visible when the PDF opens; every other group opens hidden.
pub(crate) fn layers_operand(layers: &str) -> Result<PdfLayerVisibility, Translatable> {
    if layers.trim() == "all" {
        return Ok(PdfLayerVisibility::default());
    }
    let mut shown = BTreeSet::new();
    for id in layers.split(',').filter(|id| !id.trim().is_empty()) {
        let layer = PdfLayer::from_id(id).ok_or_else(|| {
            let known: Vec<&str> = PdfLayer::ALL.iter().map(|layer| layer.id()).collect();
            Translatable::new(ids::PDF_PREVIEW_COMMAND_BAD_LAYER)
                .arg("value", id.trim())
                .arg("layers", known.join(", "))
        })?;
        shown.insert(layer);
    }
    if shown.is_empty() {
        return Err(Translatable::new(ids::PDF_PREVIEW_COMMAND_NO_LAYER));
    }
    Ok(PdfLayerVisibility {
        hidden_on_open: PdfLayer::ALL
            .into_iter()
            .filter(|layer| !shown.contains(layer))
            .collect(),
    })
}

impl Signex {
    /// The variant `variant` names for `source`: Base, or one its project
    /// defines; left out, the project's active variant, as the dialog opens.
    pub(super) fn printed_variant(
        &self,
        source: &Path,
        variant: Option<&str>,
    ) -> Result<String, Translatable> {
        printed_variant(self, source, variant)
    }
}

fn printed_variant(
    app: &Signex,
    source: &Path,
    variant: Option<&str>,
) -> Result<String, Translatable> {
    let project = app.document_state.document_project(source);
    printed_variant_name(project.map(|project| &project.data), variant).map_err(
        |UnknownVariant { asked, known }| {
            Translatable::new(ids::PDF_PREVIEW_COMMAND_BAD_VARIANT)
                .arg("variants", known.join(", "))
                .arg("value", asked)
        },
    )
}
