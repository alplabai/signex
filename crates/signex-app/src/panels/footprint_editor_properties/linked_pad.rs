//! The Linked pad section of a sketch entity that drives a pad (mockup row
//! 192, item D6; Caner 2026-11-28, #3244): "Pad N · instance" and Jump to
//! pad ▸, which shows that pad in Footprint mode. The canvas keeps only
//! "◂ Back to pad" beside the pad (`standalone::pad_link`).

use iced::widget::{Column, Row, container};
use iced::{Element, Length, Widget as _};
use signex_i18n::{ids, t};
use signex_widgets::text;

use super::super::{FootprintModeKind, PanelMsg, SketchFixMsg};
use super::body::{Ctx, caption, is_open, link, section};
use super::pad::instance_text;
use crate::styles::{Spacing, TypeScale, ti};

const SP: Spacing = Spacing::DEFAULT;
const TS: TypeScale = TypeScale::DEFAULT;

/// The section, open until it is closed.
pub(super) const KEY: &str = "fp_sketch_linked_pad";

/// The Linked pad section, in sketch mode while the selected entity drives
/// a pad; nothing otherwise.
pub(super) fn view_linked_pad<'a>(
    mut col: Column<Element<'a, PanelMsg>>,
    cx: Ctx<'a, '_>,
) -> Column<Element<'a, PanelMsg>> {
    let (tokens, i18n) = (cx.tokens, cx.i18n);
    let Some(linked) = cx.fp.linked_pad.as_ref() else {
        return col;
    };
    if cx.fp.mode_kind != FootprintModeKind::Sketch {
        return col;
    }
    let title = t!(i18n, ids::PROPERTIES_FP_LINKED_PAD_TITLE);
    col = col.push(section(KEY, &title, None, cx.collapsed, tokens, i18n));
    if !is_open(KEY, cx.collapsed) {
        return col;
    }
    let name = t!(
        i18n,
        ids::PROPERTIES_FP_LINKED_PAD_ROW,
        "number" => linked.number.as_str(),
        "instance" => instance_text(linked.instance, i18n)
    );
    let line = Row::new()
        .push(
            text(name)
                .size(TS.caption)
                .color(ti(tokens.text))
                .width(Length::Fill)
                .boxed(),
        )
        .push(link(
            t!(i18n, ids::SKETCH_TOOLS_JUMP_TO_PAD),
            PanelMsg::SketchFix(SketchFixMsg::JumpToPadClicked {
                entity: linked.entity,
            }),
            tokens,
        ))
        .spacing(SP.s)
        .align_y(iced::Alignment::Center);
    col.push(
        container(line)
            .padding([SP.xs, SP.m])
            .width(Length::Fill)
            .boxed(),
    )
    .push(caption(
        t!(i18n, ids::PROPERTIES_FP_LINKED_PAD_CAPTION),
        tokens,
    ))
}

#[cfg(test)]
#[path = "linked_pad_tests.rs"]
mod tests;
