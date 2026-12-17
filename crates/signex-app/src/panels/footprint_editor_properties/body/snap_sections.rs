//! The Snap & Grid part of the nothing-selected body: the grid and snap
//! illustration, Snap Options, the Grid Manager and the Guides under it.

use iced::Element;
use iced::widget::Column;

use super::Ctx;
use crate::panels::PanelMsg;

pub(super) fn view<'a>(
    mut col: Column<Element<'a, PanelMsg>>,
    cx: Ctx<'a, '_>,
) -> Column<Element<'a, PanelMsg>> {
    col = col.push(super::super::illustration::view_illustration(
        super::snap_illustration::illustration(cx.fp, cx.i18n),
        &cx.fp.illustration_hover,
        cx.tokens,
    ));
    col = super::super::snap_options::view_snap_options(col, cx, false);
    col = super::super::managers::view_grid_manager(col, cx);
    super::super::guides::view_guides(col, cx)
}
