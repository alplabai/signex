//! The printed variant's tag (#3152, mockup row 59 a): a page printed for a
//! named variant carries its name in a small outlined box in the top-left
//! corner, as the canvas corner tag shows it on screen, so a printout or a
//! print preview says which variant it shows. Base prints none. The PDF page
//! and the print-preview raster draw it from the same elements; the rule is
//! in docs/PDF_EXPORT.md, "Variant tag".

use super::*;
use crate::svg::{SvgPoint, SvgStyle};

/// Font size of the name.
const TEXT_MM: f64 = 2.5;
/// Height of the box.
const HEIGHT_MM: f64 = 5.0;
/// Room between the box's edge and its dot or name.
const PAD_MM: f64 = 1.5;
/// Diameter of the dot before the name.
const DOT_MM: f64 = 1.6;
/// Room between the dot and the name.
const GAP_MM: f64 = 1.0;
/// Smallest distance from the page edge, for a page with no margins.
const INSET_MM: f64 = 2.0;
/// Width of the box's outline.
const LINE_MM: f64 = 0.2;
/// Bezier handle length for a quarter circle, as a share of the radius.
const KAPPA: f64 = 0.552_284_75;

/// The name the page prints in its tag: the printed variant, unless it is
/// Base or empty.
fn tagged_variant(opts: &PdfOptions) -> Option<&str> {
    opts.variant
        .as_deref()
        .map(str::trim)
        .filter(|name| !name.is_empty() && !signex_types::project::is_base_variant(name))
}

/// The tag's elements in page units (`units_per_mm` to the mm, top-left
/// origin, Y down): the box, the dot and the name, in the sheet border's
/// ink over the paper colour. None for Base. The box sits in the top margin
/// at the left margin, or `INSET_MM` from the corner when the margins have
/// no room for it.
pub(crate) fn variant_tag_elements(opts: &PdfOptions, units_per_mm: f64) -> Vec<SvgElement> {
    let Some(name) = tagged_variant(opts) else {
        return Vec::new();
    };
    let text = normalize_pdf_text(name);
    let alias = best_alias_for_text(PdfFont::RobotoRegular.alias(), &text);
    let u = |mm: f64| (mm * units_per_mm) as f32;
    let size = u(TEXT_MM);
    let text_w_mm = f64::from(text_advance_pt(alias, &text, size)) / units_per_mm;
    let width_mm = PAD_MM + DOT_MM + GAP_MM + text_w_mm + PAD_MM;
    let left_mm = opts.margins.left_mm.max(INSET_MM);
    let top_mm = ((opts.margins.top_mm - HEIGHT_MM) / 2.0).max(INSET_MM);
    let ink = opts.palette.sheet_border;
    let at = |x: f64, y: f64| SvgPoint { x: u(x), y: u(y) };
    let (right, bottom) = (left_mm + width_mm, top_mm + HEIGHT_MM);
    let outline = SvgElement::Path {
        commands: vec![
            SvgPathCommand::MoveTo(at(left_mm, top_mm)),
            SvgPathCommand::LineTo(at(right, top_mm)),
            SvgPathCommand::LineTo(at(right, bottom)),
            SvgPathCommand::LineTo(at(left_mm, bottom)),
            SvgPathCommand::Close,
        ],
        style: SvgStyle {
            stroke_alpha: 1.0,
            stroke_rgb: Some(ink),
            fill_rgb: Some(opts.palette.paper),
            stroke_width: u(LINE_MM),
        },
    };
    let middle_y = top_mm + HEIGHT_MM / 2.0;
    let dot = SvgElement::Path {
        commands: circle(left_mm + PAD_MM + DOT_MM / 2.0, middle_y, DOT_MM / 2.0, &at),
        style: SvgStyle {
            stroke_alpha: 1.0,
            stroke_rgb: None,
            fill_rgb: Some(ink),
            stroke_width: 0.0,
        },
    };
    let label = SvgElement::Text {
        x: u(left_mm + PAD_MM + DOT_MM + GAP_MM),
        y: u(middle_y),
        font_alias: alias,
        size_pt: size,
        align: SvgTextAlign::Left,
        v_align: SvgTextVAlign::Center,
        rotation_deg: 0.0,
        fill_rgb: ink,
        text,
    };
    vec![outline, dot, label]
}

