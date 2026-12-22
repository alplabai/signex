//! The panel scaffold every panel renders through, docked, floating or in
//! its own window: the title bar (title, the document it follows, actions,
//! window controls), the tab strip (at the top or, as the dock draws it, at
//! the bottom), an optional search field, the body in a pane scroller with
//! the panel inset, and an optional footer.
//!
//! The widget is stateless: the surface passes the selected tab, the search
//! value and the content, and gets its own messages back. The dock host
//! builds its draggable tab pills itself and hands the strip in
//! ([`PanelTabs::Strip`]); the kit frames it.

use iced::font::Weight;
use iced::widget::text::{Ellipsis, Wrapping};
use iced::widget::{Column, Row, Space, container, mouse_area, svg};
use iced::{
    Alignment, Background, Border, Color, Element, Font, Length, Padding, Theme, Widget as _,
    border,
};
use signex_types::theme::ThemeTokens;
use signex_widgets::{Label, button, text};

use super::inset;
use super::metrics::{
    ICON_BUTTON_GAP, ICON_BUTTON_GLYPH, PANEL_CLOSE_WIDTH, PANEL_SIDE_INSET, PANEL_TAB_PAD_X,
    PANEL_TABS_HEIGHT, PANEL_TITLE_HEIGHT, PANEL_TITLE_PAD_LEFT, PANEL_TITLE_TEXT,
    PANEL_TOOLS_PAD_BOTTOM,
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

/// The tab strip of a panel.
pub enum PanelTabs<'a, M> {
    /// No strip.
    None,
    /// Ghost-looking tabs, the selected one on the `selected` fill.
    Chips(Vec<PanelTab<'a, M>>),
    /// A strip the host built (the dock's draggable pills); the kit gives it
    /// the strip's height, fill and hairline.
    Strip(Element<'a, M>),
}

/// The edge of the panel the tab strip sits on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TabsEdge {
    /// Under the title bar.
    Top,
    /// Under the body, as the dock draws it.
    Bottom,
}

/// The search field of a panel.
pub struct PanelSearch<'a, M> {
    pub placeholder: Label<'a>,
    pub value: &'a str,
    pub on_input: Box<dyn Fn(String) -> M + 'a>,
}

/// What fills the panel between its bars.
pub enum PanelBody<'a, M> {
    /// Content the kit puts in the pane scroller: the side inset at the left,
    /// the inset and the bar's room at the right. `scroll_id` names the
    /// scroller for a task that scrolls it.
    Scrolled {
        content: Element<'a, M>,
        scroll_id: Option<&'static str>,
    },
    /// A body that keeps its own header and scrolls its own rows (a list
    /// panel); the kit gives it the whole space and clips it.
    Own(Element<'a, M>),
}

impl<'a, M: 'a> PanelBody<'a, M> {
    /// The same body with its messages mapped.
    pub fn map<N: 'a + 'static>(self, f: impl Fn(M) -> N + 'a) -> PanelBody<'a, N> {
        match self {
            Self::Scrolled { content, scroll_id } => PanelBody::Scrolled {
                content: content.map(f).boxed(),
                scroll_id,
            },
            Self::Own(body) => PanelBody::Own(body.map(f).boxed()),
        }
    }
}

/// What a panel shows.
pub struct Panel<'a, M> {
    /// The name in the title bar. Without one the bar is left out and the
    /// actions, if any, sit in a slim row at the right (a window the OS
    /// decorates).
    pub title: Option<Label<'a>>,
    /// The document the panel follows, after the title, in the faint ink.
    pub subtitle: Option<Label<'a>>,
    /// Controls at the right end of the title bar (a menu, a close button),
    /// inside its right padding.
    pub actions: Vec<Element<'a, M>>,
    /// Window controls after the actions, flush to the right edge.
    pub end_controls: Vec<Element<'a, M>>,
    /// Sent when the title bar is pressed and released (a drag handle); the
    /// controls take their own presses.
    pub on_title_press: Option<M>,
    pub on_title_release: Option<M>,
    pub tabs: PanelTabs<'a, M>,
    pub tabs_edge: TabsEdge,
    pub search: Option<PanelSearch<'a, M>>,
    pub body: PanelBody<'a, M>,
    pub footer: Option<Element<'a, M>>,
    /// The panel's own header content, drawn in the title bar's place: the
    /// bar's band and controls (`actions`, `end_controls`, the drag), with
    /// this where the title would be. Takes the title's place when set.
    pub header: Option<Element<'a, M>>,
    /// Sent when the pointer enters and leaves the body, the whole area
    /// between the bars, scrolled or not.
    pub on_body_hover: Option<(M, M)>,
}

