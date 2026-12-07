//! The saved channel naming a design's parts and nets are named through.

use signex_types::project::ChannelNaming;

use super::{ChannelDesignators, ProjectGraph};

/// The saved channel naming to name `design`'s parts and nets through;
/// `None` when the design has a channel and the project's saved naming
/// cannot be read (`is_unreadable`), since an output named from the default
/// naming would not be the project's. A design with no repeated sheet names
/// nothing through it and is unaffected. See `docs/MULTI_CHANNEL.md`,
/// "Stitching".
pub fn naming_for_design<'a>(
    naming: &'a ChannelNaming,
    is_unreadable: bool,
    design: &ProjectGraph,
) -> Option<&'a ChannelNaming> {
    if is_unreadable && ChannelDesignators::of_project(design, naming).has_channels() {
        return None;
    }
    Some(naming)
}
