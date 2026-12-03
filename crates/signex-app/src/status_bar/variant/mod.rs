//! The Variant segment of the status bar and its popover (#3152, mockup row
//! 59 a). "Variant: Lite ▾" names the active variant of the project whose
//! sheet or board the window shows; a click opens the variant list, where a
//! pick switches the project's active variant, and two rows below it open
//! Compare variants and the Variant Manager. The card opens above the
//! segment (`anchor.rs`).

mod anchor;

pub(crate) use anchor::{VariantAnchorBar, popover_left};

use iced::widget::{Column, Widget, container, row, svg};
use iced::{Background, Border, Element, Length, Theme};
use signex_i18n::{I18n, Localized, UserText, ids, t};
use signex_output::FittedCounts;
use signex_types::theme::{ThemeId, ThemeTokens};
use signex_widgets::{button, text};

use super::graphite::{
    BAR_CONTROL_RADIUS, POPUP_PADDING, POPUP_WIDTH, SP, TS, check_ink, popup, popup_caption_height,
    popup_caption_padding, popup_row, popup_row_active, popup_row_height,
};
use crate::app::StatusBarRequest;
use crate::styles::tokens::resolve;
use crate::styles::{HAIRLINE, ti};

/// The check column at the left of a row.
const CHECK_COLUMN: f32 = TS.body + SP.xs;
/// The side padding of the segment, as of the bar's other pills.
const SEGMENT_PADDING: f32 = 6.0;
/// Theme the check is fetched for: it is tinted with an ink token, so any
/// theme gives the same.
const GLYPH_THEME: ThemeId = ThemeId::GraphiteDark;

/// What the Variant segment shows: the active variant of the window's
/// project.
#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct VariantReadout {
    /// The active variant as the project spells it; `None` is Base.
    pub active: Option<String>,
}

/// An event of the Variant segment or of its popover.
#[derive(Debug, Clone, PartialEq)]
pub enum VariantEvent {
    /// The segment was clicked: its popover opens over the window, or closes
    /// when open. The bar sends `window: None`;
    /// `Signex::status_bar_message` names the window.
    SegmentClicked { window: Option<iced::window::Id> },
    /// A variant was picked in the popover; `None` is Base.
    Picked(Option<String>),
    /// Compare variants… in the popover.
    CompareRequested,
    /// Manage variants… in the popover.
    ManageRequested,
    /// Esc, or a press outside the popover.
    Dismissed,
}

/// The open Variant popover: the window whose bar opened it. The card's
/// place is read from that bar each time it is drawn (`popover_left`), so
/// it stays over the segment while the bar changes.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct VariantPopover {
    pub window: iced::window::Id,
}

impl VariantPopover {
    /// The popover of `window`.
    pub fn new(window: iced::window::Id) -> Self {
        Self { window }
    }
}

/// The name a variant is shown by: Base's from the catalog, as the Variant
/// Manager shows it.
pub(crate) fn shown_name(i18n: &I18n, variant: Option<&str>) -> String {
    match variant {
        None => i18n.message_plain(ids::PROJECT_VARIANTS_BASE, &[]),
        Some(name) => name.to_string(),
    }
}

/// The segment's text: "Variant: Lite".
pub(super) fn segment_label(readout: &VariantReadout, i18n: &I18n) -> Localized {
    let name = shown_name(i18n, readout.active.as_deref());
    t!(i18n, ids::PANELS_STATUS_BAR_VARIANT, "name" => name.as_str())
}

