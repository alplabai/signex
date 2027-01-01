//! The area panel (#2393, #2523, mockup row 99): fills, solid regions, polygon pours,
//! keepouts and pour cutouts. Under the illustration: Net Information and the
//! net of a copper area, the layer, a keepout's kinds, a pour cutout's
//! vertices and area (#2871); a pour's Pour section with its
//! fill rules, its fill mode and corners (`pour_shape`, #2578, #2579), its
//! thermal relief (#2580), and the Copper card with what the fill holds,
//! Repour, Unfill (#2506), Shelve or Unshelve and the board-wide menu.

use std::path::PathBuf;

use iced::widget::{Space, column, container, row};
use iced::{Element, Length, Theme, Widget as _};
use signex_i18n::{MessageId, UserText, ids, t};
use signex_types::theme::ThemeTokens;
use signex_widgets::enable_section::{EnableSection, dependents_veil};
use signex_widgets::inert::Inert;
use signex_widgets::{Label, button, text};

use super::drawing::zone as dz;
use super::linked::{
    illustration, linked, linked_row, prefixed, read_only, two_fields, unit, with_unit,
};
use super::pour_shape;
use super::rows::{
    Look, Section, chip, dropdown, field, fixed_checkbox, labelled, live_checkbox, mm_field,
    net_row, optional_mm_field, stack, with_tip,
};
use super::{
    PcbPrimitiveMsg, PrimitiveCommon, PrimitiveField as F, PrimitiveTarget, SP, TS, ZoneFacts,
    ZoneKind, format_number, net_info,
};
use crate::panels::enable_section::enable_section_style;
use crate::panels::{PanelContext, PanelMsg};
use crate::pcb_canvas::layer_style;
use crate::styles::tokens::resolve;
use crate::styles::{Radii, ti};

/// An event of a pour's Copper card (#2523).
#[derive(Debug, Clone, PartialEq)]
pub enum PourMsg {
    /// Repour: the board of `target`, which need not be the tab in view, is
    /// filled again and the target's pours reported. Only an unfilled pour
    /// changes the document: its flag is cleared as one undo step (#2506).
    RepourPressed {
        target: PrimitiveTarget,
    },
    /// Unfill (#2506): the target's pours hold no copper until the next
    /// Repour; one board undo step.
    UnfillPressed {
        target: PrimitiveTarget,
    },
    /// Shelve or Unshelve: one board undo step.
    ShelveToggled {
        target: PrimitiveTarget,
        shelved: bool,
    },
    /// The ⋯ button opened or closed the board-wide menu.
    MenuToggled,
    /// The menu's Repour all, Shelve all and Unshelve all: on `board`, the
    /// board the panel shows, which need not be the tab in view.
    RepourAllPressed {
        board: PathBuf,
    },
    ShelveAllPressed {
        board: PathBuf,
    },
    UnshelveAllPressed {
        board: PathBuf,
    },
}

fn pour_msg(msg: PourMsg) -> PanelMsg {
    PanelMsg::PcbPrimitive(PcbPrimitiveMsg::Pour(msg))
}

pub(super) fn view<'a>(ctx: &'a PanelContext, f: &'a ZoneFacts) -> Element<'a, PanelMsg> {
    let look = Look::of(ctx);
    let common = &f.common;
    let drawing = illustration(look, common, dz::illustration(f, &ctx.i18n));
    let net_section = if f.is_copper {
        net_info::section(look, common)
    } else {
        None
    };
    stack(vec![
        Some(drawing),
        net_section,
        properties(look, f),
        pour(look, f),
    ])
}

fn properties<'a>(look: Look<'a>, f: &'a ZoneFacts) -> Option<Element<'a, PanelMsg>> {
    let common = &f.common;
    let mut s = Section::new(look, ids::PCB_PRIM_PROPERTIES).collapsible(
        "pcb_prim.zone.properties",
        false,
        None,
    );
    if f.is_copper {
        s.push(
            common,
            ids::PCB_PRIM_NET,
            linked(look, common, dz::NET, net_row(look, common)),
        );
    }
    let target = common.target.clone();
    let layers = dropdown(common, &f.layers, f.layer.clone(), move |choice| {
        PcbPrimitiveMsg::AreaLayerPicked {
            target: target.clone(),
            layer: choice.layer,
        }
    });
    let swatch = f.layer.as_ref().map_or_else(
        || {
            container(Space::new())
                .width(Length::Fixed(TS.body))
                .boxed()
        },
        |l| chip(layer_style::layer_colour(l.layer, look.tokens())),
    );
    s.push(
        common,
        ids::PCB_PRIM_LAYER,
        linked_row(
            look,
            common,
            dz::LAYER,
            ids::PCB_PRIM_LAYER,
            row![swatch, container(layers).width(Length::Fill)]
                .spacing(SP.s)
                .align_y(iced::Alignment::Center)
                .boxed(),
        ),
    );
    if f.kind == Some(ZoneKind::Keepout) {
        s.push(
            common,
            ids::PCB_PRIM_KEEPOUT_KINDS,
            linked_row(
                look,
                common,
                dz::KEEPS_OUT,
                ids::PCB_PRIM_KEEPOUT_KINDS,
                keeps_out(look, common, f),
            ),
        );
    }
    if f.kind == Some(ZoneKind::Cutout) {
        for (label, row) in cutout_outline(look, f) {
            s.push(common, label, row);
        }
    }
    s.finish()
}

