//! The print options of a job's PDF and PNG pages, built once for the app's
//! job run and `signex-batch` (#3636), so the two cannot print a page apart.

use std::collections::HashMap;
use std::path::PathBuf;

use signex_types::net_class::NetClassStyle;
use signex_types::schematic::SchematicDefaults;
use uuid::Uuid;

use crate::context::apply_printed_variant;
use crate::cross_ref::PortCrossRefs;
use crate::svg::ExportImages;
use crate::template::Template;
use crate::{ExportContext, PageSize, PdfOptions};

/// The reason a job prints no page: the scope holds no sheet.
pub const NO_PAGE_TO_PRINT: &str = "the project has no page to print";

/// What each caller resolves from its own project state: the net class style
/// per wire and junction, the schematic defaults and the frame template per
/// sheet path, the checked bytes of the placed images already read, and the
/// off-sheet port cross references of the scope's sheet numbering (#3650).
#[derive(Debug, Clone, Default)]
pub struct JobPageInputs {
    pub net_class_styles: HashMap<Uuid, NetClassStyle>,
    pub schematic_defaults: SchematicDefaults,
    pub sheet_templates: HashMap<PathBuf, Template>,
    pub images: ExportImages,
    pub port_cross_refs: PortCrossRefs,
}

/// The scope and print options of every page of `ctx` in `variant`: the first
/// page's paper, the print palette, every page. The scope comes back with the
/// printed variant applied ([`apply_printed_variant`]). `Err` is
/// [`NO_PAGE_TO_PRINT`].
pub fn job_pdf_options(
    ctx: &ExportContext,
    inputs: JobPageInputs,
    variant: &str,
) -> Result<(ExportContext, PdfOptions), String> {
    let Some(first) = ctx.sheets.first() else {
        return Err(NO_PAGE_TO_PRINT.to_string());
    };
    let (sheet_size, sheet_orientation) = first.schematic.sheet_size();
    let (page_size, orientation) = PageSize::from_sheet_size(&sheet_size, sheet_orientation);
    let mut options = PdfOptions {
        page_size,
        orientation,
        net_class_styles: inputs.net_class_styles,
        schematic_defaults: inputs.schematic_defaults,
        sheet_templates: inputs.sheet_templates,
        images: inputs.images,
        port_cross_refs: inputs.port_cross_refs,
        variant: Some(variant.to_string()),
        ..PdfOptions::default()
    };
    let mut ctx = ctx.clone();
    apply_printed_variant(&mut ctx.metadata, &mut options.variant);
    Ok((ctx, options))
}
