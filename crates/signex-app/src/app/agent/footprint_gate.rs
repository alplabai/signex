//! The document gate on a footprint (#3803): an agent acts on a footprint
//! open in a tab only when one open project alone owns it
//! (`DocumentState::footprint_owner`); otherwise it is refused with the
//! reason it belongs to no project. See `docs/AGENT_SOCKET.md`.

use signex_commands::DocumentTarget;

use crate::app::state::FootprintRefusal;
use crate::app::{DocumentKey, Signex};

/// What every footprint refusal ends with: the rule it broke.
const ONE_OWNER_ONLY: &str = "an agent edits a footprint only when one open project alone owns it: in a library only that project lists, as project-local, or loose in that project's folder";

impl Signex {
    /// Why an agent may not act on the open footprint `target` names; `None`
    /// when it may, or when `target` names no open footprint. The request's
    /// own Messages line carries the reason (`answer_agent`).
    pub(super) fn footprint_refusal(&self, target: &DocumentTarget) -> Option<String> {
        footprint_refusal(self, target)
    }
}

fn footprint_refusal(app: &Signex, target: &DocumentTarget) -> Option<String> {
    let footprints = (app.all_document_entries().into_iter())
        .filter(|entry| matches!(entry.key, Some(DocumentKey::Footprint(_))))
        .collect();
    let entry = app.entry_named(footprints, target)?;
    let (name, path) = (&entry.name, entry.path.as_deref()?);
    // The reason before the name and the path: Messages keeps a line's
    // first 160 bytes.
    let (why, at) = match app.document_state.footprint_owner(path).err()? {
        FootprintRefusal::SharedLibrary(at) => ("a shared or global library", at),
        FootprintRefusal::UnlistedLibrary(at) => ("an open library no open project lists", at),
        FootprintRefusal::ListedByMany(at) => ("a library more than one open project lists", at),
        FootprintRefusal::FolderOfMany(at) => ("the folder of more than one open project", at),
    };
    let at = at.display();
    Some(format!("{why} holds {name} ({at}): {ONE_OWNER_ONLY}"))
}
