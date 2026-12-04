//! The Net tie switch of a placed part and the Joins row under it (mockup
//! row 215, #3145). The switch sets the part's `net_tie` flag in one undo
//! step; Joins lists, read-only, the nets the part's pins are on, read with
//! `signex_types::net_tie`, the functions `query_net_ties` answers with. A
//! power port has no `Net Tie` row, so it shows no switch.

use super::super::*;
use super::part_panel::{PartPanelMsg, part_msg};
use crate::styles::{Spacing, TypeScale};
use iced::Widget;
use signex_engine::info_keys;
use signex_i18n::{ids, t};
use signex_types::net_tie::{NetTiePin, NetTieStatus, nets_of, status_of};

const TS: TypeScale = TypeScale::DEFAULT;
const SP: Spacing = Spacing::DEFAULT;

/// What the net-tie rows of one part show.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct NetTieRows {
    pub is_on: bool,
    /// The distinct nets the part's pins are on, sorted.
    pub nets: Vec<String>,
    pub status: NetTieStatus,
}

/// The net-tie rows of the part `info` describes; `None` for a power port,
/// which carries no `Net Tie` row.
pub(super) fn net_tie_rows(info: &[(String, String)]) -> Option<NetTieRows> {
    let flag = info.iter().find(|(k, _)| k == info_keys::NET_TIE)?;
    let pins: Vec<NetTiePin> = super::pins::pin_rows(info)
        .into_iter()
        .filter_map(|row| {
            Some(NetTiePin {
                net: row.net?,
                pin: row.designator,
            })
        })
        .collect();
    Some(NetTieRows {
        is_on: flag.1 == "Yes",
        nets: nets_of(&pins).into_iter().map(str::to_string).collect(),
        status: status_of(&pins),
    })
}

/// Push the Net tie switch of the part `id`, and while it is on the Joins
/// row, onto the General rows `c`.
pub(super) fn push_net_tie_rows<'a>(
    c: Column<Element<'a, PanelMsg>>,
    ctx: &'a PanelContext,
    id: uuid::Uuid,
    muted: Color,
) -> Column<Element<'a, PanelMsg>> {
    let Some(rows) = net_tie_rows(&ctx.selection_info) else {
        return c;
    };
    let i18n = &ctx.i18n;
    let switch = signex_widgets::toggler(rows.is_on)
        .size(TS.heading)
        .on_toggle(move |on| part_msg(PartPanelMsg::NetTieToggled(id, on)));
    let caption = text(t!(i18n, ids::PROPERTIES_NET_TIE_CAPTION))
        .size(TS.caption)
        .color(muted)
        .width(Length::Fill)
        .boxed();
    // The switch starts the control column, as every Properties control
    // does; the caption wraps on its own line under it, so the row fits the
    // narrowest dock.
    let switch_row = property_row(t!(i18n, ids::PROPERTIES_NET_TIE), switch.boxed(), muted);
    let c = c.push(switch_row).push(caption);
    if !rows.is_on {
        return c;
    }
    c.push(joins_row(ctx, &rows, muted))
}

/// A label and its value, laid out as every Properties row.
fn property_row<'a>(
    label: impl Into<signex_widgets::Label<'a>>,
    value: Element<'a, PanelMsg>,
    muted: Color,
) -> Element<'a, PanelMsg> {
    container(
        iced::widget::row![
            property_label(label, muted),
            container(value).width(Length::FillPortion(PROPERTY_CONTROL_PORTION)),
        ]
        .spacing(SP.m)
        .align_y(iced::Alignment::Center),
    )
    .padding(crate::kit::inset::vertical(2.0))
    .width(Length::Fill)
    .boxed()
}

/// Joins: one read-only chip per net, then a note on what the tie does.
fn joins_row<'a>(ctx: &'a PanelContext, rows: &NetTieRows, muted: Color) -> Element<'a, PanelMsg> {
    let i18n = &ctx.i18n;
    let resolved = crate::styles::tokens::resolve(&ctx.tokens);
    let mut chips = iced::widget::Row::<Element<'a, PanelMsg>>::new()
        .spacing(SP.xs)
        .align_y(iced::Alignment::Center);
    let last = rows.nets.len().saturating_sub(1);
    for (i, net) in rows.nets.iter().enumerate() {
        if i > 0 && i == last {
            chips = chips.push(
                text(t!(i18n, ids::PROPERTIES_NET_TIE_AND))
                    .size(TS.caption)
                    .color(muted)
                    .boxed(),
            );
        }
        chips = chips.push(net_chip(net, resolved.line_strong, resolved.ink3));
    }
    let note = match rows.status {
        NetTieStatus::Joins => ids::PROPERTIES_NET_TIE_JOINS_NOTE,
        NetTieStatus::OneNet => ids::PROPERTIES_NET_TIE_ONE_NET,
        NetTieStatus::Open => ids::PROPERTIES_NET_TIE_OPEN,
    };
    let value = Column::<Element<'a, PanelMsg>>::new()
        .spacing(SP.xs)
        .push(chips.wrap().boxed())
        .push(text(t!(i18n, note)).size(TS.caption).color(muted).boxed())
        .boxed();
    property_row(t!(i18n, ids::PROPERTIES_NET_TIE_JOINS), value, muted)
}

