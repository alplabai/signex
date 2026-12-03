//! The unit menu of a measurement slot (mockup row 139): the slot's right
//! segment, opening a list of unit glyphs with their names as muted
//! captions, under the unit's prefixes when it takes them. A current entry
//! is an accent row with a check mark. Every prefix and unit choice of the
//! library surfaces is this menu: the Edit Component dialog, the component
//! editor's Parameters tab and both range filters (#2573).

use iced::widget::{Column, Space, container, row, scrollable};
use iced::{Alignment, Background, Border, Element, Length, Theme, Widget as _};
use iced_aw::DropDown;
use iced_aw::drop_down::Alignment as DropAlignment;
use signex_i18n::{I18n, MessageId, UserText, ids, t};
use signex_types::quantity::{SiPrefix, Unit};
use signex_types::theme::ThemeTokens;
use signex_widgets::chevron::chevron;
use signex_widgets::press_outside::PressOutside;
use signex_widgets::{button, text, theme_ext};

use super::prefix_choice::{effective_prefix, prefix_choices, prefixed_glyph};
use super::unit_choice::{UnitChoice, unit_choices};

const TS: crate::styles::TypeScale = crate::styles::TypeScale::DEFAULT;
const SP: crate::styles::Spacing = crate::styles::Spacing::DEFAULT;

/// Width of the open list, in em of the body size.
const LIST_WIDTH_EM: f32 = 11.5;

/// The muted name of a menu entry. `None` for a unit whose glyph already
/// reads as its name (`%`, `ppm/°C`, `V/µs`, `AWG`).
pub(crate) fn unit_caption(choice: Option<&Unit>) -> Option<MessageId> {
    match choice {
        None => Some(ids::LIBRARY_UNIT_NAME_NONE),
        Some(Unit::Ohm) => Some(ids::LIBRARY_UNIT_NAME_OHM),
        Some(Unit::Farad) => Some(ids::LIBRARY_UNIT_NAME_FARAD),
        Some(Unit::Henry) => Some(ids::LIBRARY_UNIT_NAME_HENRY),
        Some(Unit::Volt) => Some(ids::LIBRARY_UNIT_NAME_VOLT),
        Some(Unit::Ampere) => Some(ids::LIBRARY_UNIT_NAME_AMPERE),
        Some(Unit::Watt) => Some(ids::LIBRARY_UNIT_NAME_WATT),
        Some(Unit::Hertz) => Some(ids::LIBRARY_UNIT_NAME_HERTZ),
        Some(_) => None,
    }
}

/// What the menu shows, and its open and dismiss events. Esc is not wired
/// here: the app's Esc ladder closes the menu, so the same key cannot also
/// cancel the dialog behind it.
pub(crate) struct UnitMenu<M> {
    pub selected: Option<Unit>,
    /// Whether the Unit section offers "no unit".
    pub offers_no_unit: bool,
    pub is_open: bool,
    pub on_open: M,
    pub on_dismiss: M,
    /// The parameter the menu sets ("Resistance"): the list's header
    /// (mockup row 139). `None` for a menu with no parameter to name.
    pub title: Option<String>,
}

/// The parameter header at the top of the open list, in ink.
fn title_row<'a, M: 'a>(title: String, tokens: &ThemeTokens) -> Element<'a, M> {
    container(
        text(UserText::new(title))
            .size(TS.body)
            .color(theme_ext::text_primary(tokens))
            .font(iced::Font {
                weight: iced::font::Weight::Medium,
                ..signex_widgets::ui_font::regular()
            }),
    )
    .padding([SP.xs, SP.s + SP.xs])
    .boxed()
}

/// The menu. `on_pick` gets the unit's canonical token, or an empty string
/// for "no unit".
pub(crate) fn unit_menu<'a, M: Clone + 'a>(
    menu: UnitMenu<M>,
    on_pick: impl Fn(String) -> M,
    tokens: &ThemeTokens,
    i18n: &I18n,
) -> Element<'a, M> {
    let current = UnitChoice(menu.selected.clone());
    let label = current.to_string();
    let rows = unit_rows(&current, menu.offers_no_unit, &on_pick, tokens, i18n);
    let body = Column::new().extend(rows);
    dropdown(menu, label, body, tokens)
}

