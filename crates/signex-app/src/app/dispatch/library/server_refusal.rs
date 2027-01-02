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
        server_refusal_line(self, root, feature)
    }

    /// [`Self::server_refusal_line`] for the library called `library`.
    pub(crate) fn server_refusal_named(&self, library: &str, feature: ServerFeature) -> String {
        server_refusal_named(self, library, feature)
    }

    /// Refuse `feature` when the library at `root` is a library-server
    /// library: the reason goes to Messages and `true` comes back, so the
    /// caller stops before anything starts.
    pub(crate) fn refuse_server_library(
        &mut self,
        root: &std::path::Path,
        feature: ServerFeature,
    ) -> bool {
        refuse_server_library(self, root, feature)
    }
}

fn server_refusal_line(app: &Signex, root: &std::path::Path, feature: ServerFeature) -> String {
    app.server_refusal_named(&app.library.library_label(root), feature)
}

fn server_refusal_named(app: &Signex, library: &str, feature: ServerFeature) -> String {
    app.ui_state
        .i18n
        .message_plain(feature.refusal_id(), &[("library", library.into())])
}

fn refuse_server_library(app: &mut Signex, root: &std::path::Path, feature: ServerFeature) -> bool {
    if !app.library.is_server_library_at(root) {
        return false;
    }
    crate::diagnostics::log_warning(app.server_refusal_line(root, feature));
    app.sync_diagnostics_panel_ctx();
    true
}

#[cfg(test)]
#[path = "server_refusal_tests.rs"]
mod tests;
