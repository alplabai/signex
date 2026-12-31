//! PDF export via `pdf-writer`.
//!
//! See `OUTPUT_PLAN.md` §3. `PdfSurface` (in `surface.rs`) acts as a second
//! render target for the schematic — wires, symbols, labels, title block.
//! Screen (Iced Canvas) and PDF share one source of truth for page layout.
//!
//! ## Fonts
//!
//! Roboto + Iosevka TTFs (see `font.rs`) are embedded as Type0 composite fonts
//! (`embed.rs`): `Identity-H` encoding, a `CIDFontType2` descendant with a
//! `/W` array, and a `/FontFile2` stream subset (`subset.rs`) to the glyphs
//! the document actually shows, plus a `/ToUnicode` CMap so the text stays
//! selectable and searchable. Content streams address fonts through the
//! aliases `/F1`-`/F6` and show text as 2-byte glyph ids.
//!
//! The options, their defaults, the watermark rule, the PDF layers and the
//! bookmark rules are described in docs/PDF_EXPORT.md.

use pdf_writer::{Finish, Name, Pdf, Rect, Ref};
use signex_types::markup::{ExpressionEvalContext, evaluate_expressions};
use signex_types::schematic::SheetOrientation;
use thiserror::Error;

use crate::expression::{ExpressionTables, build_expression_tables, sheet_cell_value};
use crate::template::Template;
use crate::{ExportContext, Exporter, SubstitutionContext};

pub mod block_diagram;
pub mod board;
mod bookmarks;
mod colour;
pub(crate) mod cross_ref;
mod embed;
mod font;
pub(crate) mod frame;
mod images;
pub(crate) mod layout;
mod links;
pub(crate) mod optional_content;
mod page;
mod page_list;
mod page_setup;
pub mod palette;
pub(crate) mod subset;
mod surface;
mod table_links;
pub(crate) mod text_document;
pub(crate) mod variant_tag;
mod watermark;

pub use optional_content::{PdfLayer, PdfLayerVisibility};
pub use page_list::{parse_page_list, parse_page_range};
pub use page_setup::{
    MAX_PAGE_EDGE_MM, MAX_SCALE_PERCENT, MIN_CUSTOM_EDGE_MM, MIN_PRINTABLE_MM, MarginEdge,
    MarginUpdate, PageSetupError, PageSizeKind, PdfScaleMode, parse_custom_edge_mm, parse_mm,
    parse_percent,
};
pub use palette::SchematicPalette;
pub use table_links::{PdfTableLink, pdf_table_links};
pub use watermark::{Watermark, WatermarkPages, WatermarkPlacement, WatermarkText};

use crate::svg::{
    SvgElement, SvgEvaluatorInputs, SvgPathCommand, SvgRenderContext, SvgTextAlign, SvgTextVAlign,
};
use colour::ColourMap;
use embed::{FontUsage, REFS_PER_FONT, write_fonts};
use font::RESERVED_FACES;
use font::{PdfFont, best_alias_for_text, normalize_pdf_text, text_advance_pt};
use surface::{PdfSurface, write_alpha_states};

/// 1 mm in PDF points (1 pt = 1/72 inch).
const MM_TO_PT: f64 = 72.0 / 25.4;

/// The DPI the Export PDF dialog's Medium quality writes to
/// [`PdfOptions::dpi`], and the headless batch export's fixed value.
pub const MEDIUM_QUALITY_DPI: f32 = 300.0;

pub struct PdfExporter;

