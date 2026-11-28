//! Graphite paint of the Selection Filter dropdown: its toggle chips and
//! All / None segmented control. Legacy themes never reach this module.

use iced::widget::{container, row};
use iced::{Background, Border, Color, Element, Theme, Widget};
use signex_types::theme::ThemeTokens;
use signex_widgets::{button, raw, text};

use crate::styles::{self, Radii, tokens};

const TS: styles::TypeScale = styles::TypeScale::DEFAULT;
const SP: styles::Spacing = styles::Spacing::DEFAULT;

/// Corner radius of the segmented control's frame.
const SEGMENT_FRAME_RADIUS: f32 = 8.0;
/// Inset of the segment cells inside their frame.
const SEGMENT_INSET: f32 = 2.0;

/// Colours of one filter chip.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct ChipPaint {
    pub fill: Option<Color>,
    pub ink: Color,
    pub border: Color,
}

impl ChipPaint {
    /// ON: the `selected` fill and ink and an accent hairline. OFF:
    /// transparent (the hover wash under the pointer), a line hairline and
    /// the secondary ink.
    pub(super) fn of(t: &ThemeTokens, on: bool, hovered: bool) -> Self {
        let r = tokens::resolve(t);
        if on {
            Self {
                fill: Some(r.selected),
                ink: r.selected_ink,
                border: tokens::accent(t),
            }
        } else {
            Self {
                fill: hovered.then(|| tokens::hover_overlay(t)),
                ink: tokens::muted_text(t),
                border: styles::ti(t.border),
            }
        }
    }
}

/// Which cell of the All / None control is lit for a filter set.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum FilterScope {
    All,
    None,
    /// Some categories on, some off: neither cell is lit.
    Mixed,
}

impl FilterScope {
    pub(super) fn of(on: usize, total: usize) -> Self {
        match on {
            0 => Self::None,
            n if n >= total => Self::All,
            _ => Self::Mixed,
        }
    }
}

fn chip_style(
    t: &ThemeTokens,
    on: bool,
) -> impl Fn(&Theme, button::Status) -> button::Style + use<> {
    let (rest, hover) = (ChipPaint::of(t, on, false), ChipPaint::of(t, on, true));
    move |_: &Theme, status: button::Status| {
        let hovered = matches!(status, button::Status::Hovered | button::Status::Pressed);
        let p = if hovered { hover } else { rest };
        button::Style {
            background: p.fill.map(Background::Color),
            text_color: p.ink,
            border: Border {
                width: 1.0,
                radius: Radii::GRAPHITE.small.into(),
                color: p.border,
                ..Border::default()
            },
            ..button::Style::default()
        }
    }
}

/// One toggle chip (a filter category, or a preset shown as an OFF chip).
/// `msg: None` draws it inert in the OFF paint, with `why` on hover (a
/// board kind the editor cannot pick yet, #2383).
pub(super) fn chip<M: Clone + 'static>(
    t: &ThemeTokens,
    label: String,
    on: bool,
    msg: Option<M>,
    why: Option<signex_i18n::Localized>,
) -> Element<'static, M> {
    let lit = on && msg.is_some();
    let paint = ChipPaint::of(t, lit, false);
    let ink = if msg.is_some() {
        paint.ink
    } else {
        tokens::resolve(t).ink4
    };
    let chip = button(text(raw(label)).size(TS.body).color(ink))
        .padding([SP.s, 10.0])
        .on_press_maybe(msg)
        .style(chip_style(t, lit));
    let Some(why) = why else {
        return chip.boxed();
    };
    let hint = container(text(why).size(TS.caption).color(styles::ti(t.text)))
        .padding([SP.xs, SP.m])
        .style(signex_widgets::active_bar_dropdown::tooltip_style(
            tokens::hover_overlay(t),
            styles::ti(t.border),
        ));
    signex_widgets::tooltip(chip.boxed(), hint, iced::widget::tooltip::Position::Bottom)
        .gap(SP.xs)
        .boxed()
}

fn segment_style(
    t: &ThemeTokens,
    active: bool,
) -> impl Fn(&Theme, button::Status) -> button::Style + use<> {
    let r = tokens::resolve(t);
    let (raised, wash, ink, ink3) = (
        r.raised,
        tokens::hover_overlay(t),
        styles::ti(t.text),
        r.ink3,
    );
    move |_: &Theme, status: button::Status| {
        let hovered = matches!(status, button::Status::Hovered | button::Status::Pressed);
        let fill = if active {
            Some(Background::Color(raised))
        } else if hovered {
            Some(Background::Color(wash))
        } else {
            None
        };
        button::Style {
            background: fill,
            text_color: if active { ink } else { ink3 },
            border: Border {
                radius: Radii::GRAPHITE.small.into(),
                ..Border::default()
            },
            ..button::Style::default()
        }
    }
}