/// A keepout's Keeps Out boxes (#4355): each kind on its own, ticked when
/// every selected keepout keeps it out, cleared when they differ in it (the
/// kit has no mixed box), whatever the other kinds do. A click sets that
/// kind only, on each keepout's own set (#4357), as one undo step; clearing
/// the last kind of any of them is refused, as a keepout must keep
/// something out.
fn keeps_out<'a>(look: Look<'a>, common: &PrimitiveCommon, f: &ZoneFacts) -> Element<'a, PanelMsg> {
    use crate::panels::keepout_kinds::KEEPOUT_KIND_LABELS;
    let shown = f.keepout_kinds;
    let boxes = KEEPOUT_KIND_LABELS.iter().map(|&(name, label)| {
        if covered_by_copper(f, name) {
            return fixed_checkbox(look, label, true);
        }
        let checked = shown.and_then(|kinds| kinds.kind(name));
        let target = common.target.clone();
        live_checkbox(look, common, label, checked, move |on| {
            PcbPrimitiveMsg::KeepoutKindToggled {
                target: target.clone(),
                name,
                on,
            }
        })
    });
    stack(boxes.map(Some).collect())
}

/// Whether the Keeps Out box `name` is kept out through No copper: while
/// every selected keepout forbids copper, tracks, vias, pours and both pad
/// kinds show ticked and take no click, so the boxes show what is kept out
/// (`KeepoutKinds::forbids_pour` and the others; review of #4355).
fn covered_by_copper(f: &ZoneFacts, name: &str) -> bool {
    f.keepout_kinds.and_then(|k| k.kind("copper")) == Some(true)
        && matches!(name, "routing" | "vias" | "pours" | "smd_pads" | "th_pads")
}

/// A pour cutout's Vertices and Area (#2871), read only; nothing while
/// several are selected.
fn cutout_outline<'a>(look: Look<'a>, f: &'a ZoneFacts) -> Vec<(MessageId, Element<'a, PanelMsg>)> {
    let Some((vertices, area)) = f.outline else {
        return Vec::new();
    };
    let vertices = read_only(look, UserText::new(vertices.to_string()));
    let area = with_unit(
        read_only(look, UserText::new(format_number(area))),
        unit(look, ids::PCB_PRIM_UNIT_MM2),
    );
    vec![
        (
            ids::PCB_PRIM_CUTOUT_VERTICES,
            labelled(look, ids::PCB_PRIM_CUTOUT_VERTICES, vertices),
        ),
        (
            ids::PCB_PRIM_CUTOUT_AREA,
            labelled(look, ids::PCB_PRIM_CUTOUT_AREA, area),
        ),
    ]
}

/// A pour's fill rules and its Copper card; nothing for other areas.
fn pour<'a>(look: Look<'a>, f: &'a ZoneFacts) -> Option<Element<'a, PanelMsg>> {
    if !f.is_pour {
        return None;
    }
    let common = &f.common;
    let mm = || unit(look, ids::PCB_PRIM_UNIT_MM);
    let mut s = Section::new(look, ids::PCB_PRIM_POUR_SETTINGS).collapsible(
        "pcb_prim.zone.pour_settings",
        false,
        None,
    );
    for (label, row) in pour_shape::fill_rows(look, f) {
        s.push(common, label, row);
    }
    s.push(
        common,
        ids::PCB_PRIM_CLEARANCE,
        linked_row(
            look,
            common,
            dz::CLEARANCE,
            ids::PCB_PRIM_CLEARANCE,
            with_unit(mm_field(common, F::Clearance, f.clearance, look), mm()),
        ),
    );
    s.push(
        common,
        ids::PCB_PRIM_EDGE_CLEARANCE,
        labelled(
            look,
            ids::PCB_PRIM_EDGE_CLEARANCE,
            with_unit(
                optional_mm_field(common, F::EdgeClearance, f.edge_clearance, look),
                mm(),
            ),
        ),
    );
    s.push(
        common,
        ids::PCB_PRIM_MIN_THICKNESS,
        labelled(
            look,
            ids::PCB_PRIM_MIN_THICKNESS,
            with_unit(
                mm_field(common, F::MinThickness, f.min_thickness, look),
                mm(),
            ),
        ),
    );
    s.push(
        common,
        ids::PCB_PRIM_POUR_THERMAL,
        linked(look, common, dz::THERMAL, thermal(look, f)),
    );
    for (label, row) in pour_shape::corner_rows(look, f) {
        s.push(common, label, row);
    }
    let priority = f.priority.map(|p| p.to_string());
    s.push(
        common,
        ids::PCB_PRIM_PRIORITY,
        labelled(
            look,
            ids::PCB_PRIM_PRIORITY,
            field(common, F::Priority, priority, None, look),
        ),
    );
    let islands = prefixed(
        look,
        common,
        F::MinIslandArea,
        f.min_island_area,
        ids::PCB_PRIM_POUR_BELOW,
    );
    s.push(
        common,
        ids::PCB_PRIM_POUR_REMOVE_ISLANDS,
        labelled(
            look,
            ids::PCB_PRIM_POUR_REMOVE_ISLANDS,
            with_unit(
                with_tip(look, islands, ids::PCB_PRIM_MIN_ISLAND_AREA),
                unit(look, ids::PCB_PRIM_UNIT_MM2),
            ),
        ),
    );
    let necks = prefixed(
        look,
        common,
        F::NeckWidth,
        f.neck_width,
        ids::PCB_PRIM_POUR_BELOW,
    );
    s.push(
        common,
        ids::PCB_PRIM_POUR_REMOVE_NECKS,
        labelled(
            look,
            ids::PCB_PRIM_POUR_REMOVE_NECKS,
            with_unit(
                with_tip(look, necks, ids::PCB_PRIM_NECK_WIDTH),
                unit(look, ids::PCB_PRIM_UNIT_MM),
            ),
        ),
    );
    let target = common.target.clone();
    s.push(
        common,
        ids::PCB_PRIM_REMOVE_DEAD_ISLANDS,
        container(live_checkbox(
            look,
            common,
            ids::PCB_PRIM_REMOVE_DEAD_ISLANDS,
            f.remove_dead_islands,
            move |on| PcbPrimitiveMsg::DeadIslandsToggled {
                target: target.clone(),
                on,
            },
        ))
        .padding(crate::kit::inset::vertical(SP.xs))
        .width(Length::Fill)
        .boxed(),
    );
    // The Copper card ends the section (mockup row 99, D12). What a pour
    // about to be placed holds is not known yet.
    if !common.target.is_placement() {
        s.push(
            common,
            ids::PCB_PRIM_POUR_COPPER,
            linked(look, common, dz::SHELVE, copper_card(look, f)),
        );
    }
    s.finish()
}

