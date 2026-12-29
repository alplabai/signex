//! Rows shared by the track, via and pad panels: a section, a label and
//! value, a typed field with its draft, a dropdown, a link, and the
//! disabled rows (with a tooltip) for what the board cannot store yet.

use iced::widget::{Column, Space, column, container, row};
use iced::{Color, Element, Length, Theme, Widget as _};
use signex_i18n::{Localized, MessageId, UserText, t};
use signex_types::theme::ThemeTokens;
use signex_widgets::dropdown_style::GraphiteDropdown as _;
use signex_widgets::{CheckboxLabel as _, Label, button, checkbox, text, text_input, tooltip};

use super::{PcbPrimitiveMsg, PrimitiveCommon, PrimitiveField, SP, TS, format_number};
use crate::panels::{PanelContext, PanelMsg, form_look};
use crate::styles::{ti, tokens::resolve};

const LABEL_PORTION: u16 = 4;
const VALUE_PORTION: u16 = 6;

/// The colours and catalog a panel draws with.
#[derive(Clone, Copy)]
pub(super) struct Look<'a> {
    pub ctx: &'a PanelContext,
    pub ink: Color,
    pub muted: Color,
}

impl<'a> Look<'a> {
    pub fn of(ctx: &'a PanelContext) -> Self {
        Self {
            ctx,
            ink: ti(ctx.tokens.text),
            muted: resolve(&ctx.tokens).ink3,
        }
    }

    pub fn t(&self, id: MessageId) -> Localized {
        t!(self.ctx.i18n, id)
    }

    pub fn tokens(&self) -> &'a ThemeTokens {
        &self.ctx.tokens
    }
}

/// A section: its title, then the rows the search leaves.
pub(super) struct Section<'a> {
    look: Look<'a>,
    rows: Vec<Element<'a, PanelMsg>>,
    title: MessageId,
    collapse: Option<Collapse<'a>>,
    badge: Option<Element<'a, PanelMsg>>,
}

/// How a collapsible section folds: its key in the panel's collapsed set,
/// whether it starts closed, and the summary its header shows.
struct Collapse<'a> {
    key: &'static str,
    closed_by_default: bool,
    summary: Option<Label<'a>>,
}

impl Collapse<'_> {
    /// The entry the panel's set holds for this section
    /// (`widgets::section_toggle_key`).
    fn set_key(&self) -> String {
        crate::panels::widgets::section_toggle_key(self.key, self.closed_by_default)
    }

    fn is_closed(&self, ctx: &PanelContext) -> bool {
        !crate::panels::widgets::is_section_open(
            self.key,
            self.closed_by_default,
            &ctx.collapsed_sections,
        )
    }
}

impl<'a> Section<'a> {
    pub fn new(look: Look<'a>, title: MessageId) -> Self {
        Self {
            look,
            rows: Vec::new(),
            title,
            collapse: None,
            badge: None,
        }
    }

    /// A section the chevron in its header folds; `summary` sits right in
    /// the header (a closed Net Information names the net and its class).
    pub fn collapsible(
        mut self,
        key: &'static str,
        closed_by_default: bool,
        summary: Option<Label<'a>>,
    ) -> Self {
        self.collapse = Some(Collapse {
            key,
            closed_by_default,
            summary,
        });
        self
    }

    /// A chip after the summary in the header of a collapsible section (the
    /// via's protection class, mockup row 96). Only a collapsible section
    /// draws it.
    pub fn badge(mut self, badge: Element<'a, PanelMsg>) -> Self {
        self.badge = Some(badge);
        self
    }

    /// Add `row`, labelled `label`, when the search lets it through.
    pub fn push(&mut self, common: &PrimitiveCommon, label: MessageId, row: Element<'a, PanelMsg>) {
        if common.shows(&self.look.ctx.i18n, &self.look.t(label).into_string()) {
            self.rows.push(row);
        }
    }

    /// Add `row`, whose label the caller already matched to the search.
    pub fn push_row(&mut self, row: Element<'a, PanelMsg>) {
        self.rows.push(row);
    }

