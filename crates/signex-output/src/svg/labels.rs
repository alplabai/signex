//! Label + field text placement helpers.
//!
//! Label font sizing, per-label colour, the spin/justify geometry that
//! positions net / global / hierarchical labels, and the `HAlign`/
//! `VAlign` → SVG alignment converters shared with note and field text.
//!
//! Extracted verbatim from the SVG exporter (`svg/mod.rs`); pure code
//! motion, zero behaviour change.

use super::*;
use crate::pdf::PdfScale;
use crate::pdf::layout::PageTransform;
use crate::pdf::palette::SchematicPalette;
use signex_types::font::FaceStyle;
use signex_types::schematic::{
    HAlign, Label, LabelType, PortFlag, SCHEMATIC_LABEL_MARKER_STROKE_MM, VAlign, port_flag_em_mm,
    port_flag_glyph_mm, port_flag_text_turn, port_flag_tint, port_flag_to_world,
};

/// The em, in points, of a text `font_size_mm` high in `font_alias`, a
/// bundled face or one of `opts`' project faces (#4410).
pub(super) fn label_size_pt(
    font_size_mm: f64,
    mm_to_unit: f64,
    opts: &crate::pdf::PdfOptions,
    font_alias: &str,
) -> f32 {
    if font_size_mm > 0.0 {
        let glyph_height = (font_size_mm * mm_to_unit) as f32;
        super::text::face_em(&opts.project_faces, font_alias, glyph_height)
    } else {
        match opts.scale {
            PdfScale::OneToOne | PdfScale::FitToPage | PdfScale::Percent(_) => 9.0,
        }
    }
}

pub(super) fn label_colour(label_type: LabelType, palette: &SchematicPalette) -> (f32, f32, f32) {
    match label_type {
        LabelType::Net => palette.net_label,
        LabelType::Global => palette.global_label,
        LabelType::Hierarchical => palette.hier_label,
        LabelType::Power => palette.power_label,
    }
}

#[derive(Clone, Copy)]
pub(super) enum SpinStyle {
    Left,
    Right,
    Up,
    Bottom,
}

pub(super) fn label_spin_style(justify: HAlign, rotation: f64) -> SpinStyle {
    let rot = normalize_rotation(rotation);
    let vertical = rot == 90 || rot == 270;

    if vertical {
        if matches!(justify, HAlign::Right) {
            SpinStyle::Bottom
        } else {
            SpinStyle::Up
        }
    } else if matches!(justify, HAlign::Right) {
        SpinStyle::Left
    } else {
        SpinStyle::Right
    }
}

pub(super) fn schematic_text_offset_net(spin: SpinStyle) -> (f64, f64) {
    let dist = 0.15;
    match spin {
        SpinStyle::Up | SpinStyle::Bottom => (-dist, 0.0),
        SpinStyle::Left | SpinStyle::Right => (0.0, -dist),
    }
}

/// How wide a port's flag text is: `(shown text, glyph height in mm)` to mm.
pub(super) type FlagWidth<'a> = &'a dyn Fn(&str, f64) -> f64;

/// The page's flag measure: the text's width in `family` and its `cut`
/// (#4394), as the canvas sizes the flag body.
pub(super) fn family_flag_width(
    family: Option<&str>,
    cut: FaceStyle,
) -> impl Fn(&str, f64) -> f64 + '_ {
    move |shown, unit| signex_types::font::styled_width_mm_checked(shown, family, unit, cut).0
}

/// The text a label prints, without its markup: what its flag is sized to.
fn shown_text(text: &str) -> String {
    signex_types::markup::runs::shown_text(&normalize_standard_text(text)).into_owned()
}