/// The Thermal Relief subsection (#2580): the switch over Spoke / Gap in mm,
/// all live; while on, the fill joins the pads of the pour's net through
/// spokes. The section veils Spoke / Gap while off.
fn thermal<'a>(look: Look<'a>, f: &'a ZoneFacts) -> Element<'a, PanelMsg> {
    let common = &f.common;
    let (on, spoke, gap) = match f.thermal {
        Some((on, spoke, gap)) => (on, Some(spoke), Some(gap)),
        None => (false, None, None),
    };
    let spoke_gap = labelled(
        look,
        ids::PCB_PRIM_POUR_SPOKE_GAP,
        two_fields(
            mm_field(common, F::ThermalSpokeWidth, spoke, look),
            mm_field(common, F::ThermalAirGap, gap, look),
            unit(look, ids::PCB_PRIM_UNIT_MM),
        ),
    );
    let mut section = EnableSection::new(look.t(ids::PCB_PRIM_POUR_THERMAL), on)
        .tip(look.t(ids::PCB_PRIM_POUR_THERMAL_TIP));
    if let Some(msg) = thermal_message(common) {
        section = section.on_toggle(msg);
    }
    section.view(enable_section_style(look.tokens()), spoke_gap)
}

/// What the Thermal Relief switch sends; `None` on a board that cannot be
/// edited, where the switch is read only.
fn thermal_message(common: &PrimitiveCommon) -> Option<impl Fn(bool) -> PanelMsg + use<>> {
    let target = common.target.clone();
    common.is_editable().then_some(move |on| {
        PanelMsg::PcbPrimitive(PcbPrimitiveMsg::ThermalReliefToggled {
            target: target.clone(),
            on,
        })
    })
}

/// `look` with the label ink of a greyed row.
pub(super) fn greyed(look: Look<'_>) -> Look<'_> {
    Look {
        muted: resolve(look.tokens()).ink4,
        ..look
    }
}

/// `content` greyed under the panel veil and deaf to input.
pub(super) fn veiled<'a>(
    tokens: &ThemeTokens,
    content: Element<'a, PanelMsg>,
) -> Element<'a, PanelMsg> {
    match dependents_veil(ti(tokens.panel_bg), false) {
        Some(veil) => Inert::new(content, veil).boxed(),
        None => content,
    }
}

/// Whether the Copper card says "updating" for the pours `f`: their copper
/// is not held while the board job works it out (`updating`, #3971), and
/// they are neither shelved nor unfilled.
pub(crate) fn copper_updating(f: &ZoneFacts, updating: bool) -> bool {
    updating && f.is_pour && f.copper.is_none() && f.shelved != Some(true) && f.unfilled.is_none()
}

