//! Chips: small pills for a choice among states ([`choice_chips`]), toggled
//! filters that carry a count ([`filter_chips`]), chips led by a toned tag
//! such as a severity letter ([`tag_chip`], read-only [`tag_count`]),
//! read-only kind tags ([`kind_chip`]) and a bar of tabs with count badges
//! ([`tab_chips`]).
//!
//! Stateless: the caller owns what is on and maps each press to a message.
//! Sizes derive from the body text size ([`ChipMetrics`]); colours come from
//! the caller's tokens.

use std::collections::BTreeSet;

use iced::alignment::{Horizontal, Vertical};
use iced::font::Weight;
use iced::widget::{Row, container, svg};
use iced::{Alignment, Background, Border, Color, Element, Font, Length, Padding, Theme, Widget};
use signex_i18n::{I18n, UserText};

use crate::theme_ext::DISABLED_OPACITY;
use crate::{Label, button, text};

// Graphite chip sizes at a 12 px body, kept as ratios of the body size.
const CHIP_HEIGHT_EM: f32 = 22.0 / 12.0;
const KIND_HEIGHT_EM: f32 = 20.0 / 12.0;
const CHIP_PAD_EM: f32 = 8.0 / 12.0;
const CHIP_GAP_EM: f32 = 5.0 / 12.0;
const ROW_GAP_EM: f32 = 4.0 / 11.0;
const TAB_HEIGHT_EM: f32 = 28.0 / 12.0;
const TAB_PAD_EM: f32 = 10.0 / 12.0;
const TAB_GAP_EM: f32 = 6.0 / 12.0;
const TAB_SPACING_EM: f32 = 2.0 / 12.0;
const TAB_RADIUS_EM: f32 = 8.0 / 12.0;
const BADGE_HEIGHT_EM: f32 = 16.0 / 12.0;
const BADGE_PAD_EM: f32 = 4.0 / 12.0;
const BADGE_TEXT_EM: f32 = 10.0 / 12.0;
const DOT_EM: f32 = 7.0 / 12.0;
/// The icon box of an [`icon_box_chip`]: 15 px with a 10 px glyph and a
/// 4 px corner at a 12 px body.
const ICON_BOX_EM: f32 = 15.0 / 12.0;
const ICON_BOX_GLYPH_EM: f32 = 10.0 / 12.0;
const ICON_BOX_RADIUS_EM: f32 = 4.0 / 12.0;
/// Corner radius of a chip's tag, as a share of the badge height (3 of 16).
const TAG_RADIUS_OF_BADGE: f32 = 3.0 / 16.0;
/// Caption step of the type scale (`TypeScale::caption`).
const CAPTION_RATIO: f32 = 10.0 / 11.0;

/// Opacity of a dimmed (inert) chip: the mockup's `.chip.dim`.
pub const CHIP_DIM_OPACITY: f32 = 0.5;
/// Opacity of a chip count next to its label.
const COUNT_ALPHA: f32 = 0.85;
/// Largest count shown in full; above it the badge reads "999+".
pub const COUNT_CAP: u32 = 999;

/// Sizes for every chip kind, derived from the body text size.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ChipMetrics {
    pub text_size: f32,
    pub caption_size: f32,
    pub height: f32,
    pub kind_height: f32,
    pub pad_h: f32,
    pub gap: f32,
    pub row_gap: f32,
    pub tab_height: f32,
    pub tab_pad_h: f32,
    pub tab_gap: f32,
    pub tab_spacing: f32,
    pub tab_radius: f32,
    pub badge_height: f32,
    pub badge_pad_h: f32,
    pub badge_text: f32,
}

impl ChipMetrics {
    /// Every size from `body`, the body text size of the type scale.
    pub fn from_text_size(body: f32) -> Self {
        Self {
            text_size: body,
            caption_size: body * CAPTION_RATIO,
            height: body * CHIP_HEIGHT_EM,
            kind_height: body * KIND_HEIGHT_EM,
            pad_h: body * CHIP_PAD_EM,
            gap: body * CHIP_GAP_EM,
            row_gap: body * ROW_GAP_EM,
            tab_height: body * TAB_HEIGHT_EM,
            tab_pad_h: body * TAB_PAD_EM,
            tab_gap: body * TAB_GAP_EM,
            tab_spacing: body * TAB_SPACING_EM,
            tab_radius: body * TAB_RADIUS_EM,
            badge_height: body * BADGE_HEIGHT_EM,
            badge_pad_h: body * BADGE_PAD_EM,
            badge_text: body * BADGE_TEXT_EM,
        }
    }

