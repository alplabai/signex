//! A collapsible section, as mockup v16 draws `.sec` and `.secbody`: a 1px
//! `line-soft` hairline above the header, 4px above the hairline, a 26px row
//! of chevron and upper-case title, the header's own controls at the right
//! end (a count pill, an action), then the body under it.
//!
//! The widget holds no state. Whether a section is collapsed lives in the
//! model, keyed by the section's id; the caller passes it in as
//! [`Section::collapsed`] and the header press sends `on_toggle(id)`.
//! [`section_header`] and [`section_header_in`] are the header part, which
//! the Properties panels also build on their own.

use iced::font::Weight;
use iced::widget::text::Wrapping;
use iced::widget::{Column, Row, Space, container};
use iced::{Alignment, Background, Color, Element, Font, Length, Padding, Theme, Widget};
use signex_i18n::I18n;
use signex_types::theme::ThemeTokens;
use signex_widgets::chips::count_text;
use signex_widgets::{Label, button, raw, text};

use super::metrics;
use crate::panels::PanelMsg;
use crate::styles::tokens::resolve;
use crate::styles::{HAIRLINE, PillTone, Spacing, TypeScale, pill};

const SP: Spacing = Spacing::DEFAULT;
const TS: TypeScale = TypeScale::DEFAULT;

/// Space above the hairline (`.sec` `margin-top`).
pub(crate) const SECTION_MARGIN_TOP: f32 = metrics::SECTION_MARGIN_TOP;
/// Height of the header row under the hairline (`.sec` `height`).
pub(crate) const SECTION_ROW_HEIGHT: f32 = metrics::SECTION_ROW_HEIGHT;
/// Space under an open section's rows (`.secbody` `padding-bottom`).
pub(crate) const SECTION_BODY_PAD_BOTTOM: f32 = metrics::SECTION_BODY_PAD_BOTTOM;
/// Side inset of the header row, left of the chevron and right of the
/// trailing controls: the property page's inset (#3473), so the chevron
/// lines up with the page heading and the row labels, and the controls end
/// where the fields do. The pane scroller keeps it (K0), so the row itself
/// is flush.
pub const SECTION_SIDE: f32 = crate::panels::PROPERTY_PAGE_INSET;

/// What a section header shows.
pub(crate) struct SectionHeader<'a> {
    /// The title as translated; the header puts it in capitals.
    pub title: Label<'a>,
    pub open: bool,
    /// The entry a press sends in `PanelMsg::ToggleSection`.
    pub toggle: String,
    /// Controls at the right end (a summary, a count pill, an action).
    pub trailing: Vec<Element<'a, PanelMsg>>,
}

/// The three theme colours of a section header.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SectionColors {
    /// The upper-case title (`--ink3`).
    pub title: Color,
    /// The chevron (`--ink4`).
    pub chevron: Color,
    /// The hairline above the header (`--line-soft`).
    pub rule: Color,
}

impl SectionColors {
    pub fn from_tokens(tokens: &ThemeTokens) -> Self {
        let r = resolve(tokens);
        Self {
            title: r.ink3,
            chevron: r.ink4,
            rule: r.line_soft,
        }
    }
}

/// The header of a collapsible section: hairline, chevron, title, trailing
/// controls.
pub(crate) fn section_header<'a>(
    tokens: &ThemeTokens,
    i18n: &I18n,
    spec: SectionHeader<'a>,
) -> Element<'a, PanelMsg> {
    section_header_in(SectionColors::from_tokens(tokens), i18n, spec)
}

/// [`section_header`] for a caller that holds the colours, not the tokens.
pub(crate) fn section_header_in<'a>(
    colors: SectionColors,
    i18n: &I18n,
    spec: SectionHeader<'a>,
) -> Element<'a, PanelMsg> {
    header(
        colors,
        i18n,
        spec.title,
        spec.open,
        PanelMsg::ToggleSection(spec.toggle),
        spec.trailing,
    )
}

/// The header for any message type: the press sends `on_toggle`.
fn header<'a, M: Clone + 'a>(
    colors: SectionColors,
    i18n: &I18n,
    title: Label<'a>,
    open: bool,
    on_toggle: M,
    trailing: Vec<Element<'a, M>>,
) -> Element<'a, M> {
    // raw: the title as given, upper-cased for the locale; the one place.
    let title = raw(i18n.upper_for_display(title.as_str()));
    let label = Row::<Element<'a, M>>::new()
        .spacing(SP.s)
        .align_y(Alignment::Center)
        .push(signex_widgets::chevron::chevron(open, TS.section, colors.chevron).boxed())
        .push(
            text(title)
                .size(TS.section)
                .color(colors.title)
                .font(Font {
                    weight: Weight::Medium,
                    ..signex_widgets::ui_font::regular()
                })
                .wrapping(Wrapping::None)
                .boxed(),
        );
    // A button does not centre its content; the row is 26px, the label is not.
    let toggle = button(container(label).center_y(Length::Fill))
        .padding(0)
        .width(Length::Fill)
        .height(Length::Fill)
        .on_press(on_toggle)
        .style(|_: &Theme, _| iced::widget::button::Style::default());
    let mut line = Row::<Element<'a, M>>::new()
        .spacing(SP.s)
        .align_y(Alignment::Center)
        .height(Length::Fixed(SECTION_ROW_HEIGHT))
        .push(toggle.boxed());
    for control in trailing {
        line = line.push(control);
    }
    let rule = colors.rule;
    let hairline = container(Space::new())
        .width(Length::Fill)
        .height(Length::Fixed(HAIRLINE))
        .style(move |_: &Theme| container::Style {
            background: Some(Background::Color(rule)),
            ..container::Style::default()
        });
    Column::<Element<'a, M>>::new()
        .width(Length::Fill)
        .padding(Padding {
            top: SECTION_MARGIN_TOP,
            ..Padding::ZERO
        })
        // On a whole pixel row, whatever fraction the layout above leaves.
        .push(crate::styles::pixel_snap(hairline.boxed()))
        .push(line.boxed())
        .boxed()
}

