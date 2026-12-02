//! The parts by variants matrix of the Variants section (#1293): one row per
//! part, a column for Base and one per variant definition. The parts are the
//! BOM's: every placement of every sheet, power ports left out, the units of
//! one part grouped once, each showing the value the BOM lists (an `=` value
//! evaluated on its sheet, #1986).

use signex_types::designator::compare_references;
use signex_types::project::{PlacedPart, is_base_variant};
use signex_types::schematic::{PartKey, Symbol, group_into_parts, normalized_lib_id};

use super::channels::{MatrixChannels, RowChannel, row_channel};
use super::part_is_fitted;
use crate::ExportContext;
use crate::bom::shown_parts;

/// Which parts each variant fits, read from a project's sheets.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct VariantMatrix {
    /// The variant definitions the columns after Base stand for, as read.
    pub variants: Vec<String>,
    /// One row per part, in designator order.
    pub rows: Vec<VariantRow>,
}

/// One part of a [`VariantMatrix`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VariantRow {
    pub designator: String,
    /// The placed part (`settings::part_link`): what the project's variant
    /// settings find it by.
    pub link: Option<signex_types::pcb::SymbolLink>,
    /// The value the BOM lists: an `=` value evaluated on its sheet.
    pub value: String,
    /// The value as written, which the parts filter also matches.
    pub source_value: String,
    pub footprint: String,
    /// Fitted per column: Base first, then each of [`VariantMatrix::variants`].
    pub fitted: Vec<bool>,
    /// The part's own fields as its sheets set them (fit-state fields left
    /// out), by name: what a variant's parameter value replaces.
    pub parameters: Vec<(String, String)>,
    /// Per column, whether the variant gives the part a parameter value of
    /// its own (`VariantMatrix::with_settings`); never Base.
    pub overridden: Vec<bool>,
    /// Set when the row is one channel's copy of a part in a repeated sheet
    /// (#2662).
    pub channel: Option<RowChannel>,
    /// The library row the part was placed from
    /// ([`signex_bom::library_row_key`]), as the BOM keys it: what a cost
    /// is priced from first (#3136).
    pub library_row: Option<String>,
}

/// How many parts Base and each variant fit ([`VariantMatrix::fitted_counts`]).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FittedCounts {
    /// The parts read.
    pub placed: usize,
    /// Base's count first, then one per variant asked for; `None` for a
    /// variant the matrix was not read for.
    pub fitted: Vec<Option<usize>>,
}

impl VariantRow {
    /// Whether Base fits the part.
    pub fn base_fitted(&self) -> bool {
        self.fitted.first().copied().unwrap_or(true)
    }

    /// Whether the variant in `column` fits the part differently from Base,
    /// or gives it a parameter value of its own.
    pub fn differs_at(&self, column: usize) -> bool {
        column > 0
            && (self
                .fitted
                .get(column)
                .is_some_and(|&fitted| fitted != self.base_fitted())
                || self.is_overridden_at(column))
    }

    /// Whether the variant in `column` gives the part a parameter value of
    /// its own.
    pub fn is_overridden_at(&self, column: usize) -> bool {
        self.overridden.get(column).copied().unwrap_or(false)
    }

    /// Whether any variant fits the part differently from Base.
    pub fn differs(&self) -> bool {
        (1..self.fitted.len()).any(|column| self.differs_at(column))
    }

    /// Whether the row passes the parts filter: terms split at commas and
    /// spaces, any of which matches the designator, the value as written or
    /// the value shown (evaluated), ignoring case. A term with `*` is a wildcard pattern over the whole text
    /// (`U*`); a term without one matches anywhere in it (`10k`). An empty
    /// filter passes every row.
    pub fn matches(&self, filter: &str) -> bool {
        let mut terms = filter
            .split(|c: char| c == ',' || c.is_whitespace())
            .filter(|term| !term.is_empty())
            .peekable();
        if terms.peek().is_none() {
            return true;
        }
        terms.any(|term| {
            term_matches(term, &self.designator)
                || term_matches(term, &self.source_value)
                || term_matches(term, &self.value)
        })
    }
}

impl VariantMatrix {
    /// The column of `variant`: 0 for Base (`None` or Base's name), else its
    /// place after Base among the variants read (ignoring ASCII case);
    /// `None` for a variant this matrix was not read for.
    pub fn column(&self, variant: Option<&str>) -> Option<usize> {
        match variant.filter(|name| !is_base_variant(name)) {
            None => Some(0),
            Some(name) => self
                .variants
                .iter()
                .position(|read| read.eq_ignore_ascii_case(name.trim()))
                .map(|index| index + 1),
        }
    }

    /// How many parts the variant in `column` fits.
    pub fn fitted_count(&self, column: usize) -> usize {
        self.rows
            .iter()
            .filter(|row| row.fitted.get(column).copied().unwrap_or(false))
            .count()
    }

    /// How many parts Base and each of `variants` fit, out of the parts
    /// read: the counts the Variants panel and the status bar's variant list
    /// show (mockup row 59). Ask it of the matrix with the variant settings
    /// laid over it ([`Self::with_settings`]), as the Variant Manager shows it.
    pub fn fitted_counts(&self, variants: &[String]) -> FittedCounts {
        let fitted = std::iter::once(None)
            .chain(variants.iter().map(|name| Some(name.as_str())))
            .map(|name| self.column(name).map(|column| self.fitted_count(column)))
            .collect();
        FittedCounts {
            placed: self.rows.len(),
            fitted,
        }
    }