    /// Corner radius that rounds the ends of a pill `height` tall.
    pub fn pill_radius(height: f32) -> f32 {
        height / 2.0
    }
}

/// Colours of a choice or filter chip.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ChipStyle {
    /// Fill when off (the field token).
    pub fill: Color,
    /// Outline when off.
    pub edge: Color,
    /// Fill when off and hovered.
    pub hover: Color,
    /// Label colour when off.
    pub ink: Color,
    /// Fill when on: the `selected` token (#3245).
    pub on_fill: Color,
    /// Label colour when on: the `selected_ink` token.
    pub on_ink: Color,
}

/// The coloured box that leads an [`icon_box_chip`]: its fill, the glyph's
/// ink and an optional edge (a Hazard's dark outline).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct IconBox {
    pub fill: Color,
    pub ink: Color,
    pub edge: Option<Color>,
}

/// Fill and ink of a read-only kind chip ("panel", "modal", "global").
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ChipTone {
    pub fill: Color,
    pub ink: Color,
}

/// Colours of a [`tab_chips`] bar.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TabChipStyle {
    /// Fill of a hovered, unselected tab.
    pub hover: Color,
    /// Label colour of an unselected tab.
    pub ink: Color,
    /// Fill of the selected tab.
    pub on_fill: Color,
    /// Label colour of the selected tab.
    pub on_ink: Color,
    /// Badge for a non-zero count (the error tone).
    pub badge: ChipTone,
    /// Colour of a zero count.
    pub zero_ink: Color,
}

/// How a tab shows its count.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CountBadge {
    /// No count given: nothing is drawn.
    Hidden,
    /// A zero count: a quiet mono "0".
    Zero,
    /// A non-zero count: a filled pill.
    Alert,
}

impl CountBadge {
    pub fn for_count(count: Option<u32>) -> Self {
        match count {
            None => Self::Hidden,
            Some(0) => Self::Zero,
            Some(_) => Self::Alert,
        }
    }
}

/// The text of a count in the locale's digits and grouping, capped at
/// [`COUNT_CAP`].
pub fn count_text(i18n: &I18n, count: u32) -> String {
    if count > COUNT_CAP {
        format!("{}+", i18n.count(i64::from(COUNT_CAP)))
    } else {
        i18n.count(i64::from(count))
    }
}

/// The set of filters that are on. An empty set filters nothing out.
/// It lives in the caller's model; [`filter_chips`] only reads it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FilterSet<K: Ord> {
    on: BTreeSet<K>,
}

impl<K: Ord> Default for FilterSet<K> {
    fn default() -> Self {
        Self {
            on: BTreeSet::new(),
        }
    }
}

impl<K: Ord + Copy> FilterSet<K> {
    pub fn new(on: impl IntoIterator<Item = K>) -> Self {
        Self {
            on: on.into_iter().collect(),
        }
    }

    pub fn is_on(&self, key: K) -> bool {
        self.on.contains(&key)
    }

    /// Flip `key`; returns whether it is now on.
    pub fn toggle(&mut self, key: K) -> bool {
        if self.on.remove(&key) {
            false
        } else {
            self.on.insert(key);
            true
        }
    }

    pub fn clear(&mut self) {
        self.on.clear();
    }

    /// Nothing is on, so every item shows.
    pub fn is_empty(&self) -> bool {
        self.on.is_empty()
    }

    /// Whether an item of kind `key` passes the filter.
    pub fn matches(&self, key: K) -> bool {
        self.on.is_empty() || self.on.contains(&key)
    }

    /// The keys that are on, in order.
    pub fn iter(&self) -> impl Iterator<Item = K> + '_ {
        self.on.iter().copied()
    }
}

fn faded(c: Color, alpha: f32) -> Color {
    Color {
        a: c.a * alpha,
        ..c
    }
}

fn medium() -> Font {
    Font {
        weight: Weight::Medium,
        ..crate::ui_font::regular()
    }
}

fn label_text<'a, M: 'a>(label: Label<'a>, size: f32, ink: Color, is_on: bool) -> Element<'a, M> {
    let mut t = text(label)
        .size(size)
        .color(ink)
        .wrapping(iced::widget::text::Wrapping::None);
    if is_on {
        t = t.font(medium());
    }
    t.boxed()
}

fn mono_text<'a, M: 'a>(value: String, size: f32, ink: Color) -> Element<'a, M> {
    text(UserText::new(value))
        .size(size)
        .font(crate::ui_font::mono())
        .color(ink)
        .wrapping(iced::widget::text::Wrapping::None)
        .boxed()
}

