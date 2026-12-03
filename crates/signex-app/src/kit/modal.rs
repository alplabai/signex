//! The one modal widget. Every modal of the app is built from it, so each
//! gets, and none can forget:
//!
//! - the dimming backdrop (only a modal dims) and centring;
//! - a size class (small confirm, medium form, large with a preview pane),
//!   the mockup `.dlg` widths;
//! - a title bar with the title and a close button;
//! - a body in a pane scroller, the scrollbar beside the content;
//! - the footer: a key hint at the left, the actions in the D5 order;
//! - its Esc and Enter keys, through [`ModalSpec::keys`].
//!
//! A modal supplies its id, title, size, close message, body and actions.
//! The close message is required to build a spec, and it is what Esc sends,
//! so a modal cannot leak Esc to the canvas tool (#511, #513). The app reads
//! the keys of every open modal into the Esc ladder (`OpenOverlays`) and the
//! Enter claim (`dispatch/input/kit_modal.rs`).
//!
//! Heights: a small or medium modal is as tall as its content and scrolls
//! once the window is shorter; a large modal fills the window height less
//! its margin, and its footer stays at the bottom.

use iced::advanced::widget::Id;
use iced::widget::{Column, Row, Space, Stack, container, opaque, svg};
use iced::{Alignment, Background, Border, Element, Length, Padding, Theme, Widget as _};
use signex_types::theme::{ThemeId, ThemeTokens};
use signex_widgets::{Label, button, text};

use super::dialog_footer::{FooterAction, FooterKind, dialog_footer};
use super::metrics::{
    DIALOG_BODY_PORTION, DIALOG_HEAD_GAP, DIALOG_HEAD_HEIGHT, DIALOG_HEAD_PAD_LEFT,
    DIALOG_HEAD_PAD_RIGHT, DIALOG_PREVIEW_PORTION, DIALOG_SPLITTER_WIDTH, MODAL_CLOSE_SIZE,
    MODAL_WIDTH_LARGE, MODAL_WIDTH_MEDIUM, MODAL_WIDTH_SMALL,
};
use super::pane_scroll::pane_scroll;
use super::{button as kit_button, divider, inset};
use crate::styles::radii::Radii;
use crate::styles::tokens::resolve;
use crate::styles::{Spacing, TypeScale, floating_shadow, ti};

const SP: Spacing = Spacing::DEFAULT;
const TS: TypeScale = TypeScale::DEFAULT;

/// The id of a modal's card, for probes that need to find it.
pub const CARD_ID: &str = "kit.modal.card";

/// How big a modal is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ModalSize {
    /// A confirm: 360px.
    Small,
    /// A form: 520px.
    Medium,
    /// A form with a preview pane: 900px, as tall as the window allows.
    Large,
}

impl ModalSize {
    /// The card width.
    pub fn width(self) -> f32 {
        match self {
            Self::Small => MODAL_WIDTH_SMALL,
            Self::Medium => MODAL_WIDTH_MEDIUM,
            Self::Large => MODAL_WIDTH_LARGE,
        }
    }

    /// Whether the card fills the window height (less its margin).
    pub fn fills_height(self) -> bool {
        self == Self::Large
    }
}

/// The keys of an open modal: what Esc and Enter send. The app collects these
/// from every open kit modal.
#[derive(Debug, Clone, PartialEq)]
pub struct ModalKeys<M> {
    pub id: &'static str,
    /// Esc: the close (Cancel) message.
    pub escape: M,
    /// Enter: the default action, or `None` when Enter must do nothing.
    pub enter: Option<M>,
}

/// What a modal is, apart from its body. A surface builds this from its
/// state, once, and uses it both to draw ([`modal`]) and to register the
/// keys ([`ModalSpec::keys`]).
pub struct ModalSpec<'a, M> {
    pub id: &'static str,
    pub title: Label<'a>,
    pub size: ModalSize,
    /// Sent by the close button and by Esc.
    pub close: M,
    /// Sent by Enter; `None` swallows Enter.
    pub enter: Option<M>,
    /// The key hint at the left of the footer ("Enter to save · Esc to cancel").
    pub hint: Option<Label<'a>>,
    /// The footer buttons; the kit puts them in the D5 order.
    pub actions: Vec<FooterAction<'a, M>>,
}

impl<'a, M: Clone> ModalSpec<'a, M> {
    pub fn new(id: &'static str, title: Label<'a>, size: ModalSize, close: M) -> Self {
        Self {
            id,
            title,
            size,
            close,
            enter: None,
            hint: None,
            actions: Vec::new(),
        }
    }