/// The All / None segmented control that replaces the legacy "All - On"
/// toggle: `all` turns every category on, `none` turns every one off.
pub(super) fn all_none<M: Clone + 'static>(
    t: &ThemeTokens,
    scope: FilterScope,
    all: M,
    none: M,
) -> Element<'static, M> {
    let r = tokens::resolve(t);
    let sunken = r.sunken;
    let (ink, ink3) = (styles::ti(t.text), r.ink3);
    let cell = |label: &'static str, active: bool, msg: M| {
        button(
            text(raw(label))
                .size(TS.body)
                .color(if active { ink } else { ink3 }),
        )
        .padding([SP.xs, SP.l])
        .on_press(msg)
        .style(segment_style(t, active))
        .boxed()
    };
    let cells: iced::widget::Row<Element<'static, M>> = row![
        cell("All", scope == FilterScope::All, all),
        cell("None", scope == FilterScope::None, none),
    ]
    .spacing(SEGMENT_INSET);
    container(cells)
        .padding(SEGMENT_INSET)
        .style(move |_: &Theme| container::Style {
            background: Some(Background::Color(sunken)),
            border: Border {
                radius: SEGMENT_FRAME_RADIUS.into(),
                ..Border::default()
            },
            ..container::Style::default()
        })
        .boxed()
}

#[cfg(test)]
mod tests {
    use super::*;
    use signex_types::theme::{ThemeId, theme_tokens};

    fn hex(c: Color) -> [u8; 3] {
        let b = |v: f32| (v * 255.0).round() as u8;
        [b(c.r), b(c.g), b(c.b)]
    }

    /// ON = the `selected` fill and ink (#3245), accent hairline; OFF =
    /// transparent, line hairline, secondary ink.
    #[test]
    fn chip_paint_follows_the_graphite_tokens() {
        use signex_types::theme::SelectedSegmentLook;
        let id = ThemeId::GraphiteLight;
        let t = theme_tokens(id);
        let on = ChipPaint::of(&t, true, false);
        assert_eq!(on.fill.map(hex), Some([0xE9, 0xE6, 0xDF]));
        assert_eq!(hex(on.ink), [0x15, 0x17, 0x1A]);
        assert_eq!(hex(on.border), [0xC2, 0x55, 0x2D]);
        let accent = ChipPaint::of(&SelectedSegmentLook::Accent.apply(id, t), true, false);
        assert_eq!(accent.fill.map(hex), Some([0xC2, 0x55, 0x2D]));
        assert_eq!(hex(accent.ink), [0xFF, 0xFF, 0xFF]);
        let off = ChipPaint::of(&t, false, false);
        assert_eq!(off.fill, None);
        assert_eq!(hex(off.border), [0xE4, 0xE2, 0xDC]);
        assert_eq!(hex(off.ink), [0x5B, 0x5E, 0x66]);
        assert!(
            ChipPaint::of(&t, false, true).fill.is_some(),
            "OFF hover wash"
        );
    }

    #[test]
    fn chip_paint_reads_in_graphite_dark() {
        use signex_types::theme::SelectedSegmentLook;
        let id = ThemeId::GraphiteDark;
        let t = theme_tokens(id);
        let on = ChipPaint::of(&t, true, false);
        assert_eq!(on.fill.map(hex), Some([0x3D, 0x40, 0x47]));
        assert_eq!(hex(on.ink), [0xFF, 0xFF, 0xFF]);
        let accent = ChipPaint::of(&SelectedSegmentLook::Accent.apply(id, t), true, false);
        assert_eq!(accent.fill.map(hex), Some([0xC2, 0x55, 0x2D]));
        assert_eq!(hex(accent.ink), [0xFF, 0xFF, 0xFF]);
    }

    /// Both Graphite filter and net-colour menus keep their entry shape:
    /// one chip grid; seven swatch rows in the icon column, then the Custom
    /// / Clear rows, every one an ordinary item row (Graphite mockup #61).
    #[test]
    fn graphite_menus_keep_their_entries() {
        use signex_widgets::active_bar_dropdown::DropdownEntry;
        let i18n = signex_i18n::I18n::en_us_ref();
        for id in [ThemeId::GraphiteLight, ThemeId::GraphiteDark] {
            let t = theme_tokens(id);
            let filters: std::collections::HashSet<_> = crate::active_bar::SelectionFilter::ALL
                .iter()
                .copied()
                .collect();
            let state = super::super::SchematicFilterState {
                filters: &filters,
                presets: &[],
                editing: None,
            };
            let entry = super::super::custom::filter_entry(i18n, &t, &state);
            assert!(matches!(entry, DropdownEntry::Custom(_)));
            let rows = super::super::custom::net_color_entries(i18n, id, false, true);
            let swatches = rows
                .iter()
                .filter(|e| matches!(e, DropdownEntry::Item(item) if item.swatch.is_some()))
                .count();
            assert_eq!(swatches, 7);
            assert_eq!(rows.len(), 12);
            assert!(
                !rows.iter().any(|e| matches!(e, DropdownEntry::Custom(_))),
                "no row draws its own label size"
            );
        }
    }

    #[test]
    fn filter_scope_lights_all_none_or_neither() {
        assert_eq!(FilterScope::of(0, 12), FilterScope::None);
        assert_eq!(FilterScope::of(12, 12), FilterScope::All);
        assert_eq!(FilterScope::of(5, 12), FilterScope::Mixed);
    }
}
