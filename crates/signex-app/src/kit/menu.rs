//! A menu card and its submenu (mockup row 62's `.menu`, `.mh` and the
//! submenu row; row 230's Block ▾ ▸ Timing diagram ▸ cascade): section
//! heads in the faint section ink, rows that pick, and a cascade row with
//! a chevron at its right that is hovered while its submenu is open. The
//! surface describes the menu as data ([`MenuItem`]) and says whether the
//! cascade is open; the kit holds no state.

use iced::widget::text::Wrapping;
use iced::widget::{Column, Row, container};
use iced::{Alignment, Background, Element, Length, Theme, Widget as _};
use signex_types::theme::ThemeTokens;
use signex_widgets::{Label, text};

use super::metrics::{MENU_HEAD_HEIGHT, MENU_PAD, MENU_ROW_HEIGHT};
use crate::styles::tokens::resolve;
use crate::styles::{Spacing, TypeScale, ti};

const SP: Spacing = Spacing::DEFAULT;
const TS: TypeScale = TypeScale::DEFAULT;

/// One line of a [`menu`].
pub enum MenuItem<'a, M> {
    /// A section head over the rows after it.
    Head(Label<'a>),
    /// A row; `None` greys it.
    Row {
        label: Label<'a>,
        on_press: Option<M>,
    },
    /// A row that opens a submenu beside the menu; `open` draws it hovered.
    Cascade {
        label: Label<'a>,
        open: bool,
        on_press: M,
    },
    /// A row of a list the keyboard moves through (a completion): `detail`
    /// in the faint ink after the label, `chosen` drawn selected.
    Pick {
        label: Label<'a>,
        detail: Label<'a>,
        chosen: bool,
        on_press: M,
    },
    /// A faint line under the rows: the keys, a hint.
    Note(Label<'a>),
}

impl<'a, M> MenuItem<'a, M> {
    pub fn head(label: impl Into<Label<'a>>) -> Self {
        Self::Head(label.into())
    }

    pub fn row(label: impl Into<Label<'a>>, on_press: M) -> Self {
        Self::Row {
            label: label.into(),
            on_press: Some(on_press),
        }
    }

    pub fn cascade(label: impl Into<Label<'a>>, open: bool, on_press: M) -> Self {
        Self::Cascade {
            label: label.into(),
            open,
            on_press,
        }
    }

    pub fn pick(
        label: impl Into<Label<'a>>,
        detail: impl Into<Label<'a>>,
        chosen: bool,
        on_press: M,
    ) -> Self {
        Self::Pick {
            label: label.into(),
            detail: detail.into(),
            chosen,
            on_press,
        }
    }

    pub fn note(label: impl Into<Label<'a>>) -> Self {
        Self::Note(label.into())
    }

    /// The height the line takes in the card.
    pub fn height(&self) -> f32 {
        match self {
            Self::Head(_) | Self::Note(_) => MENU_HEAD_HEIGHT,
            Self::Row { .. } | Self::Cascade { .. } | Self::Pick { .. } => MENU_ROW_HEIGHT,
        }
    }
}

/// The height of a [`menu`] holding `items`: its lines and its padding.
pub fn menu_height<M>(items: &[MenuItem<'_, M>]) -> f32 {
    items.iter().map(MenuItem::height).sum::<f32>() + 2.0 * MENU_PAD
}

/// The menu card, `width` pixels wide.
pub fn menu<'a, M: Clone + 'a>(
    tokens: &ThemeTokens,
    items: Vec<MenuItem<'a, M>>,
    width: f32,
) -> Element<'a, M> {
    let mut list = Column::<Element<'a, M>>::new().width(Length::Fill);
    for item in items {
        list = list.push(line(tokens, item));
    }
    container(list)
        .padding(MENU_PAD)
        .width(Length::Fixed(width))
        .style(crate::styles::context_menu(tokens))
        .boxed()
}

fn line<'a, M: Clone + 'a>(tokens: &ThemeTokens, item: MenuItem<'a, M>) -> Element<'a, M> {
    let r = resolve(tokens);
    match item {
        MenuItem::Head(label) => container(
            text(label)
                .size(TS.section)
                .color(r.ink3)
                .wrapping(Wrapping::None),
        )
        .height(MENU_HEAD_HEIGHT)
        .padding([0.0, SP.s])
        .align_y(Alignment::End)
        .boxed(),
        MenuItem::Row { label, on_press } => {
            let ink = if on_press.is_some() {
                ti(tokens.text)
            } else {
                r.ink4
            };
            let face = text(label)
                .size(TS.body)
                .color(ink)
                .wrapping(Wrapping::None);
            signex_widgets::button(container(face).center_y(Length::Fill))
                .width(Length::Fill)
                .height(MENU_ROW_HEIGHT)
                .padding([0.0, SP.s])
                .on_press_maybe(on_press)
                .style(crate::styles::menu_item(tokens))
                .boxed()
        }
        MenuItem::Cascade {
            label,
            open,
            on_press,
        } => cascade_row(tokens, label, open, on_press),
        MenuItem::Pick {
            label,
            detail,
            chosen,
            on_press,
        } => pick_row(tokens, label, detail, chosen, on_press),
        MenuItem::Note(label) => container(
            text(label)
                .size(TS.caption)
                .color(r.ink3)
                .wrapping(Wrapping::None),
        )
        .height(MENU_HEAD_HEIGHT)
        .padding([0.0, SP.s])
        .align_y(Alignment::Center)
        .boxed(),
    }
}

/// A row of a keyboard list: the label, its detail in the faint ink, and
/// the selected fill while `chosen`.
fn pick_row<'a, M: Clone + 'a>(
    tokens: &ThemeTokens,
    label: Label<'a>,
    detail: Label<'a>,
    chosen: bool,
    on_press: M,
) -> Element<'a, M> {
    let r = resolve(tokens);
    let (fill, ink) = if chosen {
        (Some(r.selected), r.selected_ink)
    } else {
        (None, ti(tokens.text))
    };
    let face = Row::<Element<'a, M>>::new()
        .spacing(SP.s)
        .align_y(Alignment::Center)
        .push(
            text(label)
                .size(TS.body)
                .color(ink)
                .wrapping(Wrapping::None)
                .boxed(),
        )
        .push(
            text(detail)
                .size(TS.caption)
                .color(r.ink3)
                .wrapping(Wrapping::None)
                .boxed(),
        );
    let item = crate::styles::menu_item(tokens);
    signex_widgets::button(container(face).center_y(Length::Fill))
        .width(Length::Fill)
        .height(MENU_ROW_HEIGHT)
        .padding([0.0, SP.s])
        .on_press(on_press)
        .style(move |theme: &Theme, status| {
            let mut style = item(theme, status);
            if let Some(fill) = fill {
                style.background = Some(Background::Color(fill));
            }
            style
        })
        .boxed()
}

/// A row with the chevron at its right; hovered while its submenu is open.
fn cascade_row<'a, M: Clone + 'a>(
    tokens: &ThemeTokens,
    label: Label<'a>,
    open: bool,
    on_press: M,
) -> Element<'a, M> {
    let r = resolve(tokens);
    let face = Row::<Element<'a, M>>::new()
        .align_y(Alignment::Center)
        .push(
            container(text(label).size(TS.body).wrapping(Wrapping::None))
                .width(Length::Fill)
                .boxed(),
        )
        .push(signex_widgets::chevron::chevron(false, TS.body, r.ink4).boxed());
    let hover = ti(tokens.hover);
    let item = crate::styles::menu_item(tokens);
    signex_widgets::button(container(face).center_y(Length::Fill))
        .width(Length::Fill)
        .height(MENU_ROW_HEIGHT)
        .padding([0.0, SP.s])
        .on_press(on_press)
        .style(move |theme: &Theme, status| {
            let mut style = item(theme, status);
            if open {
                style.background = Some(Background::Color(hover));
            }
            style
        })
        .boxed()
}