    /// The section, or nothing when the search left no row.
    pub fn finish(self) -> Option<Element<'a, PanelMsg>> {
        if self.rows.is_empty() {
            return None;
        }
        let title = self.look.t(self.title);
        let Some(collapse) = self.collapse else {
            debug_assert!(self.badge.is_none(), "a badge needs a collapsible section");
            let mut col: Column<Element<'a, PanelMsg>> = column![
                container(crate::panels::widgets::section_title(
                    title,
                    self.look.tokens(),
                    &self.look.ctx.i18n
                ))
                .padding(crate::kit::inset::vertical(SP.s))
            ]
            .spacing(SP.xs)
            .padding(iced::Padding {
                top: SP.m,
                ..iced::Padding::ZERO
            });
            for r in self.rows {
                col = col.push(r);
            }
            return Some(col.boxed());
        };
        let is_closed = collapse.is_closed(self.look.ctx);
        let set_key = collapse.set_key();
        let header = super::linked::section_header(
            self.look,
            title,
            !is_closed,
            collapse.summary,
            self.badge,
            set_key,
        );
        let mut col: Column<Element<'a, PanelMsg>> = column![header].spacing(SP.xs);
        if !is_closed {
            for r in self.rows {
                col = col.push(r);
            }
            // The mockup's `.secbody` bottom padding.
            col = col.padding(iced::Padding {
                bottom: crate::panels::section_header::SECTION_BODY_PAD_BOTTOM,
                ..iced::Padding::ZERO
            });
        }
        Some(col.boxed())
    }
}

/// The sections that are left, one under the other. The space between two
/// is the body's bottom padding and the next header's margin, as in the
/// mockup, so the stack adds none.
pub(super) fn stack<'a>(sections: Vec<Option<Element<'a, PanelMsg>>>) -> Element<'a, PanelMsg> {
    let mut col: Column<Element<'a, PanelMsg>> = column![];
    for s in sections.into_iter().flatten() {
        col = col.push(s);
    }
    col.width(Length::Fill).boxed()
}

fn label_cell<'a>(look: Look<'a>, label: impl Into<Label<'a>>) -> Element<'a, PanelMsg> {
    container(
        text(label)
            .size(TS.body)
            .color(look.muted)
            .wrapping(iced::widget::text::Wrapping::Word),
    )
    .width(Length::FillPortion(LABEL_PORTION))
    .clip(true)
    .boxed()
}

/// A label and its value.
pub(super) fn labelled<'a>(
    look: Look<'a>,
    id: MessageId,
    value: Element<'a, PanelMsg>,
) -> Element<'a, PanelMsg> {
    labelled_text(look, look.t(id), value)
}

/// A label given as text (a layer's name) and its value.
pub(super) fn labelled_text<'a>(
    look: Look<'a>,
    label: impl Into<Label<'a>>,
    value: Element<'a, PanelMsg>,
) -> Element<'a, PanelMsg> {
    crate::kit::property_row_in(
        label_cell(look, label),
        value,
        iced::Alignment::Center,
        SP.m,
        SP.xs,
        crate::kit::LabelColumn::Portions(LABEL_PORTION, VALUE_PORTION),
    )
}

/// A read-only value in a field box.
pub(super) fn value_box<'a>(look: Look<'a>, value: impl Into<Label<'a>>) -> Element<'a, PanelMsg> {
    container(
        text(value)
            .size(TS.body)
            .color(look.ink)
            .wrapping(iced::widget::text::Wrapping::None),
    )
    .padding([SP.xs, SP.s])
    .width(Length::Fill)
    .clip(true)
    .style(crate::kit::surface::form_box(form_look::value_box))
    .boxed()
}

/// The ink of a value the panel only reports.
pub(super) fn sunken_ink(look: Look<'_>) -> Color {
    ti(look.tokens().text_secondary)
}

