//! Properties of a dimension (#1267): Measure (From, To, the measured
//! Length read-only, Direction) and Text (Units, Precision, Arrows and an
//! Override text behind its enable header).

use iced::widget::Column;
use iced::{Element, Length, Point, Widget as _};
use signex_i18n::ids;
use signex_types::schematic::{
    DimensionArrows, DimensionDirection, DimensionUnits, SchDimension, SchDrawing,
};
use signex_widgets::property_illustration::{
    Anchor, Callout, Illustration, Ink, Part, Primitive, Style, TextLabel, TextRole,
};

use super::super::{PanelContext, PanelMsg};
use super::annotation::{AnnotationField, DimensionToolForm, Rows};
use crate::app::sch_tables::{AnnotationEdit, Axis};
use crate::choice::Choice;

const FROM_KEY: &str = "dimension.from";
const TO_KEY: &str = "dimension.to";

/// What a point row of the form holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Shown {
    /// Not clicked yet: blank.
    Blank,
    /// The pointer while placing (mockup row 157): shown, not editable.
    Following,
    /// A real point: editable.
    Clicked,
}

impl Shown {
    fn of(is_clicked: bool, is_following: bool) -> Self {
        match (is_clicked, is_following) {
            (true, _) => Self::Clicked,
            (false, true) => Self::Following,
            (false, false) => Self::Blank,
        }
    }
}

pub(super) fn view_dimension_properties<'a>(
    ctx: &'a PanelContext,
    drawing: &SchDrawing,
    d: &SchDimension,
) -> Element<'a, PanelMsg> {
    let rows = Rows::new(ctx, drawing);
    let title = match d.direction {
        DimensionDirection::Aligned => ids::PROPERTIES_DIMENSION_ALIGNED,
        _ => ids::PROPERTIES_DIMENSION_LINEAR,
    };
    let header = rows.header(
        crate::icons::icon_pcb_dimension(ctx.theme_id),
        rows.t(title),
        signex_i18n::UserText::new(d.label()),
    );
    body(
        &rows,
        header,
        d,
        (Shown::Clicked, Shown::Clicked),
        OverrideLook::default(),
    )
}

/// How the Override box of the tool's form takes typing.
#[derive(Debug, Clone, Copy, Default)]
struct OverrideLook {
    /// Tab paused the tool: the box stays live with its header off.
    is_paused: bool,
    /// Another window holds the dimension under way: the box is read-only
    /// here, veiled as during a pause elsewhere (#2842).
    is_held_elsewhere: bool,
}

/// The armed tool's form (mockup row 157): the same rows, editing what the
/// next dimension is placed with. A point not clicked yet shows blank, or
/// the pointer while To follows it.
pub(super) fn view_dimension_tool<'a>(
    ctx: &'a PanelContext,
    form: &DimensionToolForm,
) -> Element<'a, PanelMsg> {
    let d = &form.dimension;
    let rows = Rows::new(ctx, &SchDrawing::Dimension(d.clone()));
    let title = if form.is_aligned {
        ids::PROPERTIES_DIMENSION_ALIGNED
    } else {
        ids::PROPERTIES_DIMENSION_LINEAR
    };
    let header = rows.header(
        crate::icons::icon_pcb_dimension(ctx.theme_id),
        rows.t(title),
        rows.t(ids::PROPERTIES_DIMENSION_TOOL_CAPTION),
    );
    body(
        &rows,
        header,
        d,
        (
            Shown::of(form.has_from, false),
            Shown::of(form.has_to, form.is_to_following),
        ),
        OverrideLook {
            is_paused: form.is_paused,
            is_held_elsewhere: form.is_held_elsewhere,
        },
    )
}

