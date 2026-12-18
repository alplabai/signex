//! The equivalents the Add MPN card and Find alternates offer for a line:
//! `search_parts` over a catalog of the open libraries, run off the update
//! thread (#3908), asked for the line's own value, footprint and ratings
//! (or for the words typed), minus the line's own part and what it already
//! lists.

use std::collections::HashSet;
use std::sync::Arc;

use serde_json::Value;
use signex_i18n::I18n;
use signex_output::bom::studio::StudioLine;
use signex_types::project::bom_row_key;
use uuid::Uuid;

use super::state::{AddMode, Suggestion};
use crate::app::Signex;
use crate::app::state::ProjectId;
use crate::library::part_search::{PartCatalog, PartSearch, ValueFilter};
use crate::library::search_words::{SearchQuery, ValueWord};

/// The most equivalents one search lists.
const LIMIT: usize = 20;

/// The part of a footprint name that names its package: the pieces split at
/// `_` and `:`, those with a digit, last first ("C_0805" is "0805").
pub(super) fn package_candidates(footprint: &str) -> Vec<String> {
    let footprint = footprint.trim();
    if footprint.is_empty() {
        return Vec::new();
    }
    let mut out = vec![footprint.to_string()];
    for piece in footprint.rsplit(['_', ':']) {
        let piece = piece.trim();
        if piece.len() >= 3 && piece.chars().any(|c| c.is_ascii_digit()) {
            let piece = piece.to_string();
            if !out.contains(&piece) {
                out.push(piece);
            }
        }
    }
    out
}

/// The first rating the line's description names ("25V", "0.5W", "2A").
pub(super) fn rating_text(description: &str) -> Option<String> {
    description
        .split(|c: char| c.is_whitespace() || c == ',' || c == ';')
        .find(|word| {
            let last = word.chars().last().map(|c| c.to_ascii_uppercase());
            matches!(last, Some('V' | 'A' | 'W'))
                && word.chars().next().is_some_and(|c| c.is_ascii_digit())
                && ValueWord::parse(word).is_some()
        })
        .map(str::to_string)
}

/// The searches to try, in order, for `line`; the first that finds
/// something answers. None when nothing narrows the search.
pub(super) fn searches_for(
    i18n: &I18n,
    line: &StudioLine,
    mode: AddMode,
    query: &str,
) -> Vec<PartSearch> {
    let base = |query: SearchQuery| PartSearch {
        query,
        value: None,
        package: None,
        tolerance: None,
        rating: None,
        min_stock: None,
        quantity: 1,
        limit: LIMIT,
    };
    if mode == AddMode::Mpn {
        let query = query.trim();
        if query.is_empty() {
            return Vec::new();
        }
        return vec![base(SearchQuery::parse(i18n, query))];
    }
    let value = line.value.trim();
    let mut shared = base(SearchQuery::parse(i18n, ""));
    if !value.is_empty() {
        shared.value = Some(match ValueWord::parse(value) {
            Some(word) => ValueFilter::Value(word),
            None => ValueFilter::Text(value.to_string()),
        });
    }
    shared.rating = rating_text(&line.description).and_then(|text| ValueWord::parse(&text));
    let packages = package_candidates(&line.footprint);
    if packages.is_empty() {
        let narrowed = shared.value.is_some() || shared.rating.is_some();
        return if narrowed { vec![shared] } else { Vec::new() };
    }
    packages
        .into_iter()
        .map(|package| PartSearch {
            package: Some(package),
            ..shared.clone()
        })
        .collect()
}

/// The matches of a `search_parts` answer as suggestions, leaving out the
/// line's own part (`own`) and the rows it already lists (`held`).
pub(super) fn suggestions_of(answer: &Value, own: &str, held: &[String]) -> Vec<Suggestion> {
    let Some(matches) = answer.get("matches").and_then(Value::as_array) else {
        return Vec::new();
    };
    matches
        .iter()
        .filter_map(|found| {
            let text = |key: &str| {
                found
                    .get(key)
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_string()
            };
            let row = bom_row_key(&format!("{}/{}", text("library"), text("part"))).ok()?;
            (row != own && !held.contains(&row)).then(|| Suggestion {
                row,
                mpn: text("mpn"),
                manufacturer: text("manufacturer"),
                lifecycle: text("lifecycle"),
            })
        })
        .collect()
}

