//! The toolbar (mockup row 193): Open (its menu, Ctrl+O), Flip, Drills,
//! mm / mil and Highlight net. With nothing open the tools that need files
//! are greyed with "Open files first" (mockup row 193f); Highlight net is
//! greyed with its reason when the files carry no X2 nets or nothing on a
//! net is selected.

use iced::widget::{container, row};
use iced::{Alignment, Element, Widget as _};
use signex_i18n::{Localized, MessageId, UserText, ids, t};
use signex_widgets::doc_tab_shell::Toolbar;
use signex_widgets::{segmented, text};

/// The Open menu's shortcut as the keymap spells it; shown as this OS
/// writes it (Ctrl+O, or ⌘O on macOS).
const OPEN_SHORTCUT: &str = "Mod+O";
/// Measure's key, handled on the tab (`measure/keys.rs`).
const MEASURE_SHORTCUT: &str = "M";

use super::icons::{Icon, icon};
use super::{Look, SP, TS};
use crate::app::gerber_viewer::state::{GerberViewerState, LengthUnit};
use crate::app::gerber_viewer::{CompareMsg, GerberViewerMsg, MeasureMsg};
use crate::kit::inset;
use crate::panels::graphite::hint_tooltip;
use crate::styles::ti;
use crate::styles::tokens::resolve;

pub(super) fn view<'a>(
    look: Look<'a>,
    viewer: &'a GerberViewerState,
) -> Toolbar<'a, GerberViewerMsg> {
    let open = viewer.open.as_ref();
    let flipped = open.is_some_and(|open| open.flipped);
    let drills = open.is_some_and(|open| open.drills_on_top);
    let mut bar = Toolbar::new()
        .push(tool(
            look,
            ids::GERBER_VIEWER_OPEN,
            viewer.open_menu,
            Some(GerberViewerMsg::OpenMenuToggled),
            t!(
                look.i18n,
                ids::GERBER_VIEWER_OPEN_TIP,
                "key" => crate::keymap::shown_in(OPEN_SHORTCUT, look.i18n)
            ),
        ))
        .separator()
        .push(needs_files(
            look,
            viewer,
            ids::GERBER_VIEWER_FLIP,
            flipped,
            GerberViewerMsg::FlipToggled,
            ids::GERBER_VIEWER_FLIP_TIP,
        ))
        .push(needs_files(
            look,
            viewer,
            ids::GERBER_VIEWER_DRILLS,
            drills,
            GerberViewerMsg::DrillsToggled,
            ids::GERBER_VIEWER_DRILLS_TIP,
        ))
        .push(highlight_net(look, viewer))
        .push(measure(look, viewer))
        .push(compare_with_board(look, viewer))
        .separator()
        .push(units(look, viewer));
    if let Some(open) = open {
        bar = bar.push_end(zoom_readout(look, open.camera.zoom));
    }
    if viewer.reading.is_some() {
        bar = bar.push_end(
            text(look.t(ids::GERBER_VIEWER_READING))
                .size(TS.dense)
                .color(resolve(look.tokens).ink3)
                .boxed(),
        );
    }
    bar
}

/// The zoom readout (mockup `.gv-bar .zm`): the camera's zoom as a percent
/// of the fit, in the caption mono ink, right-aligned in 42 px at least.
pub(super) fn zoom_readout<'a>(look: Look<'a>, zoom: f64) -> Element<'a, GerberViewerMsg> {
    let percent = format!("{:.0}%", zoom * 100.0);
    iced::widget::container(
        text(signex_i18n::UserText::new(percent))
            .size(TS.caption)
            .font(iced::Font::MONOSPACE)
            .color(resolve(look.tokens).ink3)
            .boxed(),
    )
    .width(iced::Length::Fixed(TS.body * 42.0 / 12.0))
    .align_x(iced::alignment::Horizontal::Right)
    .boxed()
}

/// A tool that acts only on open files.
fn needs_files<'a>(
    look: Look<'a>,
    viewer: &GerberViewerState,
    label: MessageId,
    on: bool,
    event: GerberViewerMsg,
    tip: MessageId,
) -> Element<'a, GerberViewerMsg> {
    if viewer.has_files() {
        tool(look, label, on, Some(event), look.t(tip))
    } else {
        needs_files_first(look, label)
    }
}

/// A tool greyed with "Open files first" (mockup row 193f).
fn needs_files_first<'a>(look: Look<'a>, label: MessageId) -> Element<'a, GerberViewerMsg> {
    let tip = look.t(ids::GERBER_VIEWER_NEEDS_FILES);
    tool(look, label, false, None, tip)
}

/// Highlight net, or why it cannot work now.
fn highlight_net<'a>(look: Look<'a>, viewer: &GerberViewerState) -> Element<'a, GerberViewerMsg> {
    let label = ids::GERBER_VIEWER_HIGHLIGHT_NET;
    let Some(open) = viewer.open.as_ref() else {
        return needs_files_first(look, label);
    };
    let on = open.net.is_some();
    let why_not = if !open.package.has_net_attributes() {
        Some(ids::GERBER_VIEWER_HIGHLIGHT_NET_NO_X2)
    } else if !on && open.selected_net().is_none() {
        Some(ids::GERBER_VIEWER_HIGHLIGHT_NET_NO_NET)
    } else {
        None
    };
    match why_not {
        Some(reason) => tool(look, label, false, None, look.t(reason)),
        None => tool(
            look,
            label,
            on,
            Some(GerberViewerMsg::NetHighlightToggled),
            look.t(ids::GERBER_VIEWER_HIGHLIGHT_NET_TIP),
        ),
    }
}

