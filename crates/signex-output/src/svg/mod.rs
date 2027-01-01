//! Schematic -> SVG path-based intermediate context.
//!
//! This module is the canonical geometry bridge:
//! schematic page -> SVG path elements -> PDF / preview backends.

use std::collections::HashMap;

use signex_types::markup::{ExpressionEvalContext, evaluate_expressions};
use signex_types::schematic::FillType;
use tiny_skia::Color;

use crate::pdf::ColourMode;

pub mod block_diagram;
pub mod board;
#[cfg(test)]
mod bus_entry_tests;
mod directives;
mod document;
mod drawings;
mod family;
mod field_texts;
mod geometry;
#[cfg(test)]
mod glyph_height_tests;
mod harness;
mod images;
#[cfg(test)]
mod images_tests;
mod labels;
pub(crate) use labels::{port_flag_area, printed_port_flag};
mod layout_text;
mod markers;
mod not_fitted;
mod note_style;
mod placed_image;
mod repeat_stack;
mod rich_note;
mod sch_table;
mod sheet_entries;
mod sheet_text;
mod symbol_pictures;
#[cfg(test)]
mod symbol_pictures_tests;
mod symbols;
mod text;
mod timing;
#[cfg(test)]
mod timing_tests;
mod wire_style;
pub(crate) use drawings::annotation_extent;
pub use images::{ExportImages, ImageTurn, SvgPicture};
pub(crate) use images::{PictureAxes, decode_rgba};
pub(crate) use layout_text::{label_box, parameter_box, reference_box, value_box};
pub use placed_image::{FILE_NOT_THERE, placed_image_path, verify_placed_image};
pub use symbol_pictures::drawn_images;
#[cfg(test)]
pub(crate) use text::preview_char_cost;
#[cfg(test)]
mod annotation_drawing_tests;
#[cfg(test)]
mod curve_drawing_tests;
#[cfg(test)]
mod drawing_colour_tests;

#[derive(Debug, Clone, Copy)]
pub enum SvgTextAlign {
    Left,
    Center,
    Right,
}

#[derive(Debug, Clone, Copy)]
pub enum SvgTextVAlign {
    Top,
    Center,
    Bottom,
}

#[derive(Debug, Clone, Copy)]
pub struct SvgPoint {
    pub x: f32,
    pub y: f32,
}

#[derive(Debug, Clone)]
pub enum SvgPathCommand {
    MoveTo(SvgPoint),
    LineTo(SvgPoint),
    CubicTo(SvgPoint, SvgPoint, SvgPoint),
    Close,
}

#[derive(Debug, Clone, Copy)]
pub struct SvgStyle {
    /// Stroke opacity, 0.0 to 1.0 (a wire colour's alpha); 1.0 is opaque.
    pub stroke_alpha: f32,
    pub stroke_rgb: Option<(f32, f32, f32)>,
    pub fill_rgb: Option<(f32, f32, f32)>,
    pub stroke_width: f32,
}

#[derive(Debug, Clone)]
pub enum SvgElement {
    Path {
        commands: Vec<SvgPathCommand>,
        style: SvgStyle,
    },
    Text {
        x: f32,
        y: f32,
        font_alias: &'static str,
        size_pt: f32,
        align: SvgTextAlign,
        v_align: SvgTextVAlign,
        rotation_deg: f32,
        fill_rgb: (f32, f32, f32),
        text: String,
    },
    /// A placed image's pixels (#1116): its top-left corner and size in
    /// page units. An SVG picture is drawn as paths instead. A placed
    /// part's picture (#4373) is flipped and turned in this box by `turn`.
    Image {
        x: f32,
        y: f32,
        width: f32,
        height: f32,
        turn: Option<ImageTurn>,
        /// 0.0 to 1.0.
        opacity: f32,
        picture: std::sync::Arc<SvgPicture>,
    },
}

