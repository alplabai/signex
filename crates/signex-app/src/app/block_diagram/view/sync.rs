//! What the tab shows of the sync check (#3179, mockup row 171): the
//! toolbar's status ("In sync · 4 sheets · 4 connections", or an amber pill
//! "2 changes in the hierarchy"), and over the canvas the amber banner that
//! names the change with Re-sync and Show changes, which lists each change.
//! An empty diagram shows a line with Re-sync instead (#3178). Pure views;
//! the check itself is `block_diagram_sync::check`.

use iced::widget::{Column, column, container, row, scrollable};
use iced::{Alignment, Background, Border, Element, Length, Theme, Widget as _};
use signex_i18n::{Arg, I18n, Localized, ids, t};
use signex_types::block_diagram::{BlockDiagram, DiagramChange};
use signex_widgets::text;
use uuid::Uuid;

use super::{Look, SP, TS};
use crate::app::block_diagram::canvas_pending::PendingTips;
use crate::app::block_diagram::{CHANGES_LIST_ID, OpenDiagram, SyncState, TabEvent};
use crate::panels::graphite::hint_tooltip;
use crate::styles::{
    DialogButtonKind, LINE_HEIGHT, PillTone, dialog_button, pill, pill_colors, ti,
};

/// The height the banner's list of changes may take before it scrolls, in
/// body-text ems.
const CHANGES_EMS: f32 = 9.0;

/// What hovering the amber connection of each change shows (#3227): its
/// net and the two blocks it joins, in the words of the list's line. Plain
/// text, since the canvas draws it.
pub(super) fn pending_tips(look: Look<'_>, editor: OpenDiagram<'_>) -> PendingTips {
    let diagram = &editor.doc.diagram;
    let name = |block: Uuid| diagram.block(block).map_or("", |b| b.name.as_str());
    let mut tips = PendingTips::new();
    for (i, change) in editor.tab.sync.changes.iter().enumerate() {
        let (id, net, from, to) = match change {
            DiagramChange::ConnectionAdded {
                derived_from,
                from,
                to,
                ..
            } => (
                ids::BLOCK_DIAGRAM_SYNC_PENDING_ADDED,
                derived_from,
                *from,
                *to,
            ),
            DiagramChange::ConnectionRemoved {
                connection,
                derived_from,
            } => {
                let Some(link) = diagram.connection(*connection) else {
                    continue;
                };
                let ends = (link.from.block, link.to.block);
                (
                    ids::BLOCK_DIAGRAM_SYNC_PENDING_REMOVED,
                    derived_from,
                    ends.0,
                    ends.1,
                )
            }
            _ => continue,
        };
        let args: [(&str, Arg); 3] = [
            ("net", net.as_str().into()),
            ("from", name(from).into()),
            ("to", name(to).into()),
        ];
        tips.insert(i, look.i18n.message_plain(id, &args));
    }
    tips
}

/// The status as a chip (mockup row 171): the kit chip height and padding,
/// the pill fill and ink of `tone`.
pub(super) fn status_chip<'a>(
    look: Look<'a>,
    tone: PillTone,
    line: Localized,
) -> Element<'a, TabEvent> {
    let ink = pill_colors(look.tokens, tone).1;
    container(text(line).size(TS.dense).color(ink))
        .padding(crate::kit::inset::horizontal(crate::kit::metrics::CHIP_PAD_X))
        .center_y(Length::Fixed(crate::kit::metrics::CHIP_HEIGHT))
        .style(pill(look.tokens, tone))
        .boxed()
}

/// The toolbar's status after Re-sync; `None` before any check landed.
pub(super) fn status<'a>(look: Look<'a>, editor: OpenDiagram<'_>) -> Option<Element<'a, TabEvent>> {
    let sync = &editor.tab.sync;
    let caption = |line: Localized, tone| status_chip(look, tone, line);
    match sync.state() {
        SyncState::Unknown if sync.checking => Some(caption(
            look.t(ids::BLOCK_DIAGRAM_SYNC_CHECKING),
            PillTone::Neutral,
        )),
        SyncState::Unknown => None,
        SyncState::InSync {
            sheets,
            connections,
        } => Some(caption(
            t!(look.i18n, ids::BLOCK_DIAGRAM_SYNC_IN,
                "sheets" => sheets, "connections" => connections),
            PillTone::Ok,
        )),
        SyncState::OutOfSync { changes } => Some(caption(
            t!(look.i18n, ids::BLOCK_DIAGRAM_SYNC_CHANGES, "changes" => changes),
            PillTone::Warn,
        )),
        SyncState::NotChecked => {
            let reason = sync
                .refused
                .as_ref()
                .map_or_else(String::new, |why| why.render(look.i18n));
            let tip = t!(look.i18n, ids::BLOCK_DIAGRAM_SYNC_NOT_CHECKED_TIP, "reason" => reason);
            Some(hint_tooltip(
                caption(
                    look.t(ids::BLOCK_DIAGRAM_SYNC_NOT_CHECKED),
                    PillTone::Warn,
                ),
                tip,
                look.tokens,
                iced::widget::tooltip::Position::Bottom,
            ))
        }
    }
}

