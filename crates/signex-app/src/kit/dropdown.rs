//! A dropdown field (mockup v16's `.fld.dd`): the picked option in a field
//! frame with the chevron, the list under it in the Graphite menu look.
//!
//! [`dropdown`] is the plain pick list: every option can be picked, each
//! shows its `Display` text, and without `on_select` the field is inert.
//!
//! [`dropdown_menu`] lists [`DropdownItem`]s, some of which cannot be
//! picked now (mockup row 223's `.mi.dis`): such an entry is drawn in the
//! faint ink, takes no press and says why on hover; a heading groups the
//! entries under it (`.mh`). It has no keyboard selection, so nothing but a
//! press on an enabled entry picks one. Whether the list is open lives in
//! the surface's model; the field's press sends `on_toggle`, a press outside
//! sends `on_close`.

use iced::widget::text::Wrapping;
use iced::widget::tooltip::Position;
use iced::widget::{Column, Row, container};
use iced::{Alignment, Background, Border, Element, Length, Theme, Widget as _};
use signex_types::theme::ThemeTokens;
use signex_widgets::dropdown_style::GraphiteDropdown as _;
use signex_widgets::{Label, text};

use super::metrics::{FIELD_HEIGHT, FIELD_PAD_X};
use super::tooltip::tooltip;
use crate::panels::field_dropdown::FieldDropdown;
use crate::styles::tokens::resolve;
use crate::styles::{Radii, Spacing, TypeScale, ti};

const SP: Spacing = Spacing::DEFAULT;
const TS: TypeScale = TypeScale::DEFAULT;

/// The dropdown over `options` showing `selected`; a pick sends `on_select`.
pub fn dropdown<'a, T, M>(
    options: &'a [T],
    selected: Option<T>,
    on_select: Option<impl Fn(T) -> M + 'a>,
) -> Element<'a, M>
where
    T: Clone + PartialEq + std::fmt::Display + 'static,
    M: Clone + 'a,
{
    let list = iced::widget::pick_list(selected, options, |t: &T| t.to_string())
        .graphite()
        .padding(Spacing::DEFAULT.s)
        .width(Length::Fill);
    match on_select {
        Some(on_select) => list.on_select(on_select).boxed(),
        None => list.boxed(),
    }
}

/// One line of a [`dropdown_menu`].
pub enum DropdownItem<'a, T> {
    /// An entry; `reason` set means it cannot be picked now, and says why.
    Entry {
        value: T,
        label: Label<'a>,
        reason: Option<Label<'a>>,
    },
    /// A group heading over the entries after it.
    Heading(Label<'a>),
}

impl<'a, T> DropdownItem<'a, T> {
    /// An entry that can be picked.
    pub fn entry(value: T, label: impl Into<Label<'a>>) -> Self {
        Self::Entry {
            value,
            label: label.into(),
            reason: None,
        }
    }

    /// An entry that cannot be picked now, for `reason`.
    pub fn disabled(value: T, label: impl Into<Label<'a>>, reason: impl Into<Label<'a>>) -> Self {
        Self::Entry {
            value,
            label: label.into(),
            reason: Some(reason.into()),
        }
    }

    /// The value a press picks; `None` for a heading or an entry that
    /// cannot be picked.
    pub fn pickable(&self) -> Option<&T> {
        match self {
            Self::Entry {
                value,
                reason: None,
                ..
            } => Some(value),
            _ => None,
        }
    }

    /// Why the entry cannot be picked, its hover text.
    pub fn reason(&self) -> Option<&Label<'a>> {
        match self {
            Self::Entry { reason, .. } => reason.as_ref(),
            Self::Heading(_) => None,
        }
    }
}

/// What a [`dropdown_menu`] shows and sends.
pub struct DropdownMenu<'a, T, M> {
    pub items: Vec<DropdownItem<'a, T>>,
    /// The field's text: the picked entry.
    pub shown: Label<'a>,
    pub is_open: bool,
    pub on_toggle: M,
    pub on_close: M,
}