/// One chip: a pill with a label and an optional count, written in the
/// locale of `i18n`. A chip without a press message is drawn faded and
/// inert.
pub fn chip<'a, M: Clone + 'a>(
    label: impl Into<Label<'a>>,
    count: Option<u32>,
    is_on: bool,
    style: ChipStyle,
    metrics: ChipMetrics,
    i18n: &I18n,
    on_press: Option<M>,
) -> Element<'a, M> {
    let count = count.map(|n| count_text(i18n, n));
    pill(
        Lead::None,
        Some(label.into()),
        count,
        is_on,
        style,
        metrics,
        on_press,
    )
}

/// A [`chip`] with no count: it needs no locale. A chip without a press
/// message is drawn dimmed and inert.
pub fn plain_chip<'a, M: Clone + 'a>(
    label: impl Into<Label<'a>>,
    is_on: bool,
    style: ChipStyle,
    metrics: ChipMetrics,
    on_press: Option<M>,
) -> Element<'a, M> {
    pill(
        Lead::None,
        Some(label.into()),
        None,
        is_on,
        style,
        metrics,
        on_press,
    )
}

/// A [`chip`] led by a monochrome glyph, tinted with the chip's ink.
#[allow(clippy::too_many_arguments)]
pub fn icon_chip<'a, M: Clone + 'a>(
    glyph: svg::Handle,
    label: impl Into<Label<'a>>,
    count: Option<u32>,
    is_on: bool,
    style: ChipStyle,
    metrics: ChipMetrics,
    i18n: &I18n,
    on_press: Option<M>,
) -> Element<'a, M> {
    let count = count.map(|n| count_text(i18n, n));
    pill(
        Lead::Glyph(glyph),
        Some(label.into()),
        count,
        is_on,
        style,
        metrics,
        on_press,
    )
}

/// A [`chip`] led by a round colour dot (a kind's colour). `count` is
/// written out already, with [`count_text`].
pub fn dot_chip<'a, M: Clone + 'a>(
    dot: Color,
    label: impl Into<Label<'a>>,
    count: Option<String>,
    is_on: bool,
    style: ChipStyle,
    metrics: ChipMetrics,
    on_press: Option<M>,
) -> Element<'a, M> {
    pill(
        Lead::Dot(dot),
        Some(label.into()),
        count,
        is_on,
        style,
        metrics,
        on_press,
    )
}

/// A [`chip`] led by a glyph on a coloured box (an annotation kind's icon,
/// mockup row 165). `count` is written out already, with [`count_text`].
#[allow(clippy::too_many_arguments)]
pub fn icon_box_chip<'a, M: Clone + 'a>(
    glyph: svg::Handle,
    icon: IconBox,
    label: impl Into<Label<'a>>,
    count: Option<String>,
    is_on: bool,
    style: ChipStyle,
    metrics: ChipMetrics,
    on_press: Option<M>,
) -> Element<'a, M> {
    pill(
        Lead::IconBox(glyph, icon),
        Some(label.into()),
        count,
        is_on,
        style,
        metrics,
        on_press,
    )
}

/// The box and glyph of an [`icon_box_chip`], faded by `alpha`.
fn icon_box_mark<'a, M: 'a>(
    handle: svg::Handle,
    icon: IconBox,
    alpha: f32,
    metrics: ChipMetrics,
) -> Element<'a, M> {
    let size = metrics.text_size * ICON_BOX_EM;
    let glyph_size = metrics.text_size * ICON_BOX_GLYPH_EM;
    let (fill, ink) = (faded(icon.fill, alpha), faded(icon.ink, alpha));
    let edge = icon.edge.map(|edge| faded(edge, alpha));
    let glyph = svg(handle)
        .width(glyph_size)
        .height(glyph_size)
        .style(move |_: &Theme, _| svg::Style {
            color: Some(ink),
            ..svg::Style::default()
        })
        .boxed();
    container(glyph)
        .center(size)
        .style(move |_: &Theme| container::Style {
            background: Some(Background::Color(fill)),
            border: Border {
                radius: (metrics.text_size * ICON_BOX_RADIUS_EM).into(),
                width: if edge.is_some() { 1.0 } else { 0.0 },
                color: edge.unwrap_or(Color::TRANSPARENT),
                ..Border::default()
            },
            ..container::Style::default()
        })
        .boxed()
}