#[derive(Debug, Clone)]
pub struct SvgRenderContext {
    pub width: f32,
    pub height: f32,
    pub elements: Vec<SvgElement>,
    /// The page's paper colour (the sheet's own, else the theme's), which
    /// Black & White maps against.
    pub paper: (f32, f32, f32),
    /// Rich notes printed as their source because their compile did not run
    /// to its end (#3248).
    pub unfinished_notes: usize,
    /// Timing diagrams whose source did not draw, printed greyed (#3522).
    pub broken_timing: Vec<crate::timing::BrokenTiming>,
    /// The project faces the texts' `P` aliases name (#4410), which the
    /// raster outlines them in.
    pub project_faces: crate::ProjectFaces,
}

pub struct SvgEvaluatorInputs<'a> {
    pub global_refdes: &'a HashMap<String, String>,
    pub net_name_by_symbol_pin: &'a HashMap<String, HashMap<String, String>>,
    pub cell: &'a str,
    /// Resolves `${TOKEN}` special strings in text notes, the same context
    /// the title block resolves with. `None` leaves the text as stored.
    pub special_strings: Option<&'a crate::SubstitutionContext<'a>>,
    /// The project's variant settings, which decide over the sheets which
    /// parts draw as not fitted (#1294). `None` reads the sheets alone.
    pub variant_settings: Option<&'a signex_types::project::VariantSettings>,
    /// The fit of every part of the export, decided across its sheets as
    /// the BOM decides it (`ExpressionTables::placed_fits`). `None` decides
    /// each page on its own.
    pub placed_fits: Option<&'a crate::PlacedFits>,
    /// The values the printed variant gives parts in place of their own
    /// (#2948), found at the page's placement. `None` draws the sheets'.
    pub drawn_values: Option<&'a crate::DrawnValues>,
}

fn fill_to_rgb(
    fill: FillType,
    stroke: (f32, f32, f32),
    body_fill: (f32, f32, f32),
) -> Option<(f32, f32, f32)> {
    match fill {
        FillType::None => None,
        // Standard's "Outline" fill means "fill with the stroke
        // colour" — produces solid-shape glyphs like the anode
        // triangle of a diode. "Background" fills with the
        // theme's symbol body tint.
        FillType::Outline => Some(stroke),
        FillType::Background => Some(body_fill),
    }
}

fn normalize_standard_text(input: &str) -> String {
    normalize_standard_text_with_ctx(input, &ExpressionEvalContext::default())
}

fn normalize_standard_text_with_ctx(input: &str, ctx: &ExpressionEvalContext<'_>) -> String {
    // Standard-specific char-escape expansion (`{slash}` → `/`, etc.) was removed
    // in Phase 2.3 of the Apache-clean remediation. Inputs no longer carry
    // those tokens because the main repo no longer parses Standard files.
    evaluate_expressions(input, ctx)
}

/// A symbol's own text tables: its fields as `@{name}` variables, and its
/// uuid as its designator for `${refdes:<uuid>}`. The page and ERC's text
/// boxes (#3665) read a symbol's texts over these, through
/// [`symbol_eval_ctx`].
fn symbol_text_tables(
    sym: &signex_types::schematic::Symbol,
) -> (HashMap<String, String>, HashMap<String, String>) {
    let vars = crate::field_value::symbol_eval_variables(sym);
    let mut refdes = HashMap::new();
    if !sym.uuid.is_nil() && !sym.reference.is_empty() {
        refdes.insert(sym.uuid.to_string(), sym.reference.clone());
    }
    (vars, refdes)
}

/// The context a symbol's own texts are evaluated in: `part` and `refdes`
/// over [`symbol_text_tables`] (or the export's designators), `cell` the
/// export's, none outside one.
fn symbol_eval_ctx<'a>(
    sym: &'a signex_types::schematic::Symbol,
    part: &'a dyn signex_types::variables::Resolver,
    refdes: &'a dyn signex_types::variables::Resolver,
    cell: Option<&'a str>,
) -> ExpressionEvalContext<'a> {
    ExpressionEvalContext {
        current_refdes: (!sym.reference.is_empty()).then_some(sym.reference.as_str()),
        current_value: (!sym.value.is_empty()).then_some(sym.value.as_str()),
        cell,
        at_variables: Some(part),
        refdes_variables: Some(refdes),
        ..ExpressionEvalContext::default()
    }
}