/// Measure (mockup row 193c), on while measuring.
fn measure<'a>(look: Look<'a>, viewer: &GerberViewerState) -> Element<'a, GerberViewerMsg> {
    let key = crate::keymap::shown_in(MEASURE_SHORTCUT, look.i18n);
    let (on, press, tip) = match viewer.open.as_ref() {
        Some(open) => (
            open.measure.active,
            Some(GerberViewerMsg::Measure(MeasureMsg::Toggled)),
            t!(look.i18n, ids::GERBER_MEASURE_TOOL_TIP, "key" => key.clone()),
        ),
        None => (false, None, look.t(ids::GERBER_VIEWER_NEEDS_FILES)),
    };
    let r = resolve(look.tokens);
    let ink = match (press.is_some(), on) {
        (false, _) => r.ink4,
        (true, true) => ti(look.tokens.accent),
        (true, false) => ti(look.tokens.text),
    };
    // The ruler, the name and the M key cap (mockup row 193c).
    let cap = container(text(UserText::new(key)).size(TS.caption))
        .padding(inset::horizontal(SP.xs))
        .style(crate::styles::key_cap(look.tokens));
    let face = row![
        icon(Icon::Ruler, TS.body, ink),
        text(look.t(ids::GERBER_MEASURE_TOOL))
            .size(TS.dense)
            .color(ink),
        cap,
    ]
    .spacing(SP.xs)
    .align_y(Alignment::Center);
    // A bordered small button, as every tool of this bar (U14).
    let face = crate::kit::button::small_face(look.tokens, face.boxed(), press);
    hint_tooltip(
        face,
        tip,
        look.tokens,
        iced::widget::tooltip::Position::Bottom,
    )
}

/// Compare with board (mockup row 193d): on while the compare shows, and
/// pressed again it stops.
fn compare_with_board<'a>(
    look: Look<'a>,
    viewer: &GerberViewerState,
) -> Element<'a, GerberViewerMsg> {
    let label = ids::GERBER_COMPARE_TOOL;
    let Some(open) = viewer.open.as_ref() else {
        return needs_files_first(look, label);
    };
    let on = open.compare.is_some();
    let press = if on {
        CompareMsg::StopPressed
    } else {
        CompareMsg::Requested
    };
    tool(
        look,
        label,
        on,
        Some(GerberViewerMsg::Compare(press)),
        look.t(ids::GERBER_COMPARE_TOOL_TIP),
    )
}

/// The leading glyph of each tool (mockup row 193).
fn glyph_of(label: MessageId) -> Option<Icon> {
    match label {
        ids::GERBER_VIEWER_OPEN => Some(Icon::Folder),
        ids::GERBER_VIEWER_FLIP => Some(Icon::Flip),
        ids::GERBER_VIEWER_DRILLS => Some(Icon::Drill),
        ids::GERBER_VIEWER_HIGHLIGHT_NET => Some(Icon::Net),
        ids::GERBER_COMPARE_TOOL => Some(Icon::Compare),
        _ => None,
    }
}

/// A toolbar button with its hint: its glyph, then its label (Open ends in
/// the chevron of its menu); accent ink while on, greyed and deaf without
/// a message.
fn tool<'a>(
    look: Look<'a>,
    label: MessageId,
    on: bool,
    on_press: Option<GerberViewerMsg>,
    tip: Localized,
) -> Element<'a, GerberViewerMsg> {
    let r = resolve(look.tokens);
    let ink = match (on_press.is_some(), on) {
        (false, _) => r.ink4,
        (true, true) => ti(look.tokens.accent),
        (true, false) => ti(look.tokens.text),
    };
    let glyph = crate::kit::metrics::BUTTON_GLYPH;
    let mut face = iced::widget::Row::<Element<'a, GerberViewerMsg>>::new()
        .spacing(crate::kit::metrics::BUTTON_GAP)
        .align_y(Alignment::Center);
    if let Some(lead) = glyph_of(label) {
        face = face.push(icon(lead, glyph, ink));
    }
    face = face.push(text(look.t(label)).size(TS.dense).color(ink).boxed());
    if label == ids::GERBER_VIEWER_OPEN {
        face = face.push(icon(Icon::Chevron, glyph, ink));
    }
    let face = crate::kit::button::small_face(look.tokens, face.boxed(), on_press);
    hint_tooltip(
        face,
        tip,
        look.tokens,
        iced::widget::tooltip::Position::Bottom,
    )
}

/// The mm | mil switch: the unit Properties reads lengths in.
fn units<'a>(look: Look<'a>, viewer: &GerberViewerState) -> Element<'a, GerberViewerMsg> {
    let cells: Vec<(LengthUnit, signex_widgets::Label<'a>)> = LengthUnit::ALL
        .into_iter()
        .map(|unit| (unit, look.t(unit_label(unit)).into()))
        .collect();
    segmented(
        cells,
        viewer.unit,
        resolve(look.tokens).segmented(TS.dense),
        GerberViewerMsg::UnitPicked,
    )
}

pub(in crate::app::gerber_viewer) fn unit_label(unit: LengthUnit) -> MessageId {
    match unit {
        LengthUnit::Mm => ids::GERBER_VIEWER_UNIT_MM,
        LengthUnit::Mil => ids::GERBER_VIEWER_UNIT_MIL,
    }
}
