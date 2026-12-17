//! Which library rows a Refresh prices press asks the distributors about:
//! the rows the tab's lines use. A line names its library row in its id
//! (`<library id>/<row id>`), its approved alternates are library rows too,
//! and a line placed without a link is found by its MPN.

use std::collections::HashSet;
use std::path::PathBuf;

use signex_output::bom::studio::StudioLine;
use signex_output::bom::{library_row_key, mpn_key};
use signex_types::project::BomLineAlternates;
use uuid::Uuid;

use crate::library::state::LibraryState;

#[cfg(test)]
thread_local! {
    /// Test probe: how many refresh plans this thread built.
    pub(crate) static PLANS_BUILT: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// The rows of one open library to refresh.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LibraryTarget {
    /// The `.snxlib` file.
    pub path: PathBuf,
    pub name: String,
    pub rows: HashSet<Uuid>,
}

/// Every open library holding a row the tab's lines use.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct RefreshPlan {
    pub libraries: Vec<LibraryTarget>,
}

impl RefreshPlan {
    /// The rows of `library` that `lines` use, with the project's
    /// `alternates` for them.
    pub fn of(
        lines: &[StudioLine],
        alternates: &[BomLineAlternates],
        library: &LibraryState,
    ) -> Self {
        #[cfg(test)]
        PLANS_BUILT.with(|built| built.set(built.get() + 1));
        let mut keys: HashSet<&str> = lines.iter().map(|line| line.id.as_str()).collect();
        for entry in alternates {
            if keys.contains(entry.line.as_str()) {
                keys.extend(entry.rows.iter().map(String::as_str));
            }
        }
        let mpns: HashSet<String> = lines
            .iter()
            .filter_map(|line| line.mpn.as_deref())
            .map(mpn_key)
            .filter(|key| !key.is_empty())
            .collect();
        let mut libraries = Vec::new();
        for open in &library.open_libraries {
            let id = open.library_id.to_string();
            let rows: HashSet<Uuid> = open
                .tables
                .values()
                .flatten()
                .filter(|row| {
                    keys.contains(library_row_key(&id, &row.row_id.to_string()).as_str())
                        || mpns.contains(&mpn_key(&row.primary_mpn.mpn))
                })
                .map(|row| row.row_id)
                .collect();
            if !rows.is_empty() {
                libraries.push(LibraryTarget {
                    path: open.root.clone(),
                    name: open.display_name.clone(),
                    rows,
                });
            }
        }
        Self { libraries }
    }

    pub fn is_empty(&self) -> bool {
        self.libraries.is_empty()
    }
}
