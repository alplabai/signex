//! A plain sheet entry on paper (#4073): its tab across the sheet symbol's
//! edge and its name, from the geometry the canvas draws too
//! (`signex_types::schematic::sheet_entry_shape`). A harness-typed entry is
//! drawn by `harness`.

use signex_types::schematic::{ChildSheet, SCHEMATIC_TEXT_MM, SchematicSheet, sheet_entry_shape};

use super::labels::{halign_to_svg, label_size_pt};
use super::sheet_text::{sheet_text_alias, sheet_text_size};
use super::{SvgElement, SvgPathCommand, SvgStyle, SvgTextVAlign, pt};
use crate::pdf::PdfOptions;
use crate::pdf::layout::PageTransform;
use crate::pdf::palette::SchematicPalette;

/// The font alias entry names print in, as net labels.
const FONT: &str = "F3";

/// Append the plain entries of `child`, a sheet symbol of `sheet`.
pub(super) fn push_sheet_entries(
    elements: &mut Vec<SvgElement>,
    sheet: &SchematicSheet,
    child: &ChildSheet,
    xform: &PageTransform,
    palette: &SchematicPalette,
    opts: &PdfOptions,
) {
    let style = SvgStyle {
        stroke_alpha: 1.0,
        stroke_rgb: Some(palette.child_sheet_stroke),
        fill_rgb: None,
        stroke_width: (signex_types::schematic::SCHEMATIC_LABEL_MARKER_STROKE_MM * xform.mm_to_unit)
            as f32,
    };
    let document_family = sheet.font_family.as_deref();
    for pin in &child.pins {
        if sheet.harness.entry_type(pin.uuid).is_some() {
            continue;
        }
        let shape = sheet_entry_shape(child, pin);
        let mut commands: Vec<SvgPathCommand> = shape
            .outline
            .iter()
            .enumerate()
            .map(|(i, p)| {
                let at = pt(xform.x(p.x), xform.px_y(p.y));
                if i == 0 {
                    SvgPathCommand::MoveTo(at)
                } else {
                    SvgPathCommand::LineTo(at)
                }
            })
            .collect();
        commands.push(SvgPathCommand::Close);
        elements.push(SvgElement::Path { commands, style });
        if pin.name.is_empty() {
            continue;
        }
        let font_alias = sheet_text_alias(&pin.font, document_family, FONT);
        let default_pt =
            label_size_pt(SCHEMATIC_TEXT_MM, xform.mm_to_unit, &opts.scale, font_alias);
        elements.push(SvgElement::Text {
            x: xform.x(shape.name_at.x),
            y: xform.px_y(shape.name_at.y),
            font_alias,
            size_pt: sheet_text_size(&pin.font, default_pt, font_alias, xform, opts),
            align: halign_to_svg(shape.name_h_align),
            v_align: SvgTextVAlign::Center,
            rotation_deg: shape.name_rotation_deg as f32,
            fill_rgb: palette.child_sheet_text,
            text: pin.name.clone(),
        });
    }
}

#[cfg(test)]
#[path = "sheet_entries_tests.rs"]
mod tests;
