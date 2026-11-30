//! A Net Blanket's Board pour section (#2664): the net Update PCB pours
//! (None asks for no pour), the outer copper layers it pours on and the pour
//! priority. Design note: `docs/SCHEMATIC_DIRECTIVES.md`, "Board pours".

use super::super::*;
use super::directive::{
    BlanketEdit, DirectivePanel, DraftField, caption_row, class_picker, control_row, value_input,
};
use super::rows::PanelStyle;
use signex_i18n::{ids, t};
use signex_types::schematic::BlanketBoardPour;

/// The layers the section offers, by board token, with their names.
const LAYERS: [(&str, signex_i18n::MessageId); 2] = [
    ("TopCopper", ids::PCB_LAYER_TOP_COPPER),
    ("BottomCopper", ids::PCB_LAYER_BOTTOM_COPPER),
];

/// The width of the priority box.
const PRIORITY_W: f32 = 64.0;

pub(super) fn push_section<'a>(
    col: Column<Element<'a, PanelMsg>>,
    ctx: &'a PanelContext,
    panel: &'a DirectivePanel,
    st: PanelStyle,
) -> Column<Element<'a, PanelMsg>> {
    let id = panel.directive.uuid();
    let edit = move |e: BlanketEdit| PanelMsg::EditBlanket(id, e);
    let i18n: &'a signex_i18n::I18n = &ctx.i18n;
    let muted = st.muted;
    let surface = st.palette.panel_bg;
    let pour: Option<&'a BlanketBoardPour> = panel.directive.board_pour();
    col.push(
        ctx.collapsible(
            "sel_blanket_board_pour",
            ids::PANELS_BLANKET_BOARD_POUR,
            &ctx.collapsed_sections,
            move || {
                let picker = class_picker(
                    i18n,
                    ids::PANELS_BLANKET_BOARD_POUR_NONE,
                    &panel.pour_nets,
                    pour.map(|p| p.net.as_str()),
                    move |net| edit(BlanketEdit::PourNet(net)),
                    true,
                );
                let mut rows = Column::new().push(control_row(
                    t!(i18n, ids::PANELS_BLANKET_BOARD_POUR_NET),
                    picker,
                    muted,
                ));
                if let Some(pour) = pour {
                    for (layer, name) in LAYERS {
                        let on = pour.layers.iter().any(|l| l == layer);
                        rows = rows.push(form_check_row(
                            t!(i18n, name),
                            on,
                            edit(BlanketEdit::PourLayer {
                                layer: layer.to_string(),
                                on: !on,
                            }),
                            muted,
                            surface,
                        ));
                    }
                    let priority = value_input(
                        panel.shown(DraftField::PourPriority, Some(f64::from(pour.priority))),
                        move |text| edit(BlanketEdit::PourPriority(text)),
                        PRIORITY_W,
                        panel.refused_ink(DraftField::PourPriority, ctx),
                    );
                    rows = rows.push(control_row(
                        t!(i18n, ids::PANELS_BLANKET_BOARD_POUR_PRIORITY),
                        priority,
                        muted,
                    ));
                }
                rows.push(caption_row(
                    t!(i18n, ids::PANELS_BLANKET_BOARD_POUR_NOTE),
                    ctx,
                ))
            },
        )
        .boxed(),
    )
}
