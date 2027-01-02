//! The one place a document is given an id it does not have (#2172). Which
//! documents those are, and what each gets, is decided in
//! `state/document_identity.rs`; here Messages names every repeated id, and
//! the project's waivers follow a sheet's new one.

use crate::app::Signex;
use crate::app::document::DocumentKey;
use crate::app::engine_ids::app_ids;
use crate::app::state::WaiverFollow;

impl Signex {
    /// Make every loaded document's id present and unique. Returns the
    /// documents that were given a new id.
    pub(crate) fn reconcile_document_ids(&mut self) -> Vec<DocumentKey> {
        reconcile_document_ids(self)
    }
}

fn reconcile_document_ids(app: &mut Signex) -> Vec<DocumentKey> {
    // Documents are first seen in tab order, so the order a copy was opened
    // in decides who keeps the id.
    let opened: Vec<DocumentKey> = (app.document_state.tabs.iter())
        .filter_map(DocumentKey::of)
        .collect();
    let mut repaired = Vec::new();
    for repair in app
        .document_state
        .repair_document_ids(&opened, &mut app_ids())
    {
        if let Some(repeated) = &repair.repeated {
            let (label, owner) = (&repeated.document, &repeated.owner);
            crate::diagnostics::log_warning(format!(
                "{label} has the same document id as {owner}; it was given a new id, \
                 which its next save writes"
            ));
        }
        // Net waivers name their sheet by id: they move with it.
        if let (DocumentKey::Schematic(path), Some(old)) = (&repair.key, repair.sheet_was) {
            let owner = app.waiver_owner_of(path);
            app.follow_waivers(owner, old, repair.id.as_uuid(), WaiverFollow::Copy);
        }
        repaired.push(repair.key);
    }
    repaired
}