/// `content` on the sunken fill with no frame, so it cannot be taken for a
/// field (mockup rows 96 and 97).
pub(super) fn sunken_box<'a>(content: Element<'a, PanelMsg>) -> Element<'a, PanelMsg> {
    container(content)
        .padding([SP.xs, SP.s])
        .width(Length::Fill)
        .style(form_look::read_only_value)
        .boxed()
}

/// A value the panel only reports, sunken; a long one wraps.
pub(super) fn sunken_value<'a>(
    look: Look<'a>,
    value: impl Into<Label<'a>>,
) -> Element<'a, PanelMsg> {
    sunken_box(
        text(value)
            .size(TS.body)
            .color(sunken_ink(look))
            .wrapping(iced::widget::text::Wrapping::Word)
            .boxed(),
    )
}

/// Decimals a length reads with (mockup rows 95 and 98: "0.200 mm").
const MM_DECIMALS: usize = 3;
/// Decimals an angle reads with (mockup row 98: "Start 0.0 End 90.0").
const DEGREE_DECIMALS: usize = 1;

/// `value` to a fixed `decimals`; a value that rounds to zero never reads
/// with a minus sign.
fn fixed(value: f64, decimals: usize) -> String {
    let text = format!("{value:.decimals$}");
    match text.strip_prefix('-') {
        Some(rest) if rest.chars().all(|c| c == '0' || c == '.') => rest.to_string(),
        _ => text,
    }
}

/// A length in mm as the track and arc panels show it: "0.200".
pub(super) fn fixed_mm(value: f64) -> String {
    fixed(value, MM_DECIMALS)
}

/// An angle in degrees as the arc panel shows it: "90.0".
pub(super) fn fixed_degrees(value: f64) -> String {
    fixed(value, DEGREE_DECIMALS)
}

/// A length in mm to three decimals, "N/A" when `None`.
pub(super) fn mm_or_na(look: Look<'_>, value: Option<f64>) -> Localized {
    match value {
        Some(v) => t!(look.ctx.i18n, signex_i18n::ids::PCB_PRIM_MM, "value" => fixed_mm(v)),
        None => look.t(signex_i18n::ids::PCB_PRIM_NOT_APPLICABLE),
    }
}

/// A typed field: the draft while one is typed, else `value` (blank when
/// the selection does not share it). Read-only unless the selection is
/// editable. `unit` follows the field.
pub(super) fn field<'a>(
    common: &PrimitiveCommon,
    field: PrimitiveField,
    value: Option<String>,
    unit: Option<Localized>,
    look: Look<'a>,
) -> Element<'a, PanelMsg> {
    let input = input(common, field, value, look).style(form_look::text_input_style);
    match unit {
        Some(unit) => row![input, text(unit).size(TS.dense).color(look.muted)]
            .spacing(SP.s)
            .align_y(iced::Alignment::Center)
            .boxed(),
        None => input.boxed(),
    }
}

/// The face a value input reads in when it is not the default: italics
/// while it reads "Mixed".
pub(super) fn input_font(is_mixed: bool) -> Option<iced::Font> {
    is_mixed.then(|| iced::Font {
        style: iced::font::Style::Italic,
        ..crate::fonts::iced_font_for_family(crate::fonts::DEFAULT_UI_FONT)
    })
}

/// The text input of `field`, unstyled: the draft while one is typed, else
/// `value`. A value the selected items do not share reads "Mixed" in
/// italics. It sends what is typed and Enter while the selection is
/// editable.
pub(super) fn input<'a>(
    common: &PrimitiveCommon,
    field: PrimitiveField,
    value: Option<String>,
    look: Look<'a>,
) -> iced::widget::TextInput<'a, PanelMsg> {
    input_hinted(common, field, value, None, look)
}

/// [`input`] whose empty box reads `hint` in place of the "Mixed" guess:
/// the caller knows whether the selection differs (a value that follows a
/// default shows the default, #4383).
pub(super) fn input_hinted<'a>(
    common: &PrimitiveCommon,
    field: PrimitiveField,
    value: Option<String>,
    hint: Option<Label<'a>>,
    look: Look<'a>,
) -> iced::widget::TextInput<'a, PanelMsg> {
    let may_mix = common.target.items.len() > 1;
    input_with(common, field, value, hint, may_mix, look)
}