impl<'a, M> Panel<'a, M> {
    /// A panel with a title bar over `body`.
    pub fn new(title: Label<'a>, body: PanelBody<'a, M>) -> Self {
        Self::with_title(Some(title), body)
    }

    /// A panel with no title bar: only its actions, in a slim row.
    pub fn untitled(actions: Vec<Element<'a, M>>, body: PanelBody<'a, M>) -> Self {
        Self::with_title(None, body).actions(actions)
    }

    fn with_title(title: Option<Label<'a>>, body: PanelBody<'a, M>) -> Self {
        Self {
            title,
            subtitle: None,
            actions: Vec::new(),
            end_controls: Vec::new(),
            on_title_press: None,
            on_title_release: None,
            tabs: PanelTabs::None,
            tabs_edge: TabsEdge::Top,
            search: None,
            body,
            footer: None,
            header: None,
            on_body_hover: None,
        }
    }

    /// Send `enter` when the pointer enters the body and `exit` when it
    /// leaves it.
    pub fn on_body_hover(mut self, enter: M, exit: M) -> Self {
        self.on_body_hover = Some((enter, exit));
        self
    }

    pub fn subtitle(mut self, subtitle: Label<'a>) -> Self {
        self.subtitle = Some(subtitle);
        self
    }

    pub fn actions(mut self, actions: Vec<Element<'a, M>>) -> Self {
        self.actions = actions;
        self
    }

    pub fn end_controls(mut self, controls: Vec<Element<'a, M>>) -> Self {
        self.end_controls = controls;
        self
    }

    pub fn on_title_drag(mut self, press: M, release: Option<M>) -> Self {
        self.on_title_press = Some(press);
        self.on_title_release = release;
        self
    }

    pub fn tabs(mut self, tabs: PanelTabs<'a, M>, edge: TabsEdge) -> Self {
        self.tabs = tabs;
        self.tabs_edge = edge;
        self
    }

    pub fn search(mut self, search: PanelSearch<'a, M>) -> Self {
        self.search = Some(search);
        self
    }

    /// Draw `content` as the panel's own header, in a bar with the title
    /// bar's band and height and the controls given with [`Self::actions`]
    /// and [`Self::end_controls`]; the title, if any, is not drawn.
    pub fn header(mut self, content: Element<'a, M>) -> Self {
        self.header = Some(content);
        self
    }

    pub fn footer(mut self, footer: Element<'a, M>) -> Self {
        self.footer = Some(footer);
        self
    }
}

/// A fill with a 1 px hairline on one edge only.
fn band(
    fill: Color,
    ink: Color,
    line: Color,
    edge: TabsEdge,
) -> impl Fn(&Theme) -> container::Style + 'static {
    let side = border::Side::default().color(line).width(1.0);
    move |_: &Theme| container::Style {
        background: Some(Background::Color(fill)),
        text_color: Some(ink),
        border: match edge {
            TabsEdge::Top => Border {
                top: side,
                ..Border::default()
            },
            TabsEdge::Bottom => Border {
                bottom: side,
                ..Border::default()
            },
        },
        ..container::Style::default()
    }
}

/// What a title bar shows: the title, the document under it, the actions
/// and the window controls.
struct TitleBar<'a, M> {
    title: Label<'a>,
    subtitle: Option<Label<'a>>,
    actions: Vec<Element<'a, M>>,
    end_controls: Vec<Element<'a, M>>,
}

