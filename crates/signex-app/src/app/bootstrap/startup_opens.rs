//! The open messages a launch dispatches for its command-line documents.

use super::super::*;

impl Signex {
    /// The open messages a launch with `paths` dispatches, in argv order.
    pub fn startup_open_messages(paths: Vec<std::path::PathBuf>) -> Vec<Message> {
        paths
            .into_iter()
            .map(|path| Message::File(FileMsg::Opened(Some(path))))
            .collect()
    }
}
