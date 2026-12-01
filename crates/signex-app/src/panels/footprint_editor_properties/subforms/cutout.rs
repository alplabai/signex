//! Cutout role sub-form (mockup row 126): header, the hole in the board with its edge
//! radius, the Edge radius field and the "Limit depth (pocket)" switch with
//! the pocket's Depth and Cut from fields under it (#2595).

use iced::widget::Column;
use iced::{Element, Length, Point, Rectangle, Widget as _};
use signex_i18n::{I18n, ids, t};
use signex_sketch::attr::PocketSide;
use signex_sketch::id::SketchEntityId;
use signex_types::theme::ThemeTokens;
use signex_widgets::property_illustration::{
    Anchor, FieldId, Illustration, Ink, Leader, Paint, Part, Primitive, Style, TextRole, Tint,
};

use super::super::super::{
    CollapsedSections, CutoutSummary, FootprintEditorPanelContext, PanelMsg,
};
use super::super::pad::{Refusal, Shown, number_input, with_refusals};
use super::drawing::{canvas, centred, hatch, label};
use super::helpers::{
    Segment, caption, enable_section, field_row, form, header, illustration, input, is_open,
    section_header, segmented,
};
use crate::library::editor::footprint::cutout_depth::{
    DepthEntry, DepthRefusal, depth_buffer_key, read_depth,
};

pub(super) const EDGE_RADIUS: FieldId = FieldId::new("cutout.edge_radius");
pub(super) const POCKET: FieldId = FieldId::new("cutout.pocket");

const SECTION: &str = "fp_role_cutout";

/// The message the pocket switch sends: a pocket is a cutout that is not
/// through the board.
pub(super) fn pocket_toggled(id: SketchEntityId, is_pocket: bool) -> PanelMsg {
    PanelMsg::FpEditorSetCutoutThrough {
        id,
        value: !is_pocket,
    }
}

/// The message the Depth field sends with the text typed (#2595).
pub(super) fn depth_edited(id: SketchEntityId, value: String) -> PanelMsg {
    PanelMsg::FpEditorSetCutoutDepth { id, value }
}

/// The edge radius in mm when the expression is a plain length.
fn radius_mm(expr: &str) -> Option<f64> {
    crate::library::editor::footprint::length_literal::literal_mm(expr).filter(|mm| *mm >= 0.0)
}

pub(super) fn view<'a>(
    fp: &'a FootprintEditorPanelContext,
    cutout: &'a CutoutSummary,
    id: SketchEntityId,
    tokens: &'a ThemeTokens,
    collapsed: &'a CollapsedSections,
    i18n: &I18n,
) -> Element<'a, PanelMsg> {
    let mut parts = vec![
        header(
            t!(i18n, ids::EDITORS_ROLE_CUTOUT_TITLE),
            None,
            caption(t!(i18n, ids::EDITORS_ROLE_CUTOUT_CAPTION), tokens),
            tokens,
        ),
        illustration(drawing(cutout, i18n), fp, tokens),
    ];
    let open = is_open(SECTION, collapsed, true);
    parts.push(section_header(
        SECTION,
        t!(i18n, ids::EDITORS_ROLE_CUTOUT_SECTION),
        open,
        tokens,
        i18n,
    ));
    if !open {
        return form(parts);
    }
    parts.push(field_row(
        t!(i18n, ids::EDITORS_ROLE_CUTOUT_EDGE_RADIUS),
        input(
            t!(i18n, ids::EDITORS_ROLE_CUTOUT_SHARP_PLACEHOLDER),
            cutout.edge_radius_expr.clone().unwrap_or_default(),
            move |value| PanelMsg::FpEditorSetCutoutEdgeRadius { id, value },
        ),
        tokens,
    ));
    let is_pocket = !cutout.through;
    parts.push(enable_section(
        t!(i18n, ids::EDITORS_ROLE_CUTOUT_POCKET),
        is_pocket,
        move |on| pocket_toggled(id, on),
        (!is_pocket).then(|| t!(i18n, ids::EDITORS_ROLE_CUTOUT_THROUGH)),
        pocket_fields(fp, cutout, id, tokens, i18n),
        tokens,
    ));
    form(parts)
}