/// The title bar: the chrome fill with a hairline under it, the title, the
/// document, the actions, the window controls.
fn title_bar<'a, M: Clone + 'a>(
    tokens: &ThemeTokens,
    spec: TitleBar<'a, M>,
    drag: (Option<M>, Option<M>),
) -> Element<'a, M> {
    let TitleBar {
        title,
        subtitle,
        actions,
        end_controls,
    } = spec;
    let (fill, ink, line) = (ti(tokens.toolbar_bg), ti(tokens.text), ti(tokens.border));
    let mut row = Row::<Element<'a, M>>::new()
        .align_y(Alignment::Center)
        .width(Length::Fill)
        .height(Length::Fill)
        .push(
            container(
                text(title)
                    .size(PANEL_TITLE_TEXT)
                    .color(ink)
                    .font(Font {
                        weight: Weight::Medium,
                        ..signex_widgets::ui_font::regular()
                    })
                    .wrapping(Wrapping::None)
                    .boxed(),
            )
            .padding(Padding {
                left: PANEL_TITLE_PAD_LEFT,
                ..Padding::ZERO
            })
            .boxed(),
        );
    row = match subtitle {
        Some(subtitle) => row.push(
            container(
                text(subtitle)
                    .size(TS.caption)
                    .color(resolve(tokens).ink4)
                    .wrapping(Wrapping::None)
                    .ellipsis(Ellipsis::End)
                    .width(Length::Fill)
                    .boxed(),
            )
            .padding(Padding {
                left: SP.m,
                ..Padding::ZERO
            })
            .width(Length::Fill)
            .boxed(),
        ),
        None => row.push(Space::new().width(Length::Fill).boxed()),
    };
    finish_bar(row, (actions, end_controls), (fill, ink, line), drag)
}

/// The end of a title bar's row: the actions, the window controls (or a
/// small space), the band around it and the drag handle.
fn finish_bar<'a, M: Clone + 'a>(
    mut row: Row<Element<'a, M>>,
    (actions, end_controls): (Vec<Element<'a, M>>, Vec<Element<'a, M>>),
    (fill, ink, line): (Color, Color, Color),
    drag: (Option<M>, Option<M>),
) -> Element<'a, M> {
    for action in actions {
        row = row.push(action);
    }
    let flush = !end_controls.is_empty();
    for control in end_controls {
        row = row.push(control);
    }
    if !flush {
        row = row.push(Space::new().width(SP.s).boxed());
    }
    let bar = container(row)
        .width(Length::Fill)
        .center_y(Length::Fixed(PANEL_TITLE_HEIGHT))
        .style(band(fill, ink, line, TabsEdge::Bottom))
        .boxed();
    drag_area(bar, drag)
}

/// The bar of a panel that draws its own header: the same band, height and
/// controls as a title bar, with the panel's `content` where the name
/// would be, filling the row. The controls follow it at the kit's icon
/// gap, so the content's last icon button and the first control read as
/// one set.
fn header_bar<'a, M: Clone + 'a>(
    tokens: &ThemeTokens,
    content: Element<'a, M>,
    controls: (Vec<Element<'a, M>>, Vec<Element<'a, M>>),
    drag: (Option<M>, Option<M>),
) -> Element<'a, M> {
    let (fill, ink, line) = (ti(tokens.toolbar_bg), ti(tokens.text), ti(tokens.border));
    let row = Row::<Element<'a, M>>::new()
        .align_y(Alignment::Center)
        .spacing(ICON_BUTTON_GAP)
        .width(Length::Fill)
        .height(Length::Fill)
        .push(
            container(content)
                .padding(Padding {
                    left: PANEL_TITLE_PAD_LEFT,
                    ..Padding::ZERO
                })
                .width(Length::Fill)
                .boxed(),
        );
    finish_bar(row, controls, (fill, ink, line), drag)
}

/// `bar` as a drag handle when it has a press or a release message.
fn drag_area<'a, M: Clone + 'a>(
    bar: Element<'a, M>,
    (press, release): (Option<M>, Option<M>),
) -> Element<'a, M> {
    if press.is_none() && release.is_none() {
        return bar;
    }
    let mut area = mouse_area(bar);
    if let Some(message) = press {
        area = area.on_press(message);
    }
    if let Some(message) = release {
        area = area.on_release(message);
    }
    area.boxed()
}