/// The Copper card: what the fill holds (or that the pour is shelved, or
/// why it has no fill), Repour, Shelve or Unshelve, and the ⋯ menu of
/// board-wide commands.
fn copper_card<'a>(look: Look<'a>, f: &'a ZoneFacts) -> Element<'a, PanelMsg> {
    let r = resolve(look.tokens());
    let shelved = f.shelved == Some(true);
    let value: Option<Label<'a>> = if shelved {
        Some(look.t(ids::PCB_PRIM_POUR_SHELVED_VALUE).into())
    } else if let Some(why) = f.unfilled {
        let why = t!(look.ctx.i18n, unfilled_reason(why)).into_string();
        Some(t!(look.ctx.i18n, ids::PCB_PRIM_POUR_UNFILLED, "why" => why).into())
    } else if copper_updating(f, look.ctx.polygons_updating) {
        Some(look.t(ids::POLYGON_MANAGER_UPDATING).into())
    } else {
        f.copper.map(|(area, pieces)| {
            t!(
                look.ctx.i18n,
                ids::PCB_PRIM_POUR_COPPER_VALUE,
                "area" => format_number(area),
                "pieces" => pieces
            )
            .into()
        })
    };
    let mono = iced::Font {
        weight: iced::font::Weight::Medium,
        ..crate::fonts::iced_font_for_family(crate::fonts::CHROME_MONO_FONT)
    };
    let mut headline = row![
        text(look.t(ids::PCB_PRIM_POUR_COPPER))
            .size(TS.caption)
            .color(r.ink3)
    ]
    .spacing(SP.s)
    .align_y(iced::Alignment::Center);
    if let Some(value) = value {
        headline = headline.push(
            text(value)
                .size(TS.body)
                .font(mono)
                .color(if shelved { r.ink4 } else { look.ink })
                .wrapping(iced::widget::text::Wrapping::None)
                .width(Length::Fill)
                .boxed(),
        );
    }
    let headline = with_tip(look, headline.boxed(), ids::PCB_PRIM_POUR_COPPER_TIP);
    let mut card = column![headline, card_actions(look, f)].spacing(SP.s);
    if f.menu_open {
        card = card.push(pour_menu(look, &f.common));
    }
    container(
        container(card)
            .padding([SP.s, SP.s])
            .width(Length::Fill)
            .style(card_style(look.tokens())),
    )
    .padding(crate::kit::inset::vertical(SP.xs))
    .width(Length::Fill)
    .boxed()
}

/// Repour with its 12 px icon (greyed while shelved), Shelve or Unshelve,
/// Unfill (#2506), then the ⋯ button at the right end.
fn card_actions<'a>(look: Look<'a>, f: &'a ZoneFacts) -> Element<'a, PanelMsg> {
    let shelved = f.shelved == Some(true);
    let repour = small_button(
        look,
        look.t(ids::PCB_PRIM_POUR_REPOUR),
        Some(GLYPH_REPOUR),
        repour_message(f),
    );
    let repour = if shelved {
        with_tip(look, repour, ids::PCB_PRIM_POUR_REPOUR_SHELVED_TIP)
    } else {
        repour
    };
    let unfill = with_tip(
        look,
        small_button(
            look,
            look.t(ids::PCB_PRIM_POUR_UNFILL),
            None,
            unfill_message(f),
        ),
        ids::PCB_PRIM_POUR_UNFILL_TIP,
    );
    let shelve = if shelved {
        small_button(
            look,
            look.t(ids::PCB_PRIM_POUR_UNSHELVE),
            None,
            shelve_message(f),
        )
    } else {
        with_tip(
            look,
            small_button(
                look,
                look.t(ids::PCB_PRIM_POUR_SHELVE),
                None,
                shelve_message(f),
            ),
            ids::PCB_PRIM_POUR_SHELVE_TIP,
        )
    };
    let menu_button = button(text(look.t(ids::PCB_PRIM_POUR_MENU)).size(TS.body))
        .padding(crate::kit::inset::horizontal(SP.s))
        .on_press(pour_msg(PourMsg::MenuToggled))
        .style(crate::kit::panel_faces::menu_toggle(
            look.tokens(),
            f.menu_open,
        ));
    row![
        repour,
        shelve,
        unfill,
        Space::new().width(Length::Fill),
        with_tip(look, menu_button.boxed(), ids::PCB_PRIM_POUR_MENU_TIP),
    ]
    .spacing(SP.xs)
    .align_y(iced::Alignment::Center)
    .boxed()
}

/// What Repour sends: nothing while the pour is shelved, so the button is
/// greyed until it is unshelved.
fn repour_message(f: &ZoneFacts) -> Option<PourMsg> {
    (f.shelved != Some(true)).then(|| PourMsg::RepourPressed {
        target: f.common.target.clone(),
    })
}

/// What Unfill sends: nothing on a board that cannot be edited, while the
/// pour is shelved, or once it is unfilled (Repour fills it again).
fn unfill_message(f: &ZoneFacts) -> Option<PourMsg> {
    let common = &f.common;
    let unfilled = f.unfilled == Some(pcb_geom::Unfilled::UntilRepour);
    let live = common.is_editable() && f.shelved != Some(true) && !unfilled;
    live.then(|| PourMsg::UnfillPressed {
        target: common.target.clone(),
    })
}

/// What Shelve (or, for a shelved pour, Unshelve) sends; nothing on a board
/// that cannot be edited.
fn shelve_message(f: &ZoneFacts) -> Option<PourMsg> {
    let common = &f.common;
    common.is_editable().then(|| PourMsg::ShelveToggled {
        target: common.target.clone(),
        shelved: f.shelved != Some(true),
    })
}