/// The round dot of a [`dot_chip`].
fn dot_mark<'a, M: 'a>(colour: Color, metrics: ChipMetrics) -> Element<'a, M> {
    let size = metrics.text_size * DOT_EM;
    container(iced::widget::Space::new())
        .width(size)
        .height(size)
        .style(move |_: &Theme| container::Style {
            background: Some(Background::Color(colour)),
            border: Border {
                radius: (size / 2.0).into(),
                ..Border::default()
            },
            ..container::Style::default()
        })
        .boxed()
}

/// The glyph of an [`icon_chip`], one text size square.
fn glyph_mark<'a, M: 'a>(handle: svg::Handle, ink: Color, metrics: ChipMetrics) -> Element<'a, M> {
    svg(handle)
        .width(metrics.text_size)
        .height(metrics.text_size)
        .style(move |_: &Theme, _| svg::Style {
            color: Some(ink),
            ..svg::Style::default()
        })
        .boxed()
}

/// A [`chip`] led by a tag: a short mono label on a tone fill, such as a
/// severity's "ERROR" or "E". `label` is `None` when the tag says it all.
#[allow(clippy::too_many_arguments)]
pub fn tag_chip<'a, M: Clone + 'a>(
    tag: impl Into<Label<'a>>,
    tone: ChipTone,
    label: Option<Label<'a>>,
    count: Option<u32>,
    is_on: bool,
    style: ChipStyle,
    metrics: ChipMetrics,
    i18n: &I18n,
    on_press: Option<M>,
) -> Element<'a, M> {
    let count = count.map(|n| count_text(i18n, n));
    pill(
        Lead::Tag(tag.into(), tone),
        label,
        count,
        is_on,
        style,
        metrics,
        on_press,
    )
}

/// A read-only [`tag_chip`]: the same pill at full strength with no press,
/// for a count that filters nothing.
pub fn tag_count<'a, M: 'a>(
    tag: impl Into<Label<'a>>,
    tone: ChipTone,
    label: impl Into<Label<'a>>,
    count: u32,
    style: ChipStyle,
    metrics: ChipMetrics,
    i18n: &I18n,
) -> Element<'a, M> {
    let content = pill_content(
        Lead::Tag(tag.into(), tone),
        Some(label.into()),
        Some(count_text(i18n, count)),
        style.ink,
        false,
        1.0,
        metrics,
    );
    let radius = ChipMetrics::pill_radius(metrics.height);
    container(content)
        .padding(Padding::from([0.0, metrics.pad_h]))
        .height(metrics.height)
        .style(move |_: &Theme| container::Style {
            background: Some(Background::Color(style.fill)),
            border: Border {
                color: style.edge,
                width: 1.0,
                radius: radius.into(),
                ..Border::default()
            },
            ..container::Style::default()
        })
        .boxed()
}

/// The tag of a [`tag_chip`]: mono badge text on its tone, small corners.
fn tag_mark<'a, M: 'a>(
    tag: Label<'a>,
    tone: ChipTone,
    alpha: f32,
    metrics: ChipMetrics,
) -> Element<'a, M> {
    let radius = metrics.badge_height * TAG_RADIUS_OF_BADGE;
    container(
        text(tag)
            .size(metrics.badge_text)
            .font(crate::ui_font::mono())
            .color(faded(tone.ink, alpha))
            .wrapping(iced::widget::text::Wrapping::None),
    )
    .height(metrics.badge_height)
    .padding(Padding::from([0.0, metrics.badge_pad_h]))
    .align_y(Vertical::Center)
    .style(move |_: &Theme| container::Style {
        background: Some(Background::Color(faded(tone.fill, alpha))),
        border: Border {
            radius: radius.into(),
            ..Border::default()
        },
        ..container::Style::default()
    })
    .boxed()
}

/// What sits before a chip's label.
enum Lead<'a> {
    None,
    Dot(Color),
    Glyph(svg::Handle),
    IconBox(svg::Handle, IconBox),
    Tag(Label<'a>, ChipTone),
}

/// The lead, label and count of a chip in `ink`, all faded by `alpha`.
fn pill_content<'a, M: 'a>(
    lead: Lead<'a>,
    label: Option<Label<'a>>,
    count: Option<String>,
    ink: Color,
    is_on: bool,
    alpha: f32,
    metrics: ChipMetrics,
) -> Row<Element<'a, M>> {
    let ink = faded(ink, alpha);
    let mut content: Row<Element<'a, M>> = Row::new()
        .spacing(metrics.gap)
        .height(Length::Fill)
        .align_y(Alignment::Center);
    match lead {
        Lead::None => {}
        Lead::Dot(colour) => content = content.push(dot_mark(faded(colour, alpha), metrics)),
        Lead::Glyph(handle) => content = content.push(glyph_mark(handle, ink, metrics)),
        Lead::IconBox(handle, icon) => {
            content = content.push(icon_box_mark(handle, icon, alpha, metrics));
        }
        Lead::Tag(tag, tone) => content = content.push(tag_mark(tag, tone, alpha, metrics)),
    }
    if let Some(label) = label {
        content = content.push(label_text(label, metrics.text_size, ink, is_on));
    }
    if let Some(count) = count {
        content = content.push(mono_text(
            count,
            metrics.caption_size,
            faded(ink, COUNT_ALPHA),
        ));
    }
    content
}

