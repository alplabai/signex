//! The names a layout edit is looked up against, from memory only: the
//! project's open sheets (labels, power ports and part designators), its net
//! classes and the project net index the app last built, if any. No sheet
//! file is read. A name not found here is still taken; the answer lists it
//! as `not_found_in_open_sheets` and ERC flags a stale one.

use std::collections::BTreeSet;

use signex_types::schematic::SchematicSheet;

use crate::app::Signex;
use crate::app::state::ProjectId;

/// The nets, net classes and parts the app holds for one project.
pub(crate) struct KnownNames {
    pub(crate) nets: BTreeSet<String>,
    pub(crate) classes: BTreeSet<String>,
    pub(crate) parts: BTreeSet<String>,
}

impl KnownNames {
    /// The names of `wanted` not found in `known`, in the order asked.
    pub(super) fn missing<'a>(
        known: &BTreeSet<String>,
        wanted: impl IntoIterator<Item = &'a String>,
    ) -> Vec<String> {
        wanted
            .into_iter()
            .filter(|name| !known.contains(*name))
            .cloned()
            .collect()
    }
}

fn add_sheet(names: &mut KnownNames, sheet: &SchematicSheet) {
    names
        .nets
        .extend(signex_net::sheet_net_names(sheet).map(str::to_string));
    for symbol in sheet.symbols.iter().filter(|symbol| !symbol.is_power) {
        names.parts.insert(symbol.reference.trim().to_string());
        names.parts.extend(
            symbol
                .valid_instance_entries()
                .map(|(_, reference)| reference.trim().to_string()),
        );
    }
}

impl Signex {
    /// What the app holds of project `id`'s names, without reading a file.
    /// Also what the Layout page's Add lists and the Modules panel's
    /// unassigned count read.
    pub(crate) fn layout_known_names(&self, id: ProjectId) -> KnownNames {
        let docs = &self.document_state;
        let mut names = KnownNames {
            nets: BTreeSet::new(),
            classes: BTreeSet::new(),
            parts: BTreeSet::new(),
        };
        if let Some(project) = docs.project_by_id(id) {
            let classes = project.data.net_classes.iter();
            names.classes = classes.map(|class| class.name.clone()).collect();
        }
        for (path, engine) in &docs.engines {
            if docs.document_project(path).is_some_and(|p| p.id == id) {
                add_sheet(&mut names, engine.document());
            }
        }
        // The last index built for the project, however old: a hint for the
        // note, never a reason to refuse.
        if let Some(data) = self.document_view.net_nav.index.latest(id) {
            let index = &data.index;
            let nets = (0..index.net_count()).filter_map(|i| index.net(i));
            names.nets.extend(
                nets.map(|net| net.name.clone())
                    .filter(|name| !name.is_empty()),
            );
            let placed = index.placed_symbols().iter();
            names
                .parts
                .extend(placed.map(|symbol| symbol.designator.clone()));
        }
        names
    }
}