/// Header, illustration, Measure and Text; `shown` says what From and To
/// hold.
fn body<'a>(
    rows: &Rows<'a>,
    header: Element<'a, PanelMsg>,
    d: &SchDimension,
    shown: (Shown, Shown),
    look: OverrideLook,
) -> Element<'a, PanelMsg> {
    Column::new()
        .width(Length::Fill)
        .push(header)
        .push(rows.illustration(illustration(rows, d)))
        .push(rows.section(
            "dimension_measure",
            ids::PROPERTIES_DIMENSION_SECTION_MEASURE,
            measure_rows(rows, d, shown),
        ))
        .push(rows.section(
            super::annotation::DIMENSION_TEXT_SECTION,
            ids::PROPERTIES_DIMENSION_SECTION_TEXT,
            text_rows(rows, d, shown.1 == Shown::Clicked, look),
        ))
        .boxed()
}

fn point_row<'a>(
    rows: &Rows<'a>,
    label: signex_i18n::MessageId,
    second: bool,
    p: signex_types::schematic::Point,
    shown: Shown,
) -> Element<'a, PanelMsg> {
    let at = (p.x, rows.ctx.shown_y(p.y));
    match shown {
        Shown::Blank => return rows.blank_point(rows.t(label)),
        Shown::Following => return rows.read_only_point(rows.t(label), Some(at)),
        Shown::Clicked => {}
    }
    rows.point(
        rows.t(label),
        (
            AnnotationField::DimensionPoint(second, Axis::X),
            AnnotationField::DimensionPoint(second, Axis::Y),
        ),
        at,
    )
}

fn measure_rows<'a>(
    rows: &Rows<'a>,
    d: &SchDimension,
    (from, to): (Shown, Shown),
) -> Vec<Element<'a, PanelMsg>> {
    let mm = rows
        .ctx
        .i18n
        .message_plain(ids::PROPERTIES_ANNOTATION_MM, &[]);
    let length = if to != Shown::Blank {
        format!("{:.3} {mm}", d.measured_mm())
    } else {
        mm.to_string()
    };
    vec![
        point_row(rows, ids::PROPERTIES_DIMENSION_FROM, false, d.from, from),
        point_row(rows, ids::PROPERTIES_DIMENSION_TO, true, d.to, to),
        rows.field(
            rows.t(ids::PROPERTIES_DIMENSION_LENGTH),
            rows.value(signex_i18n::UserText::new(length)),
        ),
        direction_row(rows, d),
    ]
}

fn direction_row<'a>(rows: &Rows<'a>, d: &SchDimension) -> Element<'a, PanelMsg> {
    rows.field(
        rows.t(ids::PROPERTIES_DIMENSION_DIRECTION),
        rows.segmented(
            [
                (
                    DimensionDirection::Horizontal,
                    ids::PROPERTIES_DIMENSION_HORIZONTAL,
                ),
                (
                    DimensionDirection::Vertical,
                    ids::PROPERTIES_DIMENSION_VERTICAL,
                ),
                (
                    DimensionDirection::Aligned,
                    ids::PROPERTIES_DIMENSION_ALIGNED_DIRECTION,
                ),
            ]
            .into_iter()
            .map(|(v, label)| (label, d.direction == v, AnnotationEdit::Direction(v)))
            .collect(),
        ),
    )
}

fn text_rows<'a>(
    rows: &Rows<'a>,
    d: &SchDimension,
    has_measure: bool,
    look: OverrideLook,
) -> Vec<Element<'a, PanelMsg>> {
    vec![
        units_row(rows, d),
        precision_row(rows, d),
        rows.field(
            rows.t(ids::PROPERTIES_DIMENSION_ARROWS),
            rows.dropdown(
                Choice::named(&DimensionArrows::ALL, arrows_label, &rows.ctx.i18n),
                Some(d.arrows),
                AnnotationEdit::Arrows,
            ),
        ),
        override_row(rows, d, has_measure, look),
    ]
}

fn units_row<'a>(rows: &Rows<'a>, d: &SchDimension) -> Element<'a, PanelMsg> {
    rows.field(
        rows.t(ids::PROPERTIES_DIMENSION_UNITS),
        rows.segmented(
            [
                (DimensionUnits::Mm, ids::PROPERTIES_DIMENSION_UNIT_MM),
                (DimensionUnits::Mil, ids::PROPERTIES_DIMENSION_UNIT_MIL),
                (DimensionUnits::In, ids::PROPERTIES_DIMENSION_UNIT_IN),
            ]
            .into_iter()
            .map(|(v, label)| (label, d.units == v, AnnotationEdit::Units(v)))
            .collect(),
        ),
    )
}

