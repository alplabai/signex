//! The BOM's Lifecycle column (#1297): the library state of each part, as the
//! words a BOM shows. `signex_library::LifecycleState::bom_word` makes the
//! words; this crate only ranks and carries them. See `docs/BOM_COLUMNS.md`.

use std::collections::HashMap;

use crate::{BomComponent, BomRow, BomTable, MPN_FIELDS, mpn_key};

/// A released part.
pub const ACTIVE: &str = "Active";
/// A deprecated part.
pub const NRND: &str = "NRND";
/// An obsolete part.
pub const EOL: &str = "EOL";
/// A part still in draft.
pub const DRAFT: &str = "Draft";
/// A part submitted for review.
pub const IN_REVIEW: &str = "In review";
/// A part with no library row, so no state.
pub const UNKNOWN: &str = "Unknown";

/// How bad `word` is for a build, higher is worse: EOL, NRND, Unknown, Draft
/// and In review (equal), Active. A word that is none of these ranks as
/// Unknown.
pub fn severity(word: &str) -> u8 {
    match word {
        EOL => 4,
        NRND => 3,
        DRAFT | IN_REVIEW => 1,
        ACTIVE => 0,
        _ => 2,
    }
}

/// The worst of `words` by [`severity`], the first of equals; `None` for no
/// words.
pub fn worst<'a>(words: impl IntoIterator<Item = &'a str>) -> Option<&'a str> {
    words.into_iter().fold(None, |held, word| match held {
        Some(kept) if severity(kept) >= severity(word) => Some(kept),
        _ => Some(word),
    })
}

/// The lifecycle word of each library part, found the way prices are: by
/// library row, else by MPN.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LifecycleBook {
    /// By library row: [`crate::library_row_key`] of the placed symbol's row.
    pub by_row: HashMap<String, String>,
    /// By MPN, normalised with [`mpn_key`], for parts placed without a link.
    pub by_mpn: HashMap<String, String>,
}

impl LifecycleBook {
    /// The word of `part`: its library row's, else its MPN's, else
    /// [`UNKNOWN`].
    pub fn word_for(&self, part: &BomComponent) -> &str {
        let by_row = part
            .library_row
            .as_ref()
            .and_then(|key| self.by_row.get(key));
        by_row
            .or_else(|| {
                MPN_FIELDS
                    .iter()
                    .find_map(|wanted| {
                        part.custom
                            .iter()
                            .find(|(key, value)| {
                                key.eq_ignore_ascii_case(wanted) && !value.trim().is_empty()
                            })
                            .map(|(_, value)| value.as_str())
                    })
                    .and_then(|mpn| self.by_mpn.get(&mpn_key(mpn)))
            })
            .map_or(UNKNOWN, String::as_str)
    }
}

/// Give each row of `table` the worst lifecycle word of its parts
/// (`members` are the indices into `components`, as
/// [`crate::build_table_with_members`] returns them): EOL, then NRND, then
/// Unknown, then Draft and In review, then Active. A row with no part gets
/// [`UNKNOWN`].
pub fn apply_lifecycles(
    table: &mut BomTable,
    members: &[Vec<usize>],
    components: &[BomComponent],
    book: &LifecycleBook,
) {
    for (row, parts) in table.rows.iter_mut().zip(members) {
        row.lifecycle = Some(
            worst(
                parts
                    .iter()
                    .filter_map(|&index| components.get(index))
                    .map(|part| book.word_for(part)),
            )
            .unwrap_or(UNKNOWN)
            .to_string(),
        );
    }
}

