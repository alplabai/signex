//! A directive flag's own look (#4358): a colour on a Net Parameters
//! directive or a Differential Pair, drawn instead of the theme's directive
//! colour, and the way a Net Parameters directive's Box flag points. Both
//! are written only when set and need `snxsch/1.15`. Design note:
//! `docs/SCHEMATIC_DIRECTIVES.md`, "Flag look".

use serde::{Deserialize, Serialize};

use super::SchDirective;
use crate::theme::Color;

/// Which way a Net Parameters directive's Box flag points from the wire:
/// its stem leaves the directive that way and the box sits at its end. The
/// text stays horizontal.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FlagDirection {
    #[default]
    Up,
    Right,
    Left,
    Down,
}

impl FlagDirection {
    /// Every direction, in the order Properties lists them.
    pub const ALL: [Self; 4] = [Self::Up, Self::Right, Self::Left, Self::Down];

    pub fn is_up(&self) -> bool {
        *self == Self::Up
    }

    /// The unit step on the sheet this direction points along; the sheet's
    /// y grows downward, so up is `(0, -1)`.
    pub fn vector(self) -> (f64, f64) {
        match self {
            Self::Up => (0.0, -1.0),
            Self::Right => (1.0, 0.0),
            Self::Left => (-1.0, 0.0),
            Self::Down => (0.0, 1.0),
        }
    }

    /// The direction nearest the step `(dx, dy)`: how a rotate or a mirror
    /// that maps the flag's step turns the flag.
    pub fn from_vector((dx, dy): (f64, f64)) -> Self {
        if dx.abs() > dy.abs() {
            if dx > 0.0 { Self::Right } else { Self::Left }
        } else if dy > 0.0 {
            Self::Down
        } else {
            Self::Up
        }
    }
}

impl SchDirective {
    /// The colour the directive draws in, `None` for the theme's directive
    /// colour; only a Net Parameters directive and a Differential Pair have
    /// one.
    pub fn color(&self) -> Option<Color> {
        match self {
            Self::NetParameters { color, .. } | Self::DiffPair { color, .. } => *color,
            Self::Blanket { .. } | Self::CompileMask { .. } => None,
        }
    }

    /// Set the directive's colour; `None` is the theme's directive colour.
    /// Other directives have none and are left as they are.
    pub fn set_color(&mut self, to: Option<Color>) {
        if let Self::NetParameters { color, .. } | Self::DiffPair { color, .. } = self {
            *color = to;
        }
    }

    /// Which way the directive's Box flag points: a Net Parameters
    /// directive's own direction, up for every other directive.
    pub fn flag_direction(&self) -> FlagDirection {
        match self {
            Self::NetParameters { direction, .. } => *direction,
            _ => FlagDirection::Up,
        }
    }

    /// Set which way a Net Parameters directive's flag points; other
    /// directives are left as they are.
    pub fn set_flag_direction(&mut self, to: FlagDirection) {
        if let Self::NetParameters { direction, .. } = self {
            *direction = to;
        }
    }

    /// Whether a sheet holding this directive needs `snxsch/1.15`: a colour
    /// of its own, or a flag that does not point up.
    pub fn needs_look_format(&self) -> bool {
        self.color().is_some() || !self.flag_direction().is_up()
    }
}
