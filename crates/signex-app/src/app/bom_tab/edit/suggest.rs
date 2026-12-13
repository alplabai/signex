//! The equivalents the Add MPN card and Find alternates offer for a line:
//! `search_parts` over the open libraries' cache, asked for the line's own
//! value, footprint and ratings (or for the words typed), minus the line's
//! own part and what it already lists.

use serde_json::Value;
use signex_i18n::I18n;
use signex_output::bom::studio::StudioLine;
use signex_types::project::bom_row_key;

use super::state::{AddMode, Suggestion};
use crate::app::Signex;
use crate::app::state::ProjectId;
use crate::library::part_search::{PartSearch, ValueFilter, search_parts};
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

impl Signex {
    /// The equivalents of `line` in the open libraries, best search first.
    pub(super) fn bom_suggestions(
        &self,
        project: ProjectId,
        line: &StudioLine,
        mode: AddMode,
        query: &str,
    ) -> Vec<Suggestion> {
        let loaded = self.document_state.project_by_id(project);
        let held: Vec<String> = loaded
            .map(|p| p.data.bom_alternates_of(&line.id).to_vec())
            .unwrap_or_default();
        let scope = self.project_library_ids(loaded);
        // Words fold by the invariant rules, as `search_parts` answers.
        let invariant = I18n::en_us();
        let i18n = invariant.as_ref();
        for search in searches_for(i18n, line, mode, query) {
            let answer = search_parts(&self.library, i18n, &search, scope.as_ref());
            let found = suggestions_of(&answer, &line.id, &held);
            if !found.is_empty() {
                return found;
            }
        }
        Vec::new()
    }

    /// "MPN · Manufacturer" of the library row `key` when a library that
    /// holds it is open, else the key itself.
    pub(super) fn bom_row_label(&self, key: &str) -> String {
        // `<library id>/<row id>`: an id holds no `/`, so the first one
        // splits the key, and each id is compared in its stored form
        // without building a key per row.
        let Some((library, row_id)) = key.split_once('/') else {
            return key.to_string();
        };
        let mut buffer = uuid::Uuid::encode_buffer();
        for open in &self.library.open_libraries {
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
}