/// `label`'s port flag (#4060), the canvas's geometry measured as the page
/// draws the text: in `family` (the face it is measured in) with
/// `flag_width`. The flag grows with the label's size, never below the
/// schematic default (#1229).
pub(super) fn label_port_flag(
    label: &Label,
    family: Option<&str>,
    flag_width: FlagWidth<'_>,
) -> PortFlag {
    let text_mm = flag_width(&shown_text(&label.text), port_flag_glyph_mm(label));
    PortFlag::of_label(label, text_mm, port_flag_em_mm(label, family))
}

/// `label`'s port flag as the page prints it: measured in the face the
/// export draws the label in, bold or italic cut included. The flag box and
/// the cross-reference mark (#4403 review) are both placed from it. A label
/// in one of `faces` is measured in its family (#4410).
pub(crate) fn printed_port_flag(
    label: &Label,
    document_family: Option<&str>,
    faces: &crate::ProjectFaces,
) -> PortFlag {
    let (_, family, cut) = super::family::project_export_face(
        faces,
        (label.font_family.as_deref(), document_family),
        "F3",
        label.style.face(),
    );
    label_port_flag(label, family, &family_flag_width(family, cut))
}

/// The sheet-space box round a port's printed flag (#4060), measured in the
/// face the page prints it in; the name sits inside the flag. `None` for a
/// net or power label, which prints no flag.
pub(crate) fn port_flag_area(
    label: &Label,
    document_family: Option<&str>,
    faces: &crate::ProjectFaces,
) -> Option<signex_types::schematic::Aabb> {
    if !matches!(
        label.label_type,
        LabelType::Global | LabelType::Hierarchical
    ) {
        return None;
    }
    let outline = printed_port_flag(label, document_family, faces).world_outline(label);
    let (&(x0, y0), rest) = outline.split_first()?;
    let (min_x, min_y, max_x, max_y) =
        rest.iter()
            .fold((x0, y0, x0, y0), |(min_x, min_y, max_x, max_y), &(x, y)| {
                (min_x.min(x), min_y.min(y), max_x.max(x), max_y.max(y))
            });
    Some(signex_types::schematic::Aabb::new(
        min_x, min_y, max_x, max_y,
    ))
}

/// A port's flag on the page (#4060): outlined in the port's colour and
/// filled with a light tint of the wire colour; `None` for a net or power
/// label, which draws no flag.
pub(super) fn port_flag_element(
    label: &Label,
    family: Option<&str>,
    flag_width: FlagWidth<'_>,
    xform: &PageTransform,
    palette: &SchematicPalette,
) -> Option<SvgElement> {
    if !matches!(
        label.label_type,
        LabelType::Global | LabelType::Hierarchical
    ) {
        return None;
    }
    let outline = label_port_flag(label, family, flag_width).world_outline(label);
    let mut commands: Vec<SvgPathCommand> = outline
        .iter()
        .enumerate()
        .map(|(i, &(x, y))| {
            let at = pt(xform.x(x), xform.px_y(y));
            if i == 0 {
                SvgPathCommand::MoveTo(at)
            } else {
                SvgPathCommand::LineTo(at)
            }
        })
        .collect();
    commands.push(SvgPathCommand::Close);
    Some(SvgElement::Path {
        commands,
        style: SvgStyle {
            stroke_alpha: 1.0,
            stroke_rgb: Some(label_colour(label.label_type, palette)),
            fill_rgb: Some(port_flag_tint(palette.wire, palette.paper)),
            stroke_width: (SCHEMATIC_LABEL_MARKER_STROKE_MM * xform.mm_to_unit) as f32,
        },
    })
}

/// Where a port's text is drawn: at its flag's text start, vertically
/// centred, turned to read as the canvas turns it.
fn port_text_place(
    label: &Label,
    flag: &PortFlag,
) -> ((f64, f64), SvgTextAlign, SvgTextVAlign, f32) {
    let anchor = port_flag_to_world(label, (flag.text_start, 0.0));
    let (turn, right_aligned) = port_flag_text_turn(label.rotation);
    // The page takes -90° for bottom-to-top text, the canvas 270°.
    let turn = turn.rem_euclid(360.0);
    let rotation = if turn > 180.0 { turn - 360.0 } else { turn };
    let align = if right_aligned {
        SvgTextAlign::Right
    } else {
        SvgTextAlign::Left
    };
    (anchor, align, SvgTextVAlign::Center, rotation as f32)
}

