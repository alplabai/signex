//! The Messages line a library-server library gives a git, history or file
//! feature it does not have (#3425). The control is hidden from state
//! (`LibraryState::is_server_library_at`); this is for a key, a command or
//! an agent that still reaches the handler.

use super::*;
use crate::library::server_gate::ServerFeature;

impl Signex {
    /// The refusal of `feature` for the library whose file is `root`, in the
    /// UI language, without bidi marks (it is a Messages line and an error
    /// text, not mixed-script chrome).
    pub(crate) fn server_refusal_line(
        &self,
        root: &std::path::Path,
        feature: ServerFeature,
    ) -> String {
        let library = self.library.library_label(root);
        self.ui_state
            .i18n
            .message_plain(feature.refusal_id(), &[("library", library.into())])
    }

    /// Refuse `feature` when the library at `root` is a library-server
    /// library: the reason goes to Messages and `true` comes back, so the
    /// caller stops before anything starts.
    pub(crate) fn refuse_server_library(
        &mut self,
        root: &std::path::Path,
        feature: ServerFeature,
    ) -> bool {
        if !self.library.is_server_library_at(root) {
            return false;
        }
        crate::diagnostics::log_warning(self.server_refusal_line(root, feature));
        self.sync_diagnostics_panel_ctx();
        true
    }
}

#[cfg(test)]
#[path = "server_refusal_tests.rs"]
mod tests;
