//! Selection Filter (#2353): one chip per object kind. It decides what a
//! click, a box and the hover pick on the board; the header menu shows the
//! same chips. Under them `All - On` and the saved presets (#2383). Closed by
//! default, with the count of kinds on in its header (#2523, mockup row 93).

use iced::widget::text::Wrapping;
use iced::widget::{Column, Row, Space, container, row};
use iced::{Alignment, Element, Length, Widget as _};
use iced_aw::Wrap;
use pcb_geom::{PickFilter, PickKind};
use signex_i18n::{Localized, MessageId, UserText, ids, t};
use signex_widgets::{Label, text_input};

use crate::active_bar::CUSTOM_FILTER_PRESET_LIMIT;
use crate::panels::form_look;
use crate::styles::{PillTone, TypeScale};

use super::chrome::{Form, Head};
use super::{PanelMsg, PcbBoardMsg, PcbBoardSummary, SP, header};

const TS: TypeScale = TypeScale::DEFAULT;

/// The plus of Add Preset, drawn 12 px.
const GLYPH_PLUS: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16"><path d="M8 3.5v9M3.5 8h9" stroke="currentColor" stroke-width="1.5" stroke-linecap="round"/></svg>"#;

pub(super) fn section<'a>(
    form: &Form<'a>,
    board: &PcbBoardSummary,
) -> Option<Element<'a, PanelMsg>> {
    let labels: Vec<Localized> = PickKind::ALL
        .into_iter()
        .map(|kind| form.t(kind_label(kind)))
        .collect();
    let refs: Vec<&Localized> = labels.iter().collect();
    let chips = form.row(&refs, chips(form, &board.filter));
    let names: Vec<Localized> = [
        ids::PCB_BOARD_FILTER_ALL_ON,
        ids::PCB_BOARD_FILTER_PRESETS,
        ids::PCB_BOARD_FILTER_PRESET_ADD,
    ]
    .into_iter()
    .map(|id| form.t(id))
    .collect();
    let name_refs: Vec<&Localized> = names.iter().collect();
    let saved = form.row(&name_refs, presets(form, board));
    let count = form.pill(header::filter_count(form, board), PillTone::Neutral);
    form.section_with(
        "pcb_board_filter",
        ids::PCB_BOARD_SECTION_FILTER,
        Head::closed().summary(count),
        vec![chips, saved],
    )
}

/// One chip per kind. A kind the board editor cannot pick is inert and
/// dimmed, with a tooltip saying so.
pub(super) fn chips<'a>(form: &Form<'a>, filter: &PickFilter) -> Element<'a, PanelMsg> {
    let msg = |m: PcbBoardMsg| Some(PanelMsg::PcbBoard(m));
    let mut wrap = Wrap::new().spacing(SP.s).line_spacing(SP.s);
    for kind in PickKind::ALL {
        let label = form.t(kind_label(kind));
        let chip = if kind.is_pickable() {
            form.chip(
                label,
                filter.is_on(kind),
                msg(PcbBoardMsg::FilterKindToggled(kind)),
                None,
            )
        } else {
            let why = form.t(ids::PCB_BOARD_FILTER_UNAVAILABLE);
            form.chip(label, false, None, Some(why))
        };
        wrap = wrap.push(chip);
    }
    container(wrap).padding([SP.xs, SP.l]).boxed()
}

pub(crate) fn kind_label(kind: PickKind) -> MessageId {
    match kind {
        PickKind::Components => ids::PCB_BOARD_KIND_COMPONENTS,
        PickKind::Bodies3d => ids::PCB_BOARD_KIND_BODIES,
        PickKind::Keepouts => ids::PCB_BOARD_KIND_KEEPOUTS,
        PickKind::Tracks => ids::PCB_BOARD_KIND_TRACKS,
        PickKind::Arcs => ids::PCB_BOARD_KIND_ARCS,
        PickKind::Pads => ids::PCB_BOARD_KIND_PADS,
        PickKind::Vias => ids::PCB_BOARD_KIND_VIAS,
        PickKind::Regions => ids::PCB_BOARD_KIND_REGIONS,
        PickKind::Polygons => ids::PCB_BOARD_KIND_POLYGONS,
        PickKind::Fills => ids::PCB_BOARD_KIND_FILLS,
        PickKind::Texts => ids::PCB_BOARD_KIND_TEXTS,
        PickKind::Rooms => ids::PCB_BOARD_KIND_ROOMS,
        PickKind::Other => ids::PCB_BOARD_KIND_OTHER,
    }
}

/// One item of the footer row under the chips.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum FooterItem {
    /// `All - On`.
    AllOn,
    /// The muted 'Presets' caption, pushed to the right.
    PresetsCaption,
    /// A saved preset, by index.
    Preset(usize),
    /// Add Preset.
    AddPreset,
}

/// What an item is drawn as.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum FooterKind {
    /// A small bordered button (the mockup's `btn sm`).
    SmallButton,
    /// A small bordered button led by the 12 px plus.
    SmallButtonWithPlus,
    /// A muted caption, not a control.
    Caption,
}

impl FooterItem {
    pub(super) fn kind(self) -> FooterKind {
        match self {
            Self::AllOn | Self::Preset(_) => FooterKind::SmallButton,
            Self::AddPreset => FooterKind::SmallButtonWithPlus,
            Self::PresetsCaption => FooterKind::Caption,
        }
    }
}

