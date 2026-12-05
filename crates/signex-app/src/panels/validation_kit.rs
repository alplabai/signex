//! Pieces the ERC and DRC panels share (#85, #87, #88): the full-width run
//! button, notice banners, the hint card, links, collapsible group headers
//! and the two-line finding rows whose actions show on hover or selection.

use iced::widget::text::{Ellipsis, Wrapping};
use signex_i18n::Localized;
use signex_widgets::{Label, rich_text, span};

use super::*;
use crate::kit::{RowFace, RowRules, TableEmpty, TableRow, TableSpec, table_with};
#[cfg(test)]
use crate::styles::Radii;
use crate::styles::tokens::resolve;
use crate::styles::{ChromeMetrics, PillTone, Spacing, TypeScale};
#[cfg(test)]
use iced::Border;

const TS: TypeScale = TypeScale::DEFAULT;
const SP: Spacing = Spacing::DEFAULT;

/// Gap between the lines of a two-line row.
pub(super) const LINE_GAP: f32 = SP.xs / 2.0;
/// Alpha of a banner's edge, drawn in its tone's ink.
const BANNER_EDGE_ALPHA: f32 = 0.35;
/// Side inset of a finding row (mockup `.vrow` margin, 0 4.4 px).
const ROW_INSET: f32 = 4.4;
/// Id of the container holding a finding row's face, for layout probes.
const ROW_FACE_ID: &str = "validation.finding_row.face";
/// Alpha of a key cap shown on a primary button, in the button's ink.
const KEY_CAP_ALPHA: f32 = 0.7;

/// The tone of a notice banner.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Tone {
    Ok,
    Info,
    Warn,
}

impl Tone {
    fn pill(self) -> PillTone {
        match self {
            Tone::Ok => PillTone::Ok,
            Tone::Info => PillTone::Info,
            Tone::Warn => PillTone::Warn,
        }
    }

    /// The glyph in front of a banner of this tone: a check on an ok
    /// banner, a warning sign on a warn banner (mockup rows 85, 88).
    fn glyph(self) -> Option<svg::Handle> {
        match self {
            Tone::Ok => Some(glyph(CHECK_GLYPH)),
            Tone::Warn => Some(glyph(WARN_GLYPH)),
            Tone::Info => None,
        }
    }
}

// Statics, not consts: `static_glyph` caches by the bytes' address.
static PLAY_GLYPH: &[u8] = include_bytes!("../../assets/icons/command_log/play.svg");
static CHECK_GLYPH: &[u8] = include_bytes!("../../assets/icons/command_log/check.svg");
static WARN_GLYPH: &[u8] = include_bytes!("../../assets/icons/command_log/warn.svg");
static TARGET_GLYPH: &[u8] = include_bytes!("../../assets/icons/validation/target.svg");

fn glyph(bytes: &'static [u8]) -> svg::Handle {
    crate::icons::static_glyph(bytes)
}

fn faded(c: Color, alpha: f32) -> Color {
    Color {
        a: c.a * alpha,
        ..c
    }
}

fn semibold() -> iced::Font {
    iced::Font {
        weight: iced::font::Weight::Semibold,
        ..crate::fonts::iced_font_for_family(crate::fonts::DEFAULT_UI_FONT)
    }
}

/// A full-width primary button: a play glyph, the label, and the key that
/// runs it when the keymap binds one. `on_press: None` draws it disabled,
/// with no glyph ("Running…" replaces the label).
pub(super) fn run_button<'a>(
    label: Localized,
    key: &str,
    on_press: Option<PanelMsg>,
    tokens: &ThemeTokens,
) -> Element<'a, PanelMsg> {
    let ink = resolve(tokens).primary_ink;
    let mut face = row![].spacing(SP.s).align_y(iced::Alignment::Center);
    if on_press.is_some() {
        face = face.push(crate::styles::tinted_glyph(
            glyph(PLAY_GLYPH),
            TS.label,
            ink,
        ));
    }
    face = face.push(text(label).size(TS.label).color(ink).boxed());
    if !key.is_empty() {
        face = face.push(
            text(signex_i18n::UserText::new(key.to_string()))
                .size(TS.caption)
                .font(crate::fonts::iced_font_for_family(
                    crate::fonts::CHROME_MONO_FONT,
                ))
                .color(faded(ink, KEY_CAP_ALPHA))
                .boxed(),
        );
    }
    // Centred both ways: a face centred only across sat on the top edge of
    // the fixed-height button (#3057).
    button(container(face).center(Length::Fill))
        .width(Length::Fill)
        .height(Length::Fixed(ChromeMetrics::DEFAULT.button))
        .padding(crate::kit::inset::horizontal(SP.m))
        .on_press_maybe(on_press)
        .style(crate::styles::primary_button(tokens))
        .boxed()
}

