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
//! its margin, and its footer stays at the bottom. A surface that sizes a
//! window or a card to its content sums the chrome through
//! [`ModalSpec::chrome`] and [`modal_height`], never by adding constants.

use iced::advanced::widget::Id;
use iced::widget::{Column, Row, Stack, container, mouse_area, opaque, svg};
use iced::{Alignment, Background, Border, Element, Length, Padding, Theme, Widget as _};
use signex_types::theme::{ThemeId, ThemeTokens};
use signex_widgets::{Label, button, text};

use super::dialog_footer::{FooterAction, FooterKind, band_footer_actions, dialog_footer};
use super::metrics::{
    BUTTON_HEIGHT, DIALOG_BODY_PORTION, DIALOG_HEAD_GAP, DIALOG_HEAD_HEIGHT, DIALOG_HEAD_PAD_LEFT,
    DIALOG_HEAD_PAD_RIGHT, DIALOG_PREVIEW_PORTION, DIALOG_SPLITTER_WIDTH, DIVIDER_THICKNESS,
    MODAL_CLOSE_SIZE, MODAL_WIDTH_LARGE, MODAL_WIDTH_MEDIUM, MODAL_WIDTH_SMALL,
    MODAL_WINDOW_MARGIN,
};
use super::pane_scroll::pane_scroll_embedded;
use super::{button as kit_button, divider, inset, surface};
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

/// A card the user drags by its title bar. The surface owns the offset (the
/// app's `modal_offsets`) and the message a press on the bar sends (the
/// drag start); the kit places the card and wires the bar.
#[derive(Debug, Clone)]
pub struct ModalDrag<M> {
    /// Sent when the title bar is pressed.
    pub press: M,
    /// Where the card is moved from the window's centre, in px.
    pub offset: (f32, f32),
}

/// The leading block of a body: an icon tile, a title and a secondary line
/// (the global dialogs' intro).
pub struct ModalIntro {
    pub icon: crate::styles::DialogIcon,
    pub title: String,
    pub detail: Option<String>,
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

/// Height of the title bar with the hairline under it.
pub const TITLE_BAR_HEIGHT: f32 = DIALOG_HEAD_HEIGHT + DIVIDER_THICKNESS;

/// Height of the taller title bar (the subtitle on a second line) with the
/// hairline under it.
pub const STACKED_TITLE_BAR_HEIGHT: f32 = super::dialog_header::TALL_HEIGHT + DIVIDER_THICKNESS;

/// What a modal card adds around its body content, in px: the title bar
/// (none in a window of its own), the body inset above and below (none for
/// a body that pads itself) and the footer. Window sizing sums these
/// instead of adding constants of its own, so the two cannot drift apart.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ModalChrome {
    pub title_bar: f32,
    pub body_inset: f32,
    pub footer: f32,
}

impl ModalChrome {
    /// The whole chrome height.
    pub fn height(self) -> f32 {
        self.title_bar + self.body_inset + self.footer
    }
}

/// The height of a card around body content `content` px tall.
pub fn modal_height(content: f32, chrome: ModalChrome) -> f32 {
    content + chrome.height()
}

/// `desired` (width, height) capped so the card fits `window` with
/// [`MODAL_WINDOW_MARGIN`] to spare on each side (#1227): iced lays out in
/// logical px, so a high OS scale or interface scale leaves fewer of them,
/// and a card hard-sized past that clips its footer. Never below 1 px.
pub fn fit_to_window(window: (f32, f32), desired: (f32, f32)) -> (f32, f32) {
    let cap = |window: f32, want: f32| want.min((window - 2.0 * MODAL_WINDOW_MARGIN).max(1.0));
    (cap(window.0, desired.0), cap(window.1, desired.1))
}