#[derive(Debug, Clone)]
pub struct PdfOptions {
    pub page_size: PageSize,
    pub orientation: SheetOrientation,
    pub colour_mode: ColourMode,
    pub page_range: PageRange,
    /// The frame template each page draws its frame and title block with,
    /// by [`crate::SheetSnapshot::path`] (#3510); a page not listed draws
    /// [`Template::standard`]. The app fills it from each sheet's
    /// `page_template`.
    pub sheet_templates: std::collections::HashMap<std::path::PathBuf, Template>,
    pub margins: Margins,
    pub scale: PdfScale,
    pub include_title_block: bool,
    /// Render PCB content (when present) in the chosen colour mode.
    /// The schematic-only PDF path ignores this, but it's stored on the
    /// options so the future PCB exporter and the unified Print Preview
    /// modal share one source of truth.
    pub pcb_colour_mode: ColourMode,
    /// DPI hint for raster fallbacks and PDF object resolution. Vector
    /// content doesn't depend on DPI, but rasterized previews and any
    /// embedded image content do; the value seeds `PreviewOptions.dpi`
    /// when set up by the unified preview modal.
    pub dpi: f32,
    /// The printed variant's name for `${VARIANT}` and the sheet bookmark
    /// tag. `None` is Base, which prints no variant name. The
    /// preview/export modal can pin this to a specific variant
    /// without mutating the project's active variant.
    pub variant: Option<String>,
    /// Use "physical structure" expansion: logical sheets expand to
    /// physical sheets named after the variant.
    /// Today it controls the title block's `${VARIANT}` token and
    /// the bookmark sheet titles; full per-instance sheet rewriting
    /// lands once signex-types models per-variant component data.
    pub use_physical_structure: bool,
    /// Per-instance designator/net-label/port rewriting. Today
    /// signex-types stores variants as `Vec<String>` only — there's
    /// no per-variant override map — so these toggles are accepted
    /// and round-tripped but produce no visible difference until
    /// the schema gains per-variant fields. Promote the gating
    /// inside `svg/mod.rs` (designators) and `bookmarks::format_*`
    /// (labels/ports) one-liner-style when that lands.
    pub physical_designators: bool,
    pub physical_net_labels: bool,
    pub physical_ports: bool,
    /// Drops `${SHEETNUMBER}` / `${DOCUMENTNUMBER}` from the title
    /// block when off. Live today via `SubstitutionContext`.
    pub physical_sheet_number: bool,
    pub physical_document_number: bool,
    /// Render schematic chrome elements when set. False hides each
    /// element from the exported PDF: the "Schematics include" checklist.
    ///
    /// Live toggles (renderer honours the value):
    ///   `include_no_erc_markers` (No-ERC directives),
    ///   `include_no_connect_markers` (no-connect X marks),
    ///   `include_notes`,
    ///   `include_parameter_sets` (Net Parameters directives, #2656),
    ///   `include_blankets` (Net Blankets, #2656),
    ///   `include_compile_masks` and `include_diff_pairs` (off by default).
    ///
    /// Dormant toggles — the schematic model has no such object yet, so
    /// these are stored but produce no observable difference today:
    /// `include_probes` (probe markers), `include_collapsed_notes`
    /// (collapsed-note placards). They keep the user's choice until the
    /// object lands; the gating is then one line.
    pub include_no_erc_markers: bool,
    /// Draws the no-connect X marks. Separate from the No-ERC
    /// directive toggle above: they are different schematic objects.
    pub include_no_connect_markers: bool,
    pub include_parameter_sets: bool,
    pub include_probes: bool,
    pub include_blankets: bool,
    /// Compile Masks, as a dotted outline. Off by default.
    pub include_compile_masks: bool,
    /// Differential Pair directives, as two short strokes and their flag.
    /// Off by default.
    pub include_diff_pairs: bool,
    pub include_notes: bool,
    pub include_collapsed_notes: bool,
    /// The sheets' timing diagrams (#3522), as vector with their text as
    /// outlines. On by default.
    pub include_timing_diagrams: bool,
    /// The last source of each timing diagram that drew (#3522): a diagram
    /// whose source no longer reads prints from it, greyed. The app passes
    /// what its canvas last drew; empty prints such a diagram's empty frame.
    pub timing_last_good: crate::timing::TimingLastGood,
    /// Bookmark target zoom level for component / net jumps inside the
    /// PDF reader. Range 0.0 (Far) → 1.0 (Close).
    pub bookmark_zoom: f32,
    /// Emit per-net "Generate Nets Information" bookmarks.
    pub generate_nets_info: bool,
    /// Sub-bookmarks for nets — each toggle scopes which entity
    /// children appear under the per-net bookmark.
    pub bookmark_pins: bool,
    pub bookmark_net_labels: bool,
    pub bookmark_ports: bool,
    /// Pull the Components and Nets groups out from under each sheet to
    /// the top level. With `PartBookmarkOrder::Alphabetical` it governs
    /// the Nets group only (docs/PDF_EXPORT.md, "Bookmarks").
    pub global_bookmarks: bool,
    /// One bookmark per exported sheet. Off, the Components and Nets
    /// groups sit at the top level.
    pub bookmark_sheets: bool,
    /// One bookmark per part, in a Components group.
    pub bookmark_parts: bool,
    /// How the part bookmarks are grouped and ordered.
    pub part_bookmark_order: PartBookmarkOrder,
    /// A text watermark over the chosen pages. `None` draws none.
    pub watermark: Option<Watermark>,
    /// Write PDF layers (optional content groups). `None` writes a flat
    /// PDF.
    pub layers: Option<PdfLayerVisibility>,
    /// Write link annotations: ports to their partners, sheet symbols to
    /// their child pages, parts to web datasheets, text links to their
    /// addresses (#1298). On by default.
    pub links: bool,
    /// Schematic-element colour palette. The unified Print Preview
    /// passes the active theme's `CanvasColors` here so PDF wires /
    /// symbols / labels match the on-screen schematic. Default is
    /// the legacy `SchematicPalette::classic()` (cream paper / dark-
    /// blue wires) so existing direct-export callers keep their
    /// historical look.
    pub palette: SchematicPalette,
    /// Net-class style per wire and junction uuid, resolved by the caller from
    /// the project's class table and the sheets' netlists. Empty (the default)
    /// draws every wire in the palette colour at its own width, solid.
    pub net_class_styles:
        std::collections::HashMap<uuid::Uuid, signex_types::net_class::NetClassStyle>,
    /// The project's resolved defaults for unset widths and sizes (#2026),
    /// the same value the canvas draws with. Built-in by default.
    pub schematic_defaults: signex_types::schematic::SchematicDefaults,
    /// Off-sheet cross references beside Global labels (#1273), derived by
    /// the caller from the stitched project; each entry is a link to its
    /// page. Empty (the default) prints none.
    pub port_cross_refs: crate::cross_ref::PortCrossRefs,
    /// The checked bytes of the placed images' files (#1116), read by the
    /// caller. An image whose file is not here prints as an empty box.
    pub images: crate::svg::ExportImages,
    /// The faces of the project's accepted font files (#4410), from bytes
    /// the caller holds. Empty (the default) draws every text in a bundled
    /// face.
    pub project_faces: crate::ProjectFaces,
    /// Draw a part that is not fitted in `variant` (or marked DNP) greyed
    /// and crossed out, as the canvas does (#1294). The user's "Cross out
    /// not-fitted parts" preference; on by default.
    pub draw_not_fitted: bool,
    /// What compiles the rich notes, within its time limit (#3248). The app
    /// passes its own; the default is the process's shared one.
    pub note_compiler: signex_notebook::note::NoteCompiler,
}