/// The ⋯ menu: Repour all, Shelve all, Unshelve all, on the board the panel
/// shows.
fn pour_menu<'a>(look: Look<'a>, common: &PrimitiveCommon) -> Element<'a, PanelMsg> {
    let editable = common.is_editable();
    let board = || common.target.board.clone();
    let item = |id: MessageId, msg: Option<PourMsg>| {
        button(
            text(look.t(id))
                .size(TS.body)
                .wrapping(iced::widget::text::Wrapping::None),
        )
        .padding([SP.xs, SP.s])
        .width(Length::Fill)
        .on_press_maybe(msg.map(pour_msg))
        .style(crate::kit::panel_faces::overlay_menu_row(look.tokens()))
        .boxed()
    };
    let items = column![
        item(
            ids::PCB_PRIM_POUR_REPOUR_ALL,
            Some(PourMsg::RepourAllPressed { board: board() })
        ),
        item(
            ids::PCB_PRIM_POUR_SHELVE_ALL,
            editable.then(|| PourMsg::ShelveAllPressed { board: board() })
        ),
        item(
            ids::PCB_PRIM_POUR_UNSHELVE_ALL,
            editable.then(|| PourMsg::UnshelveAllPressed { board: board() })
        ),
    ]
    .spacing(SP.xs);
    container(items)
        .padding(SP.xs)
        .width(Length::Fill)
        .style(crate::styles::context_menu(look.tokens()))
        .boxed()
}

/// The 12 px Repour glyph (mockup `#i-repour`).
const GLYPH_REPOUR: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16"><path d="M13 8a5 5 0 11-1.5-3.6" fill="none" stroke="currentColor" stroke-width="1.3" stroke-linecap="round"/><path d="M12 1.8v2.8H9.2" fill="none" stroke="currentColor" stroke-width="1.3" stroke-linecap="round" stroke-linejoin="round"/></svg>"#;
/// Side of a glyph inside a small button.
const BUTTON_GLYPH: f32 = 12.0;

/// A small card button (the kit's `.btn.sm`): caption text, led by `glyph`
/// when given; greyed and deaf without a message.
fn small_button<'a>(
    look: Look<'a>,
    label: impl Into<Label<'a>>,
    glyph: Option<&'static [u8]>,
    msg: Option<PourMsg>,
) -> Element<'a, PanelMsg> {
    let tokens = look.tokens();
    let ink = if msg.is_some() {
        ti(tokens.text)
    } else {
        resolve(tokens).ink4
    };
    let caption = text(label)
        .size(TS.caption)
        .wrapping(iced::widget::text::Wrapping::None)
        .boxed();
    let face = match glyph {
        Some(bytes) => row![
            crate::styles::tinted_glyph(crate::icons::static_glyph(bytes), BUTTON_GLYPH, ink),
            caption
        ]
        .spacing(SP.xs)
        .align_y(iced::Alignment::Center)
        .boxed(),
        None => caption,
    };
    crate::kit::button::small_face(tokens, face, msg.map(pour_msg))
}

/// The card frame: the panel fill, a hairline, card corners.
pub(super) fn card_style(tokens: &ThemeTokens) -> impl Fn(&Theme) -> container::Style + 'static {
    crate::kit::surface::framed(
        Some(ti(tokens.panel_bg)),
        ti(tokens.border),
        Radii::GRAPHITE.card,
    )
}

/// Why a pour has no fill, as Properties and Messages say it.
pub(crate) fn unfilled_reason(why: pcb_geom::Unfilled) -> MessageId {
    match why {
        pcb_geom::Unfilled::NoCopperLayer => ids::PCB_POUR_UNFILLED_NO_LAYER,
        pcb_geom::Unfilled::Outline => ids::PCB_POUR_UNFILLED_OUTLINE,
        pcb_geom::Unfilled::Clearance => ids::PCB_POUR_UNFILLED_CLEARANCE,
        pcb_geom::Unfilled::UntilRepour => ids::PCB_POUR_UNFILLED_UNTIL_REPOUR,
        pcb_geom::Unfilled::Hatch => ids::PCB_POUR_UNFILLED_HATCH,
    }
}

#[cfg(test)]
mod tests {
    use pcb_geom::{ItemRef, PickKind};
    use uuid::Uuid;

    use super::super::pour_shape::{corner_size_value, fill_mode};
    use super::super::rows::sunken_value;
    use super::*;
    use crate::panels::pcb_primitive_properties::Editability;
    use crate::panels::pcb_primitive_properties::drawing::fixture;

    fn pour(shelved: Option<bool>) -> ZoneFacts {
        ZoneFacts {
            common: fixture::common(vec![ItemRef::Zone {
                zone: Uuid::from_u128(1),
                kind: PickKind::Polygons,
            }]),
            kind: Some(ZoneKind::Pour),
            is_copper: true,
            is_pour: true,
            layer: None,
            layers: Vec::new(),
            clearance: Some(0.0),
            min_thickness: Some(0.0),
            priority: Some(0),
            min_island_area: Some(0.0),
            neck_width: Some(0.0),
            remove_dead_islands: Some(false),
            edge_clearance: Some(None),
            copper: None,
            shelved,
            corners: Some(signex_types::zone_pour_shape::PourCorners::Sharp),
            corner_size: Some(0.0),
            fill_mode: Some(signex_types::zone_pour_shape::PourFillMode::Solid),
            hatch_width: Some(0.25),
            hatch_gap: Some(0.5),
            thermal: Some((false, 0.0, 0.0)),
            menu_open: false,
            unfilled: None,
            outline: None,
            keepout_kinds: None,
        }
    }

