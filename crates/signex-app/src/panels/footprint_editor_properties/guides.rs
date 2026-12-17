//! The Guides section under the Grid Manager (#2727, Caner 2026-12-16): one
//! row per guide, drawn with the Grid Manager's own table row, showing a box
//! that shows or hides the guide, its direction and its position. Direction
//! and position are read-only here; the box flips the guide's `enabled`
//! flag, which the canvas and the guide snap both read.
//!
//! The header's + opens a menu of Vertical and Horizontal floating over the
//! list (mockup row 236); a pick arms the next canvas click to place that
//! guide (`state::GuideAdd`).

use iced::widget::Column;
use iced::{Element, Widget as _};
use signex_i18n::{UserText, ids, t};
use signex_widgets::{checkbox, text};

use super::super::{FpGuideMsg, PanelMsg};
use super::body::{Ctx, caption, ghost, is_open, rule, section};
use super::managers::{Cells, table_row, tipped};
use crate::kit::MenuItem;
use crate::panels::field_dropdown::FieldDropdown;
use crate::panels::{FootprintGuideRow, form_look};
use crate::styles::tokens::resolve;
use crate::styles::{Spacing, TypeScale, ti};

const TS: TypeScale = TypeScale::DEFAULT;
const SP: Spacing = Spacing::DEFAULT;

const KEY: &str = "fp_guides";
/// Width of the + menu, in body text sizes (mockup row 236: 150 px).
const MENU_EMS: f32 = 12.5;

fn msg(m: FpGuideMsg) -> PanelMsg {
    PanelMsg::FpEditorGuide(m)
}

/// The header's +, with its menu floating under it while open.
fn add_button<'a>(cx: Ctx<'a, '_>) -> Element<'a, PanelMsg> {
    let Ctx {
        fp, tokens, i18n, ..
    } = cx;
    let plus = ghost(
        t!(i18n, ids::EDITORS_FP_PROPS_GUIDE_ADD),
        Some(msg(FpGuideMsg::MenuToggled)),
        tokens,
    );
    let plus = tipped(plus, t!(i18n, ids::EDITORS_FP_PROPS_GUIDE_ADD_TIP));
    if !fp.guide_menu_open {
        return plus;
    }
    let items = vec![
        MenuItem::row(
            t!(i18n, direction_label(true)),
            msg(FpGuideMsg::VerticalPicked),
        ),
        MenuItem::row(
            t!(i18n, direction_label(false)),
            msg(FpGuideMsg::HorizontalPicked),
        ),
    ];
    let menu = crate::kit::menu(tokens, items, TS.body * MENU_EMS);
    FieldDropdown::new(plus, menu, SP.xs)
        .on_outside_press(msg(FpGuideMsg::MenuClosed))
        .boxed()
}

fn direction_label(is_vertical: bool) -> signex_i18n::MessageId {
    if is_vertical {
        ids::PCB_BOARD_GUIDE_VERTICAL
    } else {
        ids::PCB_BOARD_GUIDE_HORIZONTAL
    }
}

/// One guide: the shown box, its direction and its position as the user
/// reads it (the panel context holds it from the board origin on a board).
fn guide_row<'a>(cx: Ctx<'a, '_>, idx: usize, guide: &FootprintGuideRow) -> Element<'a, PanelMsg> {
    let tokens = cx.tokens;
    let ink = if guide.enabled {
        ti(tokens.text)
    } else {
        resolve(tokens).ink4
    };
    let shown = checkbox(guide.enabled)
        .on_toggle(move |_| PanelMsg::FpEditorGuideToggle(idx))
        .size(TS.body)
        .spacing(iced::Pixels::ZERO)
        .style(form_look::checkbox_style)
        .boxed();
    let direction = text(t!(cx.i18n, direction_label(guide.is_vertical)))
        .size(TS.body)
        .color(ink)
        .boxed();
    let position = text(UserText::new(format!("{:.3}", guide.position_mm)))
        .size(TS.body)
        .color(ink)
        .boxed();
    table_row(Cells {
        check: tipped(shown, t!(cx.i18n, ids::EDITORS_FP_PROPS_GUIDE_SHOWN_TIP)),
        name: direction,
        step: position,
        ..Cells::empty()
    })
}

/// The Guides section, under the Grid Manager.
pub(super) fn view_guides<'a>(
    mut col: Column<Element<'a, PanelMsg>>,
    cx: Ctx<'a, '_>,
) -> Column<Element<'a, PanelMsg>> {
    let Ctx {
        fp, tokens, i18n, ..
    } = cx;
    let title = t!(i18n, ids::EDITORS_FP_PROPS_SECTION_GUIDES);
    let add = add_button(cx);
    col = col.push(section(KEY, &title, Some(add), cx.collapsed, tokens, i18n));
    if !is_open(KEY, cx.collapsed) {
        return col;
    }
    if fp.guides.is_empty() {
        return col.push(caption(t!(i18n, ids::EDITORS_FP_PROPS_GUIDES_NONE), tokens));
    }
    let head = |id: signex_i18n::MessageId| {
        text(t!(i18n, id))
            .size(TS.caption)
            .color(resolve(tokens).ink4)
            .boxed()
    };
    col = col.push(table_row(Cells {
        name: head(ids::EDITORS_FP_PROPS_GUIDE_DIRECTION),
        step: head(ids::EDITORS_FP_PROPS_GUIDE_POSITION),
        ..Cells::empty()
    }));
    col = col.push(rule(tokens));
    for (idx, guide) in fp.guides.iter().enumerate() {
        col = col.push(guide_row(cx, idx, guide));
    }
    col
}
