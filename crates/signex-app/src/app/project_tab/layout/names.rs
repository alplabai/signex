//! The names of the last project net index, which the window holds.

use crate::app::Signex;
use crate::app::core::call_context::IndexedNames;
use crate::app::state::ProjectId;
use crate::app::state::commands::known_names::KnownNames;

impl Signex {
    /// What the app holds of project `id`'s names, without reading a file:
    /// what the Layout page's Add lists and the Modules panel's unassigned
    /// count read, and what a layout command looks a name up in.
    pub(crate) fn layout_known_names(&self, id: ProjectId) -> KnownNames {
        known_names(self, id)
    }
}

fn known_names(app: &Signex, id: ProjectId) -> KnownNames {
    (app.document_state.open_names(id)).with_indexed(indexed_names(app, id))
}

/// The names of the last index built for project `id`, however old; none
/// without one.
pub(crate) fn indexed_names(app: &Signex, id: ProjectId) -> IndexedNames {
    let Some(data) = app.document_view.net_nav.index.latest(id) else {
        return IndexedNames::default();
    };
    let index = &data.index;
    let nets = (0..index.net_count()).filter_map(|i| index.net(i));
    let placed = index.placed_symbols().iter();
    IndexedNames {
        nets: nets
            .map(|net| net.name.clone())
            .filter(|name| !name.is_empty())
            .collect(),
        parts: placed.map(|symbol| symbol.designator.clone()).collect(),
    }
}