/// One net as a read-only pill in the mono face.
fn net_chip<'a>(net: &str, edge: Color, ink: Color) -> Element<'a, PanelMsg> {
    let mono = crate::fonts::iced_font_for_family(crate::fonts::CHROME_MONO_FONT);
    container(
        text(signex_i18n::UserText::new(net))
            .size(TS.caption)
            .font(mono)
            .color(ink)
            .wrapping(iced::widget::text::Wrapping::None),
    )
    .padding([1.0, SP.s])
    .style(move |_: &Theme| container::Style {
        border: iced::Border {
            color: edge,
            width: 1.0,
            radius: 8.0.into(),
            ..iced::Border::default()
        },
        ..container::Style::default()
    })
    .boxed()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn info(rows: &[(&str, &str)]) -> Vec<(String, String)> {
        rows.iter()
            .map(|(k, v)| ((*k).to_string(), (*v).to_string()))
            .collect()
    }

    fn two_pin_part(flag: &str) -> Vec<(String, String)> {
        info(&[
            ("Reference", "R1"),
            (info_keys::NET_TIE, flag),
            ("Pin: 1", "~\tpassive\tNo"),
            ("Pin: 2", "~\tpassive\tNo"),
            ("Pin Net: 1", "N$4"),
            ("Pin Net: 2", "+3V3"),
        ])
    }

    #[test]
    fn a_tie_joins_the_nets_of_its_pins_sorted() {
        let rows = net_tie_rows(&two_pin_part("Yes")).expect("a part has the rows");
        assert!(rows.is_on);
        assert_eq!(rows.nets, ["+3V3", "N$4"]);
        assert_eq!(rows.status, NetTieStatus::Joins);
    }

    #[test]
    fn an_ordinary_part_shows_the_switch_off() {
        let rows = net_tie_rows(&two_pin_part("No")).expect("a part has the rows");
        assert!(!rows.is_on);
    }

    #[test]
    fn a_power_port_has_no_net_tie_rows() {
        let port = info(&[("Reference", "#PWR1"), ("Pin: 1", "~\tpower_in\tNo")]);
        assert_eq!(net_tie_rows(&port), None);
    }

    #[test]
    fn the_status_says_when_the_tie_joins_nothing() {
        let mut one_net = two_pin_part("Yes");
        one_net.retain(|(k, _)| k != "Pin Net: 2");
        one_net.push(("Pin Net: 2".into(), "N$4".into()));
        let rows = net_tie_rows(&one_net).expect("rows");
        assert_eq!(rows.nets, ["N$4"]);
        assert_eq!(rows.status, NetTieStatus::OneNet);

        let mut open = two_pin_part("Yes");
        open.retain(|(k, _)| !k.starts_with("Pin Net: "));
        let rows = net_tie_rows(&open).expect("rows");
        assert!(rows.nets.is_empty());
        assert_eq!(rows.status, NetTieStatus::Open);
    }

    /// Whether `sent` holds the switch turning the tie on.
    fn turned_on(sent: &[PanelMsg]) -> bool {
        sent.iter()
            .any(|m| matches!(m, PanelMsg::Part(PartPanelMsg::NetTieToggled(_, true))))
    }

    /// #3529: the Net tie switch starts the control column, as every
    /// Properties control does, and is not flush at the row's right end.
    /// Graphite Light and Dark.
    #[test]
    fn the_switch_sits_in_the_control_column() {
        use crate::kit::metrics::PROPERTY_LABEL_WIDTH;
        use crate::layout_probe::{find, lay_out_texts, messages_on_click_at};
        use signex_types::theme::{ThemeId, theme_tokens};
        const WINDOW: iced::Size = iced::Size::new(300.0, 200.0);
        let part = uuid::Uuid::from_u128(7);
        let (app, _boot) = crate::app::Signex::new();
        for id in [ThemeId::GraphiteLight, ThemeId::GraphiteDark] {
            let mut ctx = app.document_view.panel_ctx.clone();
            ctx.tokens = theme_tokens(id);
            ctx.selection_info = two_pin_part("No");
            let rows = || {
                push_net_tie_rows(Column::new().width(Length::Fill), &ctx, part, Color::BLACK)
                    .boxed()
            };
            let label = find(&lay_out_texts(rows(), WINDOW), "Net tie").bounds;
            let y = label.y + label.height / 2.0;
            let control = label.x + PROPERTY_LABEL_WIDTH + SP.m + TS.heading / 2.0;
            let sent = messages_on_click_at(rows(), WINDOW, None, iced::Point::new(control, y));
            assert!(turned_on(&sent), "{id:?}: {sent:?}");
            let end = iced::Point::new(WINDOW.width - 3.0, y);
            let sent = messages_on_click_at(rows(), WINDOW, None, end);
            assert!(!turned_on(&sent), "{id:?}: {sent:?}");
        }
    }
}