/// [`input`] that reads "Mixed" when blank only if `may_mix`: for a value
/// whose blank the items share (pours that follow the edge rule, #4380).
fn input_mixing<'a>(
    common: &PrimitiveCommon,
    field: PrimitiveField,
    value: Option<String>,
    may_mix: bool,
    look: Look<'a>,
) -> iced::widget::TextInput<'a, PanelMsg> {
    input_with(common, field, value, None, may_mix, look)
}

/// The value input both [`input_hinted`] and [`input_mixing`] build: blank,
/// it reads `hint`, else "Mixed" when `may_mix`.
fn input_with<'a>(
    common: &PrimitiveCommon,
    field: PrimitiveField,
    value: Option<String>,
    hint: Option<Label<'a>>,
    may_mix: bool,
    look: Look<'a>,
) -> iced::widget::TextInput<'a, PanelMsg> {
    let shown = common
        .drafts
        .get(&field)
        .cloned()
        .or(value)
        .unwrap_or_default();
    let is_mixed = hint.is_none() && shown.is_empty() && may_mix;
    let placeholder = match hint {
        Some(hint) => hint,
        None if is_mixed => Label::from(look.t(signex_i18n::ids::PCB_PRIM_MIXED)),
        None => Label::from(UserText::new(String::new())),
    };
    let mut input = text_input(placeholder, shown)
        .size(TS.body)
        .padding(SP.s)
        .width(Length::Fill);
    if let Some(font) = input_font(is_mixed) {
        input = input.font(font);
    }
    if common.target.is_placement() && super::is_placement_focus(field) {
        input = input.id(super::PLACEMENT_INPUT_ID.clone());
    }
    if common.is_editable() {
        let target = common.target.clone();
        let submitted = PcbPrimitiveMsg::FieldSubmitted {
            target: target.clone(),
            field,
        };
        input = input
            .on_input(move |text| {
                PanelMsg::PcbPrimitive(PcbPrimitiveMsg::FieldTyped {
                    target: target.clone(),
                    field,
                    text,
                })
            })
            .on_submit(PanelMsg::PcbPrimitive(submitted));
    }
    input
}

/// A length field in mm.
pub(super) fn mm_field<'a>(
    common: &PrimitiveCommon,
    id: PrimitiveField,
    value: Option<f64>,
    look: Look<'a>,
) -> Element<'a, PanelMsg> {
    field(common, id, value.map(format_number), None, look)
}

/// A length field in mm the items may leave unset (#4380): blank when
/// none sets it, "Mixed" only when they differ.
pub(super) fn optional_mm_field<'a>(
    common: &PrimitiveCommon,
    id: PrimitiveField,
    value: Option<Option<f64>>,
    look: Look<'a>,
) -> Element<'a, PanelMsg> {
    let may_mix = value.is_none() && common.target.items.len() > 1;
    let shown = value.flatten().map(format_number);
    (input_mixing(common, id, shown, may_mix, look))
        .style(form_look::text_input_style)
        .boxed()
}

/// Two fields side by side, X then Y.
pub(super) fn pair<'a>(
    a: Element<'a, PanelMsg>,
    b: Element<'a, PanelMsg>,
) -> Element<'a, PanelMsg> {
    crate::panels::element_properties::rows::pair_line(a, b, MM_FIELD_MIN)
}

/// Narrowest an mm field gets beside its partner: its padding, the unit
/// after it and a six-character value. Below it the pair stacks.
const MM_FIELD_MIN: f32 = 3.0 * SP.s + TS.dense * 1.6 + TS.body * 3.75;