/// The one control of a measurement (mockup row 139). A unit that takes
/// prefixes shows them joined on the face (`kΩ`), and its list holds the
/// prefixes, then the units. Any other unit gets the plain [`unit_menu`].
pub(crate) fn measurement_menu<'a, M: Clone + 'a>(
    menu: UnitMenu<M>,
    prefix: SiPrefix,
    on_prefix: impl Fn(SiPrefix) -> M,
    on_pick: impl Fn(String) -> M,
    tokens: &ThemeTokens,
    i18n: &I18n,
) -> Element<'a, M> {
    let Some(unit) = menu.selected.clone().filter(Unit::takes_prefix) else {
        return unit_menu(menu, on_pick, tokens, i18n);
    };
    let prefix = effective_prefix(&unit, prefix);
    let rows = UnitRows {
        offers_no_unit: menu.offers_no_unit,
        on_pick: &on_pick,
    };
    let body = prefix_and_unit_rows(&unit, prefix, &on_prefix, rows, tokens, i18n);
    dropdown(menu, prefixed_glyph(prefix, &unit), body, tokens)
}

/// The same menu for a row whose unit is fixed (mockup row 139): only the
/// Prefix section. `None` for a unit that takes no prefix.
pub(crate) fn prefix_menu<'a, M: Clone + 'a>(
    menu: UnitMenu<M>,
    prefix: SiPrefix,
    on_prefix: impl Fn(SiPrefix) -> M,
    tokens: &ThemeTokens,
    i18n: &I18n,
) -> Option<Element<'a, M>> {
    let unit = menu.selected.clone().filter(Unit::takes_prefix)?;
    let prefix = effective_prefix(&unit, prefix);
    let body = prefix_rows(&unit, Some(prefix), None, &on_prefix, tokens, i18n);
    Some(dropdown(menu, prefixed_glyph(prefix, &unit), body, tokens))
}

/// [`prefix_menu`] for a range filter bound of the Components panel: the
/// Prefix section starts with "Any prefix" (`None`, mockup row 52), which
/// compares the number a value displays in whatever prefix.
pub(crate) fn filter_prefix_menu<'a, M: Clone + 'a>(
    menu: UnitMenu<M>,
    prefix: Option<SiPrefix>,
    on_prefix: impl Fn(Option<SiPrefix>) -> M,
    tokens: &ThemeTokens,
    i18n: &I18n,
) -> Option<Element<'a, M>> {
    let unit = menu.selected.clone().filter(Unit::takes_prefix)?;
    let prefix = prefix.map(|p| effective_prefix(&unit, p));
    let body = filter_prefix_rows(&unit, prefix, &on_prefix, tokens, i18n);
    let label = prefix.map_or_else(
        || i18n.message_plain(ids::PANELS_COMPONENTS_ANY_PREFIX, &[]),
        |p| prefixed_glyph(p, &unit),
    );
    Some(dropdown(menu, label, body, tokens))
}

/// The face labelled `label` over the open list of `body`.
fn dropdown<'a, M: Clone + 'a>(
    menu: UnitMenu<M>,
    label: String,
    body: Column<Element<'a, M>>,
    tokens: &ThemeTokens,
) -> Element<'a, M> {
    let body = match menu.title {
        Some(title) => Column::new()
            .push(title_row(title, tokens))
            .push(body.boxed()),
        None => body,
    };
    let face = face(label, menu.is_open, menu.on_open, tokens);
    let list = list(body, tokens);
    // A press anywhere off the list closes it, the face included: the face
    // sends nothing while open, so that press cannot reopen it on release.
    let list = PressOutside::new(list, Some(menu.on_dismiss)).boxed();
    DropDown::new(face, list, menu.is_open)
        .width(Length::Shrink)
        .alignment(DropAlignment::Bottom)
        .opens_above_when_short(true)
        .offset(SP.xs)
        .boxed()
}

fn mono() -> iced::Font {
    crate::fonts::iced_font_for_family(crate::fonts::CHROME_MONO_FONT)
}