/// Paint of a chip button: off is the field fill with a hairline edge, on is
/// the `selected` fill with no edge colour; `alpha` fades all of it (a
/// dimmed chip, [`CHIP_DIM_OPACITY`]).
pub fn chip_paint(
    style: ChipStyle,
    is_on: bool,
    hovered: bool,
    alpha: f32,
    radius: f32,
) -> button::Style {
    let (fill, edge) = match (is_on, hovered) {
        (true, _) => (style.on_fill, Color::TRANSPARENT),
        (false, true) => (style.hover, style.edge),
        (false, false) => (style.fill, style.edge),
    };
    let ink = if is_on { style.on_ink } else { style.ink };
    button::Style {
        background: Some(Background::Color(faded(fill, alpha))),
        text_color: faded(ink, alpha),
        border: Border {
            color: faded(edge, alpha),
            width: 1.0,
            radius: radius.into(),
            ..Border::default()
        },
        ..button::Style::default()
    }
}

/// A chip whose count, if any, is already written out.
fn pill<'a, M: Clone + 'a>(
    lead: Lead<'a>,
    label: Option<Label<'a>>,
    count: Option<String>,
    is_on: bool,
    style: ChipStyle,
    metrics: ChipMetrics,
    on_press: Option<M>,
) -> Element<'a, M> {
    let alpha = if on_press.is_some() {
        1.0
    } else {
        CHIP_DIM_OPACITY
    };
    let base_ink = if is_on { style.on_ink } else { style.ink };
    let content = pill_content(lead, label, count, base_ink, is_on, alpha, metrics);

    let radius = ChipMetrics::pill_radius(metrics.height);
    let mut b = button(content)
        .padding(Padding::from([0.0, metrics.pad_h]))
        .height(metrics.height)
        .style(move |_: &Theme, status: button::Status| {
            let hovered = matches!(status, button::Status::Hovered | button::Status::Pressed);
            chip_paint(style, is_on, hovered, alpha, radius)
        });
    if let Some(m) = on_press {
        b = b.on_press(m);
    }
    b.boxed()
}

/// A wrapping row of single-select chips: variant and state switchers.
/// `on_select` maps the picked value to the caller's message.
pub fn choice_chips<'a, V, M>(
    options: impl IntoIterator<Item = (V, Label<'a>)>,
    selected: V,
    style: ChipStyle,
    metrics: ChipMetrics,
    on_select: impl Fn(V) -> M + 'a,
) -> Element<'a, M>
where
    V: Copy + PartialEq + 'a,
    M: Clone + 'a,
{
    let mut row: Row<Element<'a, M>> = Row::new().spacing(metrics.row_gap);
    for (value, label) in options {
        let on_press = Some(on_select(value));
        row = row.push(pill(
            Lead::None,
            Some(label),
            None,
            value == selected,
            style,
            metrics,
            on_press,
        ));
    }
    row.wrap().vertical_spacing(metrics.row_gap).boxed()
}

/// A wrapping row of toggle chips, each with an optional count written in
/// the locale of `i18n`. A chip is on when `active` holds its key;
/// `on_toggle` maps the key to a message.
pub fn filter_chips<'a, K, M>(
    options: impl IntoIterator<Item = (K, Label<'a>, Option<u32>)>,
    active: &FilterSet<K>,
    style: ChipStyle,
    metrics: ChipMetrics,
    i18n: &I18n,
    on_toggle: impl Fn(K) -> M + 'a,
) -> Element<'a, M>
where
    K: Ord + Copy + 'a,
    M: Clone + 'a,
{
    let mut row: Row<Element<'a, M>> = Row::new().spacing(metrics.row_gap);
    for (key, label, count) in options {
        let on_press = Some(on_toggle(key));
        row = row.push(chip(
            label,
            count,
            active.is_on(key),
            style,
            metrics,
            i18n,
            on_press,
        ));
    }
    row.wrap().vertical_spacing(metrics.row_gap).boxed()
}

