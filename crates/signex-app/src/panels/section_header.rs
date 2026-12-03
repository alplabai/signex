//! The one Properties section header, as mockup v16 draws `.sec`: a 1px
//! `line-soft` hairline above the header, 4px above the hairline, a 26px row
//! of chevron and upper-case title, and the header's own controls at the
//! right end. Every Properties panel builds its section headers here.

use iced::font::Weight;
use iced::widget::text::Wrapping;
use iced::widget::{Column, Row, Space, container};
use iced::{Alignment, Background, Color, Element, Font, Length, Padding, Theme, Widget};
use signex_i18n::I18n;
use signex_types::theme::ThemeTokens;
use signex_widgets::{Label, button, raw, text};

use super::PanelMsg;
use crate::styles::tokens::resolve;
use crate::styles::{HAIRLINE, Spacing, TypeScale};

const SP: Spacing = Spacing::DEFAULT;
const TS: TypeScale = TypeScale::DEFAULT;

/// Space above the hairline (`.sec` `margin-top`).
pub(crate) const SECTION_MARGIN_TOP: f32 = 4.0;
/// Height of the header row under the hairline (`.sec` `height`).
pub(crate) const SECTION_ROW_HEIGHT: f32 = 26.0;
/// Space under an open section's rows (`.secbody` `padding-bottom`).
pub(crate) const SECTION_BODY_PAD_BOTTOM: f32 = 4.0;
/// Side inset of the header row, left of the chevron and right of the
/// trailing controls: the property page's inset (#3473), so the chevron
/// lines up with the page heading and the row labels, and the controls end
/// where the fields do.
pub(crate) const SECTION_SIDE: f32 = super::PROPERTY_PAGE_INSET;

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
    // raw: the title as given, upper-cased for the locale; the one place.
    let title = raw(i18n.upper_for_display(spec.title.as_str()));
    let label = Row::<Element<'a, PanelMsg>>::new()
        .spacing(SP.s)
        .align_y(Alignment::Center)
        .push(signex_widgets::chevron::chevron(spec.open, TS.section, colors.chevron).boxed())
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
        .on_press(PanelMsg::ToggleSection(spec.toggle))
        .style(|_: &Theme, _| iced::widget::button::Style::default());
    let mut line = Row::<Element<'a, PanelMsg>>::new()
        .spacing(SP.s)
        .align_y(Alignment::Center)
        .height(Length::Fixed(SECTION_ROW_HEIGHT))
        .padding(Padding {
            left: SECTION_SIDE,
            right: SECTION_SIDE,
            ..Padding::ZERO
        })
        .push(toggle.boxed());
    for control in spec.trailing {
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
    Column::<Element<'a, PanelMsg>>::new()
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