/// Alignment and rotation of label text for `spin`. Vertical text always
/// reads bottom-to-top (-90° in the y-down page frame), as on the canvas
/// (#1111): a label that runs down from its anchor is drawn turned half a
/// revolution with both alignments swapped, which covers the same strip of
/// the page as top-to-bottom text would.
pub(super) fn spin_text_style(spin: SpinStyle) -> (SvgTextAlign, SvgTextVAlign, f32) {
    match spin {
        SpinStyle::Right => (SvgTextAlign::Left, SvgTextVAlign::Bottom, 0.0),
        SpinStyle::Left => (SvgTextAlign::Right, SvgTextVAlign::Bottom, 0.0),
        SpinStyle::Up => (SvgTextAlign::Left, SvgTextVAlign::Bottom, -90.0),
        SpinStyle::Bottom => (SvgTextAlign::Left, SvgTextVAlign::Top, -90.0),
    }
}

/// Where a label's text is drawn, in sheet mm: its anchor, alignment and
/// rotation. A port's text sits in its flag, measured in `family` with
/// `flag_width`. The page and ERC's text boxes (#3665) both place it here.
pub(super) fn label_text_place(
    label: &Label,
    family: Option<&str>,
    flag_width: FlagWidth<'_>,
) -> ((f64, f64), SvgTextAlign, SvgTextVAlign, f32) {
    let spin = label_spin_style(label.justify, label.rotation);
    let (off_x, off_y) = match label.label_type {
        LabelType::Net => schematic_text_offset_net(spin),
        LabelType::Global | LabelType::Hierarchical => {
            return port_text_place(label, &label_port_flag(label, family, flag_width));
        }
        LabelType::Power => (0.0, 0.0),
    };
    let (align, v_align, rot) = spin_text_style(spin);
    let anchor = (label.position.x + off_x, label.position.y + off_y);
    (anchor, align, v_align, rot)
}

fn normalize_rotation(deg: f64) -> i32 {
    let r = (deg.round() as i32) % 360;
    if r < 0 { r + 360 } else { r }
}

pub(super) fn halign_to_svg(h: HAlign) -> SvgTextAlign {
    match h {
        HAlign::Left => SvgTextAlign::Left,
        HAlign::Center => SvgTextAlign::Center,
        HAlign::Right => SvgTextAlign::Right,
    }
}