/// The Variant segment: the variants glyph (#3373), the active variant's
/// name and a chevron. A named variant sits on the neutral chip fill, so the
/// bar shows at a glance that the window is not on Base (a status chip is
/// never the copper wash, #3245).
pub(super) fn segment<'a>(
    readout: &VariantReadout,
    tokens: &ThemeTokens,
    i18n: &I18n,
) -> Element<'a, StatusBarRequest> {
    let is_named = readout.active.is_some();
    let r = resolve(tokens);
    let ink = if is_named {
        r.chip_neutral_ink
    } else {
        ti(tokens.text)
    };
    let face = row![
        super::board::variants_glyph(ink),
        text(segment_label(readout, i18n))
            .size(TS.body)
            .color(ink)
            .wrapping(iced::widget::text::Wrapping::None),
        super::board::layer_chevron(tokens),
    ]
    .spacing(SP.s)
    .align_y(iced::Alignment::Center);
    button(face)
        .padding([1.5, SEGMENT_PADDING])
        .style(segment_style(tokens, is_named))
        .on_press(StatusBarRequest::Variant(VariantEvent::SegmentClicked {
            window: None,
        }))
        .boxed()
}

/// The segment's look: the neutral chip fill for a named variant, none for
/// Base; the hover fill on both.
fn segment_style(
    tokens: &ThemeTokens,
    is_named: bool,
) -> impl Fn(&Theme, button::Status) -> button::Style + 'static {
    let r = resolve(tokens);
    let (fill, ink) = if is_named {
        (Some(Background::Color(r.chip_neutral)), r.chip_neutral_ink)
    } else {
        (None, ti(tokens.text))
    };
    let hover = ti(tokens.hover);
    move |_, status| button::Style {
        background: match status {
            button::Status::Hovered | button::Status::Pressed => Some(Background::Color(hover)),
            _ => fill,
        },
        text_color: ink,
        border: Border {
            radius: BAR_CONTROL_RADIUS.into(),
            ..Border::default()
        },
        ..button::Style::default()
    }
}

/// The popover card: the "Active variant" caption, Base and each variant
/// (the active one checked, each with its fitted parts out of all when
/// `counts` is given), a rule, then Compare variants… (only with a variant
/// besides Base to compare) and Manage variants…. `counts` is given only
/// while the Variant Manager's parts read holds (Caner, 2026-11-30).
pub(crate) fn popover_view<'a>(
    definitions: &[String],
    active: Option<&str>,
    counts: Option<&FittedCounts>,
    tokens: &ThemeTokens,
    i18n: &I18n,
) -> Element<'a, VariantEvent> {
    // Row `at` (Base is 0) as "42/48"; none without a current parts read.
    let count = |at: usize| {
        let counts = counts?;
        let fitted = counts.fitted.get(at).copied().flatten()?;
        Some(t!(
            i18n,
            ids::PANELS_STATUS_BAR_VARIANT_FITTED,
            "fitted" => fitted,
            "total" => counts.placed,
        ))
    };
    let mut list: Column<Element<'a, VariantEvent>> = Column::new().spacing(0);
    list = list.push(caption(counts.is_some(), i18n, tokens));
    list = list.push(variant_row(
        shown_name(i18n, None),
        None,
        count(0),
        active.is_none(),
        tokens,
    ));
    for (at, name) in definitions.iter().enumerate() {
        let is_active = active.is_some_and(|active| active.eq_ignore_ascii_case(name));
        list = list.push(variant_row(
            shown_name(i18n, Some(name)),
            Some(name.clone()),
            count(at + 1),
            is_active,
            tokens,
        ));
    }
    list = list.push(separator(tokens));
    let compare = (!definitions.is_empty()).then_some(VariantEvent::CompareRequested);
    list = list.push(action_row(
        ActionGlyph::VariantDiff,
        t!(i18n, ids::PANELS_STATUS_BAR_VARIANT_COMPARE),
        compare,
        tokens,
    ));
    list = list.push(action_row(
        ActionGlyph::Variants,
        t!(i18n, ids::PANELS_STATUS_BAR_VARIANT_MANAGE),
        Some(VariantEvent::ManageRequested),
        tokens,
    ));
    container(list.width(POPUP_WIDTH - 2.0 * POPUP_PADDING))
        .padding(POPUP_PADDING)
        .style(popup(tokens))
        .boxed()
}