/// The field, and while open its list floating under it.
pub fn dropdown_menu<'a, T, M>(
    tokens: &ThemeTokens,
    menu: DropdownMenu<'a, T, M>,
    on_select: impl Fn(T) -> M + 'a,
) -> Element<'a, M>
where
    T: Clone + 'a,
    M: Clone + 'a,
{
    let DropdownMenu {
        items,
        shown,
        is_open,
        on_toggle,
        on_close,
    } = menu;
    let r = resolve(tokens);
    let face = Row::<Element<'a, M>>::new()
        .spacing(SP.s)
        .align_y(Alignment::Center)
        .push(
            container(
                text(shown)
                    .size(TS.body)
                    .color(ti(tokens.text))
                    .wrapping(Wrapping::None),
            )
            .width(Length::Fill)
            .clip(true)
            .boxed(),
        )
        .push(signex_widgets::chevron::chevron(is_open, TS.body, r.ink3).boxed());
    let field = signex_widgets::button(container(face).center_y(Length::Fill))
        .width(Length::Fill)
        .height(Length::Fixed(FIELD_HEIGHT))
        .padding([0.0, FIELD_PAD_X])
        .on_press(on_toggle)
        .style(field_style(tokens, is_open));
    if !is_open {
        return field.boxed();
    }
    FieldDropdown::new(field.boxed(), menu_list(tokens, items, on_select), SP.xs)
        .on_outside_press(on_close)
        .boxed()
}

/// The open list on its card: headings, entries that pick, entries that
/// cannot be picked (faint, inert, their reason on hover).
pub fn menu_list<'a, T, M>(
    tokens: &ThemeTokens,
    items: Vec<DropdownItem<'a, T>>,
    on_select: impl Fn(T) -> M + 'a,
) -> Element<'a, M>
where
    T: Clone + 'a,
    M: Clone + 'a,
{
    let r = resolve(tokens);
    let mut list = Column::<Element<'a, M>>::new().width(Length::Fill);
    for item in items {
        let line = match item {
            DropdownItem::Heading(label) => container(
                text(label)
                    .size(TS.section)
                    .color(r.ink3)
                    .wrapping(Wrapping::None),
            )
            .padding([SP.xs, SP.m])
            .boxed(),
            DropdownItem::Entry {
                value,
                label,
                reason: None,
            } => signex_widgets::button(text(label).size(TS.body).wrapping(Wrapping::None))
                .width(Length::Fill)
                .padding([SP.xs, SP.m])
                .on_press(on_select(value))
                .style(crate::styles::menu_item(tokens))
                .boxed(),
            DropdownItem::Entry {
                label,
                reason: Some(reason),
                ..
            } => {
                let line = Row::<Element<'a, M>>::new()
                    .push(
                        container(
                            text(label)
                                .size(TS.body)
                                .color(r.ink4)
                                .wrapping(Wrapping::None),
                        )
                        .width(Length::Fill)
                        .boxed(),
                    )
                    .push(
                        text(reason.clone())
                            .size(TS.caption)
                            .color(r.ink4)
                            .wrapping(Wrapping::None)
                            .boxed(),
                    );
                let line = container(line).padding([SP.xs, SP.m]).width(Length::Fill);
                tooltip(line.boxed(), reason, tokens, Position::Left)
            }
        };
        list = list.push(line);
    }
    container(list)
        .padding(SP.xs)
        .width(Length::Fill)
        .style(crate::styles::context_menu(tokens))
        .boxed()
}