pub(super) fn valign_to_svg(v: VAlign) -> SvgTextVAlign {
    match v {
        VAlign::Top => SvgTextVAlign::Top,
        VAlign::Center => SvgTextVAlign::Center,
        VAlign::Bottom => SvgTextVAlign::Bottom,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// One output unit per sheet mm, no offset.
    const IDENTITY: PageTransform = PageTransform {
        mm_to_unit: 1.0,
        translate_x: 0.0,
        translate_y: 0.0,
    };

    fn port(label_type: LabelType, shape: &str, font_size: f64, rotation: f64) -> Label {
        Label {
            shape: shape.to_string(),
            font_size,
            rotation,
            ..Label::new(
                "ABCD",
                signex_types::schematic::Point::new(0.0, 0.0),
                label_type,
            )
        }
    }

    /// #1229 — label text grows with the label's size, so the distance it
    /// keeps from its anchor does too; below the default it keeps the
    /// default's. #4060: that distance is the flag's own text start.
    #[test]
    fn label_offsets_scale_with_the_label_size_and_keep_the_default() {
        const DEFAULT: f64 = signex_types::schematic::SCHEMATIC_TEXT_MM;
        let page = family_flag_width(None, FaceStyle::REGULAR);
        let start = |label: &Label| label_text_place(label, None, &page).0;
        let em = DEFAULT / f64::from(signex_types::font::mm_per_em(None));
        for label_type in [LabelType::Global, LabelType::Hierarchical] {
            let (x, y) = start(&port(label_type, "input", DEFAULT, 0.0));
            let want = em * (signex_types::schematic::PORT_FLAG_POINT_EM + 0.325);
            assert!((x - want).abs() < 1e-9 && y.abs() < 1e-9, "{label_type:?}");
            let (big_x, _) = start(&port(label_type, "input", 2.0 * DEFAULT, 0.0));
            assert!((big_x - 2.0 * x).abs() < 1e-9, "{label_type:?}");

            // Smaller than the default is still the default, as on the canvas.
            let (small_x, _) = start(&port(label_type, "output", 0.5, 0.0));
            assert!((small_x - em * 0.325).abs() < 1e-9, "{label_type:?}");
        }
    }

    /// #4060: the page draws each port's flag where the canvas geometry puts
    /// it, its wire end on the anchor, and the text inside it.
    #[test]
    fn a_port_prints_its_flag_with_the_wire_end_on_the_anchor() {
        let xform = IDENTITY;
        let palette = SchematicPalette::classic();
        let page = family_flag_width(None, FaceStyle::REGULAR);
        for shape in [
            "input",
            "output",
            "bidirectional",
            "tri_state",
            "passive",
            "",
        ] {
            for rotation in [0.0, 90.0, 180.0, 270.0] {
                let label = port(LabelType::Global, shape, 1.27, rotation);
                let flag = label_port_flag(&label, None, &page);
                let Some(SvgElement::Path { commands, style }) =
                    port_flag_element(&label, None, &page, &xform, &palette)
                else {
                    panic!("{shape:?} @ {rotation}: a port prints a flag");
                };
                let world = flag.world_outline(&label);
                assert_eq!(commands.len(), world.len() + 1, "closed outline");
                let SvgPathCommand::MoveTo(first) = &commands[0] else {
                    panic!("the outline starts at its wire end");
                };
                assert_eq!(
                    (first.x, first.y),
                    (xform.x(0.0), xform.px_y(0.0)),
                    "{shape:?} @ {rotation}: wire end on the anchor"
                );
                assert!(matches!(commands.last(), Some(SvgPathCommand::Close)));
                assert_eq!(style.stroke_rgb, Some(palette.global_label));
                assert_eq!(
                    style.fill_rgb,
                    Some(port_flag_tint(palette.wire, palette.paper))
                );

                let ((tx, ty), _, v_align, rot) = label_text_place(&label, None, &page);
                assert!(matches!(v_align, SvgTextVAlign::Center));
                assert!(rot == 0.0 || rot == -90.0, "{shape:?} @ {rotation}: {rot}°");
                let (sin, cos) = f64::to_radians(rotation).sin_cos();
                let along = tx * cos + ty * sin;
                assert!(
                    (along - flag.text_start).abs() < 1e-9,
                    "{shape:?} @ {rotation}: text starts at {along}"
                );
            }
        }
    }

    /// Net and power labels print no flag.
    #[test]
    fn a_net_label_prints_no_flag() {
        let xform = IDENTITY;
        let palette = SchematicPalette::classic();
        let page = family_flag_width(None, FaceStyle::REGULAR);
        for label_type in [LabelType::Net, LabelType::Power] {
            let label = port(label_type, "input", 1.27, 0.0);
            assert!(port_flag_element(&label, None, &page, &xform, &palette).is_none());
        }
    }

    /// #4060: a junction dot at a port's anchor prints over the port's flag,
    /// whose tint is opaque on the page, so the dot stays whole as on the
    /// canvas (DECISIONS 2026-11-21).
    #[test]
    fn a_junction_dot_prints_over_the_port_flag_on_it() {
        use signex_types::schematic::Point;
        let mut label = port(LabelType::Global, "input", 1.27, 0.0);
        label.position = Point::new(100.0, 100.0);
        let schematic = signex_types::schematic::SchematicSheet {
            paper_size: "A4".into(),
            labels: vec![label],
            junctions: vec![signex_types::schematic::Junction {
                position: Point::new(100.0, 100.0),
                ..Default::default()
            }],
            ..Default::default()
        };
        let snapshot = crate::SheetSnapshot {
            path: std::path::PathBuf::from("test.snxsch"),
            schematic,
            sheet_name: "Sheet1".to_string(),
            sheet_number: 1,
            sheet_count: 1,
            placement: Default::default(),
        };
        let opts = crate::pdf::PdfOptions::default();
        let palette = opts.palette;
        let (w_mm, h_mm) = opts.page_size.dimensions_mm(opts.orientation);
        let page = crate::svg::SvgRenderContext::from_sheet(
            &snapshot,
            &opts,
            w_mm,
            h_mm,
            72.0 / 25.4,
            None,
        );
        let out = page.elements;
        let flag = (out.iter())
            .position(|e| {
                matches!(e, SvgElement::Path { style, .. }
                    if style.fill_rgb == Some(port_flag_tint(palette.wire, palette.paper))
                        && style.stroke_rgb == Some(palette.global_label))
            })
            .expect("the flag");
        let dot = (out.iter())
            .position(|e| {
                matches!(e, SvgElement::Path { commands, style }
                    if style.fill_rgb == Some(palette.junction)
                        && commands.iter().any(|c| matches!(c, SvgPathCommand::CubicTo(..))))
            })
            .expect("the dot");
        assert!(dot > flag, "the dot is drawn after the flag");
    }

    /// Every label orientation exports upright or bottom-to-top text.
    #[test]
    fn label_text_is_never_upside_down_or_top_to_bottom() {
        for justify in [HAlign::Left, HAlign::Right, HAlign::Center] {
            for rotation in [0.0, 90.0, 180.0, 270.0] {
                let (_, _, rot) = spin_text_style(label_spin_style(justify, rotation));
                assert!(
                    rot == 0.0 || rot == -90.0,
                    "{justify:?} @ {rotation}: {rot}°"
                );
            }
        }
    }

    /// Turning top-to-bottom text half a revolution keeps it on the same
    /// strip of the page and the same side of its baseline.
    #[test]
    fn downward_label_text_keeps_its_place() {
        let (align, v_align, rot) = spin_text_style(SpinStyle::Bottom);
        // Was right-aligned at +90°: the text ends at the anchor, so it
        // covers the strip above it. Left-aligned at -90° starts at the
        // anchor and runs up the same strip. Top alignment at -90° puts the
        // glyphs on the same (+x) side of the baseline as Bottom did at +90°.
        assert_eq!(rot, -90.0);
        assert!(matches!(align, SvgTextAlign::Left));
        assert!(matches!(v_align, SvgTextVAlign::Top));
    }

    /// An uninstalled font draws in the bundled face, so the export offsets
    /// the flag text by that face's width, not by the unavailable font's.
    #[test]
    fn a_missing_family_offsets_by_the_face_that_draws() {
        let label = Label {
            text: "SIGNAL".into(),
            ..port(LabelType::Hierarchical, "output", 1.27, 0.0)
        };
        let resolved = signex_types::font::resolve_family(Some("No Such Face 9f2"), None);
        let missing_face = family_flag_width(resolved.as_deref(), FaceStyle::REGULAR);
        let missing = label_port_flag(&label, resolved.as_deref(), &missing_face);
        let default_face = family_flag_width(None, FaceStyle::REGULAR);
        let default = label_port_flag(&label, None, &default_face);
        assert_eq!(missing, default);
        assert_eq!(
            label_text_place(&label, resolved.as_deref(), &missing_face).0,
            label_text_place(&label, None, &default_face).0
        );
    }
}