/// What the Add MPN and Find alternates searches read, owned so they run
/// off the update thread (#3908): the libraries' catalog and the project's
/// own libraries on the agent channel (`None` is every open library).
pub(super) struct SearchScope {
    catalog: Arc<PartCatalog>,
    allowed: Option<HashSet<Uuid>>,
}

impl SearchScope {
    /// The equivalents of `line` in the catalog, best search first, leaving
    /// out the rows the line already lists (`held`).
    pub(super) fn suggestions(
        &self,
        line: &StudioLine,
        held: &[String],
        mode: AddMode,
        query: &str,
    ) -> Vec<Suggestion> {
        // Words fold by the invariant rules, as `search_parts` answers.
        let invariant = I18n::en_us();
        let i18n = invariant.as_ref();
        for search in searches_for(i18n, line, mode, query) {
            let answer = self.catalog.search(i18n, &search, self.allowed.as_ref());
            let found = suggestions_of(&answer, &line.id, held);
            if !found.is_empty() {
                return found;
            }
        }
        Vec::new()
    }
}

impl Signex {
    /// What the searches of `project`'s tab read: the catalog taken at the
    /// current library version (taken again when the version moved) and the
    /// project's libraries. `None` when the tab is gone.
    pub(super) fn bom_search_scope(&mut self, project: ProjectId) -> Option<SearchScope> {
        bom_search_scope(self, project)
    }

    /// The rows the approved list of `line` holds.
    pub(super) fn bom_held(&self, project: ProjectId, line: &str) -> Vec<String> {
        bom_held(self, project, line)
    }

    /// "MPN · Manufacturer" of the library row `key` when a library that
    /// holds it is open, else the key itself.
    pub(super) fn bom_row_label(&self, key: &str) -> String {
        bom_row_label(self, key)
    }
}

fn bom_search_scope(app: &mut Signex, project: ProjectId) -> Option<SearchScope> {
    let version = app.library.data_version;
    let allowed = app.project_library_ids(app.document_state.project_by_id(project));
    let tab = app.document_view.bom_studio_tabs.get_mut(&project)?;
    let catalog = match &tab.edit.search.catalog {
        Some((at, catalog)) if *at == version => Arc::clone(catalog),
        _ => {
            let catalog = Arc::new(PartCatalog::of(&app.library));
            tab.edit.search.catalog = Some((version, Arc::clone(&catalog)));
            catalog
        }
    };
    Some(SearchScope { catalog, allowed })
}

fn bom_held(app: &Signex, project: ProjectId, line: &str) -> Vec<String> {
    app.document_state
        .project_by_id(project)
        .map(|p| p.data.bom_alternates_of(line).to_vec())
        .unwrap_or_default()
}

fn bom_row_label(app: &Signex, key: &str) -> String {
    // `<library id>/<row id>`: an id holds no `/`, so the first one
    // splits the key, and each id is compared in its stored form
    // without building a key per row.
    let Some((library, row_id)) = key.split_once('/') else {
        return key.to_string();
    };
    let mut buffer = uuid::Uuid::encode_buffer();
    for open in &app.library.open_libraries {
        if &*open.library_id.hyphenated().encode_lower(&mut buffer) != library {
            continue;
        }
        for row in open.tables.values().flatten() {
            if &*row.row_id.hyphenated().encode_lower(&mut buffer) == row_id {
                let mfr = row.primary_mpn.manufacturer.as_str();
                return if mfr.is_empty() {
                    row.primary_mpn.mpn.to_string()
                } else {
                    format!("{} · {mfr}", row.primary_mpn.mpn)
                };
            }
        }
    }
    key.to_string()
}