/// A circle of radius `r` about (`cx`, `cy`) in mm, as four Bezier quarters.
fn circle(cx: f64, cy: f64, r: f64, at: &impl Fn(f64, f64) -> SvgPoint) -> Vec<SvgPathCommand> {
    let k = r * KAPPA;
    vec![
        SvgPathCommand::MoveTo(at(cx + r, cy)),
        SvgPathCommand::CubicTo(at(cx + r, cy + k), at(cx + k, cy + r), at(cx, cy + r)),
        SvgPathCommand::CubicTo(at(cx - k, cy + r), at(cx - r, cy + k), at(cx - r, cy)),
        SvgPathCommand::CubicTo(at(cx - r, cy - k), at(cx - k, cy - r), at(cx, cy - r)),
        SvgPathCommand::CubicTo(at(cx + k, cy - r), at(cx + r, cy - k), at(cx + r, cy)),
        SvgPathCommand::Close,
    ]
}

#[cfg(test)]
mod tests {
    use super::super::optional_content_tests::page_ops;
    use super::super::tests::sample_ctx;
    use super::*;

    fn printed(variant: Option<&str>) -> PdfOptions {
        PdfOptions {
            variant: variant.map(str::to_string),
            include_title_block: false,
            ..PdfOptions::default()
        }
    }

    fn tag_text(elements: &[SvgElement]) -> Option<&str> {
        elements.iter().find_map(|element| match element {
            SvgElement::Text { text, .. } => Some(text.as_str()),
            _ => None,
        })
    }

    /// A named variant prints its name; Base, an empty name and no variant
    /// print no tag.
    #[test]
    fn only_a_named_variant_prints_a_tag() {
        let lite = variant_tag_elements(&printed(Some("Lite")), MM_TO_PT);
        assert_eq!(tag_text(&lite), Some("Lite"));
        for none in [None, Some("Base"), Some("base"), Some("  ")] {
            assert!(
                variant_tag_elements(&printed(none), MM_TO_PT).is_empty(),
                "{none:?}"
            );
        }
    }

    /// The tag sits in the page's top-left corner, inside the page.
    #[test]
    fn the_tag_sits_in_the_top_left_corner() {
        let opts = printed(Some("Prototype"));
        let (page_w_mm, page_h_mm) = opts.page_size.dimensions_mm(opts.orientation);
        let elements = variant_tag_elements(&opts, 1.0);
        let SvgElement::Path { commands, .. } = &elements[0] else {
            panic!("the box comes first");
        };
        for command in commands {
            if let SvgPathCommand::MoveTo(p) | SvgPathCommand::LineTo(p) = command {
                assert!(p.x >= 0.0 && f64::from(p.x) < page_w_mm / 4.0, "{p:?}");
                assert!(p.y >= 0.0 && f64::from(p.y) < page_h_mm / 4.0, "{p:?}");
            }
        }
    }

    /// The PDF page shows one text more for a named variant: the tag.
    #[test]
    fn the_pdf_page_prints_the_tag() {
        let ctx = sample_ctx(1);
        let shows = |ops: &str| ops.matches(" Tj\n").count();
        let base = page_ops(&ctx, &printed(None), 0);
        let lite = page_ops(&ctx, &printed(Some("Lite")), 0);
        assert_eq!(shows(&lite), shows(&base) + 1);
    }

    /// The print preview draws the tag too: its top-left corner differs
    /// from Base's.
    #[test]
    fn the_print_preview_draws_the_tag() {
        let ctx = sample_ctx(1);
        let raster = |variant: Option<&str>| {
            let opts = crate::PreviewOptions {
                pdf: printed(variant),
                dpi: 72.0,
            };
            crate::PreviewRasterizer
                .rasterize(&ctx, &opts)
                .into_iter()
                .next()
                .expect("one page")
        };
        let base = raster(None);
        let lite = raster(Some("Lite"));
        let corner = |page: &crate::PreviewPage| -> Vec<u8> {
            let w = page.width_px as usize;
            (0..page.height_px as usize / 8)
                .flat_map(|y| page.rgba[y * w * 4..(y * w + w / 4) * 4].to_vec())
                .collect()
        };
        assert_ne!(corner(&base), corner(&lite), "the tag is drawn");
        assert_eq!(base.rgba.len(), lite.rgba.len());
    }
}