/// The slim action row of a panel with no title bar.
fn actions_bar<'a, M: 'a>(tokens: &ThemeTokens, actions: Vec<Element<'a, M>>) -> Element<'a, M> {
    let fill = ti(tokens.panel_bg);
    let mut row = Row::<Element<'a, M>>::new().align_y(Alignment::Center);
    for action in actions {
        row = row.push(action);
    }
    container(row)
        .padding(SP.xs)
        .width(Length::Fill)
        .align_x(iced::alignment::Horizontal::Right)
        .style(move |_: &Theme| container::Style {
            background: Some(Background::Color(fill)),
            ..container::Style::default()
        })
        .boxed()
}

/// Ghost-looking tabs, the selected one on the `selected` fill.
fn chip_row<'a, M: Clone + 'a>(tokens: &ThemeTokens, tabs: Vec<PanelTab<'a, M>>) -> Element<'a, M> {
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
                    border: Border {
                        radius: Radii::GRAPHITE.small.into(),
                        ..Border::default()
                    },
                    ..button::Style::default()
                })
                .boxed(),
        );
    }
    row.boxed()
}

/// The strip's frame: one tab-strip height, the panel fill, the hairline on
/// the edge that faces the body, clipped.
fn tab_frame<'a, M: 'a>(
    tokens: &ThemeTokens,
    strip: Element<'a, M>,
    edge: TabsEdge,
) -> Element<'a, M> {
    // The hairline sits on the strip's edge that faces the body.
    let facing = match edge {
        TabsEdge::Top => TabsEdge::Bottom,
        TabsEdge::Bottom => TabsEdge::Top,
    };
    container(strip)
        .width(Length::Fill)
        .height(Length::Fixed(PANEL_TABS_HEIGHT))
        .clip(true)
        .style(band(
            ti(tokens.panel_bg),
            ti(tokens.text),
            ti(tokens.border),
            facing,
        ))
        .boxed()
}

/// The body: in the pane scroller, or as it is, clipped.
fn body_element<'a, M: 'a>(tokens: &ThemeTokens, body: PanelBody<'a, M>) -> Element<'a, M> {
    match body {
        PanelBody::Scrolled { content, scroll_id } => {
            let scroller = pane_scroll(tokens, content);
            match scroll_id {
                Some(id) => scroller.id(id).boxed(),
                None => scroller.boxed(),
            }
        }
        PanelBody::Own(body) => container(body)
            .width(Length::Fill)
            .height(Length::Fill)
            .clip(true)
            .boxed(),
    }
}

/// The close button of a window with no OS frame: 40 px wide, the height of
/// the title bar, the `error` fill on hover.
pub fn window_close<'a, M: Clone + 'a>(
    tokens: &ThemeTokens,
    glyph: svg::Handle,
    on_press: M,
) -> Element<'a, M> {
    let (ink, hover) = (ti(tokens.text_secondary), ti(tokens.error));
    let icon = svg(glyph)
        .width(ICON_BUTTON_GLYPH)
        .height(ICON_BUTTON_GLYPH)
        .style(move |_: &Theme, _| svg::Style {
            color: Some(ink),
            ..Default::default()
        });
    button(
        container(icon)
            .center_x(Length::Fill)
            .center_y(Length::Fill),
    )
    .width(PANEL_CLOSE_WIDTH)
    .height(Length::Fill)
    .padding(0)
    .on_press(on_press)
    .style(move |_: &Theme, status: button::Status| button::Style {
        background: matches!(status, button::Status::Hovered | button::Status::Pressed)
            .then_some(Background::Color(hover)),
        ..button::Style::default()
    })
    .boxed()
}