    /// How many parts the variant in `column` fits differently from Base.
    pub fn changes(&self, column: usize) -> usize {
        self.rows
            .iter()
            .filter(|row| row.differs_at(column))
            .count()
    }

    /// How many parts some variant fits differently from Base.
    pub fn differing_rows(&self) -> usize {
        self.rows.iter().filter(|row| row.differs()).count()
    }

    /// How many cells differ from Base, over every variant.
    pub fn differing_cells(&self) -> usize {
        (1..=self.variants.len())
            .map(|column| self.changes(column))
            .sum()
    }

    /// What the sheets say of the part `placed` names in the variant in
    /// `column` (#3377): the row found as the variant settings find a part,
    /// by the placed part when both know it, else by the designator. `None`
    /// when no row is that part or the column was not read.
    pub fn sheet_fit(&self, placed: PlacedPart<'_>, column: usize) -> Option<bool> {
        let row = self
            .rows
            .iter()
            .find(|row| match (row.link.as_ref(), placed.link) {
                (Some(own), Some(link)) => own.names_part(&link.sheet, &link.units),
                _ => row.designator == placed.designator.trim(),
            })?;
        row.fitted.get(column).copied()
    }
}

/// The matrix of the parts `ctx` places, for Base and each of `variants`.
pub fn variant_matrix(ctx: &ExportContext, variants: &[String]) -> VariantMatrix {
    variant_matrix_in_channels(ctx, variants, &MatrixChannels::default())
}

/// [`variant_matrix`], each row placed in one of `channels` marked as that
/// channel's copy of its part.
pub fn variant_matrix_in_channels(
    ctx: &ExportContext,
    variants: &[String],
    channels: &MatrixChannels,
) -> VariantMatrix {
    let shown = shown_parts(ctx);
    let placed: Vec<(&Symbol, &str)> = shown
        .iter()
        .map(|part| (&part.symbol, part.designator.as_str()))
        .collect();
    let parts = group_into_parts(placed.iter().map(|(sym, designator)| PartKey {
        reference: designator,
        lib_id: normalized_lib_id(&sym.lib_id),
        unit: sym.unit,
    }));
    let columns: Vec<Option<&str>> = std::iter::once(None)
        .chain(variants.iter().map(|name| Some(name.as_str())))
        .collect();
    let mut rows: Vec<VariantRow> = parts
        .iter()
        .map(|part| {
            let units: Vec<&Symbol> = part.iter().map(|&member| placed[member].0).collect();
            let link = super::part_link(
                part.iter()
                    .map(|&member| (&shown[member].path, placed[member].0.uuid)),
            );
            let channel = row_channel(channels, link.as_ref(), |logical| {
                units[0].designator_in(logical).trim().to_string()
            });
            VariantRow {
                designator: placed[part[0]].1.to_string(),
                link,
                channel,
                value: first_set(units.iter().map(|unit| unit.value.as_str())),
                source_value: first_set(
                    part.iter()
                        .map(|&member| shown[member].source_value.as_str()),
                ),
                footprint: first_set(units.iter().map(|unit| unit.footprint.as_str())),
                fitted: columns
                    .iter()
                    .map(|&variant| part_is_fitted(&units, variant))
                    .collect(),
                parameters: part_parameters(&units),
                overridden: vec![false; columns.len()],
                library_row: units[0]
                    .library_id
                    .zip(units[0].row_id)
                    .map(|(library, row)| {
                        signex_bom::library_row_key(&library.to_string(), &row.to_string())
                    }),
            }
        })
        .collect();
    rows.sort_by(|a, b| compare_references(&a.designator, &b.designator));
    VariantMatrix {
        variants: variants.to_vec(),
        rows,
    }
}

/// The fields the part's units set, the first unit's value for each name,
/// in name order; fit-state fields and empty values left out.
fn part_parameters(units: &[&Symbol]) -> Vec<(String, String)> {
    let mut out = std::collections::BTreeMap::new();
    for unit in units {
        for (name, value) in &unit.fields {
            if value.trim().is_empty() || super::is_fit_state_field(name) {
                continue;
            }
            out.entry(name.clone()).or_insert_with(|| value.clone());
        }
    }
    out.into_iter().collect()
}

/// The first value a unit sets, as the BOM merges units.
fn first_set<'a>(values: impl Iterator<Item = &'a str>) -> String {
    values
        .map(str::trim)
        .find(|value| !value.is_empty())
        .unwrap_or_default()
        .to_string()
}

/// `term` against `text`, ignoring case: a `*` pattern over the whole text,
/// or a plain term anywhere in it.
fn term_matches(term: &str, text: &str) -> bool {
    let term = term.to_lowercase();
    let text = text.to_lowercase();
    if !term.contains('*') {
        return text.contains(&term);
    }
    let pieces: Vec<&str> = term.split('*').collect();
    let Some((first, rest)) = pieces.split_first() else {
        return true;
    };
    let Some(mut left) = text.strip_prefix(first) else {
        return false;
    };
    let Some((last, middle)) = rest.split_last() else {
        return true;
    };
    for piece in middle {
        match left.find(piece) {
            Some(at) => left = &left[at + piece.len()..],
            None => return false,
        }
    }
    left.ends_with(last)
}