/// The fields under the pocket header (#2595), greyed while it is off: the
/// depth, refused text shown with its reason, and the face it is cut from.
fn pocket_fields<'a>(
    fp: &'a FootprintEditorPanelContext,
    cutout: &'a CutoutSummary,
    id: SketchEntityId,
    tokens: &'a ThemeTokens,
    i18n: &I18n,
) -> Element<'a, PanelMsg> {
    let shown = depth_shown(fp, cutout, id);
    let depth = field_row(
        t!(i18n, ids::EDITORS_ROLE_CUTOUT_DEPTH),
        number_input(&shown, move |value| depth_edited(id, value), tokens),
        tokens,
    );
    let side = |label, value: PocketSide| Segment {
        label,
        active: cutout.side == value,
        msg: Some(PanelMsg::FpEditorSetCutoutSide { id, value }),
    };
    let sides = field_row(
        t!(i18n, ids::EDITORS_ROLE_CUTOUT_SIDE),
        segmented(vec![
            side(t!(i18n, ids::EDITORS_ROLE_CUTOUT_SIDE_TOP), PocketSide::Top),
            side(
                t!(i18n, ids::EDITORS_ROLE_CUTOUT_SIDE_BOTTOM),
                PocketSide::Bottom,
            ),
        ]),
        tokens,
    );
    Column::<Element<'a, PanelMsg>>::new()
        .width(Length::Fill)
        .push(with_refusals(depth, &[shown.refusal], tokens, i18n))
        .push(sides)
        .boxed()
}

/// What the Depth field shows: the refused text and its reason while there
/// is one, else the stored depth.
pub(super) fn depth_shown(
    fp: &FootprintEditorPanelContext,
    cutout: &CutoutSummary,
    id: SketchEntityId,
) -> Shown {
    let stored = cutout.depth_expr.clone().unwrap_or_default();
    let Some(text) = fp.numeric_buffers.get(&depth_buffer_key(id)) else {
        return Shown {
            text: stored,
            refusal: None,
        };
    };
    let refusal = match read_depth(text, cutout.board_thickness_mm) {
        DepthEntry::Refused(DepthRefusal::NotANumber) => Some(Refusal::NotANumber),
        DepthEntry::Refused(DepthRefusal::NotPositive) => Some(Refusal::NotPositive),
        DepthEntry::Refused(DepthRefusal::TooDeep) => Some(Refusal::PocketTooDeep),
        DepthEntry::Refused(DepthRefusal::NoBoardThickness) => {
            Some(Refusal::PocketNoBoardThickness)
        }
        DepthEntry::Clear | DepthEntry::Expr(_) => None,
    };
    Shown {
        text: text.clone(),
        refusal,
    }
}

/// The board with the cutout in it: knocked out when it goes through, a
/// hatched pocket otherwise; a leader names the edge radius.
pub(super) fn drawing(cutout: &CutoutSummary, i18n: &I18n) -> Illustration {
    const SCALE: f32 = 30.0;
    let board = Rectangle {
        x: 14.0,
        y: 26.0,
        width: 236.0,
        height: 106.0,
    };
    let center = Point::new(124.0, 78.0);
    let hole = centred(center, 108.0, 72.0);
    let expr = cutout
        .edge_radius_expr
        .as_deref()
        .map(str::trim)
        .filter(|e| !e.is_empty());
    let radius = expr
        .and_then(radius_mm)
        .map_or(0.0, |mm| (mm as f32 * SCALE).min(hole.height / 2.0));
    let hole_style = if cutout.through {
        Style::edge().with_fill(Paint::Ink(Ink::Panel), Tint::Solid)
    } else {
        Style::edge()
    };
    let mut drawing = canvas()
        .part(Part::new(
            Primitive::RoundedRect {
                rect: board,
                radius: 3.0,
            },
            Style::edge().with_fill(Paint::Ink(Ink::Secondary), Tint::Wash),
        ))
        .part(label(
            Point::new(board.x + 6.0, board.y + 12.0),
            t!(i18n, ids::EDITORS_ROLE_CUTOUT_BOARD),
            Anchor::Start,
            TextRole::Note,
        ))
        .part(
            Part::new(Primitive::RoundedRect { rect: hole, radius }, hole_style)
                .linked_all([EDGE_RADIUS, POCKET]),
        );
    if !cutout.through {
        drawing = drawing.parts(
            hatch(hole, 5.0, Paint::Ink(Ink::Tertiary))
                .into_iter()
                .map(|part| part.linked(POCKET)),
        );
    }
    let inside = if cutout.through {
        t!(i18n, ids::EDITORS_ROLE_CUTOUT_THROUGH)
    } else {
        t!(i18n, ids::EDITORS_ROLE_CUTOUT_POCKET_SHORT)
    };
    let radius_text = match expr {
        Some(expr) => t!(
            i18n,
            ids::EDITORS_ROLE_CUTOUT_RADIUS_CALLOUT,
            "radius" => expr
        ),
        None => t!(i18n, ids::EDITORS_ROLE_CUTOUT_RADIUS_SHARP),
    };
    // The leader starts on the rounded corner, top right.
    let inset = radius * (1.0 - std::f32::consts::FRAC_1_SQRT_2);
    let corner = Point::new(hole.x + hole.width - inset, hole.y + inset);
    drawing
        .part(label(center, inside, Anchor::Middle, TextRole::Note).linked(POCKET))
        .part(
            Part::leader(Leader {
                at: corner,
                label_at: Point::new(260.0, 12.0),
                label: radius_text.into(),
                anchor: Anchor::End,
            })
            .linked(EDGE_RADIUS),
        )
}
