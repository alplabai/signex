//! Row chrome of the Graphite pad form: a labelled row, a pair of fields,
//! the segmented control and a number field that shows refused text with a
//! red outline and a one-line reason (mockup row 125, Caner, 2026-11-19).

use iced::widget::{Column, container, row};
use iced::{Color, Element, Length, Widget as _};
use signex_i18n::{I18n, MessageId, UserText, ids, t};
use signex_types::theme::ThemeTokens;
use signex_widgets::{Label, SegmentedStyle, text, text_input};

use super::super::super::PanelMsg;
use crate::library::editor::footprint::pad_field;
use crate::styles::tokens::resolve;
use crate::styles::{Spacing, TypeScale, ti};

const TS: TypeScale = TypeScale::DEFAULT;
const SP: Spacing = Spacing::DEFAULT;

/// Why the text in a pad field was not taken.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(in crate::panels::footprint_editor_properties) enum Refusal {
    NotANumber,
    NotPositive,
    /// Below zero, where zero is allowed.
    Negative,
    /// The size leaves a trapezoid with no copper.
    NoCopper,
    /// A corner radius outside `pad_field::CORNER_RADIUS_PCT`.
    CornerRadiusRange,
    /// A thermal relief spoke count that is no whole number from 1 to 4
    /// (#2593).
    SpokeCount,
    /// A pocket depth at or past the board's thickness (#2595).
    PocketTooDeep,
    /// A pocket depth on a board whose thickness is not above zero (#3320).
    PocketNoBoardThickness,
}

impl Refusal {
    /// Why `text` was not taken as a pad's spoke count.
    pub(super) fn of_spokes(text: &str) -> Option<Self> {
        match text.trim().parse::<u8>() {
            Ok(n) if signex_types::pad_thermal::is_spoke_count(n) => None,
            _ => Some(Refusal::SpokeCount),
        }
    }

    /// Why `text` was not taken by a field: a number at all, above zero
    /// when `positive`, and accepted by `fits`. `None` when it would be
    /// taken (a stale entry shows as plain text). Silent: the view asks it.
    pub(super) fn of(text: &str, positive: bool, fits: impl Fn(f64) -> bool) -> Option<Self> {
        let Ok(value) = signex_types::numeric::parse_finite_f64(text) else {
            return Some(Refusal::NotANumber);
        };
        if positive && value <= 0.0 {
            Some(Refusal::NotPositive)
        } else if !fits(value) {
            Some(Refusal::NoCopper)
        } else {
            None
        }
    }

    /// Why `text` was not taken by a field that allows zero.
    fn of_non_negative(text: &str) -> Option<Self> {
        match signex_types::numeric::parse_finite_f64(text).ok() {
            None => Some(Refusal::NotANumber),
            Some(value) if value < 0.0 => Some(Refusal::Negative),
            Some(_) => None,
        }
    }

    /// Why `text` was not taken as a corner radius.
    fn of_corner_radius(text: &str) -> Option<Self> {
        let Ok(value) = signex_types::numeric::parse_finite_f64(text) else {
            return Some(Refusal::NotANumber);
        };
        (!pad_field::CORNER_RADIUS_PCT.contains(&value)).then_some(Refusal::CornerRadiusRange)
    }

    fn message(self) -> MessageId {
        match self {
            Refusal::NotANumber => ids::EDITORS_FP_PAD_INVALID_NUMBER,
            Refusal::NotPositive => ids::EDITORS_FP_PAD_INVALID_POSITIVE,
            Refusal::Negative => ids::EDITORS_FP_PAD_INVALID_NEGATIVE,
            Refusal::NoCopper => ids::EDITORS_FP_PAD_INVALID_NO_COPPER,
            Refusal::CornerRadiusRange => ids::EDITORS_FP_PAD_INVALID_CORNER_RADIUS,
            Refusal::SpokeCount => ids::EDITORS_FP_PAD_INVALID_SPOKES,
            Refusal::PocketTooDeep => ids::EDITORS_ROLE_CUTOUT_DEPTH_TOO_DEEP,
            Refusal::PocketNoBoardThickness => ids::EDITORS_ROLE_CUTOUT_DEPTH_NO_THICKNESS,
        }
    }
}

/// What a number field shows: the refused text while there is one, else
/// the stored value.
pub(in crate::panels::footprint_editor_properties) struct Shown {
    pub text: String,
    pub refusal: Option<Refusal>,
}

impl Shown {
    pub(super) fn value(text: String) -> Self {
        Self {
            text,
            refusal: None,
        }
    }