/// The amber banner over the canvas while the diagram is out of sync, with
/// Re-sync and Show changes; Show changes lists every change in it.
pub(super) fn banner<'a>(look: Look<'a>, editor: OpenDiagram<'a>) -> Option<Element<'a, TabEvent>> {
    let sync = &editor.tab.sync;
    if !matches!(sync.state(), SyncState::OutOfSync { .. }) {
        return None;
    }
    let ink = ti(look.tokens.text);
    let mut body: Column<Element<'a, TabEvent>> = column![
        text(look.t(ids::BLOCK_DIAGRAM_SYNC_BANNER_TITLE))
            .size(TS.body)
            .font(medium())
            .color(ink)
            .boxed(),
        text(look.t(ids::BLOCK_DIAGRAM_SYNC_BANNER_NOTE))
            .size(TS.dense)
            .color(ink)
            .boxed(),
    ]
    .spacing(SP.xs);
    if sync.expanded {
        let mut lines: Column<Element<'a, TabEvent>> = column![].spacing(SP.xs);
        for (i, change) in sync.changes.iter().enumerate() {
            let line = change_line(look.i18n, &editor.doc.diagram, change);
            // The line of a clicked amber connection (#3227) reads stronger.
            let line = if sync.focused == Some(i) {
                text(line).size(TS.dense).font(medium()).color(ink)
            } else {
                text(line)
                    .size(TS.dense)
                    .color(ti(look.tokens.text_secondary))
            };
            lines = lines.push(line.boxed());
        }
        // The list is as tall as its lines, up to the cap, then scrolls.
        let row = TS.dense * LINE_HEIGHT + SP.xs;
        let height = (row * sync.changes.len() as f32).min(TS.body * CHANGES_EMS);
        let list = scrollable(lines)
            .id(CHANGES_LIST_ID)
            .height(Length::Fixed(height));
        body = body.push(list.boxed());
    }
    let (toggle, toggled) = if sync.expanded {
        (ids::BLOCK_DIAGRAM_SYNC_HIDE_CHANGES, false)
    } else {
        (ids::BLOCK_DIAGRAM_SYNC_SHOW_CHANGES, true)
    };
    let actions = row![
        dialog_button(
            look.t(ids::BLOCK_DIAGRAM_RESYNC),
            DialogButtonKind::Primary,
            (!editor.doc.is_read_only()).then_some(TabEvent::ResyncPressed),
            look.tokens,
        ),
        dialog_button(
            look.t(toggle),
            DialogButtonKind::Secondary,
            Some(TabEvent::ShowChangesToggled(toggled)),
            look.tokens,
        ),
    ]
    .spacing(SP.s)
    .align_y(Alignment::Center);
    let body = body.push(actions.boxed());
    Some(
        container(body)
            .padding([SP.s, SP.m])
            .width(Length::Fill)
            .style(banner_style(look))
            .boxed(),
    )
}

/// The empty diagram's line with Re-sync (#3178): shown on any diagram with
/// no block while neither a check nor the tab's Re-sync (a New's fill) is
/// running; a check that could not read the hierarchy adds its reason.
pub(super) fn empty_state<'a>(
    look: Look<'a>,
    editor: OpenDiagram<'_>,
) -> Option<Element<'a, TabEvent>> {
    let sync = &editor.tab.sync;
    if !editor.doc.diagram.blocks.is_empty() || sync.checking || sync.resyncing {
        return None;
    }
    let mut lines: Column<Element<'a, TabEvent>> = column![
        text(look.t(ids::BLOCK_DIAGRAM_EMPTY))
            .size(TS.body)
            .color(ti(look.tokens.text_secondary))
            .boxed()
    ]
    .spacing(SP.s)
    .align_x(Alignment::Center);
    if let Some(why) = &sync.refused {
        let line =
            t!(look.i18n, ids::BLOCK_DIAGRAM_EMPTY_REFUSED, "reason" => why.render(look.i18n));
        lines = lines.push(
            text(line)
                .size(TS.dense)
                .color(ti(look.tokens.warning))
                .boxed(),
        );
    }
    let resync = dialog_button(
        look.t(ids::BLOCK_DIAGRAM_RESYNC),
        DialogButtonKind::Primary,
        (!editor.doc.is_read_only()).then_some(TabEvent::ResyncPressed),
        look.tokens,
    );
    Some(
        container(
            column![lines, resync]
                .spacing(SP.m)
                .align_x(Alignment::Center),
        )
        .center_x(Length::Fill)
        .center_y(Length::Fill)
        .boxed(),
    )
}

