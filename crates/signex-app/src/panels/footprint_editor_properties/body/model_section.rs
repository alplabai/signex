//! The 3D model section of the nothing-selected body (#3132, Caner
//! 2026-11-27): the footprint's STEP model, its file name and the start of
//! its SHA-256 with Attach STEP… (to replace it) and Remove, or a help line
//! and Attach STEP…. Shown in every editor mode. Attach STEP… opens the same
//! file dialog as Tools ▸ Attach STEP Model….

use iced::widget::{Column, row};
use iced::{Element, Length, Widget as _};
use signex_i18n::{ids, t};

use super::Ctx;
use super::header::{caption, ghost, is_open, kv_row, section};
use crate::panels::{FpModelMsg, PanelMsg};
use crate::styles::Spacing;

const SP: Spacing = Spacing::DEFAULT;

const MODEL_KEY: &str = "fp_3d_model";

pub(super) fn view<'a>(
    mut col: Column<Element<'a, PanelMsg>>,
    cx: Ctx<'a, '_>,
) -> Column<Element<'a, PanelMsg>> {
    let Ctx {
        fp, tokens, i18n, ..
    } = cx;
    let title = t!(i18n, ids::LIBRARY_STEP_TITLE);
    col = col.push(section(MODEL_KEY, &title, None, cx.collapsed, tokens, i18n));
    if !is_open(MODEL_KEY, cx.collapsed) {
        return col;
    }
    let attach = ghost(
        t!(i18n, ids::LIBRARY_STEP_ATTACH),
        Some(PanelMsg::FpModel(FpModelMsg::AttachClicked)),
        tokens,
    );
    let buttons = match &fp.step_model {
        Some(model) => {
            col = col
                .push(kv_row(
                    &t!(i18n, ids::LIBRARY_STEP_FILE),
                    model.filename.clone(),
                    tokens,
                    i18n,
                ))
                .push(kv_row(
                    &t!(i18n, ids::LIBRARY_STEP_HASH),
                    model.hash.clone(),
                    tokens,
                    i18n,
                ));
            let remove = ghost(
                t!(i18n, ids::LIBRARY_STEP_REMOVE),
                Some(PanelMsg::FpModel(FpModelMsg::RemoveClicked)),
                tokens,
            );
            row![attach, remove]
        }
        None => {
            col = col.push(caption(t!(i18n, ids::LIBRARY_STEP_HELP), tokens));
            row![attach]
        }
    };
    col.push(
        iced::widget::container(buttons.spacing(SP.s))
            .padding([SP.xs, SP.m])
            .width(Length::Fill)
            .boxed(),
    )
}
