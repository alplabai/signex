//! The pictures of placed parts in an export (#4373): each lands in the
//! frame the canvas draws it in (`SchematicSheet::placed_symbol_images`),
//! turned and flipped with the part, through the same
//! [`push_picture`](super::images::push_picture) a sheet image uses.
//! Rules: docs/SCHEMATIC_IMAGES.md, "Export".

use signex_types::schematic::{
    NotFittedStyle, PlacedSymbolImage, SchDrawing, SchImage, SchematicSheet, Symbol,
};

use super::SvgElement;
use super::images::{ImageTurn, push_picture};
use super::not_fitted::{NotFitted, grey_elements, not_fitted_with, push_not_fitted_marks};
use super::symbols::symbol_layer;
use crate::pdf::PdfOptions;
use crate::pdf::layout::PageTransform;
use crate::pdf::optional_content::LayerSpans;
use crate::pdf::palette::SchematicPalette;
use crate::{ExportContext, SheetSnapshot};

/// Below this the picture's top edge is level: no turn to write.
const LEVEL_DEG: f32 = 1e-4;

/// Whether the not-fitted marks of `sym`, drawn in `look`, are pushed after
/// its pictures rather than with its body: the part draws its body and has
/// a picture, so an opaque picture would otherwise cover the cross.
pub(super) fn marks_follow_pictures(
    sheet: &SchematicSheet,
    sym: &Symbol,
    look: NotFittedStyle,
) -> bool {
    look.draws_body() && !sheet.part_images(sym).is_empty()
}

/// Push the picture of every placed part of `sheet` whose bytes `images`
/// holds. A part not fitted in the printed variant takes its body's look:
/// no picture when its style draws no body, a greyed one when the body is
/// greyed, its not-fitted marks over the picture ([`marks_follow_pictures`]),
/// and the body's PDF layer either way.
pub(super) fn push_symbol_pictures(
    out: &mut Vec<SvgElement>,
    sheet: &SchematicSheet,
    xform: &PageTransform,
    opts: &PdfOptions,
    not_fitted: &NotFitted,
    palette: &SchematicPalette,
    layers: &mut LayerSpans,
) {
    for sym in &sheet.symbols {
        if !not_fitted.draws_body_of(sym) {
            continue;
        }
        let look = not_fitted.look_of(sym);
        let start = out.len();
        let pictures = sheet.part_images(sym);
        for placed in &pictures {
            let (rect, turn) = page_frame(placed, xform);
            push_picture(out, placed.image, rect, turn, &opts.images);
        }
        if look.is_some_and(NotFittedStyle::greys) {
            grey_elements(&mut out[start..], palette.paper);
        }
        if let Some(look) = look
            && !pictures.is_empty()
        {
            let lib = sheet.resolve_lib_symbol(sym);
            push_not_fitted_marks(
                out,
                sym,
                lib.as_deref(),
                look,
                xform,
                palette,
                &opts.schematic_defaults,
            );
        }
        layers.mark(symbol_layer(sym, &not_fitted.in_variant), start..out.len());
    }
}

/// The pictures an export of `ctx` with `opts` draws, sheet by sheet: each
/// sheet's own images, then the pictures of its placed parts, less those of
/// a part whose not-fitted look leaves its body out, decided as the pages
/// decide it. The files an export reads are those of these pictures.
pub fn drawn_images<'a>(
    ctx: &'a ExportContext,
    opts: &PdfOptions,
) -> Vec<(&'a SheetSnapshot, Vec<&'a SchImage>)> {
    let fits =
        (opts.draw_not_fitted).then(|| crate::PlacedFits::of_context(ctx, opts.variant.as_deref()));
    let settings = Some(&ctx.metadata.variant_settings);
    let of_sheet = |sheet: &'a SheetSnapshot| {
        let mut images: Vec<&SchImage> = (sheet.schematic.drawings.iter())
            .filter_map(|d| match d {
                SchDrawing::Image(image) => Some(image),
                _ => None,
            })
            .collect();
        let not_fitted = not_fitted_with(sheet, opts, settings, fits.as_ref());
        for sym in &sheet.schematic.symbols {
            if not_fitted.draws_body_of(sym) {
                let pictures = sheet.schematic.part_images(sym);
                images.extend(pictures.into_iter().map(|p| p.image));
            }
        }
        (sheet, images)
    };
    ctx.sheets.iter().map(of_sheet).collect()
}

/// The page box and turn of `placed`: the box is the picture's own size
/// about the centre of its frame, turned by the angle of its top edge and
/// flipped when the part is mirrored.
pub(super) fn page_frame(
    placed: &PlacedSymbolImage<'_>,
    xform: &PageTransform,
) -> ((f32, f32, f32, f32), Option<ImageTurn>) {
    let page = |p: signex_types::schematic::Point| (xform.x(p.x), xform.px_y(p.y));
    let (tl, tr, bl, br) = (
        page(placed.top_left),
        page(placed.top_right),
        page(placed.bottom_left),
        page(placed.bottom_right()),
    );
    let width = (tr.0 - tl.0).hypot(tr.1 - tl.1);
    let height = (bl.0 - tl.0).hypot(bl.1 - tl.1);
    let rotation_deg = (tr.1 - tl.1).atan2(tr.0 - tl.0).to_degrees();
    if !placed.mirrored && rotation_deg.abs() < LEVEL_DEG {
        return ((tl.0, tl.1, width, height), None);
    }
    let (cx, cy) = ((tl.0 + br.0) / 2.0, (tl.1 + br.1) / 2.0);
    let turn = ImageTurn {
        rotation_deg,
        flipped: placed.mirrored,
    };
    (
        (cx - width / 2.0, cy - height / 2.0, width, height),
        Some(turn),
    )
}