/// A notice: a soft fill and edge in `tone`, the body, and an action on
/// the right when there is one.
pub(super) fn banner<'a>(
    tone: Tone,
    body: Element<'a, PanelMsg>,
    action: Option<Element<'a, PanelMsg>>,
    tokens: &ThemeTokens,
) -> Element<'a, PanelMsg> {
    let (fill, ink) = crate::styles::pill_colors(tokens, tone.pill());
    let edge = faded(ink, BANNER_EDGE_ALPHA);
    let mut line = row![].spacing(SP.s).align_y(iced::Alignment::Center);
    if let Some(handle) = tone.glyph() {
        line = line.push(crate::styles::tinted_glyph(handle, TS.body, ink));
    }
    line = line.push(container(body).width(Length::Fill).boxed());
    if let Some(action) = action {
        line = line.push(action);
    }
    container(line)
        .padding([SP.s, SP.m])
        .width(Length::Fill)
        .style(crate::kit::surface::notice(fill, edge))
        .boxed()
}

/// The words of a banner, with an inline link after them when given. The
/// line wraps inside the dock.
pub(super) fn notice<'a>(
    words: Localized,
    link: Option<Element<'a, PanelMsg>>,
    tokens: &ThemeTokens,
) -> Element<'a, PanelMsg> {
    let mut line = row![
        text(words)
            .size(TS.caption)
            .color(theme_ext::text_primary(tokens))
    ]
    .spacing(SP.xs);
    if let Some(link) = link {
        line = line.push(link);
    }
    line.wrap().vertical_spacing(SP.xs).boxed()
}

/// An inline link: accent ink, underlined, sending `on_press`.
pub(super) fn link<'a>(
    label: impl Into<Label<'a>>,
    on_press: PanelMsg,
    color: Color,
) -> Element<'a, PanelMsg> {
    let spans = vec![
        span(label)
            .underline(true)
            .color(color)
            .font(iced::Font {
                weight: iced::font::Weight::Medium,
                ..crate::fonts::iced_font_for_family(crate::fonts::DEFAULT_UI_FONT)
            })
            .link(on_press),
    ];
    rich_text(spans)
        .on_link_click(|msg: PanelMsg| msg)
        .size(TS.caption)
        .boxed()
}

/// The accent ink of a link.
pub(super) fn link_ink(tokens: &ThemeTokens) -> Color {
    resolve(tokens).accent_text
}

/// The dashed edge of a hint card: 1 px `line-strong`, button corners.
pub(super) fn hint_outline(tokens: &ThemeTokens) -> crate::styles::DashedOutline {
    crate::styles::later_fold_outline(tokens)
}

/// The corner of a finding row's fill: the small radius, whatever the
/// menu style gave the border.
#[cfg(test)]
pub(super) fn row_border(base: Border) -> Border {
    Border {
        radius: Radii::GRAPHITE.small.into(),
        ..base
    }
}

/// A hint card for an idle line: sunken fill inside a dashed `line-strong`
/// edge (mockup `.hint`).
pub(super) fn hint_card<'a>(words: Localized, tokens: &ThemeTokens) -> Element<'a, PanelMsg> {
    let r = resolve(tokens);
    let (fill, ink) = (r.sunken, r.ink3);
    let outline = hint_outline(tokens);
    let card = container(text(words).size(TS.caption).color(ink))
        .padding(SP.m)
        .width(Length::Fill)
        .style(crate::kit::surface::soft(fill))
        .boxed();
    crate::styles::dashed_frame(card, outline)
}

/// A small status pill ("waived", "default", "always").
pub(super) fn status_pill<'a>(
    words: impl Into<Label<'a>>,
    tone: PillTone,
    tokens: &ThemeTokens,
) -> Element<'a, PanelMsg> {
    container(text(words).size(TS.caption).wrapping(Wrapping::None))
        .padding(crate::kit::inset::horizontal(SP.s))
        .style(crate::styles::pill(tokens, tone))
        .boxed()
}

/// The one-letter severity square at the start of a group or row. A row on
/// the selection fill passes `selected`, so the letter stays readable there.
pub(super) fn severity_badge<'a>(
    letter: impl Into<Label<'a>>,
    tone: PillTone,
    selected: bool,
    tokens: &ThemeTokens,
) -> Element<'a, PanelMsg> {
    let side = TS.caption * crate::styles::LINE_HEIGHT;
    let ink = crate::styles::pill_colors(tokens, tone).1;
    let ink = super::erc_panel::erc_severity_text(tokens, selected, ink);
    container(
        text(letter)
            .size(TS.caption)
            .color(ink)
            .wrapping(Wrapping::None),
    )
    .center(Length::Fixed(side))
    .style(crate::styles::pill(tokens, tone))
    .boxed()
}

