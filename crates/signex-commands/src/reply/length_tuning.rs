//! The answer of `tune_net_length` and `tune_diff_pair` (#2389).

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// What a length tuning did on a board.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct LengthTuningReply {
    /// The board's file.
    pub document: String,
    /// The length the nets were tuned to, in mm.
    pub target_mm: f64,
    /// The nets lengthened, in the order they were tuned.
    pub nets: Vec<TunedNet>,
    /// The nets left as they were, each with its reason.
    pub skipped: Vec<UntunedNet>,
}

/// A net that was lengthened.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct TunedNet {
    /// Its name.
    pub net: String,
    /// Its routed length now, in mm; null when it cannot be measured.
    pub length_mm: Option<f64>,
}

/// A net that was left as it was.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct UntunedNet {
    /// Its name, else its number.
    pub net: String,
    /// Why it was left.
    pub reason: String,
    /// Whether it was left because it has the target length, or more,
    /// already.
    pub long_enough: bool,
}