/// The caption over the list, in capitals for the language; with counts, a
/// lowercase "fitted" over their column at the right (mockup row 59 a).
fn caption<'a>(has_counts: bool, i18n: &I18n, tokens: &ThemeTokens) -> Element<'a, VariantEvent> {
    let words = t!(i18n, ids::PANELS_STATUS_BAR_VARIANT_HEADING).into_string();
    let mut line = row![
        text(UserText::new(i18n.upper_for_display(&words)))
            .size(TS.section)
            .style(crate::styles::section_label(tokens)),
    ]
    .align_y(iced::Alignment::Center);
    if has_counts {
        // The heading keeps its own width; the gap goes before "fitted".
        line = line.push(iced::widget::Space::new().width(Length::Fill).boxed());
        line = line.push(
            text(t!(i18n, ids::PANELS_STATUS_BAR_VARIANT_FITTED_CAPTION))
                .size(TS.section)
                .style(crate::styles::section_label(tokens))
                .wrapping(iced::widget::text::Wrapping::None)
                .boxed(),
        );
    }
    container(line)
        .padding(popup_caption_padding())
        .height(popup_caption_height())
        .width(Length::Fill)
        .boxed()
}

/// One variant: the check when it is the active one, its name, then how
/// many parts it fits when that is known. A press picks it.
fn variant_row<'a>(
    name: String,
    variant: Option<String>,
    count: Option<Localized>,
    is_active: bool,
    tokens: &ThemeTokens,
) -> Element<'a, VariantEvent> {
    let check_c = check_ink(tokens);
    let check: Element<'a, VariantEvent> = if is_active {
        svg(crate::icons::icon_chrome_check(GLYPH_THEME))
            .width(TS.body)
            .height(TS.body)
            .style(move |_: &Theme, _| svg::Style {
                color: Some(check_c),
                ..Default::default()
            })
            .boxed()
    } else {
        iced::widget::Space::new().boxed()
    };
    // The active name is semibold, as its check (mockup row 59 a).
    let weight = if is_active {
        iced::font::Weight::Semibold
    } else {
        iced::font::Weight::Normal
    };
    let mut line = row![
        container(check).width(CHECK_COLUMN),
        text(UserText::new(name))
            .size(TS.body)
            .font(super::board::ui_font(weight))
            .wrapping(iced::widget::text::Wrapping::None)
            .ellipsis(iced::widget::text::Ellipsis::End)
            .width(Length::Fill),
    ]
    .spacing(SP.m)
    .align_y(iced::Alignment::Center);
    if let Some(count) = count {
        let mono = crate::fonts::iced_font_for_family(crate::fonts::CHROME_MONO_FONT);
        line = line.push(
            text(count)
                .size(TS.caption)
                .font(mono)
                .color(resolve(tokens).ink4)
                .wrapping(iced::widget::text::Wrapping::None)
                .boxed(),
        );
    }
    let row_button = button(line)
        .width(Length::Fill)
        .padding([0.0, SP.m])
        .height(popup_row_height())
        .on_press(VariantEvent::Picked(variant));
    if is_active {
        row_button.style(popup_row_active(tokens)).boxed()
    } else {
        row_button.style(popup_row(tokens)).boxed()
    }
}

/// The glyph in an action row's check column (mockup row 59 a).
#[derive(Debug, Clone, Copy)]
enum ActionGlyph {
    /// Compare variants….
    VariantDiff,
    /// Manage variants…: the Variant segment's own mark.
    Variants,
}

/// An action row under the rule, its glyph in the check column; with no
/// event it is drawn faint and takes no press.
fn action_row<'a>(
    mark: ActionGlyph,
    label: Localized,
    event: Option<VariantEvent>,
    tokens: &ThemeTokens,
) -> Element<'a, VariantEvent> {
    let ink = if event.is_some() {
        ti(tokens.text)
    } else {
        resolve(tokens).ink4
    };
    let glyph_ink = if event.is_some() {
        resolve(tokens).ink3
    } else {
        ink
    };
    let glyph = match mark {
        ActionGlyph::VariantDiff => super::board::variant_diff_glyph(glyph_ink),
        ActionGlyph::Variants => super::board::variants_glyph(glyph_ink),
    };
    let line = row![
        container(glyph).width(CHECK_COLUMN),
        text(label).size(TS.body).color(ink).width(Length::Fill),
    ]
    .spacing(SP.m)
    .align_y(iced::Alignment::Center);
    button(line)
        .width(Length::Fill)
        .padding([0.0, SP.m])
        .height(popup_row_height())
        .style(popup_row(tokens))
        .on_press_maybe(event)
        .boxed()
}