/// The style of the dimming backdrop behind a modal: the theme's scrim.
pub fn scrim_style(tokens: &ThemeTokens) -> impl Fn(&Theme) -> container::Style + 'static {
    surface::scrim(tokens)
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
    /// A card width other than the size class's, in px.
    pub width: Option<f32>,
    /// A fixed card height, in px; the card is as tall as its content without.
    pub height: Option<f32>,
    /// A muted line after the title (the project or the part the dialog is
    /// about).
    pub subtitle: Option<Label<'a>>,
    /// The body scrolls and pads itself: the kit adds neither (a body with
    /// a list and a preview of its own).
    pub own_scroll: bool,
    /// The dialog has an OS window of its own: no title bar (the window's
    /// carries it) and the card fills the window.
    pub windowed: bool,
    /// The title bar drags the card.
    pub drag: Option<ModalDrag<M>>,
    /// An icon-tile intro above the body.
    pub intro: Option<ModalIntro>,
    /// A tooltip on the close button, when the close is not plain Cancel
    /// ("Decide later").
    pub close_hint: Option<Label<'a>>,
    /// The footer is a band ([`super::dialog_footer::band_footer`]) with
    /// this padding instead of the plain footer row.
    pub band: Option<Padding>,
    /// A footer the dialog builds itself from the kit's footer parts
    /// ([`super::dialog_footer::dialog_footer_with`]: a count pill, a status
    /// line or a menu button beside the actions), used as it is in place of
    /// `actions`, `hint` and `band`. It is the same height as the plain
    /// footer.
    pub footer: Option<Element<'a, M>>,
    /// The subtitle sits on a second line under the title, in a taller bar
    /// ([`STACKED_TITLE_BAR_HEIGHT`]).
    pub stacked: bool,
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
            width: None,
            height: None,
            subtitle: None,
            own_scroll: false,
            windowed: false,
            drag: None,
            intro: None,
            close_hint: None,
            band: None,
            footer: None,
            stacked: false,
        }
    }

    /// The spec whose footer is `footer`, built from the kit's footer parts
    /// (see [`ModalSpec::footer`]).
    pub fn footer_element(mut self, footer: Element<'a, M>) -> Self {
        self.footer = Some(footer);
        self
    }

    /// The spec with `subtitle` on a second line under the title, in the
    /// taller bar.
    pub fn stacked_subtitle(mut self, subtitle: Label<'a>) -> Self {
        self.subtitle = Some(subtitle);
        self.stacked = true;
        self
    }

    /// The spec whose footer is a band padded by `padding` (usually
    /// [`super::dialog_footer::band_padding`]), as the dialogs that end on
    /// a band draw it (mockup row 23).
    pub fn band_footer(mut self, padding: Padding) -> Self {
        self.band = Some(padding);
        self
    }

    /// The card width: the spec's own, else its size class's.
    pub fn card_width(&self) -> f32 {
        self.width.unwrap_or_else(|| self.size.width())
    }

    /// What the card adds around its body content.
    pub fn chrome(&self) -> ModalChrome {
        ModalChrome {
            title_bar: match (self.windowed, self.stacked) {
                (true, _) => 0.0,
                (false, true) => STACKED_TITLE_BAR_HEIGHT,
                (false, false) => TITLE_BAR_HEIGHT,
            },
            body_inset: if self.own_scroll {
                0.0
            } else {
                inset::dialog().top + inset::dialog().bottom
            },
            // A band's hairline is its top border, inside its bounds.
            footer: match self.band {
                Some(padding) => padding.top + BUTTON_HEIGHT + padding.bottom,
                None => super::dialog_footer::HEIGHT,
            },
        }
    }

    /// The card height for body content `content` px tall: the content and
    /// the [`chrome`](Self::chrome).
    pub fn height_for(&self, content: f32) -> f32 {
        modal_height(content, self.chrome())
    }

    /// The spec with a tooltip on the close button.
    pub fn close_hint(mut self, hint: Label<'a>) -> Self {
        self.close_hint = Some(hint);
        self
    }

    /// The spec whose title bar drags the card: `press` is sent on a press
    /// of the bar and `offset` is where the card sits from the centre.
    pub fn draggable(mut self, press: M, offset: (f32, f32)) -> Self {
        self.drag = Some(ModalDrag { press, offset });
        self
    }

    /// The spec with an icon-tile intro above the body.
    pub fn intro(mut self, intro: ModalIntro) -> Self {
        self.intro = Some(intro);
        self
    }

    /// The spec with a card of `width` px, and `height` px when given,
    /// instead of its size class's width and its content's height.
    pub fn sized(mut self, width: f32, height: Option<f32>) -> Self {
        self.width = Some(width);
        self.height = height;
        self
    }

    /// The spec with a muted `subtitle` after the title.
    pub fn subtitle(mut self, subtitle: Label<'a>) -> Self {
        self.subtitle = Some(subtitle);
        self
    }

    /// The spec whose body scrolls and pads itself.
    pub fn own_scroll(mut self) -> Self {
        self.own_scroll = true;
        self
    }

    /// The spec for a dialog in an OS window of its own when `windowed`.
    pub fn windowed(mut self, windowed: bool) -> Self {
        self.windowed = windowed;
        self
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
    subtitle: Option<Label<'a>>,
    close: M,
    close_hint: Option<Label<'a>>,
    stacked: bool,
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
    let close: Element<'a, M> = match close_hint {
        Some(hint) => super::tooltip::tooltip(
            close.boxed(),
            hint,
            tokens,
            iced::widget::tooltip::Position::Bottom,
        ),
        None => close.boxed(),
    };
    let bar_height = if stacked {
        super::dialog_header::TALL_HEIGHT
    } else {
        DIALOG_HEAD_HEIGHT
    };
    let mut bar = Row::<Element<'a, M>>::new()
        .spacing(DIALOG_HEAD_GAP)
        .align_y(Alignment::Center)
        .height(Length::Fixed(bar_height))
        .padding(Padding {
            left: DIALOG_HEAD_PAD_LEFT,
            right: DIALOG_HEAD_PAD_RIGHT,
            ..Padding::ZERO
        });
    let mut title = text(title).size(TS.title).color(ti(tokens.text));
    if subtitle.is_none() || stacked {
        title = title.width(Length::Fill);
    }
    match subtitle {
        Some(subtitle) if stacked => {
            // The subtitle under the title, one line, in the caption size.
            bar = bar.push(
                Column::<Element<'a, M>>::new()
                    .width(Length::Fill)
                    .push(title.boxed())
                    .push(
                        text(subtitle)
                            .size(TS.caption)
                            .color(r.ink4)
                            .wrapping(iced::widget::text::Wrapping::None)
                            .boxed(),
                    )
                    .boxed(),
            );
        }
        other => {
            bar = bar.push(title.boxed());
            if let Some(subtitle) = other {
                // One line: a long path is clipped, never wrapped.
                bar = bar.push(
                    text(subtitle)
                        .size(TS.label)
                        .color(ink)
                        .wrapping(iced::widget::text::Wrapping::None)
                        .width(Length::Fill)
                        .boxed(),
                );
            }
        }
    }
    bar.push(close).boxed()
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
    let (windowed, own_scroll) = (spec.windowed, spec.own_scroll);
    let card_width = if windowed {
        Length::Fill
    } else {
        Length::Fixed(spec.card_width())
    };
    let (card_height, height) = match spec.height {
        _ if windowed => (Length::Fill, Length::Fill),
        Some(px) => (Length::Fixed(px), Length::Fill),
        None if size.fills_height() => (Length::Fill, Length::Fill),
        None => (Length::Shrink, Length::Shrink),
    };
    let body = match spec.intro {
        Some(intro) => Column::<Element<'a, M>>::new()
            .spacing(SP.m)
            .push(crate::styles::dialog_intro(
                intro.icon,
                intro.title,
                intro.detail,
                tokens,
            ))
            .push(body)
            .boxed(),
        None => body,
    };
    let body_pane: Element<'a, M> = if own_scroll {
        container(body).width(Length::Fill).height(height).boxed()
    } else {
        pane_scroll_embedded(
            tokens,
            container(body)
                .width(Length::Fill)
                .padding(inset::dialog())
                .boxed(),
        )
        .height(height)
        .boxed()
    };
    let content: Element<'a, M> = match preview {
        None => body_pane,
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
                    pane_scroll_embedded(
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
    let footer = match (spec.footer, spec.band) {
        (Some(footer), _) => footer,
        (None, Some(padding)) => band_footer_actions(tokens, spec.actions, spec.hint, padding),
        (None, None) => dialog_footer(tokens, spec.actions, spec.hint),
    };
    let (panel, line, shadow) = (
        ti(tokens.panel_bg),
        ti(tokens.border),
        floating_shadow(tokens),
    );
    let mut stack = Column::<Element<'a, M>>::new();
    if !windowed {
        let mut bar = title_bar(
            tokens,
            spec.title,
            spec.subtitle,
            spec.close,
            spec.close_hint,
            spec.stacked,
        );
        if let Some(drag) = spec.drag.as_ref() {
            bar = mouse_area(bar).on_press(drag.press.clone()).boxed();
        }
        stack = stack.push(bar).push(divider::horizontal(tokens));
    }
    let card = container(stack.push(content).push(footer));
    card.id(Id::new(CARD_ID))
        .width(card_width)
        .height(card_height)
        .clip(true)
        .style(move |theme: &Theme| {
            // In a dialog window of its own the window is the frame: a flat
            // fill, no edge, corner or shadow.
            if crate::styles::is_dialog_window(theme) {
                return container::Style {
                    background: Some(Background::Color(panel)),
                    ..container::Style::default()
                };
            }
            container::Style {
                background: Some(Background::Color(panel)),
                border: Border {
                    width: 1.0,
                    color: line,
                    radius: Radii::GRAPHITE.dialog.into(),
                    ..Border::default()
                },
                shadow,
                ..container::Style::default()
            }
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
    let backdrop = surface::backdrop(resolve(tokens).scrim);
    let offset = spec.drag.as_ref().map(|drag| drag.offset);
    let centred = container(modal_card(tokens, spec, body, preview))
        .width(Length::Fill)
        .height(Length::Fill)
        .center_x(Length::Fill)
        .center_y(Length::Fill)
        .padding(SP.xl)
        .boxed();
    // A dragged card moves from the centre by its offset, and may leave the
    // window (the OS window edge is the only boundary).
    let placed = match offset {
        Some(at) => signex_widgets::Translate::new(centred, at).boxed(),
        None => centred,
    };
    opaque(Stack::with_children([backdrop, placed])).boxed()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::layout_probe::{
        draw_pixels, find, lay_out_containers, lay_out_texts, messages_on_click_at,
    };
    use iced::widget::Space;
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
        contrast_ratio(composite_over(resolve(tokens).scrim, surface), surface)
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

    /// A sized spec sets the card's width and height whatever its class; the
    /// body then fills the card and the footer stays inside it.
    #[test]
    fn a_sized_card_has_its_own_width_and_height() {
        for id in THEMES {
            let t = theme_tokens(id);
            let sized = spec(ModalSize::Large).sized(700.0, Some(400.0));
            let b = card_bounds(modal(&t, sized, body(false), None));
            assert!((b.width - 700.0).abs() < 0.5, "{id:?} {b:?}");
            assert!((b.height - 400.0).abs() < 0.5, "{id:?} {b:?}");
            let sized = spec(ModalSize::Small).sized(700.0, Some(400.0));
            let laid = lay_out_texts(modal(&t, sized, body(false), None), WINDOW);
            let save = find(&laid, "Save");
            assert!(
                save.bounds.y + save.bounds.height <= b.y + b.height,
                "{id:?}"
            );
        }
    }

    /// A subtitle sits after the title in the title bar; an own-scroll body
    /// is not padded by the kit.
    #[test]
    fn a_subtitle_follows_the_title_and_an_own_scroll_body_is_not_padded() {
        for id in THEMES {
            let t = theme_tokens(id);
            let with = spec(ModalSize::Medium).subtitle(u("project.snxprj"));
            let laid = lay_out_texts(modal(&t, with, body(false), None), WINDOW);
            let (title, sub) = (find(&laid, "Rename"), find(&laid, "project.snxprj"));
            assert!(sub.bounds.x > title.bounds.x + title.bounds.width, "{id:?}");
            assert!(
                (sub.bounds.center_y() - title.bounds.center_y()).abs() < 4.0,
                "{id:?}: one line"
            );
            let card = card_bounds(modal(&t, spec(ModalSize::Medium), body(false), None));
            let padded = lay_out_texts(
                modal(&t, spec(ModalSize::Medium), body(false), None),
                WINDOW,
            );
            let bare = lay_out_texts(
                modal(&t, spec(ModalSize::Medium).own_scroll(), body(false), None),
                WINDOW,
            );
            let inset = find(&padded, "body").bounds.x - card.x;
            assert!(inset >= inset::dialog().left - 0.5, "{id:?}");
            assert!(find(&bare, "body").bounds.x - card.x < 1.5, "{id:?}");
        }
    }

    /// A draggable spec sends its press message from the title bar and puts
    /// the card at its offset from the centre; an intro sits above the body.
    #[test]
    fn a_draggable_card_moves_by_its_offset_and_an_intro_leads_the_body() {
        for id in THEMES {
            let t = theme_tokens(id);
            let home = card_bounds(modal(&t, spec(ModalSize::Medium), body(false), None));
            let moved_spec = spec(ModalSize::Medium).draggable(Msg::Save, (30.0, 20.0));
            let moved = card_bounds(modal(&t, moved_spec, body(false), None));
            assert!((moved.x - home.x - 30.0).abs() < 0.5, "{id:?}");
            assert!((moved.y - home.y - 20.0).abs() < 0.5, "{id:?}");
            let at = iced::Point::new(moved.x + 16.0, moved.y + DIALOG_HEAD_HEIGHT / 2.0);
            let sent = messages_on_click_at(
                modal(
                    &t,
                    spec(ModalSize::Medium).draggable(Msg::Save, (30.0, 20.0)),
                    body(false),
                    None,
                ),
                WINDOW,
                None,
                at,
            );
            assert_eq!(sent, [Msg::Save], "{id:?}: the bar sends the drag start");
            let with_intro = spec(ModalSize::Medium).intro(ModalIntro {
                icon: crate::styles::DialogIcon::Warn,
                title: "Save first?".into(),
                detail: Some("Two files changed.".into()),
            });
            let laid = lay_out_texts(modal(&t, with_intro, body(false), None), WINDOW);
            let (intro, detail, body_text) = (
                find(&laid, "Save first?"),
                find(&laid, "Two files changed."),
                find(&laid, "body"),
            );
            assert!(intro.bounds.y < detail.bounds.y, "{id:?}");
            assert!(detail.bounds.y < body_text.bounds.y, "{id:?}");
        }
    }

    /// A card in an OS window of its own has no title bar (the window's
    /// carries it) and fills the window.
    #[test]
    fn a_windowed_card_has_no_title_bar_and_fills_the_window() {
        for id in THEMES {
            let t = theme_tokens(id);
            let windowed = spec(ModalSize::Medium).windowed(true);
            let laid = lay_out_texts(modal_card(&t, windowed, body(false), None), WINDOW);
            assert!(laid.iter().all(|l| l.text != "Rename"), "{id:?}");
            let windowed = spec(ModalSize::Medium).windowed(true);
            let b = card_bounds(modal_card(&t, windowed, body(false), None));
            assert!(
                (b.width - WINDOW.width).abs() < 0.5 && (b.height - WINDOW.height).abs() < 0.5,
                "{id:?} {b:?}"
            );
        }
    }

    /// A body of a known height: the card is as tall as `height_for` says,
    /// with a padded body, a body that pads itself and a band footer.
    #[test]
    fn the_chrome_sums_to_the_laid_out_card() {
        let content = 100.0;
        let fixed = || -> Element<'static, Msg> {
            Space::new().width(Length::Fill).height(content).boxed()
        };
        for id in THEMES {
            let t = theme_tokens(id);
            let specs = [
                spec(ModalSize::Medium),
                spec(ModalSize::Medium).own_scroll(),
                spec(ModalSize::Small).band_footer(super::super::dialog_footer::band_padding(SP.l)),
            ];
            for s in specs {
                let want = s.height_for(content);
                let label = format!("{id:?} own_scroll={} band={:?}", s.own_scroll, s.band);
                let b = card_bounds(modal(&t, s, fixed(), None));
                assert!(
                    (b.height - want).abs() < 0.5,
                    "{label}: {} vs {want}",
                    b.height
                );
            }
        }
    }

    /// The chrome parts: the title bar and its rule, the dialog inset above
    /// and below a padded body, the kit footer or the band; none of the
    /// title bar in a window of its own.
    #[test]
    fn the_chrome_parts_follow_the_spec() {
        let plain = spec(ModalSize::Medium).chrome();
        assert_eq!(plain.title_bar, DIALOG_HEAD_HEIGHT + DIVIDER_THICKNESS);
        assert_eq!(plain.body_inset, 2.0 * SP.xl);
        assert_eq!(plain.footer, super::super::dialog_footer::HEIGHT);
        assert_eq!(
            plain.height(),
            plain.title_bar + plain.body_inset + plain.footer
        );
        assert_eq!(modal_height(10.0, plain), 10.0 + plain.height());
        let bare = spec(ModalSize::Medium).own_scroll().windowed(true).chrome();
        assert_eq!((bare.title_bar, bare.body_inset), (0.0, 0.0));
        let band = spec(ModalSize::Medium)
            .band_footer(Padding::from([10.0, 16.0]))
            .chrome();
        assert_eq!(band.footer, 20.0 + BUTTON_HEIGHT);
    }

    /// The card width is the spec's own, else its class's; a desired size
    /// is capped to the window less its margin on each side, never below
    /// one pixel.
    #[test]
    fn the_card_width_and_the_window_cap() {
        assert_eq!(spec(ModalSize::Small).card_width(), MODAL_WIDTH_SMALL);
        assert_eq!(
            spec(ModalSize::Small).sized(640.0, None).card_width(),
            640.0
        );
        assert_eq!(
            fit_to_window((1000.0, 600.0), (900.0, 700.0)),
            (900.0, 600.0 - 2.0 * MODAL_WINDOW_MARGIN)
        );
        assert_eq!(fit_to_window((10.0, 10.0), (500.0, 500.0)), (1.0, 1.0));
    }

    /// A band footer keeps the D5 order inside the card and sits on the
    /// chrome fill.
    #[test]
    fn a_band_footer_keeps_the_order_inside_the_card() {
        for id in THEMES {
            let t = theme_tokens(id);
            let banded = || {
                spec(ModalSize::Medium).band_footer(super::super::dialog_footer::band_padding(SP.l))
            };
            let card = card_bounds(modal(&t, banded(), body(false), None));
            let laid = lay_out_texts(modal(&t, banded(), body(false), None), WINDOW);
            let (cancel, save) = (find(&laid, "Cancel"), find(&laid, "Save"));
            assert!(cancel.bounds.x < save.bounds.x, "{id:?}");
            assert!(
                save.bounds.y + save.bounds.height <= card.y + card.height,
                "{id:?}"
            );
            let hint = find(&laid, "Enter to save");
            assert!(hint.bounds.x < cancel.bounds.x, "{id:?}");
        }
    }

    /// A footer the dialog builds from the kit's footer parts replaces the
    /// actions and the hint, at the plain footer's height; a stacked
    /// subtitle is under the title in the taller bar.
    #[test]
    fn a_ready_footer_replaces_the_actions_and_a_stacked_subtitle_is_under_the_title() {
        for id in THEMES {
            let t = theme_tokens(id);
            let footer = super::super::dialog_footer::dialog_footer_with(
                &t,
                vec![FooterAction {
                    kind: FooterKind::Primary,
                    label: u("Go"),
                    on_press: Some(Msg::Save),
                    icon: None,
                }],
                Some(text(u("lead")).boxed()),
                Some(text(u("trail")).boxed()),
            );
            let drawn = spec(ModalSize::Medium).footer_element(footer);
            let laid = lay_out_texts(modal(&t, drawn, body(false), None), WINDOW);
            let (lead, trail, go) = (find(&laid, "lead"), find(&laid, "trail"), find(&laid, "Go"));
            assert!(lead.bounds.x < trail.bounds.x, "{id:?}");
            assert!(trail.bounds.x < go.bounds.x, "{id:?}");
            assert!(laid.iter().all(|l| l.text != "Enter to save"), "{id:?}");
            let stacked = spec(ModalSize::Medium).stacked_subtitle(u("under"));
            assert_eq!(
                stacked.chrome().title_bar,
                super::super::dialog_header::TALL_HEIGHT + DIVIDER_THICKNESS
            );
            let laid = lay_out_texts(modal(&t, stacked, body(false), None), WINDOW);
            let (title, under) = (find(&laid, "Rename"), find(&laid, "under"));
            assert!(
                under.bounds.y >= title.bounds.y + title.bounds.height - 1.0,
                "{id:?}"
            );
        }
    }

    /// The backdrop's style is the theme's scrim.
    #[test]
    fn the_scrim_style_is_the_scrim_token() {
        for id in THEMES {
            let t = theme_tokens(id);
            assert_eq!(
                scrim_style(&t)(&Theme::Dark).background,
                Some(Background::Color(resolve(&t).scrim)),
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
