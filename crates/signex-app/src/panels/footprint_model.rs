//! The footprint Properties panel's 3D model section (#3132): what it shows
//! of the footprint's STEP model and what its buttons send.

use signex_library::StepAttachment;

/// Hex digits of the model's SHA-256 the section shows.
const SHOWN_HASH_DIGITS: usize = 16;

/// A press in the 3D model section, for the footprint editor in view.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FpModelMsg {
    /// Attach STEP…: the STEP file dialog, as Tools ▸ Attach STEP Model….
    AttachClicked,
    /// Remove: the footprint's model comes off, one undo step.
    RemoveClicked,
}

/// The attached model as the section shows it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FootprintModelSummary {
    /// The model's original file name.
    pub filename: String,
    /// The start of its SHA-256.
    pub hash: String,
}

impl FootprintModelSummary {
    pub fn of(attachment: &StepAttachment) -> Self {
        Self {
            filename: attachment.filename.clone(),
            hash: attachment
                .content_hash
                .chars()
                .take(SHOWN_HASH_DIGITS)
                .collect(),
        }
    }
}