/// A read-only kind tag: caption text on a tone fill, pill ends.
pub fn kind_chip<'a, M: 'a>(
    label: impl Into<Label<'a>>,
    tone: ChipTone,
    metrics: ChipMetrics,
) -> Element<'a, M> {
    let radius = ChipMetrics::pill_radius(metrics.kind_height);
    container(
        text(label.into())
            .size(metrics.caption_size)
            .color(tone.ink)
            .wrapping(iced::widget::text::Wrapping::None),
    )
    .height(metrics.kind_height)
    .padding(Padding::from([0.0, metrics.pad_h]))
    .align_y(Vertical::Center)
    .style(move |_: &Theme| container::Style {
        background: Some(Background::Color(tone.fill)),
        border: Border {
            radius: radius.into(),
            ..Border::default()
        },
        ..container::Style::default()
    })
    .boxed()
}

/// One tab of a [`tab_chips`] bar.
#[derive(Debug, Clone)]
pub struct TabChip<'a, V> {
    pub value: V,
    pub label: Label<'a>,
    /// Shown as a badge; see [`CountBadge`].
    pub count: Option<u32>,
    /// Drawn faded but still selectable (a domain marked for later).
    pub is_dimmed: bool,
}

impl<'a, V> TabChip<'a, V> {
    pub fn new(value: V, label: impl Into<Label<'a>>) -> Self {
        Self {
            value,
            label: label.into(),
            count: None,
            is_dimmed: false,
        }
    }

    pub fn count(mut self, count: u32) -> Self {
        self.count = Some(count);
        self
    }

    pub fn dimmed(mut self, is_dimmed: bool) -> Self {
        self.is_dimmed = is_dimmed;
        self
    }
}

fn count_badge<'a, M: 'a>(
    count: Option<u32>,
    style: TabChipStyle,
    metrics: ChipMetrics,
    alpha: f32,
    i18n: &I18n,
) -> Option<Element<'a, M>> {
    let n = count?;
    match CountBadge::for_count(count) {
        CountBadge::Hidden => None,
        CountBadge::Zero => Some(mono_text(
            count_text(i18n, n),
            metrics.caption_size,
            faded(style.zero_ink, alpha),
        )),
        CountBadge::Alert => Some(count_pill(
            count_text(i18n, n),
            ChipTone {
                fill: faded(style.badge.fill, alpha),
                ink: faded(style.badge.ink, alpha),
            },
            metrics,
        )),
    }
}

/// A count as a filled pill: its `text` (written with [`count_text`]) in
/// mono on `tone`, at the badge height. The pill of a [`tab_chips`] count
/// and of a sub-tab's count.
pub fn count_pill<'a, M: 'a>(text: String, tone: ChipTone, metrics: ChipMetrics) -> Element<'a, M> {
    let radius = ChipMetrics::pill_radius(metrics.badge_height);
    container(mono_text(text, metrics.badge_text, tone.ink))
        .height(metrics.badge_height)
        .padding(Padding::from([0.0, metrics.badge_pad_h]))
        .align_x(Horizontal::Center)
        .align_y(Vertical::Center)
        .style(move |_: &Theme| container::Style {
            background: Some(Background::Color(tone.fill)),
            border: Border {
                radius: radius.into(),
                ..Border::default()
            },
            ..container::Style::default()
        })
        .boxed()
}

/// A bar of tabs that carry counts, written in the locale of `i18n`, such
/// as a constraint-domain bar. `on_select` maps the picked tab's value to
/// the caller's message.
pub fn tab_chips<'a, V, M>(
    tabs: impl IntoIterator<Item = TabChip<'a, V>>,
    selected: V,
    style: TabChipStyle,
    metrics: ChipMetrics,
    i18n: &I18n,
    on_select: impl Fn(V) -> M + 'a,
) -> Element<'a, M>
where
    V: Copy + PartialEq + 'a,
    M: Clone + 'a,
{
    tab_row(tabs, selected, style, metrics, i18n, on_select).boxed()
}

/// [`tab_chips`] that wraps onto another line when the width runs out, so
/// what sits beside the tabs keeps its room.
pub fn wrapping_tab_chips<'a, V, M>(
    tabs: impl IntoIterator<Item = TabChip<'a, V>>,
    selected: V,
    style: TabChipStyle,
    metrics: ChipMetrics,
    i18n: &I18n,
    on_select: impl Fn(V) -> M + 'a,
) -> Element<'a, M>
where
    V: Copy + PartialEq + 'a,
    M: Clone + 'a,
{
    tab_row(tabs, selected, style, metrics, i18n, on_select)
        .wrap()
        .vertical_spacing(metrics.tab_spacing)
        .boxed()
}

