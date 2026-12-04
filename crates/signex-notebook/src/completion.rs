//! Completing a block function as it is typed: `#wav` offers a timing
//! diagram and a register diagram (#3522, mockup row 230). Nothing is
//! completed inside a block's WaveJSON (Q-N5).

use crate::outline::Outline;
use crate::timing::{REGISTER_SKELETON, TIMING_FUNCTION, TIMING_SKELETON, block_text, free_label};

/// The fewest characters after `#` that open the completion.
pub const COMPLETION_MIN_PREFIX: usize = 2;

/// What a completion row writes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BlockCompletionKind {
    /// A timing block with a one-lane signal skeleton.
    Timing,
    /// A timing block with a one-field register skeleton.
    Register,
}

/// One completion row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BlockCompletion {
    pub kind: BlockCompletionKind,
    /// The function it completes, without the `#`.
    pub function: &'static str,
    /// The text that replaces `#` and the prefix.
    pub text: String,
}

/// The rows for `prefix`, the word typed after a `#` on `line`: none
/// unless it is at least [`COMPLETION_MIN_PREFIX`] characters of
/// `wavedrom`. The block is labelled by the line it is written on, as an
/// inserted one is, with `-2`, `-3`, … added when a timing block of
/// `outline` already has that label.
pub fn block_completions(prefix: &str, line: u32, outline: &Outline) -> Vec<BlockCompletion> {
    let opens =
        prefix.chars().count() >= COMPLETION_MIN_PREFIX && TIMING_FUNCTION.starts_with(prefix);
    if !opens {
        return Vec::new();
    }
    [
        (BlockCompletionKind::Timing, "timing", TIMING_SKELETON),
        (BlockCompletionKind::Register, "register", REGISTER_SKELETON),
    ]
    .into_iter()
    .map(|(kind, name, source)| BlockCompletion {
        kind,
        function: TIMING_FUNCTION,
        text: block_text(&free_label(&format!("{name}-{line}"), outline), source),
    })
    .collect()
}