/// The field's frame: the field fill, the border token, the accent edge
/// while its list is open.
fn field_style(
    tokens: &ThemeTokens,
    is_open: bool,
) -> impl Fn(&Theme, iced::widget::button::Status) -> iced::widget::button::Style + 'static {
    let r = resolve(tokens);
    let (fill, ink) = (r.field, ti(tokens.text));
    let edge = if is_open {
        ti(tokens.accent)
    } else {
        ti(tokens.border)
    };
    move |_: &Theme, _| iced::widget::button::Style {
        background: Some(Background::Color(fill)),
        text_color: ink,
        border: Border {
            width: 1.0,
            color: edge,
            radius: Radii::GRAPHITE.control.into(),
            ..Border::default()
        },
        ..iced::widget::button::Style::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::layout_probe::{lay_out_texts, messages_on_click, root_size};
    use signex_i18n::UserText;
    use signex_types::theme::{ThemeId, theme_tokens};

    #[derive(Debug, Clone, PartialEq)]
    struct Mode(&'static str);

    impl std::fmt::Display for Mode {
        fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            f.write_str(self.0)
        }
    }

    /// The closed field fills the width, live or inert.
    #[test]
    fn the_field_fills_the_width_live_or_inert() {
        let options = vec![Mode("Walk around"), Mode("Push")];
        let window = iced::Size::new(260.0, 40.0);
        for live in [true, false] {
            let on_select = live.then_some(|m: Mode| m.0);
            let field = dropdown(&options, Some(Mode("Push")), on_select);
            let size = root_size(field, window);
            assert!((size.width - window.width).abs() < 0.5, "live={live}");
            assert!(size.height > 0.0, "live={live}");
        }
    }

    fn items() -> Vec<DropdownItem<'static, u8>> {
        let u = |s: &'static str| UserText::new(s);
        vec![
            DropdownItem::entry(1, u("Walk around")),
            DropdownItem::entry(2, u("Push")),
            DropdownItem::Heading(u("Needs the new router").into()),
            DropdownItem::disabled(3, u("Hug and push"), u("Phase B")),
        ]
    }

    const WINDOW: iced::Size = iced::Size::new(300.0, 300.0);

    /// A disabled entry cannot be picked: it is not pickable as data, and a
    /// press on it sends nothing, while an enabled entry's press picks it.
    #[test]
    fn a_disabled_entry_is_not_selectable() {
        let list = items();
        let pickable: Vec<Option<&u8>> = list.iter().map(DropdownItem::pickable).collect();
        assert_eq!(pickable, [Some(&1), Some(&2), None, None]);
        for id in [ThemeId::GraphiteLight, ThemeId::GraphiteDark] {
            let t = theme_tokens(id);
            let pressed =
                |label: &str| messages_on_click(menu_list(&t, items(), |v| v), WINDOW, label);
            assert_eq!(pressed("Push"), vec![2], "{id:?}");
            assert!(pressed("Hug and push").is_empty(), "{id:?}");
            assert!(pressed("Needs the new router").is_empty(), "{id:?}");
        }
    }

    /// A disabled entry exposes its reason: as data, and drawn beside it.
    #[test]
    fn a_disabled_entry_exposes_its_reason() {
        let list = items();
        let reason = list[3].reason().map(|r| r.as_str().to_string());
        assert_eq!(reason.as_deref(), Some("Phase B"));
        assert!(list[0].reason().is_none());
        let t = theme_tokens(ThemeId::GraphiteLight);
        let laid = lay_out_texts(menu_list(&t, items(), |v| v), WINDOW);
        assert!(laid.iter().any(|l| l.text == "Phase B"));
        assert!(laid.iter().any(|l| l.text == "Hug and push"));
    }

    /// The closed menu field is one field high and full width, open or not
    /// pressable to open.
    #[test]
    fn the_menu_field_opens_on_a_press() {
        let t = theme_tokens(ThemeId::GraphiteDark);
        let field = |open: bool| {
            dropdown_menu(
                &t,
                DropdownMenu {
                    items: items(),
                    shown: UserText::new("Walk around").into(),
                    is_open: open,
                    on_toggle: 10u8,
                    on_close: 11u8,
                },
                |v| v,
            )
        };
        let size = root_size(field(false), iced::Size::new(260.0, 80.0));
        assert!((size.height - FIELD_HEIGHT).abs() < 0.5);
        let sent = messages_on_click(field(false), iced::Size::new(260.0, 80.0), "Walk around");
        assert_eq!(sent, vec![10]);
    }
}
