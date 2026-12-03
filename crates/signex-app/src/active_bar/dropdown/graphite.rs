//! Graphite paint of the Selection Filter dropdown: its toggle chips and
//! All / None segmented control. Legacy themes never reach this module.

use iced::widget::container;
use iced::{Element, Widget};
use signex_types::theme::ThemeTokens;
use signex_widgets::chips::{ChipMetrics, ChipStyle, plain_chip};
use signex_widgets::{raw, text};

use crate::styles::{self, tokens};

const TS: styles::TypeScale = styles::TypeScale::DEFAULT;
const SP: styles::Spacing = styles::Spacing::DEFAULT;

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

/// The colours of the dropdown's chips: the app's one chip look.
pub(super) fn chip_look(t: &ThemeTokens) -> ChipStyle {
    styles::chip_style(t)
}

/// One toggle chip (a filter category, or a preset shown as an OFF chip),
/// the app's one chip look. `msg: None` draws it dimmed and inert, with
/// `why` on hover (a board kind the editor cannot pick yet, #2383).
pub(super) fn chip<M: Clone + 'static>(
    t: &ThemeTokens,
    label: String,
    on: bool,
    msg: Option<M>,
    why: Option<signex_i18n::Localized>,
) -> Element<'static, M> {
    let chip = plain_chip(
        raw(label),
        on,
        chip_look(t),
        ChipMetrics::from_text_size(TS.body),
        msg,
    );
    let Some(why) = why else {
        return chip;
    };
    let hint = container(text(why).size(TS.caption).color(styles::ti(t.text)))
        .padding([SP.xs, SP.m])
        .style(signex_widgets::active_bar_dropdown::tooltip_style(
            tokens::hover_overlay(t),
            styles::ti(t.border),
        ));
    signex_widgets::tooltip(chip, hint, iced::widget::tooltip::Position::Bottom)
        .gap(SP.xs)
        .boxed()
}