fn rgb_to_color(r: f32, g: f32, b: f32) -> Color {
    Color::from_rgba(r.clamp(0.0, 1.0), g.clamp(0.0, 1.0), b.clamp(0.0, 1.0), 1.0)
        .unwrap_or(Color::BLACK)
}

/// Rec.601 luma — the one luminance the preview and the PDF both use.
pub(crate) fn luma((r, g, b): (f32, f32, f32)) -> f32 {
    0.299 * r + 0.587 * g + 0.114 * b
}

/// How far a colour's luma may sit from the paper's and still print as
/// paper in Black & White.
pub(crate) const BW_PAPER_TOLERANCE: f32 = 0.25;

/// Black & White is black ink on white paper whatever the theme (#1342).
/// A colour close to the theme's paper tone prints as paper (white) and
/// anything else is ink (black). Measuring against the paper rather than a
/// fixed mid-grey cut keeps a dark theme's page white and its light marks
/// solid.
pub(crate) fn map_black_and_white(rgb: (f32, f32, f32), paper: (f32, f32, f32)) -> (f32, f32, f32) {
    if (luma(rgb) - luma(paper)).abs() < BW_PAPER_TOLERANCE {
        (1.0, 1.0, 1.0)
    } else {
        (0.0, 0.0, 0.0)
    }
}

fn map_colour_mode(
    rgb: (f32, f32, f32),
    mode: ColourMode,
    paper: (f32, f32, f32),
) -> (f32, f32, f32) {
    match mode {
        ColourMode::Colour => rgb,
        ColourMode::Grayscale => {
            let y = luma(rgb);
            (y, y, y)
        }
        ColourMode::BlackAndWhite => map_black_and_white(rgb, paper),
    }
}

/// Strokes and text: Black & White draws them black whatever the colour,
/// exactly as the PDF does (`ColourMap::map_stroke_bw`), so a light ink on a
/// light paper stays visible in the preview (#1403). Fills keep the shared
/// paper-relative mapping; the other modes map as for any colour.
fn map_ink_mode(rgb: (f32, f32, f32), mode: ColourMode, paper: (f32, f32, f32)) -> (f32, f32, f32) {
    match mode {
        ColourMode::BlackAndWhite => (0.0, 0.0, 0.0),
        _ => map_colour_mode(rgb, mode, paper),
    }
}

fn pt(x: f32, y: f32) -> SvgPoint {
    SvgPoint { x, y }
}

