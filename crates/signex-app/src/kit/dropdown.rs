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

use super::metrics::{FIELD_HEIGHT, FIELD_PAD_X, menu_list_max_height};
use super::tooltip::tooltip;
use crate::panels::field_dropdown::FieldDropdown;
use crate::styles::tokens::resolve;
use crate::styles::{Radii, Spacing, TextScale, ti};

/// The scale a [`menu_list`] opens at under a view that is not given the
/// text scale yet: the range filter's add list, whose bar is still drawn at
/// the default size (#4084). Range filter only, remove with #4084;
/// `pub(crate)` because `pub(in ..)` cannot name a module outside `kit`.
pub(crate) const UNTHREADED_SCALE: TextScale = TextScale::DEFAULT;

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

/// The field, and while open its list floating under it, sized at `scale`.
pub fn dropdown_menu<'a, T, M>(
    tokens: &ThemeTokens,
    scale: TextScale,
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
    let (sp, ts) = (scale.spacing, scale.type_scale);
    let face = Row::<Element<'a, M>>::new()
        .spacing(sp.s)
        .align_y(Alignment::Center)
        .push(
            container(
                text(shown)
                    .size(ts.body)
                    .color(ti(tokens.text))
                    .wrapping(Wrapping::None),
            )
            .width(Length::Fill)
            .clip(true)
            .boxed(),
        )
        .push(signex_widgets::chevron::chevron(is_open, ts.body, r.ink3).boxed());
    let field = signex_widgets::button(container(face).center_y(Length::Fill))
        .width(Length::Fill)
        .height(Length::Fixed(FIELD_HEIGHT))
        .padding([0.0, FIELD_PAD_X])
        .on_press(on_toggle)
        .style(field_style(tokens, is_open));
    if !is_open {
        return field.boxed();
    }
    let measure = menu_measure(scale, &items);
    let list = menu_list(tokens, scale, items, on_select);
    FieldDropdown::new(field.boxed(), list, sp.xs)
        .card_measure(measure)
        .on_outside_press(on_close)
        .boxed()
}

/// The open list's lines at their natural width, padded as [`menu_list`]
/// pads them, for the card to grow to its widest line. Never drawn.
fn menu_measure<'a, T, M: 'a>(scale: TextScale, items: &[DropdownItem<'a, T>]) -> Element<'a, M> {
    let (sp, ts) = (scale.spacing, scale.type_scale);
    let mut lines = Column::<Element<'a, M>>::new();
    for item in items {
        let line: Element<'a, M> = match item {
            DropdownItem::Heading(label) => text(label.clone())
                .size(ts.section)
                .wrapping(Wrapping::None)
                .boxed(),
            DropdownItem::Entry { label, reason, .. } => {
                let mut line = Row::<Element<'a, M>>::new().push(
                    text(label.clone())
                        .size(ts.body)
                        .wrapping(Wrapping::None)
                        .boxed(),
                );
                if let Some(reason) = reason {
                    line = line.push(
                        text(reason.clone())
                            .size(ts.caption)
                            .wrapping(Wrapping::None)
                            .boxed(),
                    );
                }
                line.boxed()
            }
        };
        lines = lines.push(container(line).padding([sp.xs, sp.m]).boxed());
    }
    container(lines).padding(sp.xs).boxed()
}

/// The open list on its card, sized at `scale`: headings, entries that
/// pick, entries that cannot be picked (faint, inert, their reason on
/// hover). Past [`menu_list_max_height`] the rows scroll under the thin
/// floating bar; a list that fits is as tall as its rows and shows no bar.
pub fn menu_list<'a, T, M>(
    tokens: &ThemeTokens,
    scale: TextScale,
    items: Vec<DropdownItem<'a, T>>,
    on_select: impl Fn(T) -> M + 'a,
) -> Element<'a, M>
where
    T: Clone + 'a,
    M: Clone + 'a,
{
    let rows: Element<'a, M> = menu_rows(tokens, scale, items, on_select).boxed();
    let max = menu_list_max_height(scale);
    container(super::capped_scroll(tokens, rows, max))
        .padding(scale.spacing.xs)
        .width(Length::Fill)
        .style(crate::styles::context_menu(tokens))
        .boxed()
}