/// A collapsible group heading: chevron, badge, title, count, and an
/// optional trailing link outside the toggle.
pub(super) struct GroupHeader<'a> {
    pub open: bool,
    pub badge: Option<Element<'a, PanelMsg>>,
    pub title: Label<'a>,
    /// Ink of the title (the Waived group is muted).
    pub title_ink: Color,
    /// Shown after the title in mono; `None` when the title carries it.
    pub count: Option<usize>,
    pub trailing: Option<Element<'a, PanelMsg>>,
    pub on_toggle: PanelMsg,
}

pub(super) fn group_header<'a>(
    header: GroupHeader<'a>,
    i18n: &signex_i18n::I18n,
    tokens: &ThemeTokens,
) -> Element<'a, PanelMsg> {
    let ink3 = resolve(tokens).ink3;
    let mut face = row![signex_widgets::chevron::chevron(header.open, TS.body, ink3)]
        .spacing(SP.s)
        .align_y(iced::Alignment::Center);
    if let Some(badge) = header.badge {
        face = face.push(badge);
    }
    face = face.push(
        text(header.title)
            .size(TS.body)
            .font(semibold())
            .color(header.title_ink)
            .wrapping(Wrapping::None)
            .ellipsis(Ellipsis::End)
            .boxed(),
    );
    if let Some(count) = header.count {
        face = face.push(
            text(signex_i18n::UserText::new(
                signex_widgets::chips::count_text(i18n, count as u32),
            ))
            .size(TS.caption)
            .font(crate::fonts::iced_font_for_family(
                crate::fonts::CHROME_MONO_FONT,
            ))
            .color(ink3)
            .boxed(),
        );
    }
    let toggle = button(face)
        .width(Length::Fill)
        .padding([SP.xs, SP.m])
        .on_press(header.on_toggle)
        .style(crate::styles::menu_item(tokens));
    let mut line = row![toggle].align_y(iced::Alignment::Center);
    if let Some(trailing) = header.trailing {
        line = line.push(
            container(trailing)
                .padding(crate::kit::inset::horizontal(SP.m))
                .boxed(),
        );
    }
    line.width(Length::Fill).boxed()
}

/// A two-line finding row: badge, the message (wrapped in full when the row
/// is open), the second line and any extra lines; then its actions, shown
/// only while the row is hovered or selected.
pub(super) struct FindingRow<'a> {
    pub badge: Element<'a, PanelMsg>,
    pub message: Label<'a>,
    pub place: Element<'a, PanelMsg>,
    pub extra: Vec<Element<'a, PanelMsg>>,
    pub actions: Vec<Element<'a, PanelMsg>>,
    pub selected: bool,
    pub hovered: bool,
    /// What a press on the row sends; `None` for a row that only lists.
    pub on_press: Option<PanelMsg>,
    pub on_enter: Option<PanelMsg>,
    pub on_exit: Option<PanelMsg>,
}

/// The finding row on its own: a one-row table in the finding spec.
#[cfg(test)]
pub(super) fn finding_row<'a>(item: FindingRow<'a>, tokens: &ThemeTokens) -> Element<'a, PanelMsg> {
    group_table(
        vec![GroupPart::Finding(Box::new(finding_table_row(
            item, tokens,
        )))],
        tokens,
    )
}

/// One piece of a group's list, in the order it is drawn.
pub(super) enum GroupPart<'a> {
    /// A finding row: inset from the dock edges, on the rounded face. Boxed:
    /// a table row is much larger than an element.
    Finding(Box<TableRow<'a, PanelMsg>>),
    /// A heading or a form: an element across the full width, no inset.
    Flat(Element<'a, PanelMsg>),
}

/// The finding rows: no header, no rules, content-height rows inset 4.4 px
/// (mockup `.vrow` margin 0 4.4px) with the list-row face and the
/// `[xs, m]` button padding inside it.
fn finding_spec() -> TableSpec {
    TableSpec::default()
        .show_header(false)
        .content_height()
        .rules(RowRules::None)
        .face(RowFace::MenuItem)
        .align_y(iced::Alignment::Start)
        .row_inset(iced::Padding {
            left: ROW_INSET,
            right: ROW_INSET,
            ..iced::Padding::ZERO
        })
        .row_padding(iced::Padding::from([SP.xs, SP.m]))
}

/// Full-width elements (a group heading, a waiver form): the same table
/// with no inset, no padding and a square, bare face.
fn flat_spec() -> TableSpec {
    TableSpec::default()
        .show_header(false)
        .content_height()
        .rules(RowRules::None)
        .face(RowFace::Plain { radius: 0.0 })
        .align_y(iced::Alignment::Start)
}

/// A group's list on the kit table: runs of finding rows share the
/// inset table, the elements between them the flat one.
pub(super) fn group_table<'a>(
    parts: Vec<GroupPart<'a>>,
    tokens: &ThemeTokens,
) -> Element<'a, PanelMsg> {
    let mut col: Column<Element<'a, PanelMsg>> = Column::new().width(Length::Fill);
    let mut findings: Vec<TableRow<'a, PanelMsg>> = Vec::new();
    let mut flats: Vec<TableRow<'a, PanelMsg>> = Vec::new();
    for part in parts {
        match part {
            GroupPart::Finding(row) => {
                col = push_table(col, &flat_spec(), std::mem::take(&mut flats), tokens);
                findings.push(*row);
            }
            GroupPart::Flat(element) => {
                col = push_table(col, &finding_spec(), std::mem::take(&mut findings), tokens);
                flats.push(TableRow::full(element));
            }
        }
    }
    col = push_table(col, &finding_spec(), findings, tokens);
    col = push_table(col, &flat_spec(), flats, tokens);
    col.boxed()
}