/// The footer row in the mockup's order: All - On, the caption, the saved
/// presets, Add Preset.
pub(super) fn footer_items(preset_count: usize) -> Vec<FooterItem> {
    let mut items = vec![FooterItem::AllOn, FooterItem::PresetsCaption];
    items.extend((0..preset_count).map(FooterItem::Preset));
    items.push(FooterItem::AddPreset);
    items
}

/// One footer item drawn as its kind says.
fn footer_element<'a>(
    form: &Form<'a>,
    board: &PcbBoardSummary,
    item: FooterItem,
) -> Element<'a, PanelMsg> {
    let msg = |m: PcbBoardMsg| Some(PanelMsg::PcbBoard(m));
    let full = board.presets.len() >= CUSTOM_FILTER_PRESET_LIMIT;
    let (label, press, tip): (Label<'a>, Option<PanelMsg>, Option<Localized>) = match item {
        FooterItem::AllOn => (
            form.t(ids::PCB_BOARD_FILTER_ALL_ON).into(),
            msg(PcbBoardMsg::FilterAllToggled),
            None,
        ),
        FooterItem::PresetsCaption => (form.t(ids::PCB_BOARD_FILTER_PRESETS).into(), None, None),
        FooterItem::Preset(idx) => (
            preset_label(form, board, idx),
            msg(PcbBoardMsg::FilterPresetApplied(idx)),
            Some(form.t(ids::PCB_BOARD_FILTER_PRESET_APPLY_TIP)),
        ),
        FooterItem::AddPreset if full => (
            form.t(ids::PCB_BOARD_FILTER_PRESET_ADD).into(),
            None,
            Some(
                t!(form.i18n, ids::PCB_BOARD_FILTER_PRESET_FULL, "limit" => CUSTOM_FILTER_PRESET_LIMIT),
            ),
        ),
        FooterItem::AddPreset => (
            form.t(ids::PCB_BOARD_FILTER_PRESET_ADD).into(),
            msg(PcbBoardMsg::FilterPresetAdded),
            Some(form.t(ids::PCB_BOARD_FILTER_PRESET_ADD_TIP)),
        ),
    };
    match item.kind() {
        FooterKind::Caption => signex_widgets::text(label)
            .size(TS.caption)
            .color(form.faint())
            .wrapping(Wrapping::None)
            .boxed(),
        FooterKind::SmallButton => form.action(label, press, tip),
        FooterKind::SmallButtonWithPlus => form.action_with_icon(GLYPH_PLUS, label, press, tip),
    }
}

/// A saved preset's name, or "Filter N" while it has none.
fn preset_label<'a>(form: &Form<'a>, board: &PcbBoardSummary, idx: usize) -> Label<'a> {
    let named = board.presets.get(idx).filter(|p| !p.name.trim().is_empty());
    match named {
        Some(preset) => UserText::new(preset.name.clone()).into(),
        None => t!(form.i18n, ids::PANELS_FILTERS_UNNAMED, "number" => idx + 1).into(),
    }
}

/// The footer row (`All - On`, the muted 'Presets' caption pushed right, a
/// small button per saved preset (#2383) that applies it and selects it for
/// editing, Add Preset) and, for the selected preset, "Editing <name>", its
/// name and Delete (#2873).
fn presets<'a>(form: &Form<'a>, board: &PcbBoardSummary) -> Element<'a, PanelMsg> {
    let mut footer = Row::new()
        .spacing(SP.s)
        .align_y(Alignment::Center)
        .width(Length::Fill);
    let mut wrap = Wrap::new().spacing(SP.s).line_spacing(SP.s);
    for item in footer_items(board.presets.len()) {
        let element = footer_element(form, board, item);
        match item {
            FooterItem::AllOn => footer = footer.push(element),
            FooterItem::PresetsCaption => {
                footer = footer
                    .push(Space::new().width(Length::Fill).boxed())
                    .push(element);
            }
            FooterItem::Preset(_) | FooterItem::AddPreset => wrap = wrap.push(element),
        }
    }
    let footer = footer.push(Element::from(wrap));
    let mut column = Column::new().spacing(SP.s).push(footer.boxed());
    let edited = board
        .preset_editing
        .and_then(|idx| Some((idx, board.presets.get(idx)?)));
    if let Some((idx, preset)) = edited {
        let editing = signex_widgets::text(crate::active_bar::preset_editing_line(
            form.i18n, idx, preset,
        ))
        .size(TS.caption)
        .color(form.faint());
        column = column.push(editing.boxed());
        let name = text_input(
            form.t(ids::PCB_BOARD_FILTER_PRESET_NAME),
            preset.name.clone(),
        )
        .size(TS.body)
        .padding([SP.xs, SP.s])
        .on_input(move |name| PanelMsg::PcbBoard(PcbBoardMsg::FilterPresetRenamed(idx, name)))
        .style(form_look::text_input_style)
        .width(Length::Fill);
        let edit = row![
            name,
            form.action(
                form.t(ids::PCB_BOARD_DELETE),
                Some(PanelMsg::PcbBoard(PcbBoardMsg::FilterPresetRemoved(idx))),
                None,
            ),
        ]
        .spacing(SP.s)
        .align_y(Alignment::Center);
        column = column.push(edit.boxed());
    }
    container(column).padding([SP.xs, SP.l]).boxed()
}