impl BomRow {
    /// The lifecycle word the Lifecycle column shows: empty until
    /// [`apply_lifecycles`] has run.
    pub fn lifecycle_word(&self) -> &str {
        self.lifecycle.as_deref().unwrap_or_default()
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use super::*;
    use crate::{BomContext, BomEngineOptions, BomMetadata, build_table_with_members};

    fn part(reference: &str, row: Option<&str>, mpn: Option<&str>) -> BomComponent {
        BomComponent {
            reference: reference.into(),
            name: "R".into(),
            value: "10k".into(),
            footprint: String::new(),
            lib_ref: "Device:R".into(),
            description: String::new(),
            dnp: false,
            in_bom: true,
            on_board: true,
            variant_fitted: None,
            base_fitted: None,
            custom: mpn
                .map(|mpn| BTreeMap::from([("MPN".to_string(), mpn.to_string())]))
                .unwrap_or_default(),
            unit_conflicts: Vec::new(),
            library_row: row.map(str::to_string),
        }
    }

    fn book() -> LifecycleBook {
        LifecycleBook {
            by_row: HashMap::from([
                ("l/active".to_string(), ACTIVE.to_string()),
                ("l/eol".to_string(), EOL.to_string()),
                ("l/draft".to_string(), DRAFT.to_string()),
            ]),
            by_mpn: HashMap::from([(mpn_key("RC0603"), NRND.to_string())]),
        }
    }

    fn lifecycles(parts: Vec<BomComponent>, grouped: bool) -> Vec<String> {
        let ctx = BomContext {
            components: parts,
            metadata: BomMetadata::default(),
        };
        let opts = BomEngineOptions {
            grouping: if grouped {
                crate::BomGrouping::Grouped
            } else {
                crate::BomGrouping::Ungrouped
            },
            include_dnp: false,
            include_not_fitted: false,
            include_excluded_from_bom: false,
            include_not_on_board: false,
        };
        let (mut table, members) = build_table_with_members(&ctx, &opts);
        apply_lifecycles(&mut table, &members, &ctx.components, &book());
        table
            .rows
            .iter()
            .map(|r| r.lifecycle_word().into())
            .collect()
    }

    #[test]
    fn the_order_is_eol_nrnd_unknown_draft_active() {
        assert!(severity(EOL) > severity(NRND));
        assert!(severity(NRND) > severity(UNKNOWN));
        assert!(severity(UNKNOWN) > severity(DRAFT));
        assert_eq!(severity(DRAFT), severity(IN_REVIEW));
        assert!(severity(DRAFT) > severity(ACTIVE));
        assert_eq!(worst([ACTIVE, NRND, DRAFT]), Some(NRND));
        assert_eq!(worst([ACTIVE, UNKNOWN]), Some(UNKNOWN));
        assert_eq!(worst([DRAFT, ACTIVE]), Some(DRAFT));
        assert_eq!(worst([]), None);
    }

    #[test]
    fn a_part_is_found_by_row_then_by_mpn_else_unknown() {
        let book = book();
        assert_eq!(book.word_for(&part("R1", Some("l/eol"), None)), EOL);
        assert_eq!(book.word_for(&part("R2", None, Some("rc0603"))), NRND);
        assert_eq!(
            book.word_for(&part("R3", Some("l/eol"), Some("RC0603"))),
            EOL
        );
        assert_eq!(book.word_for(&part("R4", Some("l/gone"), None)), UNKNOWN);
        assert_eq!(book.word_for(&part("R5", None, None)), UNKNOWN);
    }

    #[test]
    fn a_grouped_line_shows_its_worst_part() {
        // Same value and name: one line; the library row is not grouped on.
        let words = lifecycles(
            vec![
                part("R1", Some("l/active"), None),
                part("R2", Some("l/eol"), None),
                part("R3", Some("l/draft"), None),
            ],
            true,
        );
        assert_eq!(words, vec![EOL.to_string()]);
        let words = lifecycles(
            vec![
                part("R1", Some("l/active"), None),
                part("R2", Some("l/draft"), None),
            ],
            true,
        );
        assert_eq!(words, vec![DRAFT.to_string()]);
    }

    #[test]
    fn an_ungrouped_part_shows_its_own_word_and_a_stranger_is_unknown() {
        let words = lifecycles(
            vec![part("R1", Some("l/active"), None), part("R2", None, None)],
            false,
        );
        assert_eq!(words, vec![ACTIVE.to_string(), UNKNOWN.to_string()]);
    }
}