/// A dropdown over `options`; blank when the selection does not share a
/// value, inert when it cannot be edited.
pub(super) fn dropdown<'a, T>(
    common: &PrimitiveCommon,
    options: &'a [T],
    selected: Option<T>,
    on_select: impl Fn(T) -> PcbPrimitiveMsg + 'a,
) -> Element<'a, PanelMsg>
where
    T: Clone + Eq + std::fmt::Display + 'static,
{
    let list = iced::widget::pick_list(selected, options, |t: &T| t.to_string())
        .graphite()
        .padding(SP.s)
        .width(Length::Fill);
    if common.is_editable() {
        list.on_select(move |v| PanelMsg::PcbPrimitive(on_select(v)))
            .boxed()
    } else {
        list.boxed()
    }
}

/// A square colour chip for a layer.
pub(super) fn chip<'a>(colour: Color) -> Element<'a, PanelMsg> {
    container(Space::new())
        .width(Length::Fixed(TS.body))
        .height(Length::Fixed(TS.body))
        .style(crate::kit::surface::framed(
            Some(colour),
            Color { a: 0.5, ..colour },
            TS.body / 5.0,
        ))
        .boxed()
}

/// A text button styled as a link, with a tooltip; plain text without a
/// message.
pub(super) fn link<'a>(
    look: Look<'a>,
    label: impl Into<Label<'a>>,
    on_press: Option<PcbPrimitiveMsg>,
    tip: MessageId,
) -> Element<'a, PanelMsg> {
    let accent = ti(look.tokens().accent);
    let Some(msg) = on_press else {
        return value_box(look, label);
    };
    let link = button(text(label).size(TS.body).color(accent))
        .padding(crate::kit::inset::vertical(SP.xs))
        .style(crate::kit::button::bare)
        .on_press(PanelMsg::PcbPrimitive(msg));
    with_tip(look, link.boxed(), tip)
}

/// `content` with the catalog text `tip` under it on hover.
pub(super) fn with_tip<'a>(
    look: Look<'a>,
    content: Element<'a, PanelMsg>,
    tip: MessageId,
) -> Element<'a, PanelMsg> {
    tooltip(
        content,
        container(text(look.t(tip)).size(TS.body))
            .padding([SP.xs, SP.s])
            .style(crate::styles::context_menu(look.tokens())),
        iced::widget::tooltip::Position::Bottom,
    )
    .boxed()
}

/// A checkbox with its label, ticked when `checked` is `Some(true)`; it
/// sends `on_toggle` when the selection can be edited.
pub(super) fn live_checkbox<'a>(
    look: Look<'a>,
    common: &PrimitiveCommon,
    label: MessageId,
    checked: Option<bool>,
    on_toggle: impl Fn(bool) -> PcbPrimitiveMsg + 'a,
) -> Element<'a, PanelMsg> {
    checkbox_with(
        look,
        label,
        checked,
        common.is_editable().then_some(on_toggle),
    )
}

/// A box that shows `checked` and takes no click: what a stored value
/// already covers (#4355, a keepout's kinds under No copper).
pub(super) fn fixed_checkbox<'a>(
    look: Look<'a>,
    label: MessageId,
    checked: bool,
) -> Element<'a, PanelMsg> {
    checkbox_with(
        look,
        label,
        Some(checked),
        None::<fn(bool) -> PcbPrimitiveMsg>,
    )
}

fn checkbox_with<'a>(
    look: Look<'a>,
    label: MessageId,
    checked: Option<bool>,
    on_toggle: Option<impl Fn(bool) -> PcbPrimitiveMsg + 'a>,
) -> Element<'a, PanelMsg> {
    let check = checkbox::<PanelMsg, Theme, iced::Renderer>(checked == Some(true))
        .labelled(look.t(label))
        .size(TS.body)
        .text_size(TS.body)
        .style(form_look::checkbox_style);
    match on_toggle {
        Some(on_toggle) => check
            .on_toggle(move |on| PanelMsg::PcbPrimitive(on_toggle(on)))
            .boxed(),
        None => check.boxed(),
    }
}