fn push_table<'a>(
    col: Column<Element<'a, PanelMsg>>,
    spec: &TableSpec,
    rows: Vec<TableRow<'a, PanelMsg>>,
    tokens: &ThemeTokens,
) -> Column<Element<'a, PanelMsg>> {
    if rows.is_empty() {
        return col;
    }
    let none = TableEmpty::Note(Space::new().boxed());
    col.push(table_with(tokens, spec, &[], rows, none))
}

pub(super) fn finding_table_row<'a>(
    item: FindingRow<'a>,
    tokens: &ThemeTokens,
) -> TableRow<'a, PanelMsg> {
    let open = item.selected || item.hovered;
    let (ink, _) = super::erc_panel::erc_row_text(tokens, item.selected);
    let mut message = text(item.message).size(TS.body).color(ink);
    if !open {
        message = message.wrapping(Wrapping::None).ellipsis(Ellipsis::End);
    }
    let mut lines: Column<Element<'a, PanelMsg>> = Column::new()
        .spacing(LINE_GAP)
        .width(Length::Fill)
        .push(message.width(Length::Fill).boxed())
        .push(item.place);
    for extra in item.extra {
        lines = lines.push(extra);
    }
    if open && !item.actions.is_empty() {
        let mut acts = row![].spacing(SP.xs);
        for action in item.actions {
            acts = acts.push(action);
        }
        lines = lines.push(
            container(acts.wrap().vertical_spacing(SP.xs).boxed())
                .padding(crate::kit::inset::vertical(SP.xs))
                .boxed(),
        );
    }
    let body = container(
        row![item.badge, lines]
            .spacing(SP.s)
            .align_y(iced::Alignment::Start),
    )
    .id(iced::advanced::widget::Id::new(ROW_FACE_ID))
    .width(Length::Fill);
    let mut row = TableRow::full(body.boxed()).selected(item.selected);
    if let Some(press) = item.on_press {
        row = row.on_press(press);
    }
    if let Some(enter) = item.on_enter {
        row = row.on_enter(enter);
    }
    if let Some(exit) = item.on_exit {
        row = row.on_exit(exit);
    }
    row
}

/// The row action that selects and frames a finding: "Show" behind a
/// target glyph (mockup rows 85, 88).
pub(super) fn show_action<'a>(
    label: impl Into<Label<'a>>,
    on_press: PanelMsg,
    tokens: &ThemeTokens,
) -> Element<'a, PanelMsg> {
    crate::styles::dialog_icon_button(
        glyph(TARGET_GLYPH),
        label,
        crate::styles::DialogButtonKind::Secondary,
        Some(on_press),
        tokens,
    )
}

/// A `.btn.sm`: 22 px tall, as wide as its label, caption text. Bordered,
/// or ghost (no edge at rest) when `is_ghost`.
pub(super) fn small_action<'a>(
    label: impl Into<Label<'a>>,
    on_press: PanelMsg,
    is_ghost: bool,
    tokens: &ThemeTokens,
) -> Element<'a, PanelMsg> {
    let size = crate::kit::button::size(true);
    let face =
        container(text(label).size(TS.caption).wrapping(Wrapping::None)).center_y(Length::Fill);
    let small = button(face)
        .height(size.height)
        .padding(size.padding)
        .on_press(on_press);
    if is_ghost {
        small.style(crate::kit::ghost(tokens)).boxed()
    } else {
        small.style(crate::kit::small(tokens)).boxed()
    }
}

/// A small secondary row action ("Show", "Waive net").
pub(super) fn row_action<'a>(
    label: impl Into<Label<'a>>,
    on_press: PanelMsg,
    tokens: &ThemeTokens,
) -> Element<'a, PanelMsg> {
    crate::styles::dialog_button(
        label,
        crate::styles::DialogButtonKind::Secondary,
        Some(on_press),
        tokens,
    )
}

#[cfg(test)]
#[path = "validation_kit_tests.rs"]
mod tests;
