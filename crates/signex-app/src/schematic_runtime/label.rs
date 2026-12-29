use super::*;

/// The flag polygon (global and hierarchical labels only) and the text of a
/// label, in `color`. `fill` is the flag's fill: the wire tint on the sheet
/// (`flag_fill`), the preview colour while placing.
pub(super) fn label_draw_inputs(
    widths: Option<WidthSources<'_>>,
    label: &Label,
    color: Color,
    fill: [f32; 4],
    document_family: Option<&str>,
) -> (Option<PolygonInput>, TextInput) {
    let size_mm = signex_types::schematic::text_height_mm(label.font_size) as f32;
    let family = resolve_family(label.font_family.as_deref(), document_family);
    if matches!(
        label.label_type,
        LabelType::Global | LabelType::Hierarchical
    ) {
        let polygon = super::label_marker_polygon(widths, label, color, fill, document_family);
        let ((x, y), rotation, h_align) = flag_text_with(widths, label, document_family);
        let text = TextInput {
            content: label.text.clone(),
            position: [x as f32, y as f32],
            size_mm,
            color: to_rgba(color),
            bold: label.style.bold,
            italic: label.style.italic,
            family,
            rotation_rad: rotation.to_radians() as f32,
            h_align,
            v_align: VAlign::Center,
        };
        (Some(polygon), text)
    } else {
        let text = TextInput {
            content: label.text.clone(),
            position: [label.position.x as f32, label.position.y as f32],
            size_mm,
            color: to_rgba(color),
            bold: label.style.bold,
            italic: label.style.italic,
            family,
            rotation_rad: label.rotation.to_radians() as f32,
            h_align: label.justify,
            v_align: label.justify_v,
        };
        (None, text)
    }
}

pub fn draw_label_preview(
    frame: &mut canvas::Frame,
    label: &Label,
    transform: &ScreenTransform,
    stroke_color: Color,
    fill_color: Color,
    colors: &CanvasColors,
    document_family: Option<&str>,
) {
    let (polygon, text) = label_draw_inputs(
        None,
        label,
        stroke_color,
        to_rgba(fill_color),
        document_family,
    );
    let polygons: Vec<PolygonInput> = polygon.into_iter().collect();
    let labels = vec![text];

    let snapshot = RendererSnapshot {
        polygons,
        labels,
        ..Default::default()
    };

    draw_renderer_snapshot(
        frame,
        &snapshot,
        &ResolvedTheme::from_canvas_colors(*colors),
        DirtyFlags::POLYGONS | DirtyFlags::TEXT,
        transform,
    );
}

/// A port flag's fill on the sheet: a light tint of the wire colour (#4060).
pub(super) fn flag_fill(colors: &CanvasColors) -> [f32; 4] {
    let wire = to_iced(&colors.wire);
    [
        wire.r,
        wire.g,
        wire.b,
        signex_types::schematic::PORT_FLAG_TINT_ALPHA,
    ]
}

/// Global and hierarchical labels are drawn as a flag; net labels are bare text.
pub(super) fn is_flag(label: &Label) -> bool {
    matches!(
        label.label_type,
        LabelType::Global | LabelType::Hierarchical
    )
}

/// The label's flag in its local frame, from the shared port geometry
/// (`signex_types::schematic::PortFlag`, #4060). The body is as wide as the
/// text drawn in the label's resolved family, and its height follows the em
/// that family draws the text at.
fn flag_local(
    widths: Option<WidthSources<'_>>,
    label: &Label,
    document_family: Option<&str>,
) -> signex_types::schematic::PortFlag {
    let size_mm = signex_types::schematic::port_flag_glyph_mm(label);
    let family = resolve_family(label.font_family.as_deref(), document_family);
    let em_mm = signex_types::schematic::port_flag_em_mm(label, family.as_deref());
    let slot = text_width::slot(
        widths,
        label.uuid,
        TextField::Label,
        label.font_family.as_deref(),
        document_family,
    );
    let face = (family.as_deref(), label.style.face());
    let glyph_w = text_width::text_width_mm(slot, &label.text, face, size_mm);
    signex_types::schematic::PortFlag::of_label(label, glyph_w, em_mm)
}

/// `label`'s flag as the canvas draws it on `sheet`, from the sheet's live and
/// stored widths: the cross-reference marks sit past this flag (#4403).
pub(crate) fn canvas_flag(
    sheet: &SchematicSheet,
    label: &Label,
) -> signex_types::schematic::PortFlag {
    flag_local(
        Some(WidthSources::of(sheet)),
        label,
        sheet.font_family.as_deref(),
    )
}

/// World-space flag outline; the single source for draw and hit-test.
/// Vertex 0 is the wire end, on the anchor.
pub(super) fn marker_vertices_with(
    widths: Option<WidthSources<'_>>,
    label: &Label,
    document_family: Option<&str>,
) -> Vec<(f64, f64)> {
    flag_local(widths, label, document_family).world_outline(label)
}

#[cfg(test)]
pub(super) fn marker_vertices(label: &Label, document_family: Option<&str>) -> Vec<(f64, f64)> {
    marker_vertices_with(None, label, document_family)
}

/// World-space start of the flag text (vertically centred), inside the body
/// so the text runs away from the connection point.
pub(super) fn flag_text_anchor_with(
    widths: Option<WidthSources<'_>>,
    label: &Label,
    document_family: Option<&str>,
) -> (f64, f64) {
    let text_start = flag_local(widths, label, document_family).text_start;
    signex_types::schematic::port_flag_to_world(label, (text_start, 0.0))
}

#[cfg(test)]
pub(super) fn flag_text_anchor(label: &Label, document_family: Option<&str>) -> (f64, f64) {
    flag_text_anchor_with(None, label, document_family)
}

/// How the flag text is drawn: `(anchor, rotation_deg, h_align)`.
///
/// `label.rotation` is the flag's direction and stays as stored. Where text
/// at that angle would read upside down (180°) or top-to-bottom (90°), it is
/// turned half a revolution and right-aligned at the same anchor, so it
/// covers the same stretch of the body but reads normally. World space is
/// y-down and rotation clockwise-positive on screen, so vertical text reads
/// bottom-to-top (270°), as net-label and note text do (#1083). The rule is
/// `port_flag_text_turn`, which the exports read too.
pub(super) fn flag_text_with(
    widths: Option<WidthSources<'_>>,
    label: &Label,
    document_family: Option<&str>,
) -> ((f64, f64), f64, HAlign) {
    let (rotation, right_aligned) = signex_types::schematic::port_flag_text_turn(label.rotation);
    let h_align = if right_aligned {
        HAlign::Right
    } else {
        HAlign::Left
    };
    (
        flag_text_anchor_with(widths, label, document_family),
        rotation,
        h_align,
    )
}

#[cfg(test)]
pub(super) fn flag_text(label: &Label, document_family: Option<&str>) -> ((f64, f64), f64, HAlign) {
    flag_text_with(None, label, document_family)
}