    /// `buffer` (refused text) when present, else `stored`.
    pub(in crate::panels::footprint_editor_properties) fn from_buffer(
        buffer: Option<&String>,
        stored: String,
        positive: bool,
        fits: impl Fn(f64) -> bool,
    ) -> Self {
        match buffer {
            Some(text) => Self {
                refusal: Refusal::of(text, positive, fits),
                text: text.clone(),
            },
            None => Self::value(stored),
        }
    }

    /// A field that allows zero: `buffer` when present, else `stored`.
    pub(in crate::panels::footprint_editor_properties) fn non_negative(
        buffer: Option<&String>,
        stored: String,
    ) -> Self {
        match buffer {
            Some(text) => Self {
                refusal: Refusal::of_non_negative(text),
                text: text.clone(),
            },
            None => Self::value(stored),
        }
    }

    /// A corner radius field: `buffer` (refused text) when present, with
    /// the reason it was refused, else `stored`.
    pub(in crate::panels::footprint_editor_properties) fn corner_radius(
        buffer: Option<&String>,
        stored: String,
    ) -> Self {
        match buffer {
            Some(text) => Self {
                refusal: Refusal::of_corner_radius(text),
                text: text.clone(),
            },
            None => Self::value(stored),
        }
    }
}

/// The segmented control look of the pad form, from the theme tokens.
pub(super) fn segment_style(tokens: &ThemeTokens) -> SegmentedStyle {
    let r = resolve(tokens);
    r.segmented(TS.caption)
}

/// A number field showing `shown`, outlined in the error ink while its
/// text is refused.
pub(in crate::panels::footprint_editor_properties) fn number_input<'a>(
    shown: &Shown,
    on_input: impl Fn(String) -> PanelMsg + 'a,
    tokens: &ThemeTokens,
) -> Element<'a, PanelMsg> {
    let error = shown.refusal.map(|_| ti(tokens.error));
    let input = text_input(UserText::new(String::new()), shown.text.clone())
        .size(TS.caption)
        .width(Length::Fill)
        .padding(SP.xs)
        .style(crate::kit::form::outlined_input(
            error,
            crate::panels::form_look::text_input_style,
        ))
        .on_input(on_input);
    // The keypad's decimal key types `.` on a comma layout too (#2182).
    signex_widgets::numpad_point::numpad_point(input.boxed())
}

/// The one-line reason under a refused field, in the error ink.
pub(super) fn refusal_line<'a>(
    refusal: Refusal,
    tokens: &ThemeTokens,
    i18n: &I18n,
) -> Element<'a, PanelMsg> {
    container(
        text(t!(i18n, refusal.message()))
            .size(TS.caption)
            .color(ti(tokens.error)),
    )
    .padding(crate::kit::inset::horizontal(SP.m))
    .width(Length::Fill)
    .boxed()
}

/// `label` on the left and `content` in the value column, the pad form's
/// row chrome; `fw` are the label and value widths. The label is body text,
/// as in the footprint form, so the dock has one label size (#2262).
pub(super) fn labelled_row<'a>(
    label: impl Into<Label<'a>>,
    content: Element<'a, PanelMsg>,
    fw: (Length, Length),
    muted: Color,
) -> Element<'a, PanelMsg> {
    container(
        row![
            text(label).size(TS.body).color(muted).width(fw.0),
            container(content).width(fw.1),
        ]
        .spacing(SP.s)
        .align_y(iced::Alignment::Center),
    )
    .padding([SP.xs, SP.m])
    .width(Length::Fill)
    .boxed()
}

/// Two fields side by side, sharing the value column.
pub(super) fn pair<'a>(
    a: Element<'a, PanelMsg>,
    b: Element<'a, PanelMsg>,
) -> Element<'a, PanelMsg> {
    row![a, b].spacing(SP.s).width(Length::Fill).boxed()
}

/// `row` with the reasons of its refused fields under it.
pub(in crate::panels::footprint_editor_properties) fn with_refusals<'a>(
    row: Element<'a, PanelMsg>,
    refusals: &[Option<Refusal>],
    tokens: &ThemeTokens,
    i18n: &I18n,
) -> Element<'a, PanelMsg> {
    let mut col: Column<Element<'a, PanelMsg>> = Column::new().width(Length::Fill).push(row);
    for refusal in refusals.iter().flatten() {
        col = col.push(refusal_line(*refusal, tokens, i18n));
    }
    col.boxed()
}

