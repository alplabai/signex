//! A panel's row search: the typed query folded once, so a panel with many
//! rows does not fold it again for every row it lays out.

use signex_i18n::I18n;

/// The search query folded for matching; empty keeps every row.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct SearchNeedle(String);

impl SearchNeedle {
    /// `query`, trimmed and folded by the language of `i18n`.
    pub fn new(i18n: &I18n, query: &str) -> Self {
        Self(i18n.fold_for_search(query.trim()))
    }

    /// Whether no search is typed.
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// Whether a row labelled `label` passes the search.
    pub fn finds(&self, i18n: &I18n, label: &str) -> bool {
        self.is_empty() || i18n.fold_for_search(label).contains(&self.0)
    }
}

#[cfg(test)]
mod tests {
    use super::SearchNeedle;

    #[test]
    fn an_empty_search_keeps_every_row_and_a_query_folds_once() {
        let i18n = signex_i18n::I18n::en_us_ref();
        let none = SearchNeedle::new(i18n, "   ");
        assert!(none.is_empty());
        assert!(none.finds(i18n, "Layer"));
        let wid = SearchNeedle::new(i18n, " WID ");
        assert!(!wid.is_empty());
        assert!(wid.finds(i18n, "Track width"));
        assert!(!wid.finds(i18n, "Layer"));
    }
}