#[cfg(test)]
mod drawing_placement_tests;
#[cfg(test)]
mod field_texts_tests;
#[cfg(test)]
mod net_class_tests;
#[cfg(test)]
mod sheet_color_tests;
#[cfg(test)]
mod special_string_field_tests;
#[cfg(test)]
mod stroke_rule_tests;

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use signex_types::schematic::{Point, SchematicSheet, Wire};
    use uuid::Uuid;

    use super::*;
    use crate::SheetSnapshot;
    use crate::pdf::PdfOptions;

    fn empty_sheet_snapshot() -> SheetSnapshot {
        SheetSnapshot {
            path: PathBuf::from("test.snxsch"),
            schematic: SchematicSheet {
                paper_size: "A4".to_string(),
                ..Default::default()
            },
            sheet_name: "Sheet1".to_string(),
            sheet_number: 1,
            sheet_count: 1,
            placement: Default::default(),
        }
    }

    fn ink_ctx(paper: (f32, f32, f32), ink: (f32, f32, f32)) -> SvgRenderContext {
        let line = vec![
            SvgPathCommand::MoveTo(pt(2.0, 10.0)),
            SvgPathCommand::LineTo(pt(38.0, 10.0)),
        ];
        let elements = vec![
            SvgElement::Path {
                commands: line,
                style: SvgStyle {
                    stroke_alpha: 1.0,
                    stroke_rgb: Some(ink),
                    fill_rgb: None,
                    stroke_width: 6.0,
                },
            },
            SvgElement::Text {
                x: 2.0,
                y: 30.0,
                font_alias: "F1",
                size_pt: 16.0,
                align: SvgTextAlign::Left,
                v_align: SvgTextVAlign::Center,
                rotation_deg: 0.0,
                fill_rgb: ink,
                text: "HHHH".to_string(),
            },
        ];
        SvgRenderContext {
            width: 40.0,
            height: 40.0,
            elements,
            paper,
            unfinished_notes: 0,
            broken_timing: Vec::new(),
            project_faces: Default::default(),
        }
    }

    /// #1403 - on a light paper a light stroke or text (luma ~0.8, within
    /// the paper tolerance) must still print black in Black & White, as the
    /// PDF does, not vanish as paper.
    #[test]
    fn black_and_white_preview_draws_light_ink_black_on_light_paper() {
        let paper = (
            0xEE as f32 / 255.0,
            0xE8 as f32 / 255.0,
            0xD5 as f32 / 255.0,
        );
        let ink = (0.8, 0.8, 0.8);
        assert!((luma(ink) - luma(paper)).abs() < BW_PAPER_TOLERANCE);
        let px = ink_ctx(paper, ink)
            .rasterize_rgba_with_colour_mode(40, 40, ColourMode::BlackAndWhite)
            .expect("rasterized");
        let at = |x: usize, y: usize| &px[(y * 40 + x) * 4..(y * 40 + x) * 4 + 3];
        assert_eq!(at(20, 10), [0, 0, 0], "stroke must be black");
        let text_has_black = (0..12).any(|row| (0..40).any(|x| at(x, 24 + row) == [0, 0, 0]));
        assert!(text_has_black, "text must be black");
    }

    /// #1403 - a symbol's body tint prints as paper (white) in Black & White
    /// on every built-in theme; a theme whose tint drifted outside the paper
    /// tolerance would print its symbol bodies solid black.
    #[test]
    fn every_builtin_theme_body_fill_prints_as_paper_in_black_and_white() {
        use crate::pdf::SchematicPalette;
        use signex_types::theme::{ThemeId, canvas_colors};
        for id in ThemeId::BUILTINS {
            let palette = SchematicPalette::from(&canvas_colors(*id));
            assert_eq!(
                map_black_and_white(palette.symbol_fill, palette.paper),
                (1.0, 1.0, 1.0),
                "{id:?} body_fill would print black"
            );
            let tint = palette.symbol_body_tint.expect("a body tint");
            assert_eq!(
                map_black_and_white(tint, palette.paper),
                (1.0, 1.0, 1.0),
                "{id:?} body_tint would print black"
            );
        }
    }

    #[test]
    fn svg_document_is_emitted() {
        let mut sheet = empty_sheet_snapshot();
        sheet.schematic.wires.push(Wire {
            uuid: Uuid::now_v7(),
            end: Point::new(25.0, 20.0),
            stroke_width: 0.15,
            ..Default::default()
        });
        let opts = PdfOptions::default();
        let (w_mm, h_mm) = opts.page_size.dimensions_mm(opts.orientation);
        let svg = SvgRenderContext::from_sheet(&sheet, &opts, w_mm, h_mm, 72.0 / 25.4, None);
        assert!(svg.svg_document().starts_with("<svg"));
        assert!(svg.svg_document().contains("<path"));
        assert!(svg.svg_document().contains("</svg>"));
    }

    /// The note drawn by the exporter's rasterizer, which is where the face
    /// is chosen (the SVG text carries no family).
    fn pixels_of_note_in(family: Option<&str>) -> Vec<u8> {
        let mut sheet = empty_sheet_snapshot();
        sheet
            .schematic
            .text_notes
            .push(signex_types::schematic::TextNote {
                uuid: Uuid::from_u128(1),
                text: "Wiggle 0123".to_string(),
                position: Point::new(30.0, 30.0),
                rotation: 0.0,
                font_size: 2.0,
                font_family: family.map(str::to_string),
                style: Default::default(),
                justify_h: Default::default(),
                justify_v: Default::default(),
                locked: false,
                format: Default::default(),
                rich: Default::default(),
                fill: None,
                border_color: None,
                text_color: None,
                author: None,
            });
        let opts = PdfOptions::default();
        let (w_mm, h_mm) = opts.page_size.dimensions_mm(opts.orientation);
        SvgRenderContext::from_sheet(&sheet, &opts, w_mm, h_mm, 96.0 / 25.4, None)
            .rasterize_rgba((w_mm * 96.0 / 25.4) as u32, (h_mm * 96.0 / 25.4) as u32)
            .expect("rasterized")
    }

    /// #510 - the export can only outline the bundled faces, so a family it
    /// cannot embed exports in Iosevka, the same face the canvas falls back
    /// to, and a bundled family exports in its own face.
    #[test]
    fn export_text_follows_a_bundled_family_and_falls_back_to_iosevka() {
        let unset = pixels_of_note_in(None);
        let iosevka = pixels_of_note_in(Some("Iosevka"));
        let unembeddable = pixels_of_note_in(Some("Fira Mono"));
        let roboto = pixels_of_note_in(Some("Roboto"));

        assert!(unembeddable == iosevka, "fallback is the bundled default");
        assert!(iosevka != unset, "an unset note keeps its existing face");
        assert!(
            roboto == unset,
            "notes were Roboto before they could name a family"
        );
    }

    #[test]
    fn can_rasterize_context() {
        let sheet = empty_sheet_snapshot();
        let opts = PdfOptions::default();
        let (w_mm, h_mm) = opts.page_size.dimensions_mm(opts.orientation);
        let svg = SvgRenderContext::from_sheet(&sheet, &opts, w_mm, h_mm, 96.0 / 25.4, None);
        let rgba = svg.rasterize_rgba((w_mm * 96.0 / 25.4) as u32, (h_mm * 96.0 / 25.4) as u32);
        assert!(rgba.is_some());
    }

    fn texts(sheet: &SheetSnapshot) -> Vec<String> {
        let opts = PdfOptions::default();
        let (w_mm, h_mm) = opts.page_size.dimensions_mm(opts.orientation);
        SvgRenderContext::from_sheet(sheet, &opts, w_mm, h_mm, 72.0 / 25.4, None)
            .elements
            .into_iter()
            .filter_map(|e| match e {
                SvgElement::Text { text, .. } => Some(text),
                _ => None,
            })
            .collect()
    }

    /// One file, two placements: each page copy prints the designator its
    /// placement resolves to, not the file's own.
    #[test]
    fn page_copies_print_their_placements_designator() {
        use signex_types::schematic::{InstancePath, Symbol, SymbolInstance, TextProp};
        let at = |n: u128| InstancePath::from_chain(vec![Uuid::from_u128(n)]);
        let entry = |n: u128, reference: &str| SymbolInstance {
            project: String::new(),
            path: at(n).to_string(),
            reference: reference.to_string(),
            unit: 1,
        };
        let mut base = empty_sheet_snapshot();
        base.schematic.symbols.push(Symbol {
            uuid: Uuid::from_u128(7),
            reference: "R1".to_string(),
            ref_text: Some(TextProp {
                position: Point::new(10.0, 10.0),
                rotation: 0.0,
                font_size: 1.27,
                justify_h: Default::default(),
                justify_v: Default::default(),
                hidden: false,
                font_family: None,
                style: Default::default(),
            }),
            instances: vec![entry(1, "R1"), entry(2, "R101")],
            ..Default::default()
        });
        let a = base.clone().for_placement(at(1), "A");
        let b = base.clone().for_placement(at(2), "B");
        assert!(texts(&a).contains(&"R1".to_string()), "{:?}", texts(&a));
        assert!(!texts(&a).contains(&"R101".to_string()));
        assert!(texts(&b).contains(&"R101".to_string()), "{:?}", texts(&b));
        assert!(!texts(&b).contains(&"R1".to_string()));
        assert_eq!(b.sheet_name, "Sheet1 (B)");
        assert_eq!(b.placement, at(2));
    }
}