    #[test]
    fn repour_is_greyed_while_the_pour_is_shelved() {
        let open = pour(Some(false));
        assert_eq!(
            repour_message(&open),
            Some(PourMsg::RepourPressed {
                target: open.common.target.clone()
            })
        );
        assert_eq!(repour_message(&pour(Some(true))), None);
    }

    #[test]
    fn shelve_toggles_the_pour_and_is_greyed_on_a_read_only_board() {
        let open = pour(Some(false));
        let Some(PourMsg::ShelveToggled { shelved, target }) = shelve_message(&open) else {
            panic!("Shelve sends a toggle");
        };
        assert!(shelved);
        assert_eq!(target, open.common.target);
        let Some(PourMsg::ShelveToggled { shelved, .. }) = shelve_message(&pour(Some(true))) else {
            panic!("Unshelve sends a toggle");
        };
        assert!(!shelved);
        let mut read_only = pour(Some(false));
        read_only.common.editability = Editability::ReadOnly;
        assert_eq!(shelve_message(&read_only), None);
    }

    /// #2506: Unfill sends the target's pours; it is greyed while shelved,
    /// once unfilled and on a read-only board.
    #[test]
    fn unfill_sends_the_pours_and_is_greyed_when_there_is_nothing_to_unfill() {
        let open = pour(Some(false));
        assert_eq!(
            unfill_message(&open),
            Some(PourMsg::UnfillPressed {
                target: open.common.target.clone()
            })
        );
        assert_eq!(unfill_message(&pour(Some(true))), None, "shelved");
        let mut unfilled = pour(Some(false));
        unfilled.unfilled = Some(pcb_geom::Unfilled::UntilRepour);
        assert_eq!(unfill_message(&unfilled), None, "already unfilled");
        assert!(repour_message(&unfilled).is_some(), "Repour fills it again");
        let mut read_only = pour(Some(false));
        read_only.common.editability = Editability::ReadOnly;
        assert_eq!(unfill_message(&read_only), None);
    }

    /// D12: the Copper card's buttons read Repour, Shelve, Unfill from left
    /// to right, on one line, in Light and Dark; the buttons are the small
    /// 22 px height.
    #[test]
    fn the_copper_card_reads_repour_shelve_then_unfill_on_one_line() {
        use crate::layout_probe::{find, lay_out_texts};
        for id in [
            signex_types::theme::ThemeId::GraphiteLight,
            signex_types::theme::ThemeId::GraphiteDark,
        ] {
            let mut ctx = context();
            ctx.tokens = signex_types::theme::theme_tokens(id);
            let look = Look::of(&ctx);
            let f = pour(Some(false));
            let texts = lay_out_texts(card_actions(look, &f), iced::Size::new(400.0, 200.0));
            let (repour, shelve, unfill) = (
                find(&texts, "Repour").bounds,
                find(&texts, "Shelve").bounds,
                find(&texts, "Unfill").bounds,
            );
            assert!(repour.x < shelve.x && shelve.x < unfill.x, "{id:?}");
            // A button's text fills its height, but the one led by a glyph sits
            // in a row at its own height; one line means the same centre.
            assert!(
                (repour.center_y() - shelve.center_y()).abs() < 0.5
                    && (shelve.center_y() - unfill.center_y()).abs() < 0.5,
                "{id:?}: {repour:?} {shelve:?} {unfill:?}"
            );
            let size = crate::layout_probe::root_size(
                card_actions(look, &f),
                iced::Size::new(400.0, 200.0),
            );
            assert!(size.height <= 24.5, "{id:?}: small buttons, {size:?}");
        }
    }

    /// D12 (mockup row 99): a placed pour's Copper card is the last row of
    /// its Pour section, below Remove Dead Copper, and the "Shelve is one
    /// undo step" sentence is gone.
    #[test]
    fn the_copper_card_ends_the_pour_section() {
        use crate::layout_probe::{find, lay_out_texts};
        for id in [
            signex_types::theme::ThemeId::GraphiteLight,
            signex_types::theme::ThemeId::GraphiteDark,
        ] {
            let mut ctx = context();
            ctx.tokens = signex_types::theme::theme_tokens(id);
            let look = Look::of(&ctx);
            let f = pour(Some(false));
            let section = super::pour(look, &f).expect("a pour has a Pour section");
            let texts = lay_out_texts(section, iced::Size::new(400.0, 2000.0));
            let copper = find(&texts, "Copper").bounds.y;
            let dead = find(&texts, "Remove Dead Copper").bounds.y;
            let fill_mode = find(&texts, "Fill Mode").bounds.y;
            assert!(fill_mode < dead && dead < copper, "{id:?}");
            for t in &texts {
                assert!(!t.text.starts_with("Shelve is one undo step"), "{id:?}");
            }
        }
    }