/// The panel: title bar, tabs, search, body, footer, tabs again when they
/// sit at the bottom.
pub fn panel<'a, M: Clone + 'a>(tokens: &ThemeTokens, spec: Panel<'a, M>) -> Element<'a, M> {
    let mut column = Column::<Element<'a, M>>::new()
        .width(Length::Fill)
        .height(Length::Fill);
    match (spec.header, spec.title) {
        (Some(content), _) => {
            column = column.push(header_bar(
                tokens,
                content,
                (spec.actions, spec.end_controls),
                (spec.on_title_press, spec.on_title_release),
            ));
        }
        (None, Some(title)) => {
            column = column.push(title_bar(
                tokens,
                TitleBar {
                    title,
                    subtitle: spec.subtitle,
                    actions: spec.actions,
                    end_controls: spec.end_controls,
                },
                (spec.on_title_press, spec.on_title_release),
            ));
        }
        // The slim row is a drag handle too, when the panel has a drag.
        (None, None) if !spec.actions.is_empty() => {
            column = column.push(drag_area(
                actions_bar(tokens, spec.actions),
                (spec.on_title_press, spec.on_title_release),
            ));
        }
        (None, None) => {}
    }
    let strip = match spec.tabs {
        PanelTabs::None => None,
        PanelTabs::Chips(tabs) if tabs.is_empty() => None,
        PanelTabs::Chips(tabs) => Some(chip_row(tokens, tabs)),
        PanelTabs::Strip(strip) => Some(strip),
    }
    .map(|strip| tab_frame(tokens, strip, spec.tabs_edge));
    let (top, bottom) = match spec.tabs_edge {
        TabsEdge::Top => (strip, None),
        TabsEdge::Bottom => (None, strip),
    };
    if let Some(strip) = top {
        column = column.push(strip);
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
    let body = body_element(tokens, spec.body);
    column = column.push(match spec.on_body_hover {
        Some((enter, exit)) => mouse_area(body).on_enter(enter).on_exit(exit).boxed(),
        None => body,
    });
    if let Some(footer) = spec.footer {
        column = column.push(
            container(footer)
                .padding([SP.xs, SP.m])
                .width(Length::Fill)
                .boxed(),
        );
    }
    if let Some(strip) = bottom {
        column = column.push(strip);
    }
    let fill = ti(tokens.panel_bg);
    container(column)
        .width(Length::Fill)
        .height(Length::Fill)
        .style(move |_: &Theme| container::Style {
            background: Some(Background::Color(fill)),
            ..container::Style::default()
        })
        .boxed()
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

    fn scrolled(s: &'static str) -> PanelBody<'static, u8> {
        PanelBody::Scrolled {
            content: text(u(s)).boxed(),
            scroll_id: None,
        }
    }

    fn spec<'a>(full: bool) -> Panel<'a, u8> {
        let mut panel = Panel::new(u("Properties"), scrolled("body"));
        if full {
            panel = panel
                .tabs(
                    PanelTabs::Chips(vec![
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
                    ]),
                    TabsEdge::Top,
                )
                .search(PanelSearch {
                    placeholder: u("Search"),
                    value: "",
                    on_input: Box::new(|_| 0),
                })
                .footer(text(u("footer")).boxed());
        }
        panel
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

    /// A strip at the bottom sits under the body and the footer, one strip
    /// high, and the title starts at the dock's title inset.
    #[test]
    fn a_bottom_strip_sits_under_the_body_and_the_title_keeps_its_inset() {
        for id in THEMES {
            let t = theme_tokens(id);
            let strip: Element<'_, u8> = text(u("Tabs")).boxed();
            let laid = lay_out_texts(
                panel(
                    &t,
                    spec(false)
                        .footer(text(u("footer")).boxed())
                        .tabs(PanelTabs::Strip(strip), TabsEdge::Bottom),
                ),
                WINDOW,
            );
            let y = |s: &str| find(&laid, s).bounds.y;
            assert!(y("body") < y("footer") && y("footer") < y("Tabs"), "{id:?}");
            assert!(
                (find(&laid, "Properties").bounds.x - PANEL_TITLE_PAD_LEFT).abs() < 0.5,
                "{id:?}"
            );
            let strip_bottom = find(&laid, "Tabs").bounds.y + find(&laid, "Tabs").bounds.height;
            assert!(strip_bottom <= WINDOW.height + 0.5, "{id:?}");
            assert!(strip_bottom > WINDOW.height - PANEL_TABS_HEIGHT, "{id:?}");
        }
    }

    /// An untitled panel draws its actions and the body, no title.
    #[test]
    fn an_untitled_panel_keeps_its_actions_and_the_body() {
        for id in THEMES {
            let t = theme_tokens(id);
            let spec = Panel::untitled(vec![text(u("Clear")).boxed()], scrolled("body"));
            let laid = lay_out_texts(panel(&t, spec), WINDOW);
            assert!(
                find(&laid, "Clear").bounds.y < find(&laid, "body").bounds.y,
                "{id:?}"
            );
            assert!(laid.iter().all(|l| l.text != "Properties"), "{id:?}");
        }
    }
}
