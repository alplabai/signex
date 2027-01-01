//! A directive flag's own look (#4358): a colour on a Net Parameters
//! directive or a Differential Pair, drawn instead of the theme's directive
//! colour, and the way a Net Parameters directive's Box flag points. Both
//! are written only when set and need `snxsch/1.15`. A Net Blanket's own
//! look (#4423): an outline colour, a see-through fill and a line style,
//! written only when set, needing `snxsch/1.21`. Design note:
//! `docs/SCHEMATIC_DIRECTIVES.md`, "Flag look" and "Blanket look".

use serde::{Deserialize, Serialize};

use super::SchDirective;
use crate::net_class::NetLineStyle;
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
    /// colour; a Net Parameters directive, a Differential Pair and a Net
    /// Blanket (#4423) have one, a Compile Mask has none.
    pub fn color(&self) -> Option<Color> {
        match self {
            Self::NetParameters { color, .. }
            | Self::DiffPair { color, .. }
            | Self::Blanket { color, .. } => *color,
            Self::CompileMask { .. } => None,
        }
    }

    /// Set the directive's colour; `None` is the theme's directive colour.
    /// A Compile Mask has none and is left as it is.
    pub fn set_color(&mut self, to: Option<Color>) {
        if let Self::NetParameters { color, .. }
        | Self::DiffPair { color, .. }
        | Self::Blanket { color, .. } = self
        {
            *color = to;
        }
    }

    /// The see-through fill of a Net Blanket's region (#4423); `None` for
    /// no fill and for every other directive.
    pub fn region_fill(&self) -> Option<Color> {
        match self {
            Self::Blanket { fill, .. } => *fill,
            _ => None,
        }
    }

    /// The region fill as it is drawn: see-through, at 125 of 255 of its
    /// own opacity, so what the blanket covers still shows.
    pub fn region_fill_shown(&self) -> Option<Color> {
        self.region_fill().map(|c| Color {
            a: (u16::from(c.a) * 125 / 255) as u8,
            ..c
        })
    }

    /// Set a Net Blanket's region fill; other directives are left as they
    /// are.
    pub fn set_region_fill(&mut self, to: Option<Color>) {
        if let Self::Blanket { fill, .. } = self {
            *fill = to;
        }
    }

    /// The line the directive's region outline is drawn in: a Compile Mask
    /// dotted, a Net Blanket its own style (#4423) or dashed.
    pub fn region_line_style(&self) -> NetLineStyle {
        match self {
            Self::CompileMask { .. } => NetLineStyle::Dotted,
            Self::Blanket { line_style, .. } => line_style.unwrap_or(NetLineStyle::Dashed),
            Self::NetParameters { .. } | Self::DiffPair { .. } => NetLineStyle::Dashed,
        }
    }

    /// Set a Net Blanket's outline style, `None` for dashed; other
    /// directives are left as they are.
    pub fn set_region_line_style(&mut self, to: Option<NetLineStyle>) {
        if let Self::Blanket { line_style, .. } = self {
            *line_style = to;
        }
    }

    /// Whether a sheet holding this directive needs `snxsch/1.21`: a Net
    /// Blanket with a colour, a fill or a line style of its own (#4423). A
    /// build that reads up to 1.20 drops those keys of a typed directive on
    /// save.
    pub fn needs_blanket_look_format(&self) -> bool {
        match self {
            Self::Blanket {
                color,
                fill,
                line_style,
                ..
            } => color.is_some() || fill.is_some() || line_style.is_some(),
            _ => false,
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
        let flag_color = match self {
            Self::NetParameters { color, .. } | Self::DiffPair { color, .. } => color.is_some(),
            Self::Blanket { .. } | Self::CompileMask { .. } => false,
        };
        flag_color || !self.flag_direction().is_up()
    }
}