    /// Mockup row 99: Corner Size is greyed and takes no typing while the
    /// only corner is Sharp.
    #[test]
    fn corner_size_is_greyed_and_cannot_be_typed() {
        use crate::layout_probe::{draw_pixels, lay_out_inputs};
        let (app, _boot) = crate::app::Signex::new();
        let ctx = app.document_view.panel_ctx.clone();
        let look = Look::of(&ctx);
        let window = iced::Size::new(120.0, 30.0);
        assert!(lay_out_inputs(corner_size_value(look), window).is_empty());
        let greyed = draw_pixels(corner_size_value(look), window);
        let plain = draw_pixels(sunken_value(look, UserText::new(String::new())), window);
        assert_ne!(greyed, plain, "the veil dims the sunken value");
    }

    fn context() -> PanelContext {
        let (app, _boot) = crate::app::Signex::new();
        app.document_view.panel_ctx.clone()
    }

    fn plain(text: &str) -> String {
        text.replace(['\u{2068}', '\u{2069}'], "")
    }

    fn said(ctx: &PanelContext, id: MessageId) -> String {
        plain(&t!(ctx.i18n, id).into_string())
    }

    /// Fill Mode offers Solid, Hatched and None, in that order (mockup row
    /// 99, #3380); None is the Shelve state (docs/DECISIONS.md 2026-11-19).
    #[test]
    fn fill_mode_offers_solid_hatched_and_none() {
        let ctx = context();
        let shown: Vec<String> = crate::layout_probe::lay_out_texts(
            fill_mode(Look::of(&ctx), &pour(Some(false))),
            iced::Size::new(300.0, 60.0),
        )
        .into_iter()
        .map(|t| plain(&t.text))
        .collect();
        let want = [
            ids::PCB_PRIM_POUR_FILL_SOLID,
            ids::PCB_PRIM_POUR_FILL_HATCHED,
            ids::PCB_PRIM_POUR_FILL_NONE,
        ]
        .map(|id| said(&ctx, id));
        assert_eq!(shown, want);
    }

    /// #3380: Fill Mode None shelves the pours; it sends nothing once they
    /// are all shelved, on a read-only board, or for the area being placed.
    #[test]
    fn fill_mode_none_shelves_the_pours() {
        use super::super::pour_shape::fill_none_message;
        let open = pour(Some(false));
        assert_eq!(
            fill_none_message(&open),
            Some(PcbPrimitiveMsg::Pour(PourMsg::ShelveToggled {
                target: open.common.target.clone(),
                shelved: true,
            }))
        );
        assert!(fill_none_message(&pour(None)).is_some(), "some shelved");
        assert_eq!(fill_none_message(&pour(Some(true))), None, "all shelved");
        let mut read_only = pour(Some(false));
        read_only.common.editability = Editability::ReadOnly;
        assert_eq!(fill_none_message(&read_only), None, "read-only");
        let mut placing = pour(Some(false));
        placing.common.target.items.clear();
        assert_eq!(fill_none_message(&placing), None, "being placed");
    }

    /// Mockup row 99: a keepout's Keeps Out row sits right under Layer; a
    /// pour has none.
    #[test]
    fn a_keepout_lists_keeps_out_right_under_layer() {
        let ctx = context();
        let texts = |f: &ZoneFacts| -> Vec<String> {
            let section = properties(Look::of(&ctx), f).expect("the properties");
            crate::layout_probe::lay_out_texts(section, iced::Size::new(300.0, 600.0))
                .into_iter()
                .map(|t| plain(&t.text))
                .collect()
        };
        let (layer, keeps_out) = (
            said(&ctx, ids::PCB_PRIM_LAYER),
            said(&ctx, ids::PCB_PRIM_KEEPOUT_KINDS),
        );
        let mut keepout = pour(None);
        keepout.kind = Some(ZoneKind::Keepout);
        keepout.is_copper = false;
        keepout.is_pour = false;
        let shown = texts(&keepout);
        let at = shown.iter().position(|t| *t == layer).expect("Layer");
        assert_eq!(shown.get(at + 1), Some(&keeps_out), "{shown:?}");
        assert!(!texts(&pour(Some(false))).contains(&keeps_out));
    }

    /// #4414 review: No copper keeps pours out too (`forbids_pour`), so No
    /// pours shows ticked and fixed under it, like tracks, vias and pads;
    /// drilling and bodies stay their own.
    #[test]
    fn no_copper_covers_no_pours() {
        use signex_types::sketch::attr::KeepoutKinds;
        use signex_types::zone_keepout::SharedKeepoutKinds;
        let mut keepout = pour(None);
        keepout.kind = Some(ZoneKind::Keepout);
        let copper_only = KeepoutKinds {
            no_copper: true,
            ..KeepoutKinds::default()
        };
        assert!(copper_only.forbids_pour());
        keepout.keepout_kinds = SharedKeepoutKinds::of([copper_only]);
        for name in ["routing", "vias", "pours", "smd_pads", "th_pads"] {
            assert!(covered_by_copper(&keepout, name), "{name}");
        }
        for name in ["copper", "drilling", "components"] {
            assert!(!covered_by_copper(&keepout, name), "{name}");
        }
        let pours_only = KeepoutKinds {
            no_pours: true,
            ..KeepoutKinds::default()
        };
        keepout.keepout_kinds = SharedKeepoutKinds::of([pours_only]);
        assert!(!covered_by_copper(&keepout, "pours"), "a live box");
    }