/// The All / None segmented control that replaces the legacy "All - On"
/// toggle: `all` turns every category on, `none` turns every one off. It is
/// the shared [`signex_widgets::segmented`]; a mixed set lights neither cell.
pub(super) fn all_none<M: Clone + 'static>(
    t: &ThemeTokens,
    scope: FilterScope,
    all: M,
    none: M,
) -> Element<'static, M> {
    let style = tokens::resolve(t).segmented(TS.body);
    let cells = [("All", FilterScope::All), ("None", FilterScope::None)]
        .map(|(label, cell_scope)| (cell_scope, raw(label)));
    signex_widgets::segmented(cells, scope, style, move |pick| {
        if pick == FilterScope::None {
            none.clone()
        } else {
            all.clone()
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use signex_types::theme::{ThemeId, theme_tokens};

    fn hex(c: iced::Color) -> [u8; 3] {
        let b = |v: f32| (v * 255.0).round() as u8;
        [b(c.r), b(c.g), b(c.b)]
    }

    /// The All / None strip is the shared segmented widget: pressing a
    /// segment still publishes that segment's own message (#2564).
    #[test]
    fn pressing_all_or_none_publishes_that_segments_message() {
        let t = theme_tokens(ThemeId::GraphiteDark);
        let window = iced::Size::new(400.0, 200.0);
        for (label, expected) in [("All", "all"), ("None", "none")] {
            let strip = all_none(&t, FilterScope::Mixed, "all", "none");
            let sent = crate::layout_probe::messages_on_click(strip, window, label);
            assert_eq!(sent, [expected], "{label}");
        }
    }

    /// The dropdown's chips are the app's one chip look (#3245): the
    /// `selected` fill and ink when on, the border token and muted ink when
    /// off, the accent fill under the Accent look.
    #[test]
    fn the_dropdown_chip_is_the_shared_chip_style() {
        use signex_types::theme::SelectedSegmentLook;
        // Light: ON the `selected` fill and ink, no edge colour; OFF the
        // border token and the secondary ink; the OFF hover wash.
        let id = ThemeId::GraphiteLight;
        let t = theme_tokens(id);
        let rest = paint(&t, true, false);
        assert_eq!(hex(fill_of(&rest)), [0xE9, 0xE6, 0xDF]);
        assert_eq!(hex(rest.text_color), [0x15, 0x17, 0x1A]);
        assert_eq!(rest.border.color.a, 0.0, "ON has no edge colour");
        assert_eq!(paint(&t, true, true), rest, "ON ignores hover");
        let off = paint(&t, false, false);
        assert_eq!(hex(off.border.color), [0xE4, 0xE2, 0xDC]);
        assert_eq!(hex(off.text_color), [0x5B, 0x5E, 0x66]);
        assert_eq!(fill_of(&off), styles::chip_style(&t).fill);
        assert_ne!(
            fill_of(&paint(&t, false, true)),
            fill_of(&off),
            "OFF hover wash"
        );
        // The Accent look: ON on the accent fill with white ink.
        let accent = SelectedSegmentLook::Accent.apply(id, t);
        let on = paint(&accent, true, false);
        assert_eq!(hex(fill_of(&on)), [0xC2, 0x55, 0x2D]);
        assert_eq!(hex(on.text_color), [0xFF, 0xFF, 0xFF]);
        // Dark: ON the dark `selected` fill with white ink; Accent too.
        let id = ThemeId::GraphiteDark;
        let on = paint(&theme_tokens(id), true, false);
        assert_eq!(hex(fill_of(&on)), [0x3D, 0x40, 0x47]);
        assert_eq!(hex(on.text_color), [0xFF, 0xFF, 0xFF]);
        let accent = SelectedSegmentLook::Accent.apply(id, theme_tokens(id));
        let on = paint(&accent, true, false);
        assert_eq!(hex(fill_of(&on)), [0xC2, 0x55, 0x2D]);
        assert_eq!(hex(on.text_color), [0xFF, 0xFF, 0xFF]);
    }

    /// For Light and Dark, the default and the Accent look, and every state
    /// (OFF resting, OFF hovered, ON resting, ON hovered), the dropdown's
    /// chip paints exactly as the shared painter does.
    #[test]
    fn the_dropdown_chip_paints_as_the_shared_painter_in_every_state() {
        use signex_types::theme::SelectedSegmentLook;
        let radius = ChipMetrics::pill_radius(ChipMetrics::from_text_size(TS.body).height);
        for id in [ThemeId::GraphiteLight, ThemeId::GraphiteDark] {
            let looks = [
                theme_tokens(id),
                SelectedSegmentLook::Accent.apply(id, theme_tokens(id)),
            ];
            for t in looks {
                for on in [false, true] {
                    for hovered in [false, true] {
                        let shared = signex_widgets::chips::chip_paint(
                            styles::chip_style(&t),
                            on,
                            hovered,
                            1.0,
                            radius,
                        );
                        let own = signex_widgets::chips::chip_paint(
                            chip_look(&t),
                            on,
                            hovered,
                            1.0,
                            radius,
                        );
                        assert_eq!(
                            (fill_of(&own), own.text_color, own.border),
                            (fill_of(&shared), shared.text_color, shared.border),
                            "{id:?} on={on} hovered={hovered}"
                        );
                    }
                }
            }
        }
    }

    /// A drawn button look, as the chip painter returns it.
    type Painted = iced::widget::button::Style;

    /// What the shared painter draws for the dropdown's chip in a state.
    fn paint(t: &ThemeTokens, on: bool, hovered: bool) -> Painted {
        let radius = ChipMetrics::pill_radius(ChipMetrics::from_text_size(TS.body).height);
        signex_widgets::chips::chip_paint(chip_look(t), on, hovered, 1.0, radius)
    }

    fn fill_of(style: &iced::widget::button::Style) -> iced::Color {
        match style.background {
            Some(iced::Background::Color(c)) => c,
            other => panic!("a chip is a plain fill, not {other:?}"),
        }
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