    /// The spec with one more footer button.
    pub fn action(mut self, kind: FooterKind, label: Label<'a>, on_press: Option<M>) -> Self {
        self.actions.push(FooterAction {
            kind,
            label,
            on_press,
            icon: None,
        });
        self
    }

    /// The spec with Enter sending `message`.
    pub fn on_enter(mut self, message: M) -> Self {
        self.enter = Some(message);
        self
    }

    /// The spec with a key hint in the footer.
    pub fn hint(mut self, hint: Label<'a>) -> Self {
        self.hint = Some(hint);
        self
    }

    /// The keys to register while the modal is open.
    pub fn keys(&self) -> ModalKeys<M> {
        ModalKeys {
            id: self.id,
            escape: self.close.clone(),
            enter: self.enter.clone(),
        }
    }
}

/// The title bar: title, spacer, close button, a hairline under it.
fn title_bar<'a, M: Clone + 'a>(
    tokens: &ThemeTokens,
    title: Label<'a>,
    close: M,
) -> Element<'a, M> {
    let r = resolve(tokens);
    let ink = r.ink3;
    let glyph = svg(crate::icons::icon_chrome_window_close(
        ThemeId::GraphiteDark,
    ))
    .width(TS.body)
    .height(TS.body)
    .style(move |_: &Theme, _| svg::Style {
        color: Some(ink),
        ..Default::default()
    });
    let close = button(
        container(glyph)
            .width(Length::Fill)
            .height(Length::Fill)
            .center_x(Length::Fill)
            .center_y(Length::Fill),
    )
    .width(MODAL_CLOSE_SIZE)
    .height(MODAL_CLOSE_SIZE)
    .padding(0)
    .on_press(close)
    .style(kit_button::ghost(tokens));
    Row::<Element<'a, M>>::new()
        .spacing(DIALOG_HEAD_GAP)
        .align_y(Alignment::Center)
        .height(Length::Fixed(DIALOG_HEAD_HEIGHT))
        .padding(Padding {
            left: DIALOG_HEAD_PAD_LEFT,
            right: DIALOG_HEAD_PAD_RIGHT,
            ..Padding::ZERO
        })
        .push(
            text(title)
                .size(TS.title)
                .color(ti(tokens.text))
                .width(Length::Fill)
                .boxed(),
        )
        .push(close.boxed())
        .boxed()
}

/// The card: title bar, body (with the optional preview pane at its right),
/// footer. [`modal`] puts it over the backdrop; a surface that draws its own
/// window uses the card alone.
pub fn modal_card<'a, M: Clone + 'a>(
    tokens: &ThemeTokens,
    spec: ModalSpec<'a, M>,
    body: Element<'a, M>,
    preview: Option<Element<'a, M>>,
) -> Element<'a, M> {
    let size = spec.size;
    let height = if size.fills_height() {
        Length::Fill
    } else {
        Length::Shrink
    };
    let body_pane = pane_scroll(
        tokens,
        container(body)
            .width(Length::Fill)
            .padding(inset::dialog())
            .boxed(),
    )
    .height(height);
    let content: Element<'a, M> = match preview {
        None => body_pane.boxed(),
        Some(preview) => Row::<Element<'a, M>>::new()
            .height(height)
            .push(
                container(body_pane)
                    .width(Length::FillPortion(DIALOG_BODY_PORTION))
                    .boxed(),
            )
            .push(
                container(divider::vertical(tokens))
                    .width(Length::Fixed(DIALOG_SPLITTER_WIDTH))
                    .center_x(Length::Fixed(DIALOG_SPLITTER_WIDTH))
                    .boxed(),
            )
            .push(
                container(
                    pane_scroll(
                        tokens,
                        container(preview)
                            .width(Length::Fill)
                            .padding(inset::dialog())
                            .boxed(),
                    )
                    .height(height),
                )
                .width(Length::FillPortion(DIALOG_PREVIEW_PORTION))
                .boxed(),
            )
            .boxed(),
    };
    let head = title_bar(tokens, spec.title, spec.close);
    let footer = dialog_footer(tokens, spec.actions, spec.hint);
    let (panel, line, shadow) = (
        ti(tokens.panel_bg),
        ti(tokens.border),
        floating_shadow(tokens),
    );
    container(
        Column::<Element<'a, M>>::new()
            .push(head)
            .push(divider::horizontal(tokens))
            .push(content)
            .push(footer),
    )
    .id(Id::new(CARD_ID))
    .width(Length::Fixed(size.width()))
    .height(height)
    .clip(true)
    .style(move |_: &Theme| container::Style {
        background: Some(Background::Color(panel)),
        border: Border {
            width: 1.0,
            color: line,
            radius: Radii::GRAPHITE.dialog.into(),
            ..Border::default()
        },
        shadow,
        ..container::Style::default()
    })
    .boxed()
}