fn precision_row<'a>(rows: &Rows<'a>, d: &SchDimension) -> Element<'a, PanelMsg> {
    let precision_ids = [
        ids::PROPERTIES_DIMENSION_PRECISION_0,
        ids::PROPERTIES_DIMENSION_PRECISION_1,
        ids::PROPERTIES_DIMENSION_PRECISION_2,
        ids::PROPERTIES_DIMENSION_PRECISION_3,
    ];
    rows.field(
        rows.t(ids::PROPERTIES_DIMENSION_PRECISION),
        rows.segmented(
            (0u8..=3)
                .map(|p| {
                    (
                        precision_ids[usize::from(p)],
                        d.precision.min(3) == p,
                        AnnotationEdit::Precision(p),
                    )
                })
                .collect(),
        ),
    )
}

/// The Override text header, which switches its Text row. While the tool is
/// paused the box stays live with the header off: typing turns it on. While
/// another window holds the dimension the row is veiled and deaf.
fn override_row<'a>(
    rows: &Rows<'a>,
    d: &SchDimension,
    has_measure: bool,
    look: OverrideLook,
) -> Element<'a, PanelMsg> {
    let row = override_section(rows, d, has_measure, look.is_paused);
    crate::panels::properties::read_only_unless(rows.ctx, row, !look.is_held_elsewhere)
}

fn override_section<'a>(
    rows: &Rows<'a>,
    d: &SchDimension,
    has_measure: bool,
    is_paused: bool,
) -> Element<'a, PanelMsg> {
    let measured = if has_measure {
        d.measured_text()
    } else {
        String::new()
    };
    let input = if is_paused {
        rows.override_tool_input(d.override_text.clone().unwrap_or_default(), measured)
    } else {
        rows.input(
            AnnotationField::OverrideText,
            d.override_text.clone().unwrap_or(measured),
        )
    };
    signex_widgets::enable_section::EnableSection::new(
        rows.t(ids::PROPERTIES_DIMENSION_OVERRIDE),
        d.override_text.is_some(),
    )
    .on_toggle(|on| super::annotation::picked(AnnotationEdit::OverrideEnabled(on)))
    .live_while_off(is_paused)
    .view(
        crate::panels::enable_section::enable_section_style(&rows.ctx.tokens),
        rows.field(rows.t(ids::PROPERTIES_DIMENSION_OVERRIDE_TEXT), input),
    )
}

fn arrows_label(a: DimensionArrows) -> signex_i18n::MessageId {
    match a {
        DimensionArrows::FilledInside => ids::PROPERTIES_DIMENSION_ARROWS_INSIDE,
        DimensionArrows::FilledOutside => ids::PROPERTIES_DIMENSION_ARROWS_OUTSIDE,
        DimensionArrows::Open => ids::PROPERTIES_DIMENSION_ARROWS_OPEN,
    }
}