/// A read-only value cell (a rule value, a position) on the sunken fill.
pub(super) fn read_only_cell<'a>(
    label: impl Into<Label<'a>>,
    tokens: &ThemeTokens,
) -> Element<'a, PanelMsg> {
    let ink = resolve(tokens).ink3;
    container(
        text(label)
            .size(TS.caption)
            .color(ink)
            .wrapping(iced::widget::text::Wrapping::None),
    )
    .padding(SP.xs)
    .width(Length::Fill)
    .clip(true)
    .style(crate::styles::read_only_field(tokens))
    .boxed()
}

/// A caption line in the faint ink, inset like the rows.
pub(super) fn caption_line<'a>(label: impl Into<Label<'a>>, ink: Color) -> Element<'a, PanelMsg> {
    container(text(label).size(TS.caption).color(ink))
        .padding([SP.xs, SP.m])
        .width(Length::Fill)
        .boxed()
}

/// `value` with `decimals` decimals, never with a sign on a shown zero: a
/// negative zero, or a small negative value that rounds to zero, reads
/// `0.0`, not `-0.0` (#2858).
pub(super) fn fixed(value: f64, decimals: usize) -> String {
    let text = format!("{value:.decimals$}");
    match text.strip_prefix('-') {
        Some(unsigned) if unsigned.chars().all(|c| c == '0' || c == '.') => unsigned.to_string(),
        _ => text,
    }
}

#[cfg(test)]
mod tests {
    use super::{Refusal, fixed};

    #[test]
    fn a_shown_zero_carries_no_sign() {
        assert_eq!(fixed(-0.0, 1), "0.0");
        assert_eq!(fixed(-0.04, 1), "0.0");
        assert_eq!(fixed(-0.0, 3), "0.000");
        assert_eq!(fixed(0.0, 1), "0.0");
        assert_eq!(
            fixed(-0.05, 1),
            "-0.1",
            "a value that shows a digit keeps its sign"
        );
        assert_eq!(fixed(-90.0, 1), "-90.0");
        assert_eq!(fixed(270.0, 1), "270.0");
        assert_eq!(fixed(-1.25, 3), "-1.250");
    }

    #[test]
    fn a_refusal_names_why_the_text_was_not_taken() {
        let any = |_: f64| true;
        assert_eq!(Refusal::of("1,5", true, any), Some(Refusal::NotANumber));
        assert_eq!(Refusal::of("", true, any), Some(Refusal::NotANumber));
        assert_eq!(Refusal::of("0", true, any), Some(Refusal::NotPositive));
        assert_eq!(Refusal::of("-0.05", false, any), None);
        assert_eq!(
            Refusal::of("0.4", true, |v| v > 1.0),
            Some(Refusal::NoCopper)
        );
        assert_eq!(Refusal::of("2", true, |v| v > 1.0), None);
    }

    /// The view asks for refusals on every redraw, so a refused infinity
    /// must not add a Messages line each time.
    #[test]
    fn a_refused_infinity_logs_nothing() {
        let text = "+InFiNiTy";
        // Both are direct calls, so they would log on this thread.
        let caught = crate::test_scope::OwnLines::begin();
        assert_eq!(Refusal::of(text, true, |_| true), Some(Refusal::NotANumber));
        assert_eq!(Refusal::of_non_negative(text), Some(Refusal::NotANumber));
        assert_eq!(caught.count(text), 0);
    }

    #[test]
    fn a_corner_radius_is_refused_outside_its_range() {
        for fine in ["0", "25", "50"] {
            assert_eq!(Refusal::of_corner_radius(fine), None, "{fine}");
        }
        for bad in ["60", "-1", "50.1"] {
            assert_eq!(
                Refusal::of_corner_radius(bad),
                Some(Refusal::CornerRadiusRange),
                "{bad}"
            );
        }
        assert_eq!(Refusal::of_corner_radius("x"), Some(Refusal::NotANumber));
    }

    /// #2182: the pad and body number fields take the keypad's decimal key
    /// as `.` on a comma layout.
    #[test]
    fn the_keypad_decimal_key_types_a_point_in_a_number_field() {
        use crate::keypad_probe::{keypad_decimal_into, last_typed};
        use crate::panels::PanelMsg;
        use signex_types::theme::{ThemeId, theme_tokens};
        let tokens = theme_tokens(ThemeId::GraphiteDark);
        let shown = super::Shown::value("1".into());
        let messages = keypad_decimal_into(|| {
            super::number_input(&shown, PanelMsg::FpEditorSetNextPadSizeX, &tokens)
        });
        let typed = last_typed(messages, |m| match m {
            PanelMsg::FpEditorSetNextPadSizeX(text) => Some(text),
            _ => None,
        });
        assert!(typed.contains('.') && !typed.contains(','), "{typed:?}");
    }
}