/// A modal over the whole window: the dimming backdrop, the card centred on
/// it, and clicks stopped from reaching what is behind. `preview` is the
/// optional preview pane of a large modal.
pub fn modal<'a, M: Clone + 'a>(
    tokens: &ThemeTokens,
    spec: ModalSpec<'a, M>,
    body: Element<'a, M>,
    preview: Option<Element<'a, M>>,
) -> Element<'a, M> {
    let scrim = resolve(tokens).scrim;
    let backdrop = container(Space::new())
        .width(Length::Fill)
        .height(Length::Fill)
        .style(move |_: &Theme| container::Style {
            background: Some(Background::Color(scrim)),
            ..container::Style::default()
        });
    let centred = container(modal_card(tokens, spec, body, preview))
        .width(Length::Fill)
        .height(Length::Fill)
        .center_x(Length::Fill)
        .center_y(Length::Fill)
        .padding(SP.xl);
    opaque(Stack::with_children([backdrop.boxed(), centred.boxed()])).boxed()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::layout_probe::{
        draw_pixels, find, lay_out_containers, lay_out_texts, messages_on_click_at,
    };
    use signex_i18n::UserText;
    use signex_types::theme::theme_tokens;

    const THEMES: [ThemeId; 2] = [ThemeId::GraphiteLight, ThemeId::GraphiteDark];
    const WINDOW: iced::Size = iced::Size::new(1200.0, 800.0);

    #[derive(Debug, Clone, PartialEq)]
    enum Msg {
        Close,
        Save,
    }

    fn u(s: &'static str) -> Label<'static> {
        UserText::new(s).into()
    }

    fn spec(size: ModalSize) -> ModalSpec<'static, Msg> {
        ModalSpec::new("test", u("Rename"), size, Msg::Close)
            .on_enter(Msg::Save)
            .hint(u("Enter to save"))
            .action(FooterKind::Primary, u("Save"), Some(Msg::Save))
            .action(FooterKind::Cancel, u("Cancel"), Some(Msg::Close))
    }

    fn body<'a>(tall: bool) -> Element<'a, Msg> {
        let mut column =
            Column::<Element<'a, Msg>>::new().push(text(u("body")).width(Length::Fill).boxed());
        if tall {
            column = column.push(Space::new().height(2000).boxed());
        }
        column.boxed()
    }

    fn card_bounds(el: Element<'_, Msg>) -> iced::Rectangle {
        lay_out_containers(el, WINDOW)
            .into_iter()
            .find(|(id, _)| *id == Id::new(CARD_ID))
            .map(|(_, b)| b)
            .expect("card laid out")
    }

    /// The card is centred in the window at its size class's width; a large
    /// card fills the height less the margin.
    #[test]
    fn the_card_is_centred_per_size_class() {
        for id in THEMES {
            let t = theme_tokens(id);
            for size in [ModalSize::Small, ModalSize::Medium, ModalSize::Large] {
                let b = card_bounds(modal(&t, spec(size), body(false), None));
                assert!((b.width - size.width()).abs() < 0.5, "{id:?} {size:?}");
                assert!(
                    (b.center_x() - WINDOW.width / 2.0).abs() < 0.5,
                    "{id:?} {size:?} {b:?}"
                );
                assert!(
                    (b.center_y() - WINDOW.height / 2.0).abs() < 0.5,
                    "{id:?} {size:?} {b:?}"
                );
                if size.fills_height() {
                    assert!(
                        (b.height - (WINDOW.height - 2.0 * SP.xl)).abs() < 0.5,
                        "{id:?}"
                    );
                } else {
                    assert!(b.height < WINDOW.height / 2.0, "{id:?} {size:?}");
                }
            }
        }
    }

    /// `el` drawn over a white window, so a dark scrim shows on either theme
    /// (the probe's own clear colour is black, which a scrim cannot darken).
    fn over_white(el: Element<'_, Msg>) -> Element<'_, Msg> {
        let white = container(Space::new())
            .width(Length::Fill)
            .height(Length::Fill)
            .style(|_: &Theme| container::Style {
                background: Some(Background::Color(iced::Color::WHITE)),
                ..container::Style::default()
            });
        Stack::<Element<'_, Msg>>::new()
            .width(Length::Fill)
            .height(Length::Fill)
            .push(white.boxed())
            .push(el)
            .boxed()
    }

    /// Only a modal dims: the modal's pixels differ from the card alone at
    /// the window corner, where the backdrop is.
    #[test]
    fn only_a_modal_has_a_backdrop() {
        let at = |pixels: &[u8]| pixels[..4].to_vec();
        for id in THEMES {
            let t = theme_tokens(id);
            let dimmed = draw_pixels(
                over_white(modal(&t, spec(ModalSize::Small), body(false), None)),
                WINDOW,
            );
            let bare = draw_pixels(
                over_white(modal_card(&t, spec(ModalSize::Small), body(false), None)),
                WINDOW,
            );
            assert_ne!(at(&dimmed), at(&bare), "{id:?}");
        }
    }

    /// How visibly the modal's scrim dims `surface`: the contrast between the
    /// surface and the surface under the scrim.
    fn dimming(tokens: &ThemeTokens, surface: iced::Color) -> f32 {
        use crate::styles::tokens::{composite_over, contrast_ratio};
        contrast_ratio(
            composite_over(resolve(tokens).scrim, surface),
            surface,
        )
    }

    /// The modal's scrim, the one dimming the window now that menus and the
    /// palette leave it alone (D1), dims the panels on Graphite Light at least
    /// as visibly as on Graphite Dark.
    #[test]
    fn light_dims_the_panels_at_least_as_visibly_as_dark() {
        let [light, dark] = THEMES.map(|id| {
            let t = theme_tokens(id);
            dimming(&t, ti(t.panel_bg))
        });
        assert!(
            light >= dark,
            "the Light scrim dims less than the Dark one: {light} < {dark}"
        );
    }

    /// A tall body scrolls beside its scrollbar: the content is narrower than
    /// the card by the bar, and the footer stays inside the window.
    #[test]
    fn a_tall_body_scrolls_clear_of_the_scrollbar_and_keeps_the_footer() {
        for id in THEMES {
            let t = theme_tokens(id);
            let laid = lay_out_texts(modal(&t, spec(ModalSize::Large), body(true), None), WINDOW);
            let card = card_bounds(modal(&t, spec(ModalSize::Large), body(true), None));
            let body_text = find(&laid, "body");
            let bar = crate::styles::ChromeMetrics::DEFAULT.scroller;
            assert!(
                body_text.bounds.x + body_text.bounds.width
                    <= card.x + card.width - bar - inset::dialog().right + 0.5,
                "{id:?}: content under the scrollbar"
            );
            let save = find(&laid, "Save");
            assert!(
                save.bounds.y + save.bounds.height <= card.y + card.height,
                "{id:?}"
            );
        }
    }

    /// The close button at the right of the title bar sends the close message.
    #[test]
    fn the_x_sends_close() {
        for id in THEMES {
            let t = theme_tokens(id);
            let card = card_bounds(modal(&t, spec(ModalSize::Medium), body(false), None));
            let at = iced::Point::new(
                card.x + card.width - DIALOG_HEAD_PAD_RIGHT - MODAL_CLOSE_SIZE / 2.0,
                card.y + DIALOG_HEAD_HEIGHT / 2.0,
            );
            let sent = messages_on_click_at(
                modal(&t, spec(ModalSize::Medium), body(false), None),
                WINDOW,
                None,
                at,
            );
            assert_eq!(sent, [Msg::Close], "{id:?}");
        }
    }

    /// A preview pane sits right of the body, split by the splitter.
    #[test]
    fn a_preview_pane_splits_the_body() {
        for id in THEMES {
            let t = theme_tokens(id);
            let preview = text(u("preview")).boxed();
            let laid = lay_out_texts(
                modal(&t, spec(ModalSize::Large), body(false), Some(preview)),
                WINDOW,
            );
            assert!(
                find(&laid, "preview").bounds.x > find(&laid, "body").bounds.x + 300.0,
                "{id:?}"
            );
        }
    }

    /// Esc is the close message and Enter the default action: the keys the
    /// app registers for the open modal.
    #[test]
    fn the_keys_are_close_and_the_default_action() {
        let keys = spec(ModalSize::Small).keys();
        assert_eq!(keys.escape, Msg::Close);
        assert_eq!(keys.enter, Some(Msg::Save));
        let none = ModalSpec::new("quiet", u("Notice"), ModalSize::Small, Msg::Close).keys();
        assert_eq!(none.enter, None);
    }
}