fn tab_row<'a, V, M>(
    tabs: impl IntoIterator<Item = TabChip<'a, V>>,
    selected: V,
    style: TabChipStyle,
    metrics: ChipMetrics,
    i18n: &I18n,
    on_select: impl Fn(V) -> M + 'a,
) -> Row<Element<'a, M>>
where
    V: Copy + PartialEq + 'a,
    M: Clone + 'a,
{
    let mut bar: Row<Element<'a, M>> = Row::new().spacing(metrics.tab_spacing);
    for tab in tabs {
        let is_on = tab.value == selected;
        let alpha = if tab.is_dimmed { DISABLED_OPACITY } else { 1.0 };
        let ink = faded(if is_on { style.on_ink } else { style.ink }, alpha);
        let mut content: Row<Element<'a, M>> = Row::new()
            .spacing(metrics.tab_gap)
            .height(Length::Fill)
            .align_y(Alignment::Center);
        content = content.push(label_text(tab.label, metrics.text_size, ink, is_on));
        if let Some(badge) = count_badge(tab.count, style, metrics, alpha, i18n) {
            content = content.push(badge);
        }
        let radius = metrics.tab_radius;
        bar = bar.push(
            button(content)
                .padding(Padding::from([0.0, metrics.tab_pad_h]))
                .height(metrics.tab_height)
                .on_press(on_select(tab.value))
                .style(move |_: &Theme, status: button::Status| {
                    let hovered =
                        matches!(status, button::Status::Hovered | button::Status::Pressed);
                    let fill = match (is_on, hovered) {
                        (true, _) => Some(style.on_fill),
                        (false, true) => Some(style.hover),
                        (false, false) => None,
                    };
                    button::Style {
                        background: fill.map(Background::Color),
                        text_color: ink,
                        border: Border {
                            radius: radius.into(),
                            ..Border::default()
                        },
                        ..button::Style::default()
                    }
                })
                .boxed(),
        );
    }
    bar
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Fixture text for the tests.
    fn sample(text: &str) -> Label<'static> {
        crate::raw(text.to_owned())
    }

    #[test]
    fn metrics_at_the_12_px_body_match_the_mockup() {
        let m = ChipMetrics::from_text_size(12.0);
        assert!((m.height - 22.0).abs() < 1e-4);
        assert!((m.kind_height - 20.0).abs() < 1e-4);
        assert!((m.tab_height - 28.0).abs() < 1e-4);
        assert!((m.pad_h - 8.0).abs() < 1e-4);
        assert!((m.badge_height - 16.0).abs() < 1e-4);
        assert!((m.caption_size - 12.0 * 10.0 / 11.0).abs() < 1e-4);
    }

    #[test]
    fn metrics_scale_with_the_body_size() {
        let a = ChipMetrics::from_text_size(12.0);
        let b = ChipMetrics::from_text_size(24.0);
        assert!((b.height - 2.0 * a.height).abs() < 1e-4);
        assert!((b.tab_radius - 2.0 * a.tab_radius).abs() < 1e-4);
        assert_eq!(ChipMetrics::pill_radius(b.height), b.height / 2.0);
    }

    #[test]
    fn count_badge_kind_follows_the_count() {
        assert_eq!(CountBadge::for_count(None), CountBadge::Hidden);
        assert_eq!(CountBadge::for_count(Some(0)), CountBadge::Zero);
        assert_eq!(CountBadge::for_count(Some(7)), CountBadge::Alert);
    }

    #[test]
    fn count_text_caps_large_counts() {
        assert_eq!(count_text(I18n::en_us_ref(), 0), "0");
        assert_eq!(count_text(I18n::en_us_ref(), COUNT_CAP), "999");
        assert_eq!(count_text(I18n::en_us_ref(), COUNT_CAP + 1), "999+");
    }

    #[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
    enum Kind {
        Errors,
        Warnings,
        Notes,
    }

    #[test]
    fn empty_filter_set_matches_everything() {
        let set = FilterSet::<Kind>::default();
        assert!(set.is_empty());
        assert!(set.matches(Kind::Errors) && set.matches(Kind::Notes));
    }

    #[test]
    fn toggle_flips_and_reports_the_new_state() {
        let mut set = FilterSet::default();
        assert!(set.toggle(Kind::Warnings));
        assert!(set.is_on(Kind::Warnings));
        assert!(set.matches(Kind::Warnings));
        assert!(!set.matches(Kind::Errors));
        assert!(!set.toggle(Kind::Warnings));
        assert!(set.is_empty());
    }

    #[test]
    fn new_and_clear_and_iter_order() {
        let mut set = FilterSet::new([Kind::Notes, Kind::Errors]);
        assert_eq!(set.iter().collect::<Vec<_>>(), [Kind::Errors, Kind::Notes]);
        set.clear();
        assert!(set.is_empty());
    }

    fn style() -> ChipStyle {
        ChipStyle {
            fill: Color::WHITE,
            edge: Color::BLACK,
            hover: Color::WHITE,
            ink: Color::BLACK,
            on_fill: Color::BLACK,
            on_ink: Color::WHITE,
        }
    }

    fn tab_style() -> TabChipStyle {
        TabChipStyle {
            hover: Color::WHITE,
            ink: Color::BLACK,
            on_fill: Color::BLACK,
            on_ink: Color::WHITE,
            badge: ChipTone {
                fill: Color::BLACK,
                ink: Color::WHITE,
            },
            zero_ink: Color::BLACK,
        }
    }

    #[test]
    fn every_chip_kind_builds_an_element() {
        let m = ChipMetrics::from_text_size(12.0);
        let set = FilterSet::new([Kind::Errors]);
        let _: Element<'_, Kind> = choice_chips(
            [
                (Kind::Errors, sample("Errors")),
                (Kind::Notes, sample("Notes")),
            ],
            Kind::Notes,
            style(),
            m,
            |k| k,
        );
        let _: Element<'_, Kind> = filter_chips(
            [
                (Kind::Errors, sample("Errors"), Some(3)),
                (Kind::Warnings, sample("Warnings"), None),
            ],
            &set,
            style(),
            m,
            I18n::en_us_ref(),
            |k| k,
        );
        let tone = ChipTone {
            fill: Color::WHITE,
            ink: Color::BLACK,
        };
        let _: Element<'_, Kind> = kind_chip(sample("panel"), tone, m);
        let i18n = I18n::en_us_ref();
        let _: Element<'_, Kind> = chip(sample("Off"), Some(2), false, style(), m, i18n, None);
        let glyph = svg::Handle::from_memory(&b"<svg xmlns='http://www.w3.org/2000/svg'/>"[..]);
        let _: Element<'_, Kind> = icon_chip(
            glyph,
            sample("GUI"),
            Some(1),
            true,
            style(),
            m,
            i18n,
            Some(Kind::Errors),
        );
        let _: Element<'_, Kind> = tag_chip(
            sample("ERROR"),
            tone,
            None,
            Some(2),
            false,
            style(),
            m,
            i18n,
            Some(Kind::Errors),
        );
        let _: Element<'_, Kind> = tag_chip(
            sample("E"),
            tone,
            Some(sample("Errors")),
            Some(15),
            true,
            style(),
            m,
            i18n,
            Some(Kind::Errors),
        );
        let _: Element<'_, Kind> =
            tag_count(sample("W"), tone, sample("Warnings"), 12, style(), m, i18n);
        let _: Element<'_, Kind> = tab_chips(
            [
                TabChip::new(Kind::Errors, sample("Clearance")).count(4),
                TabChip::new(Kind::Warnings, sample("Physical")).count(0),
                TabChip::new(Kind::Notes, sample("Signal integrity")).dimmed(true),
            ],
            Kind::Errors,
            tab_style(),
            m,
            I18n::en_us_ref(),
            |k| k,
        );
    }

    /// An off chip is the field fill with a hairline; an on chip is the
    /// selected fill with a transparent edge; a dimmed chip is half faded.
    #[test]
    fn chip_paint_follows_the_mockup_states() {
        let s = style();
        let off = chip_paint(s, false, false, 1.0, 11.0);
        assert_eq!(off.background, Some(Background::Color(s.fill)));
        assert_eq!(off.border.color, s.edge);
        assert_eq!(off.text_color, s.ink);
        let on = chip_paint(s, true, false, 1.0, 11.0);
        assert_eq!(on.background, Some(Background::Color(s.on_fill)));
        assert_eq!(on.border.color, Color::TRANSPARENT);
        assert_eq!(on.text_color, s.on_ink);
        let dim = chip_paint(s, false, false, CHIP_DIM_OPACITY, 11.0);
        assert_eq!(dim.text_color.a, CHIP_DIM_OPACITY);
        assert_eq!(
            dim.background,
            Some(Background::Color(faded(s.fill, CHIP_DIM_OPACITY)))
        );
    }
}