/// How the part bookmarks are grouped.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PartBookmarkOrder {
    /// Under the sheet each part is on, in drawing order.
    #[default]
    BySheet,
    /// One top-level Components group in natural designator order
    /// (R2 before R10).
    Alphabetical,
}

#[derive(Debug, Clone)]
pub struct PdfOutput {
    pub bytes: Vec<u8>,
    pub page_count: usize,
    /// Characters none of the bundled fonts cover. They are drawn as the
    /// font's `.notdef` box; the caller should warn the user. Sorted, unique.
    pub uncovered_chars: Vec<char>,
    /// The image files whose picture could not be embedded and printed as an
    /// empty box (#3249); the caller should warn the user. Sorted, unique.
    pub blank_images: Vec<String>,
    /// The table rows written as links to their sheet's page (#2663).
    pub table_links: Vec<PdfTableLink>,
    /// Rich notes printed as their source because their compile was stopped
    /// at its limit or found no free slot (#3248); the caller should warn.
    pub unfinished_notes: usize,
    /// Timing diagrams whose source did not draw, printed greyed (#3522),
    /// in page order; the export summary lists them.
    pub broken_timing_diagrams: Vec<crate::timing::BrokenTiming>,
    /// The families (trimmed, lower case) the exported texts are in whose
    /// project file the export could not draw from (#4410), or drew from
    /// otherwise than the text's cut asks, each pair once with why
    /// ([`crate::ProjectFaces::undrawn_in`]). The caller should say so.
    pub undrawn_fonts: Vec<(String, crate::UndrawnFont)>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum PageSize {
    IsoA0,
    IsoA1,
    IsoA2,
    IsoA3,
    IsoA4,
    IsoA5,
    IsoB5,
    AnsiA,
    AnsiB,
    AnsiC,
    AnsiD,
    AnsiE,
    UsLetter,
    UsLegal,
    Tabloid,
    Custom { width_mm: f64, height_mm: f64 },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ColourMode {
    Colour,
    Grayscale,
    BlackAndWhite,
}

#[derive(Debug, Clone)]
pub enum PageRange {
    All,
    Current,
    Specific(Vec<usize>),
    Range(usize, usize),
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Margins {
    pub top_mm: f64,
    pub right_mm: f64,
    pub bottom_mm: f64,
    pub left_mm: f64,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum PdfScale {
    FitToPage,
    OneToOne,
    Percent(f64),
}

impl Default for PdfOptions {
    fn default() -> Self {
        Self {
            page_size: PageSize::IsoA4,
            orientation: SheetOrientation::Landscape,
            colour_mode: ColourMode::Colour,
            page_range: PageRange::All,
            sheet_templates: std::collections::HashMap::new(),
            margins: Margins {
                top_mm: 10.0,
                right_mm: 10.0,
                bottom_mm: 10.0,
                left_mm: 10.0,
            },
            scale: PdfScale::FitToPage,
            include_title_block: true,
            pcb_colour_mode: ColourMode::Colour,
            dpi: 96.0,
            variant: None,
            use_physical_structure: true,
            physical_designators: true,
            physical_net_labels: true,
            physical_ports: true,
            physical_sheet_number: true,
            physical_document_number: true,
            include_no_erc_markers: true,
            include_no_connect_markers: true,
            include_parameter_sets: true,
            include_probes: true,
            include_blankets: true,
            include_compile_masks: false,
            include_diff_pairs: false,
            include_notes: true,
            include_collapsed_notes: false,
            include_timing_diagrams: true,
            timing_last_good: Default::default(),
            bookmark_zoom: 0.5,
            generate_nets_info: true,
            bookmark_pins: true,
            bookmark_net_labels: true,
            bookmark_ports: true,
            global_bookmarks: false,
            bookmark_sheets: true,
            bookmark_parts: true,
            part_bookmark_order: PartBookmarkOrder::BySheet,
            watermark: None,
            layers: None,
            links: true,
            palette: SchematicPalette::classic(),
            net_class_styles: std::collections::HashMap::new(),
            schematic_defaults: Default::default(),
            port_cross_refs: Default::default(),
            images: Default::default(),
            project_faces: Default::default(),
            draw_not_fitted: true,
            note_compiler: Default::default(),
        }
    }
}

#[derive(Debug, Error)]
pub enum PdfError {
    #[error("no sheets in export context")]
    NoSheets,

    #[error("page range references sheet {0} but project only has {1} sheets")]
    OutOfRange(usize, usize),

    /// A sheet number inside the project's count that no exported page
    /// prints (a gap, or a page left out of the export).
    #[error("page range references sheet {0}, which no exported page prints")]
    NotPrinted(usize),

    #[error("font subsetting failed: {0}")]
    Font(String),

    /// MD-29: PDF Ref is `i32` so a project with billions of sheets
    /// would silently wrap to a negative id. We bail out before
    /// allocating any refs to keep the output well-formed.
    #[error("project has {0} pages — exceeds the safe PDF Ref id limit")]
    TooManyPages(usize),
}

impl Exporter for PdfExporter {
    type Options = PdfOptions;
    type Output = PdfOutput;
    type Error = PdfError;

    fn export(
        &self,
        ctx: &ExportContext,
        opts: &Self::Options,
    ) -> Result<Self::Output, Self::Error> {
        if ctx.sheets.is_empty() {
            return Err(PdfError::NoSheets);
        }

        let sheet_indices =
            resolve_page_range(&opts.page_range, &ctx.sheets, ctx.current_sheet_index())?;
        let expr_tables = build_expression_tables(&ctx.sheets, ctx.netlist.as_ref())
            .with_placed_fits(ctx, opts.variant.as_deref(), opts.draw_not_fitted)
            .with_drawn_values(ctx, opts.variant.as_deref());
        let (page_w_mm, page_h_mm) = opts.page_size.dimensions_mm(opts.orientation);
        let page_w_pt = (page_w_mm * MM_TO_PT) as f32;
        let page_h_pt = (page_h_mm * MM_TO_PT) as f32;

        let mut pdf = Pdf::new();

        let catalog_id = Ref::new(1);
        let page_tree_id = Ref::new(2);

        // MD-29: bound the page count up front so the `usize → i32` cast
        // below cannot overflow into a negative `Ref` id. Each sheet
        // claims one page Ref + one content Ref; reserve headroom for
        // fonts, outline root, and per-bookmark refs by leaving an
        // ample margin under `i32::MAX`.
        let max_sheets = (i32::MAX as usize) / 4;
        if sheet_indices.len() > max_sheets {
            return Err(PdfError::TooManyPages(sheet_indices.len()));
        }

        // Reserve one Ref per page, starting at 3 (after catalog + page tree).
        let page_refs: Vec<Ref> = (0..sheet_indices.len())
            .map(|i| Ref::new(3 + i as i32))
            .collect();

        // Reserve content stream Refs after page Refs.
        let content_refs: Vec<Ref> = (0..sheet_indices.len())
            .map(|i| Ref::new(3 + sheet_indices.len() as i32 + i as i32))
            .collect();

        // Reserve REFS_PER_FONT refs per reserved PdfFont variant after the
        // content stream refs. Only the fonts the document uses are written.
        let font_base: i32 = 3 + 2 * sheet_indices.len() as i32;
        let font_ref_count = RESERVED_FACES as i32 * REFS_PER_FONT;

        // Build bookmark items up front so the catalog can decide
        // whether to write `/Outlines` and how many `Ref` slots to
        // reserve for outline-item dicts.
        let pending_bookmarks =
            bookmarks::build_bookmarks(ctx, opts, &sheet_indices, page_w_mm, page_h_mm, page_h_pt);
        let bookmarks_active = !pending_bookmarks.is_empty();
        let outline_root_id = Ref::new(font_base + font_ref_count);
        let bookmark_id_base = outline_root_id.get() + 1;

        // One `/OCG` object per written PDF layer, after the outline items.
        let layer_groups = optional_content::assign_refs(
            &opts.written_layers(),
            bookmark_id_base + pending_bookmarks.len() as i32,
        );

        // One `/Link` annotation per linked table row (#2663), off with the
        // other links.
        let row_links = if opts.links {
            table_links::collect(ctx, opts, &sheet_indices, page_w_mm, page_h_mm, page_h_pt)
        } else {
            Vec::new()
        };

        let mut catalog = pdf.catalog(catalog_id);
        catalog.pages(page_tree_id);
        if bookmarks_active {
            catalog.outlines(outline_root_id);
        }
        if let Some(visibility) = &opts.layers {
            optional_content::write_oc_properties(&mut catalog, &layer_groups, visibility);
        }
        catalog.finish();
        optional_content::write_groups(&mut pdf, &layer_groups);

        pdf.pages(page_tree_id)
            .kids(page_refs.iter().copied())
            .count(page_refs.len() as i32);

        // Build every page's content first: encoding text is what discovers
        // the glyphs each embedded font must carry.
        let mut fonts = FontUsage::with_project(opts.project_faces.clone());
        let mut contents = sheet_indices
            .iter()
            .enumerate()
            .map(|(page_idx, &sheet_idx)| {
                build_page_content(
                    &ctx.sheets[sheet_idx],
                    page_idx,
                    opts,
                    ctx,
                    page_h_pt,
                    &expr_tables,
                    &mut fonts,
                )
            })
            .collect::<Result<Vec<_>, _>>()?;

        // Link annotations (#1298) and the cross-reference entries (#1273),
        // numbered after the layer groups, then the table rows' links
        // (#2663), then the used italic faces (#4394), then the placed
        // images' objects (#1116). Each page has one `/Annots` array holding
        // both kinds of link. Numbering only; the fonts are still written
        // first, so the file's object order is unchanged.
        let page_links = links::page_links(
            ctx,
            opts,
            &sheet_indices,
            (page_w_mm, page_h_mm),
            &mut contents,
        );
        let annot_base =
            bookmark_id_base + pending_bookmarks.len() as i32 + layer_groups.len() as i32;
        let annot_refs = links::assign_refs(&page_links, annot_base);
        let link_base = annot_base + annot_refs.iter().map(Vec::len).sum::<usize>() as i32;
        let extra_font_base = link_base + row_links.len() as i32;
        let embedded = write_fonts(&mut pdf, &fonts, font_base, extra_font_base)?;
        let mut image_objects =
            images::ImageObjects::new(extra_font_base + fonts.extra_ref_count());

        for (idx, content) in contents.iter().enumerate() {
            let content_ref = content_refs[idx];
            pdf.stream(content_ref, &content.bytes);
            let page_images: Vec<Ref> = content
                .images
                .iter()
                .map(|picture| image_objects.object(&mut pdf, picture))
                .collect();

            // Create the page object referencing the content stream.
            let mut page = pdf.page(page_refs[idx]);
            page.parent(page_tree_id)
                .media_box(Rect::new(0.0, 0.0, page_w_pt, page_h_pt))
                .contents(content_ref);
            let mut annotations = annot_refs[idx].clone();
            annotations.extend(table_links::page_annotation_refs(
                &row_links, idx, link_base,
            ));
            if !annotations.is_empty() {
                page.annotations(annotations);
            }

            // /Font resources dict — maps the F1-F6 aliases used in the
            // content streams to the embedded Type0 font objects.
            let mut resources = page.resources();
            let mut font_dict = resources.fonts();
            for f in &embedded {
                font_dict.pair(Name(f.alias.as_bytes()), f.type0);
            }
            font_dict.finish();
            if !page_images.is_empty() {
                let mut x_objects = resources.x_objects();
                for (index, image) in page_images.iter().enumerate() {
                    x_objects.pair(Name(surface::image_name(index).as_bytes()), *image);
                }
                x_objects.finish();
            }
            write_alpha_states(&mut resources, content);
            optional_content::write_page_properties(&mut resources, &layer_groups);
            resources.finish();

            page.finish();
        }
        table_links::write_annotations(&mut pdf, &row_links, link_base, &page_refs);

        // Outline tree must be written after every page Ref has been
        // allocated so /Dest entries can point at concrete pages.
        if bookmarks_active {
            bookmarks::emit_bookmarks(
                &mut pdf,
                &pending_bookmarks,
                outline_root_id,
                bookmark_id_base,
                &page_refs,
                opts,
            );
        }
        links::write_annotations(&mut pdf, &page_links, &annot_refs, &page_refs);

        let bytes = pdf.finish();

        Ok(PdfOutput {
            bytes,
            page_count: page_refs.len(),
            uncovered_chars: fonts.uncovered_chars(),
            blank_images: image_objects.blanks(),
            table_links: row_links,
            unfinished_notes: contents.iter().map(|page| page.unfinished_notes).sum(),
            broken_timing_diagrams: (contents.iter())
                .flat_map(|page| page.broken_timing.iter().cloned())
                .collect(),
            undrawn_fonts: opts.project_faces.undrawn_in(
                (sheet_indices.iter()).filter_map(|&i| ctx.sheets.get(i).map(|s| &s.schematic)),
            ),
        })
    }
}

mod content;
pub(crate) use content::{drawn_text_width_in, drawn_text_width_pt};
#[cfg(test)]
mod cross_ref_tests;
#[cfg(test)]
mod glyph_height_tests;
#[cfg(test)]
mod links_tests;
#[cfg(test)]
mod optional_content_tests;
pub(crate) mod page_range;
#[cfg(test)]
mod page_range_tests;
#[cfg(test)]
mod pin_mark_tests;
#[cfg(test)]
pub(crate) mod symbol_text_style_tests;
#[cfg(test)]
pub(crate) mod tests;
#[cfg(test)]
mod unicode_tests;
#[cfg(test)]
mod watermark_tests;

use content::build_page_content;
use page_range::resolve_page_range;
pub use page_range::{check_page_range, printed_sheet_numbers, printed_sheet_paths};
