//! A part's parameter texts in the PDF, SVG, PNG and print output (#4070):
//! the words `shown_field_text` gives, at the point, turn, justification and
//! size the canvas draws them with. The size is the text's own, not the fixed
//! size the designator and value print at (docs/DECISIONS.md, 2026-12-20).

use super::family::project_alias_for_family;
use super::labels::{halign_to_svg, valign_to_svg};
use super::text::face_em_pt;
use super::*;
use crate::pdf::layout::PageTransform;
use signex_types::schematic::{Symbol, field_effective_style};

/// The page a part's texts are pushed on: its transform, the value's
/// colour, the sheet's font family and the project's faces (#4410).
pub(super) type FieldPage<'a> = (
    &'a PageTransform,
    (f32, f32, f32),
    Option<&'a str>,
    &'a crate::ProjectFaces,
);

/// Push the drawn parameter texts of `sym` on the page `(xform, ink,
/// document_family, faces)`, in the value's colour `ink`.
pub(super) fn push_field_texts(
    elements: &mut Vec<SvgElement>,
    scope: &crate::ValueScope<'_>,
    sym: &Symbol,
    (xform, ink, document_family, faces): FieldPage<'_>,
) {
    for field in &sym.field_texts {
        let Some(text) = crate::shown_field_text(scope, sym, field) else {
            continue;
        };
        let prop = &field.text;
        let (rotation, h, v) = field_effective_style(prop, sym);
        let alias = project_alias_for_family(
            faces,
            (prop.font_family.as_deref(), document_family),
            "F1",
            prop.style.face(),
        );
        elements.push(SvgElement::Text {
            x: xform.x(prop.position.x),
            y: xform.px_y(prop.position.y),
            font_alias: alias,
            size_pt: face_em_pt(faces, alias, prop.font_size, xform.mm_to_unit),
            align: halign_to_svg(h),
            v_align: valign_to_svg(v),
            rotation_deg: rotation as f32,
            fill_rgb: ink,
            text,
        });
    }
}
