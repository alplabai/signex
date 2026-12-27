//! A last compile that could not read a sheet (#4221), for the tests of the
//! canvas edits that set every channel's copy from the channel strip.

use std::sync::Arc;

use super::state::CompiledResult;
use crate::app::Signex;
use crate::app::state::ProjectId;

/// Record for `project` a compile that could not read `gone.snxsch`.
pub(crate) fn with_an_unread_compile(app: &mut Signex, project: ProjectId) {
    app.document_state.compiled_design.results.insert(
        project,
        CompiledResult {
            design: Arc::new(signex_net::CompiledDesign::default()),
            paths: Default::default(),
            compiled_at: chrono::DateTime::<chrono::Utc>::UNIX_EPOCH,
            miniatures: Default::default(),
            channel_symbols: Default::default(),
            stale: Default::default(),
            has_unread_sheets: true,
            unread_paths: vec!["gone.snxsch".into()],
            bare_links_missing: Vec::new(),
        },
    );
}