/// A disabled field box showing `value`, with `tip`.
pub(super) fn fixed_value<'a>(
    look: Look<'a>,
    value: impl Into<Label<'a>>,
    tip: MessageId,
) -> Element<'a, PanelMsg> {
    let boxed = container(text(value).size(TS.body).color(resolve(look.tokens()).ink4))
        .padding([SP.xs, SP.s])
        .width(Length::Fill)
        .style(crate::kit::form_face::form_value_faint);
    with_tip(look, boxed.boxed(), tip)
}

/// The Net row: its dropdown and pick button.
pub(super) fn net_row<'a>(look: Look<'a>, common: &'a PrimitiveCommon) -> Element<'a, PanelMsg> {
    labelled(
        look,
        signex_i18n::ids::PCB_PRIM_NET,
        net_value(look, common),
    )
}

/// The Net dropdown and its pick button.
pub(super) fn net_value<'a>(look: Look<'a>, common: &'a PrimitiveCommon) -> Element<'a, PanelMsg> {
    use signex_i18n::ids;
    let target = common.target.clone();
    let list = dropdown(common, &common.nets, common.net.clone(), move |choice| {
        PcbPrimitiveMsg::NetPicked {
            target: target.clone(),
            net: choice.number,
        }
    });
    let pick = pick_net_button(look, common);
    let pick = with_tip(look, pick, ids::PCB_PRIM_PICK_NET);
    // A shrinking row, so the Fill button takes the dropdown's height, not
    // the panel's.
    row![container(list).width(Length::Fill), pick]
        .spacing(SP.s)
        .align_y(iced::Alignment::Center)
        .height(Length::Shrink)
        .boxed()
}

/// "Pick a net from the board": the kit's icon button at the kit's glyph
/// size, as tall as the Net dropdown beside it, pressed while picking
/// (#3986).
pub(super) fn pick_net_button<'a>(
    look: Look<'a>,
    common: &'a PrimitiveCommon,
) -> Element<'a, PanelMsg> {
    use crate::kit::icon_button::{icon_button_styled, icon_glyph};
    let icon = icon_glyph(crate::icons::icon_dd_cross_probe(look.ctx.theme_id));
    let on_press = common.is_editable().then(|| {
        PanelMsg::PcbPrimitive(PcbPrimitiveMsg::NetPickStarted {
            target: common.target.clone(),
        })
    });
    let style = form_look::option_tile(common.picking_net);
    icon_button_styled(icon, on_press, style, Length::Fill)
}

/// The Layer row of an arc, string or dimension (#2373): its colour chip
/// and a dropdown of the layers it can move to.
pub(super) fn any_layer_row<'a>(
    look: Look<'a>,
    common: &'a PrimitiveCommon,
    layers: &'a [super::AreaLayerChoice],
    layer: Option<&'a super::AreaLayerChoice>,
) -> Element<'a, PanelMsg> {
    labelled(
        look,
        signex_i18n::ids::PCB_PRIM_LAYER,
        any_layer_value(look, common, layers, layer),
    )
}

/// The colour chip and Layer dropdown of an arc, string, dimension or
/// drawing.
pub(super) fn any_layer_value<'a>(
    look: Look<'a>,
    common: &'a PrimitiveCommon,
    layers: &'a [super::AreaLayerChoice],
    layer: Option<&'a super::AreaLayerChoice>,
) -> Element<'a, PanelMsg> {
    let target = common.target.clone();
    let list = dropdown(common, layers, layer.cloned(), move |choice| {
        PcbPrimitiveMsg::AreaLayerPicked {
            target: target.clone(),
            layer: choice.layer,
        }
    });
    let swatch = layer.map_or_else(
        || {
            container(Space::new())
                .width(Length::Fixed(TS.body))
                .boxed()
        },
        |l| {
            chip(crate::pcb_canvas::layer_style::layer_colour(
                l.layer,
                look.tokens(),
            ))
        },
    );
    row![swatch, container(list).width(Length::Fill)]
        .spacing(SP.s)
        .align_y(iced::Alignment::Center)
        .boxed()
}
