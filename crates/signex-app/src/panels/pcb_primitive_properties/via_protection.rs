//! The Via panel's Protection section (mockup row 96, #2576): the IPC-4761
//! Type preset, Fill, Plug From, Cap and Tented per side, each stored per
//! via. A via's type includes its protection, so a change here makes the
//! via a type of its own until a stored type matches it; the link opens
//! the Layer Stack Manager's Via Types sub-tab, where types are stored.

use iced::widget::{pick_list, row};
use iced::{Element, Length, Widget as _};
use signex_i18n::{I18n, Localized, MessageId, ids, t};
use signex_types::pcb_via_protection::{Ipc4761, PlugSide, ViaFill};
use signex_widgets::dropdown_style::GraphiteDropdown as _;
use signex_widgets::text;

use super::drawing::via as drawing;
use super::linked::{Segment, segments};
use super::mask::{flag_box, greyed_unless};
use super::rows::{Look, Section, labelled, with_tip};
use super::stack_rows::{caption, linked, pill};
use super::via::ViaMsg;
use super::{PcbPrimitiveMsg, PrimitiveFlag, SP, TS, ViaFacts};
use crate::panels::PanelMsg;
use crate::styles::tokens::resolve;

/// A protection type in the Type dropdown.
#[derive(Debug, Clone, PartialEq)]
struct ClassChoice {
    class: Ipc4761,
    label: String,
}

/// The catalog name of an IPC-4761 class, as the Type dropdowns and the
/// Protection pill show it.
pub(crate) fn class_label(class: Ipc4761) -> MessageId {
    match class {
        Ipc4761::Open => ids::PCB_PRIM_IPC_OPEN,
        Ipc4761::IA => ids::PCB_PRIM_IPC_IA,
        Ipc4761::IB => ids::PCB_PRIM_IPC_IB,
        Ipc4761::II => ids::PCB_PRIM_IPC_II,
        Ipc4761::IIIA => ids::PCB_PRIM_IPC_IIIA,
        Ipc4761::IIIB => ids::PCB_PRIM_IPC_IIIB,
        Ipc4761::IVA => ids::PCB_PRIM_IPC_IVA,
        Ipc4761::IVB => ids::PCB_PRIM_IPC_IVB,
        Ipc4761::V => ids::PCB_PRIM_IPC_V,
        Ipc4761::VIA => ids::PCB_PRIM_IPC_VIA,
        Ipc4761::VIB => ids::PCB_PRIM_IPC_VIB,
        Ipc4761::VII => ids::PCB_PRIM_IPC_VII,
        Ipc4761::Custom => ids::PCB_PRIM_IPC_CUSTOM,
    }
}

/// The short name of a class: "Type I-b", "open", "Custom". A via type's
/// spec and the Protection header's chip both name it so.
pub(crate) fn class_short(i18n: &I18n, class: Ipc4761) -> Localized {
    match class.code() {
        Some(code) => t!(i18n, ids::PCB_PRIM_IPC_CODE, "code" => code),
        None if class == Ipc4761::Open => t!(i18n, ids::PCB_PRIM_IPC_SHORT_OPEN),
        None => t!(i18n, ids::PCB_PRIM_IPC_CUSTOM),
    }
}

/// The Protection header's badge (mockup row 96): the class chip and
/// "from type".
fn protection_badge<'a>(look: Look<'a>, class: Ipc4761) -> Element<'a, PanelMsg> {
    row![
        pill(look, class_short(&look.ctx.i18n, class)),
        text(look.t(ids::PCB_PRIM_FROM_TYPE))
            .size(TS.dense)
            .color(resolve(look.tokens()).ink4)
            .wrapping(iced::widget::text::Wrapping::None)
            .boxed(),
    ]
    .spacing(SP.xs)
    .align_y(iced::Alignment::Center)
    .boxed()
}

/// A Via panel event as the message a segment or dropdown sends.
fn via_msg(msg: ViaMsg) -> PcbPrimitiveMsg {
    PcbPrimitiveMsg::Via(msg)
}