/// What a section shows. The surface describes it; the kit draws it.
pub struct Section<'a, M> {
    /// The section's id: the key of its collapsed state in the model.
    pub id: &'a str,
    /// The title as translated.
    pub title: Label<'a>,
    /// Whether the model has the section collapsed.
    pub collapsed: bool,
    /// A count pill after the title.
    pub count: Option<u32>,
    /// Controls at the right end of the header.
    pub trailing: Vec<Element<'a, M>>,
    /// The rows, drawn only while the section is open.
    pub body: Element<'a, M>,
}

/// A section: its header, and under it the body while it is open. A press on
/// the header sends `on_toggle` with the section's id.
pub fn section<'a, M: Clone + 'a>(
    tokens: &ThemeTokens,
    i18n: &I18n,
    on_toggle: impl Fn(&str) -> M,
    spec: Section<'a, M>,
) -> Element<'a, M> {
    let body = Padding {
        left: SP.m,
        right: SP.m,
        bottom: SECTION_BODY_PAD_BOTTOM,
        ..Padding::ZERO
    };
    let toggle = on_toggle(spec.id);
    section_in(tokens, i18n, toggle, spec, body)
}

/// [`section`] with the message of a header press given and the padding of
/// the open body set by the caller: a panel body inside `kit::pane_scroll`
/// passes none, as the pane keeps the side inset. `spec.id` is not read, so
/// a surface whose id does not live as long as the section passes `""`.
pub fn section_in<'a, M: Clone + 'a>(
    tokens: &ThemeTokens,
    i18n: &I18n,
    toggle: M,
    spec: Section<'a, M>,
    body_padding: Padding,
) -> Element<'a, M> {
    let mut trailing = spec.trailing;
    if let Some(count) = spec.count {
        trailing.insert(0, count_pill(tokens, i18n, count));
    }
    let head = header(
        SectionColors::from_tokens(tokens),
        i18n,
        spec.title,
        !spec.collapsed,
        toggle,
        trailing,
    );
    let mut column = Column::<Element<'a, M>>::new()
        .width(Length::Fill)
        .push(head);
    if !spec.collapsed {
        column = column.push(
            container(spec.body)
                .width(Length::Fill)
                .padding(body_padding)
                .boxed(),
        );
    }
    column.boxed()
}

/// The neutral count pill of a section header.
pub fn count_pill<'a, M: 'a>(tokens: &ThemeTokens, i18n: &I18n, count: u32) -> Element<'a, M> {
    let ink = crate::styles::pill_colors(tokens, PillTone::Neutral).1;
    container(
        text(signex_i18n::UserText::new(count_text(i18n, count)))
            .size(TS.caption)
            .color(ink)
            .wrapping(Wrapping::None),
    )
    .padding([0.0, SP.s])
    .style(pill(tokens, PillTone::Neutral))
    .boxed()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::layout_probe::{find, lay_out_texts, messages_on_click};
    use signex_i18n::UserText;
    use signex_types::theme::{ThemeId, theme_tokens};

    const THEMES: [ThemeId; 2] = [ThemeId::GraphiteLight, ThemeId::GraphiteDark];

    #[derive(Debug, Clone, PartialEq)]
    enum Msg {
        Toggled(String),
    }

    fn view<'a>(tokens: &ThemeTokens, i18n: &I18n, collapsed: bool) -> Element<'a, Msg> {
        section(
            tokens,
            i18n,
            |id| Msg::Toggled(id.to_owned()),
            Section {
                id: "dimensions",
                title: UserText::new("Dimensions").into(),
                collapsed,
                count: Some(3),
                trailing: Vec::new(),
                body: text(UserText::new("body row")).boxed(),
            },
        )
    }

    /// The header is upper-case, the count pill follows it, and the body is
    /// drawn under the header while the section is open.
    #[test]
    fn an_open_section_shows_header_count_and_body_in_order() {
        let i18n = I18n::en_us();
        for id in THEMES {
            let t = theme_tokens(id);
            let laid = lay_out_texts(view(&t, &i18n, false), iced::Size::new(300.0, 200.0));
            let (head, body) = (find(&laid, "DIMENSIONS"), find(&laid, "body row"));
            assert!(body.bounds.y > head.bounds.y, "{id:?}");
            assert!(
                laid.iter().any(|l| l.text.contains('3')),
                "{id:?}: no count"
            );
        }
    }

    /// A collapsed section draws the header and no body.
    #[test]
    fn a_collapsed_section_hides_its_body() {
        let i18n = I18n::en_us();
        for id in THEMES {
            let t = theme_tokens(id);
            let laid = lay_out_texts(view(&t, &i18n, true), iced::Size::new(300.0, 200.0));
            assert!(laid.iter().any(|l| l.text == "DIMENSIONS"), "{id:?}");
            assert!(laid.iter().all(|l| l.text != "body row"), "{id:?}");
        }
    }

    /// A press on the header sends the toggle message with the section id.
    #[test]
    fn a_press_on_the_header_toggles_by_id() {
        let i18n = I18n::en_us();
        for id in THEMES {
            let t = theme_tokens(id);
            let size = iced::Size::new(300.0, 200.0);
            let sent = messages_on_click(view(&t, &i18n, false), size, "DIMENSIONS");
            assert_eq!(sent, [Msg::Toggled("dimensions".into())], "{id:?}");
        }
    }
}
