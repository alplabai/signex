//! The panel scaffold every dock panel renders through, as the mockup
//! `.dock` draws it, top to bottom: the title bar (title, actions), an
//! optional tab strip, an optional search field, the body in a pane scroller
//! with the panel inset, and an optional footer.
//!
//! The widget is stateless: the surface passes the selected tab, the search
//! value and the content, and gets its own messages back.

use iced::font::Weight;
use iced::widget::{Column, Row, Space, container};
use iced::{Alignment, Background, Element, Font, Length, Padding, Theme, Widget as _};
use signex_types::theme::ThemeTokens;
use signex_widgets::{Label, button, text};

use super::divider;
use super::inset;
use super::metrics::{
    PANEL_SIDE_INSET, PANEL_TAB_PAD_X, PANEL_TABS_HEIGHT, PANEL_TITLE_GAP, PANEL_TITLE_HEIGHT,
    PANEL_TITLE_TEXT, PANEL_TOOLS_PAD_BOTTOM,
};
use super::pane_scroll::pane_scroll;
use super::search_field::search_field;
use crate::styles::radii::Radii;
use crate::styles::tokens::{Overlay, overlay, resolve};
use crate::styles::{Spacing, TypeScale, ti};

const SP: Spacing = Spacing::DEFAULT;
const TS: TypeScale = TypeScale::DEFAULT;

/// One tab of the strip.
pub struct PanelTab<'a, M> {
    pub label: Label<'a>,
    pub selected: bool,
    /// What a press sends.
    pub on_press: M,
}

/// The search field of a panel.
pub struct PanelSearch<'a, M> {
    pub placeholder: Label<'a>,
    pub value: &'a str,
    pub on_input: Box<dyn Fn(String) -> M + 'a>,
}

/// What a panel shows.
pub struct Panel<'a, M> {
    pub title: Label<'a>,
    /// Controls at the right end of the title bar (a menu, a close button).
    pub actions: Vec<Element<'a, M>>,
    /// The tab strip, drawn when it has tabs.
    pub tabs: Vec<PanelTab<'a, M>>,
    pub search: Option<PanelSearch<'a, M>>,
    pub body: Element<'a, M>,
    pub footer: Option<Element<'a, M>>,
}

/// The title bar: the chrome fill, the title, a spacer, the actions.
fn title_bar<'a, M: 'a>(
    tokens: &ThemeTokens,
    title: Label<'a>,
    actions: Vec<Element<'a, M>>,
) -> Element<'a, M> {
    let chrome = ti(tokens.toolbar_bg);
    let mut row = Row::<Element<'a, M>>::new()
        .spacing(PANEL_TITLE_GAP)
        .align_y(Alignment::Center)
        .height(Length::Fixed(PANEL_TITLE_HEIGHT))
        .padding(Padding {
            left: SP.m,
            right: SP.s,
            ..Padding::ZERO
        })
        .push(
            text(title)
                .size(PANEL_TITLE_TEXT)
                .color(ti(tokens.text))
                .font(Font {
                    weight: Weight::Medium,
                    ..signex_widgets::ui_font::regular()
                })
                .boxed(),
        )
        .push(Space::new().width(Length::Fill).boxed());
    for action in actions {
        row = row.push(action);
    }
    container(row)
        .width(Length::Fill)
        .style(move |_: &Theme| container::Style {
            background: Some(Background::Color(chrome)),
            ..container::Style::default()
        })
        .boxed()
}

/// The tab strip: ghost-looking tabs, the selected one on the `selected` fill.
fn tab_strip<'a, M: Clone + 'a>(
    tokens: &ThemeTokens,
    tabs: Vec<PanelTab<'a, M>>,
) -> Element<'a, M> {
    let r = resolve(tokens);
    let (ink, hover) = (ti(tokens.text), overlay(tokens, Overlay::Hover));
    let mut row = Row::<Element<'a, M>>::new()
        .height(Length::Fixed(PANEL_TABS_HEIGHT))
        .width(Length::Fill);
    for tab in tabs {
        let selected = tab.selected;
        row = row.push(
            button(text(tab.label).size(TS.body))
                .height(Length::Fill)
                .padding([0.0, PANEL_TAB_PAD_X])
                .on_press(tab.on_press)
                .style(move |_: &Theme, status: button::Status| button::Style {
                    background: if selected {
                        Some(Background::Color(r.selected))
                    } else if status == button::Status::Hovered {
                        Some(Background::Color(hover))
                    } else {
                        None
                    },
                    text_color: if selected { r.selected_ink } else { ink },
                    border: iced::Border {
                        radius: Radii::GRAPHITE.small.into(),
                        ..iced::Border::default()
                    },
                    ..button::Style::default()
                })
                .boxed(),
        );
    }
    row.boxed()
}

