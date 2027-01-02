//! The names a layout edit is looked up against, from memory only: the
//! project's open sheets (labels, power ports and part designators) and its
//! net classes, and the names of its last net index, which the shell hands
//! over ([`IndexedNames`]). No sheet file is read. A name not found is still
//! taken; the answer lists it as `not_found_in_open_sheets` and ERC flags a
//! stale one.

use std::collections::BTreeSet;

use signex_types::schematic::SchematicSheet;

use crate::app::core::call_context::IndexedNames;
use crate::app::state::{DocumentState, ProjectId};

/// The nets, net classes and parts the app holds for one project.
#[derive(Default)]
pub(crate) struct KnownNames {
    pub(crate) nets: BTreeSet<String>,
    pub(crate) classes: BTreeSet<String>,
    pub(crate) parts: BTreeSet<String>,
}

impl KnownNames {
    /// These names and those of the project's last net index.
    pub(crate) fn with_indexed(mut self, mut indexed: IndexedNames) -> Self {
        self.nets.append(&mut indexed.nets);
        self.parts.append(&mut indexed.parts);
        self
    }

    fn add_sheet(&mut self, sheet: &SchematicSheet) {
        self.nets
            .extend(signex_net::sheet_net_names(sheet).map(str::to_string));
        for symbol in sheet.symbols.iter().filter(|symbol| !symbol.is_power) {
            self.parts.insert(symbol.reference.trim().to_string());
            self.parts.extend(
                symbol
                    .valid_instance_entries()
                    .map(|(_, reference)| reference.trim().to_string()),
            );
        }
    }
}

/// The names of `wanted` that none of `known` holds, in the order asked.
pub(super) fn not_found<'a>(
    wanted: impl IntoIterator<Item = &'a String>,
    known: &[&BTreeSet<String>],
) -> Vec<String> {
    wanted
        .into_iter()
        .filter(|name| !known.iter().any(|names| names.contains(*name)))
        .cloned()
        .collect()
}

impl DocumentState {
    /// The names project `id`'s open sheets and net classes hold.
    pub(crate) fn open_names(&self, id: ProjectId) -> KnownNames {
        let mut names = KnownNames::default();
        if let Some(project) = self.project_by_id(id) {
            let classes = project.data.net_classes.iter();
            names.classes = classes.map(|class| class.name.clone()).collect();
        }
        for (path, engine) in &self.engines {
            if self.document_project(path).is_some_and(|p| p.id == id) {
                names.add_sheet(engine.document());
            }
        }
        names
    }
}