pub(super) fn protection<'a>(look: Look<'a>, f: &'a ViaFacts) -> Option<Element<'a, PanelMsg>> {
    let common = &f.common;
    let live = common.is_editable() && !common.target.is_placement();
    let class = f.protection.map(|p| p.class());
    let mut s = Section::new(look, ids::PCB_PRIM_PROTECTION).collapsible(
        "pcb_prim.via.protection",
        false,
        None,
    );
    if let Some(class) = class {
        s = s.badge(protection_badge(look, class));
    }
    s.push(
        common,
        ids::PCB_PRIM_PROTECTION_TYPE,
        linked(
            look,
            common,
            drawing::PROTECTION,
            labelled(
                look,
                ids::PCB_PRIM_PROTECTION_TYPE,
                with_tip(
                    look,
                    type_list(look, f, class, live),
                    ids::PCB_PRIM_PROTECTION_TYPE_TIP,
                ),
            ),
        ),
    );
    let row_of = |cells: Vec<(MessageId, bool, ViaMsg)>, tip: MessageId| {
        let cells = cells
            .into_iter()
            .map(|(id, is_on, msg)| Segment {
                label: look.t(id),
                is_on,
                msg: live.then(|| via_msg(msg)),
            })
            .collect();
        with_tip(look, segments(cells), tip)
    };
    let target = &common.target;
    let fill = f.protection.map(|p| p.fill);
    let fill_cell = |id, value: ViaFill| {
        let msg = ViaMsg::FillPicked {
            target: target.clone(),
            fill: value,
        };
        (id, fill == Some(value), msg)
    };
    s.push(
        common,
        ids::PCB_PRIM_FILL,
        labelled(
            look,
            ids::PCB_PRIM_FILL,
            row_of(
                vec![
                    fill_cell(ids::PCB_PRIM_NONE, ViaFill::None),
                    fill_cell(ids::PCB_PRIM_FILL_PLUG, ViaFill::Plugged),
                    fill_cell(ids::PCB_PRIM_FILL_RESIN, ViaFill::Resin),
                    fill_cell(ids::PCB_PRIM_FILL_CONDUCTIVE, ViaFill::Conductive),
                ],
                ids::PCB_PRIM_FILL_TIP,
            ),
        ),
    );
    if let Some(p) = f.protection.filter(|p| p.fill == ViaFill::Plugged) {
        let side_cell = |id, side: PlugSide| {
            let msg = ViaMsg::PlugFromPicked {
                target: target.clone(),
                side,
            };
            (id, p.plug_from == side, msg)
        };
        s.push(
            common,
            ids::PCB_PRIM_PLUG_FROM,
            labelled(
                look,
                ids::PCB_PRIM_PLUG_FROM,
                row_of(
                    vec![
                        side_cell(ids::PCB_PRIM_TOP, PlugSide::Top),
                        side_cell(ids::PCB_PRIM_BOTTOM, PlugSide::Bottom),
                        side_cell(ids::PCB_PRIM_BOTH, PlugSide::Both),
                    ],
                    ids::PCB_PRIM_PLUG_FROM_TIP,
                ),
            ),
        );
    }
    let capped = f.protection.map(|p| p.capped);
    let cap_cell = |id, on: bool| {
        let msg = ViaMsg::CapPicked {
            target: target.clone(),
            capped: on,
        };
        (id, capped == Some(on), msg)
    };
    s.push(
        common,
        ids::PCB_PRIM_CAP,
        labelled(
            look,
            ids::PCB_PRIM_CAP,
            row_of(
                vec![
                    cap_cell(ids::PCB_PRIM_NONE, false),
                    cap_cell(ids::PCB_PRIM_CAPPED, true),
                ],
                ids::PCB_PRIM_CAP_TIP,
            ),
        ),
    );
    tented_row(look, f, &mut s);
    s.push_row(caption(look, look.t(ids::PCB_PRIM_PROTECTION_FROM_TYPE)));
    s.push_row(
        iced::widget::container(super::via::via_types_link(
            look,
            look.t(ids::PCB_PRIM_EDIT_VIA_TYPES),
        ))
        .padding([0.0, super::rows::PAD_X])
        .boxed(),
    );
    s.finish()
}

/// The Type dropdown: every IPC-4761 type; picking one with settings sets
/// them on the vias in one step. Open, II and Custom name what the vias
/// have; picking II or Custom changes nothing, as neither has one set of
/// settings the board stores.
fn type_list<'a>(
    look: Look<'a>,
    f: &'a ViaFacts,
    class: Option<Ipc4761>,
    live: bool,
) -> Element<'a, PanelMsg> {
    let choices: Vec<ClassChoice> = Ipc4761::ALL
        .into_iter()
        .map(|class| ClassChoice {
            class,
            label: look.t(class_label(class)).into_string(),
        })
        .collect();
    let selected = class.and_then(|c| choices.iter().find(|x| x.class == c).cloned());
    let target = f.common.target.clone();
    let list = pick_list(selected, choices, |c: &ClassChoice| c.label.clone())
        .graphite()
        .padding(SP.s)
        .width(Length::Fill);
    if live {
        list.on_select(move |c: ClassChoice| {
            PanelMsg::PcbPrimitive(via_msg(ViaMsg::ProtectionTypePicked {
                target: target.clone(),
                class: c.class,
            }))
        })
        .boxed()
    } else {
        greyed_unless(look, false, list.boxed())
    }
}

/// Tented Top and Bottom, each greyed on a side the vias do not reach.
fn tented_row<'a>(look: Look<'a>, f: &'a ViaFacts, s: &mut Section<'a>) {
    let common = &f.common;
    let side = |flag: PrimitiveFlag, label: MessageId, tented: Option<bool>, reaches: bool| {
        greyed_unless(
            look,
            reaches,
            flag_box(look, common, flag, label, tented, ids::PCB_PRIM_TENTED_TIP),
        )
    };
    let (top, bottom) = f.reaches;
    s.push(
        common,
        ids::PCB_PRIM_TENTED,
        linked(
            look,
            common,
            drawing::TENT,
            labelled(
                look,
                ids::PCB_PRIM_TENTED,
                row![
                    side(
                        PrimitiveFlag::TentedTop,
                        ids::PCB_PRIM_TOP,
                        f.top.tented,
                        top
                    ),
                    side(
                        PrimitiveFlag::TentedBottom,
                        ids::PCB_PRIM_BOTTOM,
                        f.bottom.tented,
                        bottom
                    ),
                ]
                .spacing(SP.m)
                .boxed(),
            ),
        ),
    );
    if !bottom {
        s.push_row(caption(look, look.t(ids::PCB_PRIM_NO_MASK_BOTTOM)));
    }
    if !top {
        s.push_row(caption(look, look.t(ids::PCB_PRIM_NO_MASK_TOP)));
    }
}