    /// #2580: the Thermal Relief switch sends a toggle for the panel's
    /// pours; on a read-only board it sends nothing.
    #[test]
    fn the_thermal_switch_toggles_the_pours_and_is_read_only_on_a_read_only_board() {
        let open = pour(Some(false));
        let send = thermal_message(&open.common).expect("a live switch");
        let PanelMsg::PcbPrimitive(sent) = send(true) else {
            panic!("the switch speaks to the board panel");
        };
        assert_eq!(
            sent,
            PcbPrimitiveMsg::ThermalReliefToggled {
                target: open.common.target.clone(),
                on: true,
            }
        );
        let mut read_only = pour(Some(false));
        read_only.common.editability = Editability::ReadOnly;
        assert!(thermal_message(&read_only.common).is_none());
    }

    /// #2580: with Thermal Relief on, Spoke and Gap are two live fields.
    #[test]
    fn spoke_and_gap_take_typing_while_thermal_relief_is_on() {
        let ctx = context();
        let mut on = pour(Some(false));
        on.thermal = Some((true, 0.254, 0.508));
        let window = iced::Size::new(300.0, 80.0);
        let inputs = crate::layout_probe::lay_out_inputs(thermal(Look::of(&ctx), &on), window);
        assert_eq!(inputs.len(), 2, "{inputs:?}");
    }

    /// Mockup row 99: the greyed Corner Size still shows its value, the
    /// size a Sharp corner has, under the veil.
    #[test]
    fn the_greyed_corner_size_shows_its_value() {
        use crate::layout_probe::draw_pixels;
        let ctx = context();
        let look = Look::of(&ctx);
        let window = iced::Size::new(120.0, 30.0);
        let shown = draw_pixels(corner_size_value(look), window);
        let blank = draw_pixels(
            veiled(
                look.tokens(),
                sunken_value(look, UserText::new(String::new())),
            ),
            window,
        );
        assert_ne!(shown, blank, "the greyed field draws its value");
        let unveiled = draw_pixels(
            sunken_value(look, UserText::new(format_number(0.0))),
            window,
        );
        assert_ne!(shown, unveiled, "the value is greyed");
    }

    /// #2579: Fill Mode picks Solid or Hatched as one edit, and sends
    /// nothing on a read-only board; Hatch Width and Hatch Gap show only
    /// while the pours are hatched.
    #[test]
    fn fill_mode_is_live_and_a_hatched_pour_shows_its_hatch() {
        use super::super::pour_shape::{fill_message, fill_rows};
        use signex_types::zone_pour_shape::PourFillMode;
        let ctx = context();
        let solid = pour(Some(false));
        assert_eq!(
            fill_message(&solid, PourFillMode::Hatched),
            Some(PcbPrimitiveMsg::PourFillPicked {
                target: solid.common.target.clone(),
                fill: PourFillMode::Hatched,
            })
        );
        let mut read_only = pour(Some(false));
        read_only.common.editability = Editability::ReadOnly;
        assert_eq!(fill_message(&read_only, PourFillMode::Hatched), None);
        let labels = |f: &ZoneFacts| -> Vec<MessageId> {
            fill_rows(Look::of(&ctx), f)
                .into_iter()
                .map(|(id, _)| id)
                .collect()
        };
        assert_eq!(labels(&solid), vec![ids::PCB_PRIM_POUR_FILL_MODE]);
        let mut hatched = pour(Some(false));
        hatched.fill_mode = Some(PourFillMode::Hatched);
        assert_eq!(
            labels(&hatched),
            vec![
                ids::PCB_PRIM_POUR_FILL_MODE,
                ids::PCB_PRIM_POUR_HATCH_WIDTH,
                ids::PCB_PRIM_POUR_HATCH_GAP,
            ]
        );
    }

    /// #2578: Corners picks Sharp, Rounded or Chamfer as one edit; Corner
    /// Size takes typing while the corners are Rounded or Chamfer and is
    /// greyed while Sharp (mockup row 99).
    #[test]
    fn corners_are_live_and_corner_size_takes_typing_unless_sharp() {
        use super::super::pour_shape::{corner_rows, corners_message};
        use crate::layout_probe::lay_out_inputs;
        use signex_types::zone_pour_shape::PourCorners;
        let ctx = context();
        let look = Look::of(&ctx);
        let mut rounded = pour(Some(false));
        rounded.corners = Some(PourCorners::Rounded);
        rounded.corner_size = Some(0.5);
        assert_eq!(
            corners_message(&rounded, PourCorners::Chamfer),
            Some(PcbPrimitiveMsg::PourCornersPicked {
                target: rounded.common.target.clone(),
                corners: PourCorners::Chamfer,
            })
        );
        let window = iced::Size::new(300.0, 40.0);
        let [_, (_, size)] = corner_rows(look, &rounded);
        assert_eq!(lay_out_inputs(size, window).len(), 1, "a typed size");
        let sharp = pour(Some(false));
        let [_, (_, size)] = corner_rows(look, &sharp);
        assert!(
            lay_out_inputs(size, window).is_empty(),
            "greyed while Sharp"
        );
    }
}
