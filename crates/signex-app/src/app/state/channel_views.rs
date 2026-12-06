//! The sheets shown as a channel view (#1279, #2737): the core's write of
//! `CompiledDesigns::channel_views`, which every edit gate reads.

use std::path::PathBuf;

use super::DocumentState;

impl DocumentState {
    /// Show the sheet at `sheet` on channel `channel` (1-based), or on
    /// Editor for `None`.
    pub(crate) fn show_channel(&mut self, sheet: PathBuf, channel: Option<u32>) {
        let views = &mut self.compiled_design.channel_views;
        match channel {
            Some(index) => {
                views.insert(sheet, index);
            }
            None => {
                views.remove(&sheet);
            }
        }
    }
}