/// The rows of a [`menu_list`], one under the other.
fn menu_rows<'a, T, M>(
    tokens: &ThemeTokens,
    scale: TextScale,
    items: Vec<DropdownItem<'a, T>>,
    on_select: impl Fn(T) -> M + 'a,
) -> Column<Element<'a, M>>
where
    T: Clone + 'a,
    M: Clone + 'a,
{
    let r = resolve(tokens);
    let (sp, ts) = (scale.spacing, scale.type_scale);
    let mut list = Column::<Element<'a, M>>::new().width(Length::Fill);
    for item in items {
        let line = match item {
            DropdownItem::Heading(label) => container(
                text(label)
                    .size(ts.section)
                    .color(r.ink3)
                    .wrapping(Wrapping::None),
            )
            .padding([sp.xs, sp.m])
            .boxed(),
            DropdownItem::Entry {
                value,
                label,
                reason: None,
            } => signex_widgets::button(text(label).size(ts.body).wrapping(Wrapping::None))
                .width(Length::Fill)
                .padding([sp.xs, sp.m])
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
                                .size(ts.body)
                                .color(r.ink4)
                                .wrapping(Wrapping::None),
                        )
                        .width(Length::Fill)
                        .boxed(),
                    )
                    .push(
                        text(reason.clone())
                            .size(ts.caption)
                            .color(r.ink4)
                            .wrapping(Wrapping::None)
                            .boxed(),
                    );
                let line = container(line).padding([sp.xs, sp.m]).width(Length::Fill);
                tooltip(line.boxed(), reason, tokens, Position::Left)
            }
        };
        list = list.push(line);
    }
    list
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
    use crate::kit::metrics::menu_list_row_height;
    use crate::layout_probe::{
        draw_pixels, lay_out_scrollables, lay_out_texts, messages_on_click, root_size,
    };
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
    /// The lists here are drawn at the default text size.
    const SCALE: TextScale = TextScale::DEFAULT;
    const SP: Spacing = SCALE.spacing;
    /// The list cap and an entry row's height at [`SCALE`].
    const MAX_HEIGHT: f32 = menu_list_max_height(SCALE);
    const ROW_HEIGHT: f32 = menu_list_row_height(SCALE);

    /// A disabled entry cannot be picked: it is not pickable as data, and a
    /// press on it sends nothing, while an enabled entry's press picks it.
    #[test]
    fn a_disabled_entry_is_not_selectable() {
        let list = items();
        let pickable: Vec<Option<&u8>> = list.iter().map(DropdownItem::pickable).collect();
        assert_eq!(pickable, [Some(&1), Some(&2), None, None]);
        for id in [ThemeId::GraphiteLight, ThemeId::GraphiteDark] {
            let t = theme_tokens(id);
            let pressed = |label: &str| {
                messages_on_click(menu_list(&t, SCALE, items(), |v| v), WINDOW, label)
            };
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
        let laid = lay_out_texts(menu_list(&t, SCALE, items(), |v| v), WINDOW);
        assert!(laid.iter().any(|l| l.text == "Phase B"));
        assert!(laid.iter().any(|l| l.text == "Hug and push"));
    }

    /// `count` pickable entries, more than [`MAX_HEIGHT`] holds
    /// when `count` is large.
    fn many(count: u8) -> Vec<DropdownItem<'static, u8>> {
        (0..count)
            .map(|i| DropdownItem::entry(i, UserText::new(format!("Column {i}"))))
            .collect()
    }

    /// A list longer than the window could hold stops at the max height and
    /// scrolls: one scroller [`MAX_HEIGHT`] high over all the rows,
    /// the card that plus its padding.
    #[test]
    fn a_long_list_scrolls_at_the_max_height() {
        let tall = iced::Size::new(300.0, 2000.0);
        let t = theme_tokens(ThemeId::GraphiteDark);
        let scrolls = lay_out_scrollables(menu_list(&t, SCALE, many(40), |v| v), tall);
        assert_eq!(scrolls.len(), 1, "the rows sit in one scroller");
        let rows = &scrolls[0];
        assert!((rows.bounds.height - MAX_HEIGHT).abs() < 0.5, "{rows:?}");
        assert!(rows.content.height > MAX_HEIGHT + 100.0, "{rows:?}");
        let row = rows.content.height / 40.0;
        assert!(
            (row - ROW_HEIGHT).abs() < 0.25,
            "a row is {row} px, the cap counts {ROW_HEIGHT}: it would cut a row"
        );
        let card = root_size(menu_list(&t, SCALE, many(40), |v| v), tall);
        assert!((card.height - (MAX_HEIGHT + 2.0 * SP.xs)).abs() < 0.5);
    }

    /// An open `dropdown_menu` over `items`, its field `field_w` wide at the
    /// right of the window.
    fn open_dropdown<'a>(
        t: &ThemeTokens,
        items: Vec<DropdownItem<'a, u8>>,
        field_w: f32,
    ) -> Element<'a, u8> {
        let field = dropdown_menu(
            t,
            SCALE,
            DropdownMenu {
                items,
                shown: UserText::new("Column 0").into(),
                is_open: true,
                on_toggle: 100u8,
                on_close: 101u8,
            },
            |v| v,
        );
        Row::<Element<'a, u8>>::new()
            .width(Length::Fill)
            .push(iced::widget::Space::new().width(Length::Fill).boxed())
            .push(container(field).width(Length::Fixed(field_w)).boxed())
            .boxed()
    }

    /// An open dropdown whose list is longer than the cap, as it is shown:
    /// the card floats under the field through its overlay, as wide as the
    /// field (not unbounded), no taller than the cap and its padding, and its
    /// scroller, bar included, lies inside the window. Every entry spans the
    /// card inside its padding, and a press on one picks it.
    #[test]
    fn an_open_long_dropdown_floats_a_capped_card_inside_the_window() {
        const FIELD_W: f32 = 200.0;
        let window = iced::Size::new(600.0, 500.0);
        let t = theme_tokens(ThemeId::GraphiteLight);
        let open = || open_dropdown(&t, many(40), FIELD_W);
        let texts = crate::layout_probe::lay_out_overlay_texts(open(), window);
        let picked =
            crate::layout_probe::messages_on_overlay_click(open(), window, "Column 3", &texts);
        assert_eq!(picked, vec![3], "a press on an entry picks it");
        let frames = crate::layout_probe::lay_out_overlay_frames(open(), window);
        let card = frames.first().copied().expect("the open card");
        assert!(card.width.is_finite(), "card {card:?}");
        assert!((card.width - FIELD_W).abs() < 0.5, "card {card:?}");
        let entries: Vec<_> = (frames.iter())
            .filter(|f| (f.height - ROW_HEIGHT).abs() < 0.5)
            .collect();
        assert_eq!(entries.len(), 40, "{frames:#?}");
        for entry in entries {
            assert!(
                (entry.width - (card.width - 2.0 * SP.xs)).abs() < 0.5,
                "entry {entry:?} in card {card:?}"
            );
        }
        assert!(
            card.x >= 0.0 && card.x + card.width <= window.width,
            "{card:?}"
        );
        assert!(
            card.height <= MAX_HEIGHT + 2.0 * SP.xs + 0.5,
            "card {card:?}"
        );
        let scrolls = crate::layout_probe::lay_out_overlay_scrollables(open(), window);
        assert_eq!(scrolls.len(), 1, "{scrolls:?}");
        let rows = scrolls[0].bounds;
        assert!(
            rows.x >= 0.0 && rows.x + rows.width <= window.width,
            "{rows:?}"
        );
        assert!(
            rows.y >= 0.0 && rows.y + rows.height <= window.height,
            "{rows:?}"
        );
        assert!((rows.height - MAX_HEIGHT).abs() < 0.5, "{rows:?}");
    }

    /// A field narrower than the longest entry opens a card wide enough for
    /// it: the card is at least the label plus the row and card padding,
    /// the label ends inside its entry, the card's right edge stays on the
    /// field's, and the card stays in the window.
    #[test]
    fn a_narrow_field_opens_a_card_as_wide_as_its_longest_entry() {
        const FIELD_W: f32 = 60.0;
        const LONG: &str = "Maximum junction temperature (°C)";
        let window = iced::Size::new(600.0, 500.0);
        let t = theme_tokens(ThemeId::GraphiteDark);
        let list = || {
            vec![
                DropdownItem::entry(1u8, UserText::new("Short")),
                DropdownItem::entry(2u8, UserText::new(LONG)),
            ]
        };
        let open = || open_dropdown(&t, list(), FIELD_W);
        let texts = crate::layout_probe::lay_out_overlay_texts(open(), window);
        let label = crate::layout_probe::find(&texts, LONG).bounds;
        let frames = crate::layout_probe::lay_out_overlay_frames(open(), window);
        let card = frames.first().copied().expect("the open card");
        assert!(
            card.width + 0.5 >= label.width + 2.0 * (SP.m + SP.xs),
            "card {card:?} for label {label:?}"
        );
        assert!(card.width > FIELD_W, "card {card:?}");
        assert!(
            label.x + label.width <= card.x + card.width - SP.xs - SP.m + 0.5,
            "label {label:?} runs past its entry in card {card:?}"
        );
        assert!(
            card.x >= 0.0 && card.x + card.width <= window.width,
            "{card:?}"
        );
        assert!(
            (card.x + card.width - window.width).abs() < 0.5,
            "the card's right edge {card:?} is not the field's ({})",
            window.width
        );
        let picked = crate::layout_probe::messages_on_overlay_click(open(), window, LONG, &texts);
        assert_eq!(picked, vec![2]);
    }

    /// The card also grows to its widest line when that line is a disabled
    /// entry (its label and its reason side by side) or a heading: at least
    /// that line's text plus the row and card padding.
    #[test]
    fn a_narrow_field_opens_a_card_as_wide_as_a_reason_line_or_a_heading() {
        const FIELD_W: f32 = 60.0;
        const LABEL: &str = "Hug and push";
        const REASON: &str = "Needs the router of the next release";
        const HEADING: &str = "Modes that need the router of the next release";
        let window = iced::Size::new(600.0, 500.0);
        let t = theme_tokens(ThemeId::GraphiteLight);
        let u = |s: &'static str| UserText::new(s);
        let reason_list = || {
            vec![
                DropdownItem::entry(1u8, u("Short")),
                DropdownItem::disabled(2u8, u(LABEL), u(REASON)),
            ]
        };
        let heading_list = || {
            vec![
                DropdownItem::Heading(u(HEADING).into()),
                DropdownItem::entry(1u8, u("Short")),
            ]
        };
        type MakeList<'a> = &'a dyn Fn() -> Vec<DropdownItem<'static, u8>>;
        let cases: [(&str, &[&str], MakeList<'_>); 2] = [
            ("reason", &[LABEL, REASON], &reason_list),
            ("heading", &[HEADING], &heading_list),
        ];
        for (case, line, items) in cases {
            let open = || open_dropdown(&t, items(), FIELD_W);
            let texts = crate::layout_probe::lay_out_overlay_texts(open(), window);
            let text_width: f32 = (line.iter())
                .map(|s| crate::layout_probe::find(&texts, s).bounds.width)
                .sum();
            let frames = crate::layout_probe::lay_out_overlay_frames(open(), window);
            let card = frames.first().copied().expect("the open card");
            assert!(
                card.width + 0.5 >= text_width + 2.0 * (SP.m + SP.xs),
                "{case}: card {card:?} for a {text_width} px line"
            );
            assert!(
                (card.x + card.width - window.width).abs() < 0.5,
                "{case}: the card's right edge {card:?} is not the field's"
            );
        }
    }

    /// A list that fits looks exactly as the plain padded column of rows it
    /// was before lists scrolled: same size, same text places, same pixels,
    /// and its scroller has nothing to scroll.
    #[test]
    fn a_short_list_keeps_its_size_and_look() {
        for id in [ThemeId::GraphiteLight, ThemeId::GraphiteDark] {
            let t = theme_tokens(id);
            let plain = || {
                container(menu_rows(&t, SCALE, items(), |v| v))
                    .padding(SP.xs)
                    .width(Length::Fill)
                    .style(crate::styles::context_menu(&t))
                    .boxed()
            };
            let list = || menu_list(&t, SCALE, items(), |v| v);
            assert_eq!(
                root_size(list(), WINDOW),
                root_size(plain(), WINDOW),
                "{id:?}"
            );
            assert_eq!(
                lay_out_texts(list(), WINDOW),
                lay_out_texts(plain(), WINDOW)
            );
            assert!(
                draw_pixels(list(), WINDOW) == draw_pixels(plain(), WINDOW),
                "{id:?}: a short list is drawn as before"
            );
            let scrolls = lay_out_scrollables(list(), WINDOW);
            assert_eq!(scrolls.len(), 1, "{id:?}");
            assert!(
                (scrolls[0].bounds.height - scrolls[0].content.height).abs() < 0.5,
                "{id:?}: {:?}",
                scrolls[0]
            );
        }
    }

    /// The closed menu field is one field high and full width, open or not
    /// pressable to open.
    #[test]
    fn the_menu_field_opens_on_a_press() {
        let t = theme_tokens(ThemeId::GraphiteDark);
        let field = |open: bool| {
            dropdown_menu(
                &t,
                SCALE,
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

    /// At the largest Text size the closed field keeps its height, and its
    /// face, the text line and the chevron, fits inside it less the 1 px
    /// border above and below.
    #[test]
    fn the_face_fits_the_field_at_the_largest_text_size() {
        let largest = TextScale::from_base(f32::from(crate::text_size::TEXT_SIZE_MAX_PX));
        let room = FIELD_HEIGHT - 2.0;
        let chevron = signex_widgets::chevron::side(largest.type_scale.body);
        assert!(chevron <= room, "chevron {chevron} px in {room} px");
        let t = theme_tokens(ThemeId::GraphiteLight);
        let field = || {
            dropdown_menu(
                &t,
                largest,
                DropdownMenu {
                    items: items(),
                    shown: UserText::new("Walk around").into(),
                    is_open: false,
                    on_toggle: 10u8,
                    on_close: 11u8,
                },
                |v| v,
            )
        };
        let window = iced::Size::new(260.0, 80.0);
        let size = root_size(field(), window);
        assert!((size.height - FIELD_HEIGHT).abs() < 0.5, "{size:?}");
        let laid = lay_out_texts(field(), window);
        let line = crate::layout_probe::find(&laid, "Walk around").bounds;
        assert!(
            line.height >= largest.type_scale.body,
            "the face text is set at the largest size: {line:?}"
        );
        assert!(
            line.height <= room + 0.01,
            "text line {line:?} in {room} px"
        );
    }
}