/// The closed control: the label and a down chevron, with the accent ring
/// while open. The slot draws the border otherwise.
fn face<'a, M: Clone + 'a>(
    label: String,
    is_open: bool,
    on_open: M,
    tokens: &ThemeTokens,
) -> Element<'a, M> {
    let r = crate::styles::tokens::resolve(tokens);
    let (ink, ink3, accent) = (
        theme_ext::text_primary(tokens),
        r.ink3,
        theme_ext::accent(tokens),
    );
    let radius = crate::styles::Radii::GRAPHITE.control;
    let label = row![
        text(UserText::new(label))
            .size(TS.body)
            .font(mono())
            .color(ink),
        Space::new().width(Length::Fill),
        chevron(true, TS.body, ink3),
    ]
    .align_y(Alignment::Center);
    button(label)
        .width(Length::Fill)
        .padding([SP.xs + SP.xs, SP.s + SP.xs])
        .on_press_maybe((!is_open).then_some(on_open))
        .style(move |_: &Theme, _| iced::widget::button::Style {
            background: None,
            text_color: ink,
            border: Border {
                width: if is_open { 1.0 } else { 0.0 },
                color: accent,
                radius: iced::border::right(radius),
                ..Border::default()
            },
            ..iced::widget::button::Style::default()
        })
        .boxed()
}

/// A muted section heading of the open list.
fn heading<'a, M: 'a>(id: MessageId, tokens: &ThemeTokens, i18n: &I18n) -> Element<'a, M> {
    let ink3 = crate::styles::tokens::resolve(tokens).ink3;
    container(text(t!(i18n, id)).size(TS.caption).color(ink3))
        .padding([SP.xs, SP.s + SP.xs])
        .boxed()
}

/// The "Unit" heading and its entries, the current one marked.
fn unit_rows<'a, M: Clone + 'a>(
    current: &UnitChoice,
    offers_no_unit: bool,
    on_pick: &impl Fn(String) -> M,
    tokens: &ThemeTokens,
    i18n: &I18n,
) -> Vec<Element<'a, M>> {
    let rows = unit_choices(offers_no_unit).into_iter().map(|choice| {
        let token = choice.0.as_ref().map_or("", Unit::token).to_string();
        let caption = unit_caption(choice.0.as_ref());
        let is_current = choice == *current;
        let look = EntryLook {
            label: choice.to_string(),
            caption,
            is_current,
        };
        entry(look, on_pick(token), tokens, i18n)
    });
    std::iter::once(heading(ids::LIBRARY_EDIT_ROW_UNIT, tokens, i18n))
        .chain(rows)
        .collect()
}

/// The "Prefix" heading, `leading` (a filter's "Any prefix") and the
/// prefix entries, the current one marked. A prefix reads joined to the
/// unit, so "no prefix" is a plain `Ω`.
fn prefix_rows<'a, M: Clone + 'a>(
    unit: &Unit,
    prefix: Option<SiPrefix>,
    leading: Option<Element<'a, M>>,
    on_prefix: &impl Fn(SiPrefix) -> M,
    tokens: &ThemeTokens,
    i18n: &I18n,
) -> Column<Element<'a, M>> {
    let prefixes = prefix_choices(unit).into_iter().map(|choice| {
        let look = EntryLook {
            label: choice.to_string(),
            caption: None,
            is_current: Some(choice.prefix) == prefix,
        };
        entry(look, on_prefix(choice.prefix), tokens, i18n)
    });
    Column::new()
        .push(heading(ids::LIBRARY_EDIT_ROW_PREFIX, tokens, i18n))
        .extend(leading)
        .extend(prefixes)
}

/// The Prefix section of a filter bound: "Any prefix" (`None`), then the
/// unit's prefixes.
fn filter_prefix_rows<'a, M: Clone + 'a>(
    unit: &Unit,
    prefix: Option<SiPrefix>,
    on_prefix: &impl Fn(Option<SiPrefix>) -> M,
    tokens: &ThemeTokens,
    i18n: &I18n,
) -> Column<Element<'a, M>> {
    let any = EntryLook {
        label: i18n.message_plain(ids::PANELS_COMPONENTS_ANY_PREFIX, &[]),
        caption: None,
        is_current: prefix.is_none(),
    };
    let any = entry(any, on_prefix(None), tokens, i18n);
    let on_one = |p: SiPrefix| on_prefix(Some(p));
    prefix_rows(unit, prefix, Some(any), &on_one, tokens, i18n)
}