/// The measured span: its two points, extension lines and the dimension
/// line with the value; From / To named at the outer ends of the line.
fn illustration(rows: &Rows<'_>, d: &SchDimension) -> Illustration {
    const W: f32 = 240.0;
    const H: f32 = 110.0;
    const PAD: f32 = 34.0;
    let g = d.geometry();
    let all = d.outline_points();
    let min_x = all.iter().map(|p| p.x).fold(f64::INFINITY, f64::min);
    let min_y = all.iter().map(|p| p.y).fold(f64::INFINITY, f64::min);
    let max_x = all.iter().map(|p| p.x).fold(f64::NEG_INFINITY, f64::max);
    let max_y = all.iter().map(|p| p.y).fold(f64::NEG_INFINITY, f64::max);
    let span = ((max_x - min_x).max(max_y - min_y)).max(1e-6) as f32;
    let scale = ((W - 2.0 * PAD) / span).min((H - 2.0 * PAD) / span);
    let at = |p: signex_types::schematic::Point| {
        Point::new(
            PAD + (p.x - min_x) as f32 * scale,
            PAD + (p.y - min_y) as f32 * scale,
        )
    };
    let (from, to) = (at(d.from), at(d.to));
    let (a, b) = (at(g.line[0]), at(g.line[1]));
    let callout = Callout::new(a, b)
        .label(signex_i18n::UserText::new(d.label()))
        .extension(from, a)
        .extension(to, b);
    let end_label = |p: Point, toward: Point, id, field: &'static str| {
        let dx = p.x - toward.x;
        let anchor = if dx >= 0.0 {
            Anchor::Start
        } else {
            Anchor::End
        };
        Part::label(
            TextLabel {
                at: Point::new(p.x + dx.signum() * 6.0, p.y + 3.0),
                text: rows.t(id).into(),
                anchor,
                role: TextRole::Caption,
            },
            Ink::Faint,
        )
        .linked(field)
    };
    Illustration::new(W, H)
        .part(
            Part::new(
                Primitive::Circle {
                    center: from,
                    radius: 2.5,
                },
                Style::edge(),
            )
            .linked(FROM_KEY),
        )
        .part(
            Part::new(
                Primitive::Circle {
                    center: to,
                    radius: 2.5,
                },
                Style::edge(),
            )
            .linked(TO_KEY),
        )
        .part(Part::callout(callout).linked(FROM_KEY).linked(TO_KEY))
        .part(end_label(a, b, ids::PROPERTIES_DIMENSION_FROM, FROM_KEY))
        .part(end_label(b, a, ids::PROPERTIES_DIMENSION_TO, TO_KEY))
}

#[cfg(test)]
mod segmented_row_tests {
    use super::*;
    use signex_types::schematic::Point as SheetPoint;

    /// The texts of `row` laid out in a 300 px dock (narrower than the
    /// 320 px default), each on one line with the others.
    fn assert_one_line(row: Element<'_, PanelMsg>, labels: &[String]) {
        let shown = crate::layout_probe::lay_out_texts(row, iced::Size::new(300.0, 200.0));
        let ys: Vec<f32> = labels
            .iter()
            .map(|label| {
                shown
                    .iter()
                    .find(|t| &t.text == label)
                    .unwrap_or_else(|| panic!("{label}: {shown:?}"))
                    .bounds
                    .y
            })
            .collect();
        assert!(
            ys.iter().all(|y| (y - ys[0]).abs() < 0.5),
            "{labels:?} fold: {ys:?}"
        );
    }

    /// Mockup row 157 (#3460): Direction (Horizontal / Vertical / Aligned)
    /// and Precision (0 / 0.0 / 0.00 / 0.000) each stay on one line.
    #[test]
    fn direction_and_precision_stay_on_one_line_at_a_300_px_dock() {
        let (app, _boot) = crate::app::Signex::new();
        let ctx = app.document_view.panel_ctx.clone();
        let d = SchDimension::new(
            uuid::Uuid::from_u128(1),
            SheetPoint::new(0.0, 0.0),
            SheetPoint::new(25.4, 0.0),
            5.08,
            DimensionDirection::Horizontal,
        );
        let rows = Rows::new(&ctx, &SchDrawing::Dimension(d.clone()));
        let words = |ids: &[signex_i18n::MessageId]| -> Vec<String> {
            ids.iter().map(|id| rows.t(*id).into_string()).collect()
        };
        assert_one_line(
            direction_row(&rows, &d),
            &words(&[
                ids::PROPERTIES_DIMENSION_HORIZONTAL,
                ids::PROPERTIES_DIMENSION_VERTICAL,
                ids::PROPERTIES_DIMENSION_ALIGNED_DIRECTION,
            ]),
        );
        assert_one_line(
            precision_row(&rows, &d),
            &words(&[
                ids::PROPERTIES_DIMENSION_PRECISION_0,
                ids::PROPERTIES_DIMENSION_PRECISION_1,
                ids::PROPERTIES_DIMENSION_PRECISION_2,
                ids::PROPERTIES_DIMENSION_PRECISION_3,
            ]),
        );
    }
}