/// The panel: title bar, hairline, tabs, search, body, footer.
pub fn panel<'a, M: Clone + 'a>(tokens: &ThemeTokens, spec: Panel<'a, M>) -> Element<'a, M> {
    let mut column = Column::<Element<'a, M>>::new()
        .width(Length::Fill)
        .height(Length::Fill)
        .push(title_bar(tokens, spec.title, spec.actions))
        .push(divider::horizontal(tokens));
    if !spec.tabs.is_empty() {
        column = column
            .push(tab_strip(tokens, spec.tabs))
            .push(divider::horizontal(tokens));
    }
    if let Some(search) = spec.search {
        column = column.push(
            container(search_field(
                tokens,
                search.placeholder,
                search.value,
                search.on_input,
                None,
            ))
            .width(Length::Fill)
            .padding(Padding {
                top: inset::panel().top,
                bottom: PANEL_TOOLS_PAD_BOTTOM,
                left: PANEL_SIDE_INSET,
                right: PANEL_SIDE_INSET,
            })
            .boxed(),
        );
    }
    column = column.push(
        pane_scroll(
            tokens,
            container(spec.body)
                .width(Length::Fill)
                .padding(inset::panel_scrolled())
                .boxed(),
        )
        .boxed(),
    );
    if let Some(footer) = spec.footer {
        column = column.push(divider::horizontal(tokens)).push(footer);
    }
    column.boxed()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::layout_probe::{find, lay_out_inputs, lay_out_texts, messages_on_click};
    use signex_i18n::UserText;
    use signex_types::theme::{ThemeId, theme_tokens};

    const THEMES: [ThemeId; 2] = [ThemeId::GraphiteLight, ThemeId::GraphiteDark];
    const WINDOW: iced::Size = iced::Size::new(300.0, 400.0);

    fn u(s: &'static str) -> Label<'static> {
        UserText::new(s).into()
    }

    fn spec<'a>(full: bool) -> Panel<'a, u8> {
        Panel {
            title: u("Properties"),
            actions: Vec::new(),
            tabs: if full {
                vec![
                    PanelTab {
                        label: u("General"),
                        selected: true,
                        on_press: 1,
                    },
                    PanelTab {
                        label: u("Advanced"),
                        selected: false,
                        on_press: 2,
                    },
                ]
            } else {
                Vec::new()
            },
            search: full.then(|| PanelSearch {
                placeholder: u("Search"),
                value: "",
                on_input: Box::new(|_| 0),
            }),
            body: text(u("body")).boxed(),
            footer: full.then(|| text(u("footer")).boxed()),
        }
    }

    /// Title, then tabs, then search, then body, then footer, top to bottom.
    #[test]
    fn the_parts_stack_in_order() {
        for id in THEMES {
            let t = theme_tokens(id);
            let laid = lay_out_texts(panel(&t, spec(true)), WINDOW);
            let inputs = lay_out_inputs(panel(&t, spec(true)), WINDOW);
            let y = |s: &str| find(&laid, s).bounds.y;
            let search = inputs[0].bounds.y;
            assert!(y("Properties") < y("General"), "{id:?}");
            assert!(y("General") < search, "{id:?}");
            assert!(search < y("body"), "{id:?}");
            assert!(y("body") < y("footer"), "{id:?}");
        }
    }

    /// Without tabs, search and footer only the title and the body remain.
    #[test]
    fn the_optional_parts_are_left_out() {
        for id in THEMES {
            let t = theme_tokens(id);
            let laid = lay_out_texts(panel(&t, spec(false)), WINDOW);
            assert!(
                laid.iter()
                    .all(|l| l.text != "General" && l.text != "footer"),
                "{id:?}"
            );
            assert!(
                lay_out_inputs(panel(&t, spec(false)), WINDOW).is_empty(),
                "{id:?}"
            );
            assert!(
                find(&laid, "body").bounds.y > find(&laid, "Properties").bounds.y,
                "{id:?}"
            );
        }
    }

    /// The body starts one panel inset in from the left, and a tab press
    /// sends its message.
    #[test]
    fn the_body_is_inset_and_tabs_send_their_message() {
        for id in THEMES {
            let t = theme_tokens(id);
            let laid = lay_out_texts(panel(&t, spec(true)), WINDOW);
            assert!(
                (find(&laid, "body").bounds.x - PANEL_SIDE_INSET).abs() < 0.5,
                "{id:?}"
            );
            assert_eq!(
                messages_on_click(panel(&t, spec(true)), WINDOW, "Advanced"),
                [2u8],
                "{id:?}"
            );
        }
    }
}