/// What the Unit section of a joined list offers and sends.
struct UnitRows<'f, F> {
    offers_no_unit: bool,
    on_pick: &'f F,
}

/// The "Prefix" section, then the "Unit" section, each marking its current
/// entry.
fn prefix_and_unit_rows<'a, M: Clone + 'a, F: Fn(String) -> M>(
    unit: &Unit,
    prefix: SiPrefix,
    on_prefix: &impl Fn(SiPrefix) -> M,
    rows: UnitRows<'_, F>,
    tokens: &ThemeTokens,
    i18n: &I18n,
) -> Column<Element<'a, M>> {
    let current = UnitChoice(Some(unit.clone()));
    let units = unit_rows(&current, rows.offers_no_unit, rows.on_pick, tokens, i18n);
    prefix_rows(unit, Some(prefix), None, on_prefix, tokens, i18n).extend(units)
}

/// The open list around its sections.
fn list<'a, M: Clone + 'a>(body: Column<Element<'a, M>>, tokens: &ThemeTokens) -> Element<'a, M> {
    let body = body.width(Length::Fill);
    // Scrolls when neither side of the row has room for the whole list.
    let body = scrollable(body)
        .direction(crate::styles::scrollbar::thin_vertical())
        .style(crate::styles::scrollbar::scrollbar_style(tokens));
    container(body)
        .width(TS.body * LIST_WIDTH_EM)
        .padding(SP.xs)
        .style(crate::styles::context_menu(tokens))
        .boxed()
}

/// What one list entry shows.
struct EntryLook {
    label: String,
    caption: Option<MessageId>,
    is_current: bool,
}

/// One entry: glyph on the left; muted name and the current mark right.
fn entry<'a, M: Clone + 'a>(
    look: EntryLook,
    on_press: M,
    tokens: &ThemeTokens,
    i18n: &I18n,
) -> Element<'a, M> {
    let EntryLook {
        label,
        caption,
        is_current,
    } = look;
    let r = crate::styles::tokens::resolve(tokens);
    let ink = if is_current {
        r.selected_ink
    } else {
        theme_ext::text_primary(tokens)
    };
    let mut line = row![
        text(UserText::new(label))
            .size(TS.body)
            .font(mono())
            .color(ink),
        Space::new().width(Length::Fill),
    ]
    .spacing(SP.s)
    .align_y(Alignment::Center);
    if let Some(id) = caption {
        let caption_ink = if is_current {
            r.selected_ink_muted
        } else {
            r.ink3
        };
        line = line.push(
            text(t!(i18n, id))
                .size(TS.caption)
                .color(caption_ink)
                .boxed(),
        );
    }
    if is_current {
        // A mark, not language.
        let mark = "\u{2713}";
        line = line.push(
            text(UserText::new(mark))
                .size(TS.caption)
                .color(ink)
                .boxed(),
        );
    }
    let soft = r.selected;
    let idle = crate::styles::menu_item(tokens);
    button(line)
        .width(Length::Fill)
        .padding([SP.xs, SP.s + SP.xs])
        .on_press(on_press)
        .style(move |theme: &Theme, status| {
            let mut style = idle(theme, status);
            if is_current {
                style.background = Some(Background::Color(soft));
            }
            style.border.radius = crate::styles::Radii::GRAPHITE.control.into();
            style
        })
        .boxed()
}

#[cfg(test)]
mod tests {
    use super::*;
    use iced::advanced::shell::{Bus, Waker};
    use iced::{Point, Size, mouse};
    use iced_runtime::UserInterface;
    use iced_runtime::user_interface::Cache;

    /// Mockup row 139: the units with a name carry it as a caption, "—"
    /// reads "no unit", and a glyph that is its own name has none.
    #[test]
    fn the_menu_captions_name_the_units() {
        let i18n = I18n::en_us();
        let name = |u: Option<Unit>| unit_caption(u.as_ref()).map(|id| t!(i18n, id).to_string());
        assert_eq!(name(None).as_deref(), Some("no unit"));
        assert_eq!(name(Some(Unit::Ohm)).as_deref(), Some("ohm"));
        assert_eq!(name(Some(Unit::Farad)).as_deref(), Some("farad"));
        assert_eq!(name(Some(Unit::Henry)).as_deref(), Some("henry"));
        assert_eq!(name(Some(Unit::Volt)).as_deref(), Some("volt"));
        assert_eq!(name(Some(Unit::Ampere)).as_deref(), Some("ampere"));
        assert_eq!(name(Some(Unit::Watt)).as_deref(), Some("watt"));
        assert_eq!(name(Some(Unit::Percent)), None);
        assert_eq!(name(Some(Unit::PpmPerKelvin)), None);
    }

