//! Stable ids for the app chrome's widgets, so a test or an agent finds a
//! widget by name (an iced selector) instead of by position (#2426).
//!
//! One rule, built here and nowhere else: a command button's id is
//! `<surface>.<command id>`, e.g. `active_bar.draw_wire`. The rule and its
//! rollout are in `docs/WIDGET_IDS.md`.

use iced::widget;

use crate::keymap::AppCommandId;

/// A piece of the app chrome whose widgets carry stable ids. Only the
/// schematic Active Bar so far; the rest of the chrome follows in the
/// rollout (`docs/WIDGET_IDS.md`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ChromeSurface {
    /// The schematic Active Bar strip over the canvas.
    ActiveBar,
}

impl ChromeSurface {
    /// The surface's part of an id.
    const fn as_str(self) -> &'static str {
        match self {
            Self::ActiveBar => "active_bar",
        }
    }
}

/// The name of the button on `surface` that runs `command`.
fn command_widget_name(surface: ChromeSurface, command: &AppCommandId) -> String {
    format!("{}.{}", surface.as_str(), command.as_str())
}

/// The id of the button on `surface` that runs `command`.
pub(crate) fn command_widget_id(surface: ChromeSurface, command: &AppCommandId) -> widget::Id {
    widget::Id::from(command_widget_name(surface, command))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn command(id: &str) -> AppCommandId {
        AppCommandId::new(id).expect("a valid command id")
    }

    #[test]
    fn a_command_buttons_id_is_its_surface_then_its_command() {
        let wire = command("place_wire");
        assert_eq!(
            command_widget_name(ChromeSurface::ActiveBar, &wire),
            "active_bar.place_wire"
        );
        assert_eq!(
            command_widget_id(ChromeSurface::ActiveBar, &wire),
            widget::Id::new("active_bar.place_wire")
        );
    }

    #[test]
    fn two_commands_never_share_an_id() {
        let a = command_widget_id(ChromeSurface::ActiveBar, &command("draw_wire"));
        let b = command_widget_id(ChromeSurface::ActiveBar, &command("draw_bus"));
        assert_ne!(a, b);
        assert_eq!(
            a,
            command_widget_id(ChromeSurface::ActiveBar, &command("draw_wire")),
            "the same command always gets the same id"
        );
    }
}