/// One change, worded with the diagram's block names and the sheets' paths.
pub(super) fn change_line(
    i18n: &I18n,
    diagram: &BlockDiagram,
    change: &DiagramChange,
) -> Localized {
    let name = |block: &Uuid| {
        diagram
            .block(*block)
            .map_or_else(String::new, |b| b.name.clone())
    };
    match change {
        DiagramChange::BlockAdded { name, path, .. } => t!(i18n,
            ids::BLOCK_DIAGRAM_SYNC_BLOCK_ADDED, "name" => name.as_str(), "path" => path.as_str()),
        DiagramChange::SheetMoved { from, to, .. } => t!(i18n,
            ids::BLOCK_DIAGRAM_SYNC_SHEET_MOVED, "from" => from.as_str(), "to" => to.as_str()),
        DiagramChange::NameFollowed { from, to, .. } => t!(i18n,
            ids::BLOCK_DIAGRAM_SYNC_NAME_FOLLOWED, "from" => from.as_str(), "to" => to.as_str()),
        DiagramChange::SheetRemoved { path, .. } => {
            t!(i18n, ids::BLOCK_DIAGRAM_SYNC_SHEET_REMOVED, "path" => path.as_str())
        }
        DiagramChange::SheetReturned { path, .. } => {
            t!(i18n, ids::BLOCK_DIAGRAM_SYNC_SHEET_RETURNED, "path" => path.as_str())
        }
        DiagramChange::RailsChanged { block, .. } => {
            t!(i18n, ids::BLOCK_DIAGRAM_SYNC_RAILS_CHANGED, "block" => name(block))
        }
        DiagramChange::PortAdded {
            block, name: port, ..
        } => t!(i18n, ids::BLOCK_DIAGRAM_SYNC_PORT_ADDED,
            "block" => name(block), "port" => port.as_str()),
        DiagramChange::PortRemoved {
            block, name: port, ..
        } => t!(i18n, ids::BLOCK_DIAGRAM_SYNC_PORT_REMOVED,
            "block" => name(block), "port" => port.as_str()),
        DiagramChange::PortChanged {
            block, name: port, ..
        } => t!(i18n, ids::BLOCK_DIAGRAM_SYNC_PORT_CHANGED,
            "block" => name(block), "port" => port.as_str()),
        DiagramChange::ConnectionAdded { derived_from, .. } => t!(i18n,
            ids::BLOCK_DIAGRAM_SYNC_CONNECTION_ADDED, "net" => derived_from.as_str()),
        DiagramChange::ConnectionChanged { derived_from, .. } => t!(i18n,
            ids::BLOCK_DIAGRAM_SYNC_CONNECTION_CHANGED, "net" => derived_from.as_str()),
        DiagramChange::ConnectionRemoved { derived_from, .. } => t!(i18n,
            ids::BLOCK_DIAGRAM_SYNC_CONNECTION_REMOVED, "net" => derived_from.as_str()),
    }
}

/// The banner box: the warning tone's soft fill with a hairline of it.
fn banner_style(look: Look<'_>) -> impl Fn(&Theme) -> container::Style + 'static {
    let (fill, ink) = pill_colors(look.tokens, PillTone::Warn);
    let edge = iced::Color { a: 0.35, ..ink };
    move |_: &Theme| container::Style {
        background: Some(Background::Color(fill)),
        border: Border {
            width: 1.0,
            color: edge,
            radius: crate::styles::Radii::GRAPHITE.button.into(),
            ..Border::default()
        },
        ..container::Style::default()
    }
}

fn medium() -> iced::Font {
    iced::Font {
        weight: iced::font::Weight::Medium,
        ..crate::fonts::iced_font_for_family(crate::fonts::DEFAULT_UI_FONT)
    }
}

/// The banner over the canvas, the canvas under it.
pub(super) fn over_canvas<'a>(
    banner: Element<'a, TabEvent>,
    canvas: Element<'a, TabEvent>,
) -> Element<'a, TabEvent> {
    column![
        container(banner).padding([SP.s, SP.m]).width(Length::Fill),
        canvas,
    ]
    .height(Length::Fill)
    .boxed()
}