    /// The slot of a fixed unit is the measurement menu's Prefix section,
    /// and there is none where the unit takes no prefix.
    #[test]
    fn a_fixed_unit_has_a_prefix_menu_only_where_it_takes_a_prefix() {
        let tokens = signex_types::theme::theme_tokens(signex_types::theme::ThemeId::GraphiteLight);
        let i18n = I18n::en_us();
        let segment = |unit: Unit, prefix: SiPrefix| {
            let menu = UnitMenu {
                selected: Some(unit),
                offers_no_unit: true,
                is_open: false,
                on_open: SiPrefix::One,
                on_dismiss: SiPrefix::One,
                title: None,
            };
            prefix_menu(menu, prefix, |p| p, &tokens, &i18n)
        };
        assert!(segment(Unit::Ohm, SiPrefix::Kilo).is_some());
        assert!(segment(Unit::Percent, SiPrefix::One).is_none());
    }

    #[derive(Debug, Clone, PartialEq)]
    enum Hit {
        Opened,
        Dismissed,
        Picked(String),
    }

    const WINDOW: Size = Size::new(400.0, 480.0);

    /// What a click at height `y` publishes with the open menu's face at
    /// the top of the window, or at the bottom when `is_low`.
    fn clicked(is_low: bool, y: f32) -> Vec<Hit> {
        let tokens = signex_types::theme::theme_tokens(signex_types::theme::ThemeId::GraphiteLight);
        let i18n = I18n::en_us();
        let menu = UnitMenu {
            selected: Some(Unit::Ohm),
            offers_no_unit: true,
            is_open: true,
            on_open: Hit::Opened,
            on_dismiss: Hit::Dismissed,
            title: None,
        };
        let menu = unit_menu(menu, Hit::Picked, &tokens, &i18n);
        let gap = Space::new().height(Length::Fill).boxed();
        let page: Element<'_, Hit> = if is_low {
            Column::new().push(gap).push(menu).boxed()
        } else {
            Column::new().push(menu).push(gap).boxed()
        };
        click_through_overlays(page, y)
    }

    /// What a click at height `y` publishes, open overlays included.
    fn click_through_overlays<M>(page: Element<'_, M>, y: f32) -> Vec<M> {
        let mut renderer = crate::layout_probe::headless_renderer();
        let mut ui = UserInterface::build(page, WINDOW, Cache::default(), &mut renderer);
        let mut bus = Bus::new();
        let at = Point::new(WINDOW.width / 2.0, y);
        let events = [
            mouse::Event::CursorMoved { position: at },
            mouse::Event::ButtonPressed(mouse::Button::Left),
            mouse::Event::ButtonReleased(mouse::Button::Left),
        ]
        .map(iced::Event::Mouse);
        for event in events {
            let _ = ui.update(
                &iced::window::Headless,
                &Waker::noop(),
                std::slice::from_ref(&event),
                mouse::Cursor::Available(at),
                &mut renderer,
                &mut bus,
            );
        }
        bus.drain().map(|(hit, _)| hit).collect()
    }

    fn is_pick(hits: &[Hit]) -> bool {
        matches!(hits, [Hit::Picked(_)])
    }

    /// On a low row the list opens above its face at full height, where the
    /// room below would leave a sliver.
    #[test]
    fn the_menu_of_a_low_row_opens_above_it() {
        assert!(is_pick(&clicked(true, WINDOW.height - 80.0)));
        assert!(is_pick(&clicked(true, WINDOW.height - 160.0)));
    }

    #[test]
    fn the_menu_of_a_high_row_still_opens_below_it() {
        assert!(is_pick(&clicked(false, 80.0)));
        assert_eq!(clicked(false, WINDOW.height - 10.0), vec![Hit::Dismissed]);
    }

    #[derive(Debug, Clone, PartialEq)]
    enum Pick {
        Prefix(SiPrefix),
        Unit(String),
    }

    const TALL: Size = Size::new(400.0, 1200.0);

    fn kilo_ohm_list(i18n: &I18n) -> Element<'static, Pick> {
        let tokens = signex_types::theme::theme_tokens(signex_types::theme::ThemeId::GraphiteLight);
        let rows = UnitRows {
            offers_no_unit: true,
            on_pick: &Pick::Unit,
        };
        let body = prefix_and_unit_rows(
            &Unit::Ohm,
            SiPrefix::Kilo,
            &Pick::Prefix,
            rows,
            &tokens,
            i18n,
        );
        list(body, &tokens)
    }

    /// Mockup row 139: prefixes, then units, under two headings, with the
    /// unit captions and one mark on the prefix and one on the unit.
    #[test]
    fn the_list_holds_prefixes_then_units_with_both_marked() {
        let i18n = I18n::en_us();
        let texts: Vec<String> = crate::layout_probe::lay_out_texts(kilo_ohm_list(&i18n), TALL)
            .into_iter()
            .map(|t| t.text)
            .collect();
        let at = |wanted: &str| texts.iter().position(|t| t == wanted).expect(wanted);
        assert_eq!(at("Prefix"), 0, "{texts:?}");
        assert_eq!(&texts[1..3], ["mΩ", "Ω"], "{texts:?}");
        assert_eq!(texts[3], "kΩ", "{texts:?}");
        assert_eq!(texts[4], "\u{2713}", "the current prefix: {texts:?}");
        assert!(at("GΩ") < at("Unit"), "{texts:?}");
        assert_eq!(texts[at("Unit") + 1], "\u{2014}", "{texts:?}");
        assert_eq!(texts[at("ohm") - 1], "Ω", "{texts:?}");
        assert_eq!(texts[at("ohm") + 1], "\u{2713}", "the unit: {texts:?}");
        assert!(texts.contains(&"farad".to_string()), "{texts:?}");
        let marks = texts.iter().filter(|t| *t == "\u{2713}").count();
        assert_eq!(marks, 2, "{texts:?}");
    }

    #[test]
    fn a_prefix_and_a_unit_entry_each_send_their_own_pick() {
        let i18n = I18n::en_us();
        let prefix = crate::layout_probe::messages_on_click(kilo_ohm_list(&i18n), TALL, "MΩ");
        assert_eq!(prefix, vec![Pick::Prefix(SiPrefix::Mega)]);
        let unit = crate::layout_probe::messages_on_click(kilo_ohm_list(&i18n), TALL, "farad");
        assert_eq!(unit, vec![Pick::Unit("F".into())]);
    }

    /// The menu's list is the plain unit list for a unit with no prefixes.
    #[test]
    fn a_unit_with_no_prefix_has_no_prefix_section() {
        let tokens = signex_types::theme::theme_tokens(signex_types::theme::ThemeId::GraphiteLight);
        let i18n = I18n::en_us();
        let current = UnitChoice(Some(Unit::Percent));
        let rows = unit_rows(&current, true, &Pick::Unit, &tokens, &i18n);
        let element = list(Column::new().extend(rows), &tokens);
        let texts = crate::layout_probe::lay_out_texts(element, TALL);
        assert!(texts.iter().all(|t| t.text != "Prefix"));
        assert_eq!(texts[0].text, "Unit");
    }

    /// Mockup row 139, decided 2026-11-23: a fixed unit's list is the Prefix
    /// section alone, with the current prefix marked.
    #[test]
    fn a_fixed_unit_list_holds_only_the_prefixes_with_the_current_marked() {
        let tokens = signex_types::theme::theme_tokens(signex_types::theme::ThemeId::GraphiteLight);
        let i18n = I18n::en_us();
        let body = prefix_rows(
            &Unit::Ohm,
            Some(SiPrefix::Kilo),
            None,
            &Pick::Prefix,
            &tokens,
            &i18n,
        );
        let texts: Vec<String> = crate::layout_probe::lay_out_texts(list(body, &tokens), TALL)
            .into_iter()
            .map(|t| t.text)
            .collect();
        let expected = ["Prefix", "mΩ", "Ω", "kΩ", "\u{2713}", "MΩ", "GΩ"];
        assert_eq!(texts, expected);
    }

    /// The real open menu stops after the prefixes: where the joined list
    /// would hold its unit entries, a press is off the list and dismisses.
    #[test]
    fn the_open_prefix_menu_ends_after_its_prefixes() {
        let tokens = signex_types::theme::theme_tokens(signex_types::theme::ThemeId::GraphiteLight);
        let i18n = I18n::en_us();
        let click = |y: f32| {
            let menu = UnitMenu {
                selected: Some(Unit::Ohm),
                offers_no_unit: true,
                is_open: true,
                on_open: Pick::Unit("opened".into()),
                on_dismiss: Pick::Unit("dismissed".into()),
                title: None,
            };
            let menu = prefix_menu(menu, SiPrefix::Kilo, Pick::Prefix, &tokens, &i18n)
                .expect("ohm takes prefixes");
            let gap = Space::new().height(Length::Fill).boxed();
            let page: Element<'_, Pick> = Column::new().push(menu).push(gap).boxed();
            click_through_overlays(page, y)
        };
        let on_list = click(80.0);
        assert!(
            matches!(on_list.as_slice(), [Pick::Prefix(_)]),
            "{on_list:?}"
        );
        assert_eq!(click(300.0), vec![Pick::Unit("dismissed".into())]);
    }

    /// The fixed unit's menu opens above a low row too, and a press on an
    /// entry sends a prefix pick.
    #[test]
    fn the_prefix_menu_of_a_low_row_opens_above_it() {
        let tokens = signex_types::theme::theme_tokens(signex_types::theme::ThemeId::GraphiteLight);
        let i18n = I18n::en_us();
        let menu = UnitMenu {
            selected: Some(Unit::Ohm),
            offers_no_unit: true,
            is_open: true,
            on_open: Pick::Unit("opened".into()),
            on_dismiss: Pick::Unit("dismissed".into()),
            title: None,
        };
        let menu = prefix_menu(menu, SiPrefix::Kilo, Pick::Prefix, &tokens, &i18n)
            .expect("ohm takes prefixes");
        let gap = Space::new().height(Length::Fill).boxed();
        let page: Element<'_, Pick> = Column::new().push(gap).push(menu).boxed();
        let hits = click_through_overlays(page, WINDOW.height - 80.0);
        assert!(matches!(hits.as_slice(), [Pick::Prefix(_)]), "{hits:?}");
    }

    /// The longer joined list still opens above a low row, in reach.
    #[test]
    fn the_joined_menu_of_a_low_row_opens_above_it() {
        let tokens = signex_types::theme::theme_tokens(signex_types::theme::ThemeId::GraphiteLight);
        let i18n = I18n::en_us();
        let menu = UnitMenu {
            selected: Some(Unit::Ohm),
            offers_no_unit: true,
            is_open: true,
            on_open: Pick::Unit("opened".into()),
            on_dismiss: Pick::Unit("dismissed".into()),
            title: None,
        };
        let menu = measurement_menu(
            menu,
            SiPrefix::Kilo,
            Pick::Prefix,
            Pick::Unit,
            &tokens,
            &i18n,
        );
        let gap = Space::new().height(Length::Fill).boxed();
        let page: Element<'_, Pick> = Column::new().push(gap).push(menu).boxed();
        let hits = click_through_overlays(page, WINDOW.height - 120.0);
        assert!(
            matches!(hits.as_slice(), [Pick::Prefix(_)] | [Pick::Unit(_)])
                && hits != [Pick::Unit("dismissed".into())],
            "{hits:?}"
        );
    }

    /// #2573: the Components panel's filter bound lists "Any prefix"
    /// first, marked while the bound compares displayed numbers, and a
    /// picked prefix moves the mark.
    #[test]
    fn a_filter_bound_lists_any_prefix_first_with_the_current_marked() {
        let tokens = signex_types::theme::theme_tokens(signex_types::theme::ThemeId::GraphiteLight);
        let i18n = I18n::en_us();
        let texts = |prefix: Option<SiPrefix>| -> Vec<String> {
            let body = filter_prefix_rows(&Unit::Ohm, prefix, &|p| p, &tokens, &i18n);
            crate::layout_probe::lay_out_texts(list(body, &tokens), TALL)
                .into_iter()
                .map(|t| t.text)
                .collect()
        };
        let any = i18n.message_plain(ids::PANELS_COMPONENTS_ANY_PREFIX, &[]);
        let marked = texts(None);
        assert_eq!(
            &marked[..3],
            ["Prefix", any.as_str(), "\u{2713}"],
            "{marked:?}"
        );
        let kilo = texts(Some(SiPrefix::Kilo));
        let expected = [
            "Prefix",
            any.as_str(),
            "mΩ",
            "Ω",
            "kΩ",
            "\u{2713}",
            "MΩ",
            "GΩ",
        ];
        assert_eq!(kilo, expected);
    }

    #[test]
    fn a_filter_bound_entry_sends_any_or_its_prefix() {
        let tokens = signex_types::theme::theme_tokens(signex_types::theme::ThemeId::GraphiteLight);
        let i18n = I18n::en_us();
        let click = |label: &str| {
            let body = filter_prefix_rows(&Unit::Ohm, None, &|p| p, &tokens, &i18n);
            crate::layout_probe::messages_on_click(list(body, &tokens), TALL, label)
        };
        let any = i18n.message_plain(ids::PANELS_COMPONENTS_ANY_PREFIX, &[]);
        assert_eq!(click(&any), vec![None]);
        assert_eq!(click("kΩ"), vec![Some(SiPrefix::Kilo)]);
    }

    /// A unit that takes no prefix has no filter prefix menu: the bound
    /// shows the plain unit.
    #[test]
    fn a_filter_bound_of_a_unit_without_prefixes_has_no_menu() {
        let tokens = signex_types::theme::theme_tokens(signex_types::theme::ThemeId::GraphiteLight);
        let i18n = I18n::en_us();
        let menu = UnitMenu {
            selected: Some(Unit::Percent),
            offers_no_unit: false,
            is_open: false,
            on_open: None,
            on_dismiss: None,
            title: None,
        };
        assert!(filter_prefix_menu(menu, None, |p| p, &tokens, &i18n).is_none());
    }

    /// Mockup row 139: the open list's header names the parameter, above the
    /// Prefix section, in both Graphite themes.
    #[test]
    fn the_open_list_is_headed_by_the_parameter_name() {
        use signex_types::theme::ThemeId;
        let i18n = I18n::en_us();
        for id in [ThemeId::GraphiteLight, ThemeId::GraphiteDark] {
            let tokens = signex_types::theme::theme_tokens(id);
            let menu = UnitMenu {
                selected: Some(Unit::Ohm),
                offers_no_unit: true,
                is_open: true,
                on_open: Pick::Unit("opened".into()),
                on_dismiss: Pick::Unit("dismissed".into()),
                title: Some("Resistance".into()),
            };
            let menu = measurement_menu(
                menu,
                SiPrefix::Kilo,
                Pick::Prefix,
                Pick::Unit,
                &tokens,
                &i18n,
            );
            let page: Element<'_, Pick> = Column::new().push(menu).boxed();
            let texts = crate::layout_probe::lay_out_overlay_texts(page, WINDOW);
            let title = crate::layout_probe::find(&texts, "Resistance").bounds;
            let prefix = crate::layout_probe::find(&texts, "Prefix").bounds;
            assert!(title.y < prefix.y, "{id:?}: {title:?} above {prefix:?}");
        }
    }

    /// The component editor's custom row keeps "no unit" out of the list
    /// while the row has a unit.
    #[test]
    fn a_menu_without_no_unit_lists_only_the_units() {
        let tokens = signex_types::theme::theme_tokens(signex_types::theme::ThemeId::GraphiteLight);
        let i18n = I18n::en_us();
        let current = UnitChoice(Some(Unit::Ohm));
        let rows = unit_rows(&current, false, &Pick::Unit, &tokens, &i18n);
        let texts: Vec<String> =
            crate::layout_probe::lay_out_texts(list(Column::new().extend(rows), &tokens), TALL)
                .into_iter()
                .map(|t| t.text)
                .collect();
        assert!(!texts.iter().any(|t| t == "no unit"), "{texts:?}");
        assert!(!texts.iter().any(|t| t == "\u{2014}"), "{texts:?}");
        assert_eq!(texts[1], "Ω", "{texts:?}");
    }
}
