//! Generated footprint features (mockup row 124): the switches and values
//! the Properties panel edits, and the strokes the last bake made from them.
//! The courtyard line width applies to the courtyard outline whatever drew it.
//! The strokes stay out of the hand-drawn silk and fab lists, so a re-bake
//! never touches those. See `docs/FOOTPRINT_SKETCH.md`, "Generated features".

use serde::{Deserialize, Serialize};

use super::{FpGraphic, Pad, default_true};

/// The pad the Pin 1 marker sits beside when the footprint names none.
pub const DEFAULT_PIN_ONE_PAD: &str = "1";

/// Silkscreen outline line width a footprint starts with, in mm.
pub const DEFAULT_SILK_LINE_WIDTH_MM: f64 = 0.12;
/// Silkscreen clearance to the pads a footprint starts with, in mm.
pub const DEFAULT_PAD_CLEARANCE_MM: f64 = 0.20;
/// Courtyard line width a footprint starts with, in mm (mockup row 124).
pub const DEFAULT_COURTYARD_LINE_WIDTH_MM: f64 = 0.05;

fn default_courtyard_line_width() -> f64 {
    DEFAULT_COURTYARD_LINE_WIDTH_MM
}

fn default_silk_line_width() -> f64 {
    DEFAULT_SILK_LINE_WIDTH_MM
}

fn default_pad_clearance() -> f64 {
    DEFAULT_PAD_CLEARANCE_MM
}

fn is_off(value: &bool) -> bool {
    !*value
}

/// What a footprint generates. All off at the defaults, which is not written
/// to the file, so such a footprint keeps its lower format token.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct GeneratedFeatures {
    /// Stroke width of the courtyard outline on the board, in mm.
    #[serde(default = "default_courtyard_line_width")]
    pub courtyard_line_width_mm: f64,
    #[serde(default, skip_serializing_if = "is_off")]
    pub silk_outline: bool,
    #[serde(default = "default_silk_line_width")]
    pub silk_line_width_mm: f64,
    #[serde(default = "default_pad_clearance")]
    pub pad_clearance_mm: f64,
    #[serde(default = "default_true")]
    pub pin_one_marker: bool,
    /// The number of the pad the Pin 1 marker sits beside (#4219); unset is
    /// pad [`DEFAULT_PIN_ONE_PAD`] and is not written (`snxfpt/1.13`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pin_one_pad: Option<String>,
    #[serde(default, skip_serializing_if = "is_off")]
    pub assembly_outline: bool,
    /// Front silkscreen strokes of the last bake.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub silk: Vec<FpGraphic>,
    /// Front assembly strokes of the last bake.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub assembly: Vec<FpGraphic>,
}

impl Default for GeneratedFeatures {
    fn default() -> Self {
        Self {
            courtyard_line_width_mm: DEFAULT_COURTYARD_LINE_WIDTH_MM,
            silk_outline: false,
            silk_line_width_mm: DEFAULT_SILK_LINE_WIDTH_MM,
            pad_clearance_mm: DEFAULT_PAD_CLEARANCE_MM,
            pin_one_marker: true,
            pin_one_pad: None,
            assembly_outline: false,
            silk: Vec::new(),
            assembly: Vec::new(),
        }
    }
}

impl GeneratedFeatures {
    /// Nothing to store: every switch and value is at its default.
    pub fn is_default(&self) -> bool {
        *self == Self::default()
    }

    /// The number of the pad the Pin 1 marker sits beside.
    pub fn pin_one_number(&self) -> &str {
        self.pin_one_pad.as_deref().unwrap_or(DEFAULT_PIN_ONE_PAD)
    }

    /// Put the Pin 1 marker beside the pad numbered `number`. Pad
    /// [`DEFAULT_PIN_ONE_PAD`] is the default, so it is stored as unset and
    /// the file keeps its bytes and token.
    pub fn set_pin_one_number(&mut self, number: &str) {
        self.pin_one_pad = (number != DEFAULT_PIN_ONE_PAD).then(|| number.to_owned());
    }

    /// The pads went from `before` to `after`: when the pad the setting
    /// names was renamed, the marker follows it (#4219). Followed only when
    /// the setting is set, its pad is gone from `after`, the pad count is
    /// the same and the pad at that place now has another number; anything
    /// else leaves the setting as it is.
    pub fn follow_renamed_pad(&mut self, before: &[Pad], after: &[Pad]) {
        let Some(named) = self.pin_one_pad.as_deref() else {
            return;
        };
        if before.len() != after.len() || after.iter().any(|pad| pad.number == named) {
            return;
        }
        let Some(at) = before.iter().position(|pad| pad.number == named) else {
            return;
        };
        let renamed = after[at].number.clone();
        self.set_pin_one_number(&renamed);
    }
}