/// A hairline between the list and the actions.
fn separator<'a>(tokens: &ThemeTokens) -> Element<'a, VariantEvent> {
    let ink = resolve(tokens).line_soft;
    container(
        container(iced::widget::Space::new())
            .width(Length::Fill)
            .height(HAIRLINE)
            .style(move |_: &Theme| container::Style {
                background: Some(Background::Color(ink)),
                ..container::Style::default()
            }),
    )
    .padding([SP.xs, 0.0])
    .width(Length::Fill)
    .boxed()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn plain(text: &str) -> String {
        text.replace(['\u{2068}', '\u{2069}'], "")
    }

    fn drawn(element: Element<'_, VariantEvent>) -> Vec<String> {
        crate::layout_probe::lay_out_texts(element, iced::Size::new(400.0, 400.0))
            .into_iter()
            .map(|t| plain(&t.text))
            .collect()
    }

    /// Mockup row 59 a: the segment names the active variant, Base by its
    /// catalog name.
    #[test]
    fn the_segment_names_the_active_variant() {
        let i18n = I18n::en_us();
        let lite = VariantReadout {
            active: Some("Lite".into()),
        };
        assert_eq!(
            plain(&segment_label(&lite, &i18n).into_string()),
            "Variant: Lite"
        );
        let base = VariantReadout::default();
        assert_eq!(
            plain(&segment_label(&base, &i18n).into_string()),
            "Variant: Base"
        );
    }

    /// The popover lists Base and every variant, then the two actions.
    #[test]
    fn the_popover_lists_base_every_variant_and_the_actions() {
        let i18n = I18n::en_us();
        let tokens = signex_types::theme::theme_tokens(ThemeId::GraphiteLight);
        let definitions = ["Lite".to_string(), "Pro".to_string()];
        let card = popover_view(&definitions, Some("Lite"), None, &tokens, &i18n);
        let texts = drawn(card);
        for wanted in [
            "ACTIVE VARIANT",
            "Base",
            "Lite",
            "Pro",
            "Compare variants…",
            "Manage variants…",
        ] {
            assert!(texts.iter().any(|t| t == wanted), "{wanted}: {texts:?}");
        }
        let at = |wanted: &str| texts.iter().position(|t| t == wanted).expect("drawn");
        assert!(at("Base") < at("Lite") && at("Lite") < at("Pro"));
        assert!(at("Pro") < at("Compare variants…"));
    }

    /// Mockup row 59 a: with counts each row says how many parts its
    /// variant fits, "42/48"; a variant with no count shows none.
    #[test]
    fn a_row_shows_its_variants_fitted_parts_out_of_all() {
        let i18n = I18n::en_us();
        let tokens = signex_types::theme::theme_tokens(ThemeId::GraphiteLight);
        let definitions = ["Lite".to_string(), "Pro".to_string()];
        let counts = FittedCounts {
            placed: 48,
            fitted: vec![Some(48), Some(42), None],
        };
        let card = popover_view(&definitions, Some("Lite"), Some(&counts), &tokens, &i18n);
        let texts = drawn(card);
        let at = |wanted: &str| texts.iter().position(|t| t == wanted).expect("drawn");
        assert_eq!(texts[at("Base") + 1], "48/48", "{texts:?}");
        assert_eq!(texts[at("Lite") + 1], "42/48", "{texts:?}");
        assert_eq!(texts[at("Pro") + 1], "Compare variants…", "{texts:?}");
    }

    /// #3455, mockup row 59 a: with counts the caption says what they
    /// count, "fitted", right of "ACTIVE VARIANT"; without counts it is not
    /// drawn.
    #[test]
    fn the_counts_are_captioned_fitted() {
        let i18n = I18n::en_us();
        let tokens = signex_types::theme::theme_tokens(ThemeId::GraphiteLight);
        let definitions = ["Lite".to_string()];
        let counts = FittedCounts {
            placed: 48,
            fitted: vec![Some(48), Some(42)],
        };
        let card = popover_view(&definitions, None, Some(&counts), &tokens, &i18n);
        let texts = crate::layout_probe::lay_out_texts(card, iced::Size::new(400.0, 400.0));
        let find = |wanted: &str| {
            texts
                .iter()
                .find(|t| plain(&t.text) == wanted)
                .unwrap_or_else(|| panic!("{wanted} drawn"))
                .bounds
        };
        let heading = find("ACTIVE VARIANT");
        let fitted = find("fitted");
        let count = find("42/48");
        assert!(fitted.x > heading.x + heading.width, "{fitted:?}");
        assert!(
            (fitted.x + fitted.width - (count.x + count.width)).abs() <= 1.0,
            "right-aligned over the counts: {fitted:?} vs {count:?}"
        );
        let bare = drawn(popover_view(&definitions, None, None, &tokens, &i18n));
        assert!(!bare.iter().any(|t| t == "fitted"), "{bare:?}");
    }

    /// #3373, mockup row 59 a: the segment starts with the variants glyph,
    /// so its text sits a glyph and a gap after the padding, on Base and on
    /// a named variant alike.
    #[test]
    fn the_segment_starts_with_the_variants_glyph() {
        let i18n = I18n::en_us();
        let tokens = signex_types::theme::theme_tokens(ThemeId::GraphiteLight);
        let glyph = super::super::board::BAR_GLYPH;
        for readout in [
            VariantReadout::default(),
            VariantReadout {
                active: Some("Lite".into()),
            },
        ] {
            let texts = crate::layout_probe::lay_out_texts(
                segment(&readout, &tokens, &i18n),
                iced::Size::new(400.0, 28.0),
            );
            let label = texts
                .iter()
                .find(|t| plain(&t.text).starts_with("Variant: "))
                .expect("the label is drawn");
            let wanted = SEGMENT_PADDING + glyph + SP.s;
            assert!(
                (label.bounds.x - wanted).abs() <= 0.5,
                "{readout:?}: text at {}, wanted {wanted}",
                label.bounds.x
            );
        }
    }

    /// #3373: the glyph is a 16 px monochrome stroke the segment tints
    /// with its own ink, like the bar's other glyphs, and a drawing of its
    /// own.
    #[test]
    fn the_variants_glyph_is_a_monochrome_stroke_of_its_own() {
        let svg = include_str!("../../../assets/icons/status/variants.svg");
        assert!(svg.starts_with("<svg "), "{svg}");
        assert!(svg.contains(r#"viewBox="0 0 16 16""#), "{svg}");
        assert!(svg.contains(r#"stroke="currentColor""#), "{svg}");
        assert!(svg.contains(r#"fill="none""#), "{svg}");
        assert!(!svg.contains("#f59e0b"), "no accent sentinel: {svg}");
        assert!(svg.trim_end().ends_with("</svg>"), "{svg}");
        for other in [
            include_str!("../../../assets/icons/status/grid.svg"),
            include_str!("../../../assets/icons/status/layers.svg"),
            include_str!("../../../assets/icons/status/part.svg"),
            include_str!("../../../assets/icons/chrome/git.svg"),
        ] {
            assert_ne!(svg, other);
        }
    }

    /// #3374: the popover keeps only its window; where its card goes is
    /// read from that window's bar when it is drawn (`anchor.rs`).
    #[test]
    fn the_popover_belongs_to_the_window_that_opened_it() {
        let window = iced::window::Id::unique();
        assert_eq!(VariantPopover::new(window).window, window);
    }
}
