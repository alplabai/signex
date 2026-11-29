//! Library Browser looks, drawn from the Graphite tokens. The grid, sidebar
//! and header ask here instead of hard-coding white overlays.

use iced::{Border, Color, Font};
use signex_types::theme::ThemeTokens;

use super::columns::ColumnKind;
use crate::styles::tokens::{self, Overlay, resolve};

/// Width of the Graphite "Lifecycle" pill column.
pub(super) const LIFECYCLE_PILL_W: f32 = 96.0;

pub(super) use crate::library::editor::kit::{lifecycle_label, lifecycle_tone};

/// The mono face for part numbers and values.
pub(super) fn cell_font(kind: &ColumnKind) -> Font {
    let mono = matches!(
        kind,
        ColumnKind::InternalPn | ColumnKind::Mpn | ColumnKind::Parameter(_)
    );
    if mono {
        crate::fonts::iced_font_for_family(crate::fonts::CHROME_MONO_FONT)
    } else {
        signex_widgets::ui_font::regular()
    }
}

/// Column-header band fill: sunken on Graphite.
pub(super) fn header_fill(tokens: &ThemeTokens) -> Color {
    resolve(tokens).sunken
}

/// Column-header label ink.
pub(super) fn header_ink(tokens: &ThemeTokens) -> Color {
    resolve(tokens).ink3
}

/// Hover wash on a row or cell.
pub(super) fn hover_fill(tokens: &ThemeTokens) -> Color {
    tokens::overlay(tokens, Overlay::Hover)
}

/// Fill of the active sidebar row: the `selected` fill (#3245).
pub(super) fn active_fill(tokens: &ThemeTokens) -> Color {
    crate::panels::graphite::selected_row_fill(tokens)
}

/// Fill of the selected grid row: the `selected` fill (#3245).
pub(super) fn selected_fill(tokens: &ThemeTokens) -> Color {
    crate::panels::graphite::selected_row_fill(tokens)
}

/// Wash of a deprecated row.
pub(super) fn deprecated_fill(tokens: &ThemeTokens) -> Color {
    resolve(tokens).warn_soft
}

/// Resting fill of a quiet bordered control (the old 4 % white wash).
pub(super) fn control_fill(tokens: &ThemeTokens) -> Color {
    resolve(tokens).field
}

/// Faint resting fill of an inert control (the old 2 % white wash).
pub(super) fn inert_fill(tokens: &ThemeTokens) -> Color {
    resolve(tokens).sunken
}

/// Border of a body row: a 1 px soft line below it.
pub(super) fn row_border(tokens: &ThemeTokens) -> Border {
    Border {
        color: resolve(tokens).line_soft,
        bottom: iced::border::Side::default().width(1.0),
        ..Border::default()
    }
}

/// Hover wash of a sidebar row (the old 4 % white wash).
pub(super) fn row_hover_fill(tokens: &ThemeTokens) -> Color {
    tokens::overlay(tokens, Overlay::Hover)
}

/// Ink on a wash: the theme text.
pub(super) fn ink_over_wash(tokens: &ThemeTokens) -> Color {
    crate::styles::ti(tokens.text)
}

/// Style of a confirm button (Create, rename tick): the theme primary.
pub(super) fn confirm_style(
    tokens: &ThemeTokens,
) -> impl Fn(&iced::Theme, iced::widget::button::Status) -> iced::widget::button::Style + 'static {
    crate::styles::primary_button(tokens)
}

/// Style of an editable grid cell: plain text until hovered or
/// focused, then the field frame. Typing, focus and commit are unchanged.
/// At rest on a selected row (`on_selected`) its text takes the `selected`
/// inks (#3245).
pub(super) fn plain_cell_input(
    tokens: &ThemeTokens,
    on_selected: bool,
) -> impl Fn(&iced::Theme, iced::widget::text_input::Status) -> iced::widget::text_input::Style + 'static
{
    use iced::widget::text_input::{Status, Style};
    let r = resolve(tokens);
    let ink = crate::styles::ti(tokens.text);
    let accent = crate::styles::ti(tokens.accent);
    let radius = crate::styles::Radii::GRAPHITE.control;
    move |_, status| {
        let (fill, line, width) = match status {
            Status::Focused { .. } => (r.field, accent, 1.0),
            Status::Hovered => (r.field, r.line_soft, 1.0),
            _ => (Color::TRANSPARENT, Color::TRANSPARENT, 0.0),
        };
        let at_rest = matches!(status, Status::Active | Status::Disabled);
        let (ink, hint) = if on_selected && at_rest {
            (r.selected_ink, r.selected_ink_muted)
        } else {
            (ink, r.ink4)
        };
        Style {
            background: iced::Background::Color(fill),
            border: Border {
                width,
                color: line,
                radius: radius.into(),
                ..Border::default()
            },
            placeholder: hint,
            value: ink,
            selection: Color { a: 0.4, ..accent },
        }
    }
}

/// Height of the column-header row.
pub(super) fn header_height() -> f32 {
    30.0
}

/// Text-input style for a field that sits inside a framed container: no
/// fill or border of its own, so the container's Graphite field look shows.
pub(super) fn bare_input(
    tokens: &ThemeTokens,
) -> impl Fn(&iced::Theme, iced::widget::text_input::Status) -> iced::widget::text_input::Style + 'static
{
    use iced::widget::text_input::Style;
    let r = resolve(tokens);
    let ink = crate::styles::ti(tokens.text);
    let accent = crate::styles::ti(tokens.accent);
    move |_, _| Style {
        background: iced::Background::Color(Color::TRANSPARENT),
        border: Border::default(),
        placeholder: r.ink4,
        value: ink,
        selection: Color { a: 0.4, ..accent },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use signex_types::theme::{ThemeId, theme_tokens};

    /// #3245: the selected grid row and the active sidebar row take the
    /// `selected` fill: a neutral under the Neutral look, the solid accent
    /// under Accent, never the copper wash. A selected row's resting cell
    /// text takes the `selected` inks.
    #[test]
    fn selected_and_active_rows_use_the_neutral_selection_not_the_accent() {
        use iced::widget::text_input::Status;
        use signex_types::theme::SelectedSegmentLook;
        for id in ThemeId::BUILTINS {
            for look in [SelectedSegmentLook::Neutral, SelectedSegmentLook::Accent] {
                let t = look.apply(*id, theme_tokens(*id));
                let r = resolve(&t);
                assert_eq!(selected_fill(&t), r.selected, "{id:?} {look:?} grid row");
                assert_eq!(active_fill(&t), r.selected, "{id:?} {look:?} sidebar row");
                assert_ne!(selected_fill(&t), r.accent_soft, "{id:?}");
                let neutral = look == SelectedSegmentLook::Neutral;
                assert_eq!(selected_fill(&t) == crate::styles::ti(t.accent), !neutral);
                let theme = iced::Theme::Dark;
                let cell = plain_cell_input(&t, true)(&theme, Status::Active);
                assert_eq!(cell.value, r.selected_ink, "{id:?} {look:?}");
                let plain = plain_cell_input(&t, false)(&theme, Status::Active);
                assert_eq!(plain.value, crate::styles::ti(t.text), "{id:?} {look:?}");
            }
        }
    }
}
