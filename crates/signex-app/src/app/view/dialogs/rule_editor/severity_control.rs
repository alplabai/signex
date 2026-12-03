//! A rule's severity control, in the look of the surface that shows it
//! (mockup rows 84 and 148): the solid `.sevseg` in the ERC dialog,
//! tone-text chips in Preferences > Rule Profiles, where the order starts
//! with Off.

use iced::widget::{Row, container};
use iced::{Background, Border, Color, Element, Font, Length, Shadow, Theme, Vector, Widget};
use signex_erc::{RuleKind, Severity};
use signex_i18n::t;
use signex_types::theme::ThemeTokens;
use signex_widgets::segmented::SegmentedMetrics;
use signex_widgets::{button, text};

use super::{RuleEditor, Segment, TS, severity_segments};
use crate::styles::tokens::ResolvedTokens;
use crate::styles::{Radii, Spacing, ti};

const SP: Spacing = Spacing::DEFAULT;

// Graphite sizes at the 12 px body, kept as ratios of the body size.
const SEG_H: f32 = TS.body * 20.0 / 12.0;
const SEG_LETTER_W: f32 = TS.body * 26.0 / 12.0;
const SEG_OFF_W: f32 = TS.body * 34.0 / 12.0;
const SEG_ON_W: f32 = TS.body * 40.0 / 12.0;
/// A Rule Profiles segment: the mockup's `min-width: 28px`.
const SEG_TONE_W: f32 = TS.body * 28.0 / 12.0;

/// The Severity column of the Rule Profiles table head: the control's width.
pub(super) const SEVERITY_COL: f32 = SEG_TONE_W * 4.0 + SP.s * 2.0;

/// How a surface draws the control.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum SeverityLook {
    /// ERC dialog (mockup `.sevseg`): the picked segment is a solid tone
    /// fill with paper text, mono letters, order E, W, I, Off.
    Solid,
    /// Rule Profiles: the picked segment is a raised chip with tone text,
    /// order Off, E, W, I.
    ToneText,
}

/// The segments of `rule` in the order `look` draws them.
pub(super) fn ordered_segments(
    rule: RuleKind,
    current: Severity,
    look: SeverityLook,
) -> Vec<Segment> {
    let mut segments = severity_segments(rule, current);
    if look == SeverityLook::ToneText {
        // Off comes last in the model and first in Rule Profiles.
        segments.rotate_right(1);
    }
    segments
}

/// `(fill, ink, is_raised)` of a segment. An unpicked one is bare, in the
/// muted ink.
pub(super) fn segment_colors(
    tokens: &ThemeTokens,
    r: &ResolvedTokens,
    look: SeverityLook,
    (value, is_word): (Severity, bool),
    selected: bool,
) -> (Color, Color, bool) {
    if !selected {
        let muted = match look {
            SeverityLook::Solid => r.ink4,
            SeverityLook::ToneText => r.ink3,
        };
        return (Color::TRANSPARENT, muted, false);
    }
    let tone = match value {
        Severity::Error => ti(tokens.error),
        Severity::Warning => ti(tokens.warning),
        Severity::Info => r.info,
        Severity::Off => ti(tokens.text),
    };
    match look {
        // `.sevseg button.on.e/w/i`: the tone fill, paper text; Off is raised.
        SeverityLook::Solid if value == Severity::Off => (r.raised, tone, true),
        SeverityLook::Solid => (tone, ti(tokens.paper), false),
        // "On" is a word, not a level: plain ink on the chip.
        SeverityLook::ToneText if is_word => (r.raised, ti(tokens.text), true),
        SeverityLook::ToneText => (r.raised, tone, true),
    }
}

/// A rule's severity control: a sunken track of segments (On / Off for an
/// on/off-only rule). Inert when the editor is read-only.
pub(super) fn severity_control<M: Clone + 'static>(
    editor: &RuleEditor<'_, M>,
    r: &ResolvedTokens,
    rule: RuleKind,
    current: Severity,
) -> Element<'static, M> {
    let tokens = editor.tokens;
    let look = if editor.on_open_rule.is_some() {
        SeverityLook::ToneText
    } else {
        SeverityLook::Solid
    };
    let m = SegmentedMetrics::from_text_size(TS.body);
    let mono = crate::fonts::iced_font_for_family(crate::fonts::CHROME_MONO_FONT);
    let shadow = r.shadow;
    let mut track: Row<Element<'static, M>> = Row::new().spacing(m.gap);
    for Segment {
        value,
        label,
        selected,
    } in ordered_segments(rule, current, look)
    {
        // Off and On are words; E / W / I are letters.
        let is_word = value == Severity::Off || rule.is_on_off_only();
        let width = match (look, value, is_word) {
            (SeverityLook::ToneText, ..) => SEG_TONE_W,
            (_, Severity::Off, _) => SEG_OFF_W,
            (_, _, true) => SEG_ON_W,
            (_, _, false) => SEG_LETTER_W,
        };
        let (fill, ink, raised) = segment_colors(tokens, r, look, (value, is_word), selected);
        let font = match look {
            SeverityLook::ToneText => Font {
                weight: if selected {
                    iced::font::Weight::Semibold
                } else {
                    iced::font::Weight::Normal
                },
                ..signex_widgets::ui_font::regular()
            },
            SeverityLook::Solid if is_word => Font {
                weight: iced::font::Weight::Medium,
                ..signex_widgets::ui_font::regular()
            },
            SeverityLook::Solid => Font {
                weight: iced::font::Weight::Semibold,
                ..mono
            },
        };
        let segment = button(
            text(t!(editor.i18n, label))
                .size(TS.caption)
                .font(font)
                .color(ink)
                .width(Length::Fill)
                .height(Length::Fill)
                .align_x(iced::alignment::Horizontal::Center)
                .align_y(iced::alignment::Vertical::Center),
        )
        .padding(iced::Padding::ZERO)
        .width(width)
        .height(SEG_H)
        .on_press_maybe(editor.editable.then(|| (editor.on_severity)(rule, value)))
        .style(move |_: &Theme, _| button::Style {
            background: Some(Background::Color(fill)),
            text_color: ink,
            border: Border {
                radius: m.segment_radius.into(),
                ..Border::default()
            },
            shadow: if raised {
                Shadow {
                    color: shadow,
                    offset: Vector::new(0.0, m.shadow_offset),
                    blur_radius: m.shadow_blur,
                }
            } else {
                Shadow::default()
            },
            ..button::Style::default()
        });
        track = track.push(segment.boxed());
    }
    let sunken = r.sunken;
    container(track)
        .padding(m.track_pad)
        .style(move |_: &Theme| container::Style {
            background: Some(Background::Color(sunken)),
            border: Border {
                radius: Radii::GRAPHITE.control.into(),
                ..Border::default()
            },
            ..container::Style::default()
        })
        .boxed()
}
