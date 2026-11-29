//! The Selected-option look carried in an iced theme's name, so a style that
//! sees only the `Theme` (the panel form controls) paints the same `selected`
//! tokens as the rest of the chrome (#3245). The mark changes nothing else.

use iced::Theme;
use signex_types::theme::SelectedSegmentLook;

/// Marks a theme whose selected states use the Accent look.
const ACCENT_SELECTED_MARK: &str = "\u{200B}accent-selected";

/// `base` with `look` on its selected states.
pub fn with_selected_look(base: Theme, look: SelectedSegmentLook) -> Theme {
    match look {
        SelectedSegmentLook::Neutral => base,
        SelectedSegmentLook::Accent => {
            Theme::custom(format!("{base}{ACCENT_SELECTED_MARK}"), base.seed())
        }
    }
}

/// The look `theme` carries; a theme with no mark is Neutral.
pub fn selected_look_of(theme: &Theme) -> SelectedSegmentLook {
    if theme.to_string().contains(ACCENT_SELECTED_MARK) {
        SelectedSegmentLook::Accent
    } else {
        SelectedSegmentLook::Neutral
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_look_round_trips_through_the_theme_and_keeps_its_palette() {
        let base = Theme::custom("Graphite Dark".to_string(), Theme::Dark.seed());
        for look in [SelectedSegmentLook::Neutral, SelectedSegmentLook::Accent] {
            let theme = with_selected_look(base.clone(), look);
            assert_eq!(selected_look_of(&theme), look);
            assert!(theme.to_string().starts_with("Graphite Dark"));
            assert_eq!(theme.palette(), base.palette());
            let window = super::super::dialog_window_theme(&theme, iced::Color::WHITE);
            assert_eq!(selected_look_of(&window), look);
            assert!(super::super::is_dialog_window(&window));
        }
    }
}
