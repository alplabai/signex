//! The Variants panel's facts, built from the project's variants, the
//! Variant Manager's parts read and the BOM's price book. Pure: `update`
//! calls [`facts`] whenever [`VariantsPanelKey`] changes.

use signex_output::bom::PriceBook;
use signex_output::{VariantMatrix, VariantRow};
use signex_types::project::{
    PartRef, PlacedPart, VALUE_PARAMETER, VariantPart, VariantSettings, is_base_variant,
};
use signex_types::schematic::MPN_FIELDS;

use super::{ChangeRow, CostLine, PartChange, VariantEntry, VariantsFacts};
use crate::app::ProjectId;

/// What the panel is built from. A view built from an equal key is current.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct VariantsPanelKey {
    pub project_id: ProjectId,
    pub definitions: Vec<String>,
    pub active: Option<String>,
    pub settings: VariantSettings,
    /// The Variant Manager's parts read: its generation, the sheet content
    /// count it was read at, whether a read is running and whether the
    /// last one holds now (`parts_read_holds`); one that does not hold is
    /// not shown.
    pub read: (u64, u64, bool, bool),
    /// The open libraries' prices: libraries, priced rows and refreshes.
    pub prices: (usize, usize, u64),
    pub boards: u32,
}

/// Everything [`facts`] reads, borrowed from the model.
pub(crate) struct VariantsSource<'a> {
    pub project_id: ProjectId,
    /// The project's variant definitions.
    pub definitions: &'a [String],
    /// The project's active variant as stored; Base, unknown or `None` is
    /// Base.
    pub active: Option<&'a str>,
    /// The default variant's definition; `None` is Base.
    pub default: Option<&'a str>,
    pub settings: &'a VariantSettings,
    /// The Variant Manager's parts read, while it holds; `None` before it
    /// lands or after a sheet edit, never a stale one.
    pub matrix: Option<&'a VariantMatrix>,
    /// The last parts read failed, and still holds.
    pub read_failed: bool,
    pub book: &'a PriceBook,
    /// How many boards are built: the quantity parts are priced at.
    pub boards: u32,
}

/// The panel's facts for `source`.
pub(crate) fn facts(source: &VariantsSource<'_>) -> VariantsFacts {
    let definitions = source.definitions;
    let active_index = source
        .active
        .filter(|name| !is_base_variant(name))
        .and_then(|name| {
            definitions
                .iter()
                .position(|defined| defined.eq_ignore_ascii_case(name.trim()))
        });
    let active = active_index.map(|index| definitions[index].as_str());
    let shown = source
        .matrix
        .map(|matrix| matrix.with_settings(source.settings));
    let shown = shown.as_ref();
    // The status bar's variant list counts with the same call.
    let counts = shown.map(|matrix| matrix.fitted_counts(definitions));
    let variants = std::iter::once(None)
        .chain(definitions.iter().map(|name| Some(name.as_str())))
        .enumerate()
        .map(|(at, name)| {
            let column = shown.and_then(|matrix| matrix.column(name).map(|c| (matrix, c)));
            VariantEntry {
                name: name.map(str::to_string),
                is_default: is_default(name, source.default),
                fitted: counts
                    .as_ref()
                    .and_then(|counts| counts.fitted.get(at).copied().flatten()),
                changes: column.map(|(matrix, c)| matrix.changes(c)),
            }
        })
        .collect();
    let changes = active
        .zip(shown)
        .and_then(|(name, matrix)| {
            let column = matrix.column(Some(name))?;
            Some(change_rows(matrix, source.settings, name, column))
        })
        .unwrap_or_default();
    VariantsFacts {
        project_id: source.project_id,
        variants,
        active: active_index.map_or(0, |index| index + 1),
        total: counts.map(|counts| counts.placed),
        read_failed: source.read_failed,
        cost: source
            .matrix
            .and_then(|matrix| cost_line(matrix, source, active)),
        changes,
    }
}

fn is_default(name: Option<&str>, default: Option<&str>) -> bool {
    match (name, default) {
        (None, None) => true,
        (Some(name), Some(default)) => name.eq_ignore_ascii_case(default),
        _ => false,
    }
}

/// The active variant's cost, and how it differs from Base's when both are
/// priced in one currency. `matrix` is the read as it came from the sheets:
/// `VariantMatrix::cost` lays the settings over it.
fn cost_line(
    matrix: &VariantMatrix,
    source: &VariantsSource<'_>,
    active: Option<&str>,
) -> Option<CostLine> {
    let price = |variant: Option<&str>| {
        matrix
            .cost(source.settings, variant, source.book, source.boards)
            .ok()
    };
    let cost = price(active)?;
    let vs_base = active
        .and_then(|_| price(None))
        .and_then(|base| cost.more_than(&base));
    Some(CostLine { cost, vs_base })
}

/// The parts `variant` (in `column`) changes against Base.
fn change_rows(
    matrix: &VariantMatrix,
    settings: &VariantSettings,
    variant: &str,
    column: usize,
) -> Vec<ChangeRow> {
    matrix
        .rows
        .iter()
        .filter(|row| row.differs_at(column))
        .map(|row| {
            let fitted = row.fitted.get(column).copied().unwrap_or(true);
            let change = if fitted != row.base_fitted() {
                if fitted {
                    PartChange::Fitted
                } else {
                    PartChange::NotFitted
                }
            } else {
                let placed = PlacedPart::new(&row.designator, row.link.as_ref());
                settings
                    .part(Some(variant), placed)
                    .map_or(PartChange::Values, |own| own_change(row, own))
            };
            ChangeRow {
                part: PartRef::new(row.designator.clone(), row.link.clone()),
                channel: row.channel.clone(),
                change,
            }
        })
        .collect()
}

/// What a variant's own values change on `row`: an alternate part first,
/// then the value.
fn own_change(row: &VariantRow, own: &VariantPart) -> PartChange {
    if let Some(mpn) = part_number(own) {
        return PartChange::Alternate(mpn.to_string());
    }
    let value = own.parameters.iter().find(|(name, value)| {
        name.eq_ignore_ascii_case(VALUE_PARAMETER) && !value.trim().is_empty()
    });
    match value {
        Some((_, to)) => PartChange::Value {
            from: row.value.clone(),
            to: to.trim().to_string(),
        },
        None => PartChange::Values,
    }
}

/// The part number a variant gives its part, by the BOM's MPN field names
/// in their order; `None` when it sets none.
fn part_number(own: &VariantPart) -> Option<&str> {
    MPN_FIELDS.iter().find_map(|wanted| {
        own.parameters
            .iter()
            .find(|(name, value)| name.eq_ignore_ascii_case(wanted) && !value.trim().is_empty())
            .map(|(_, value)| value.trim())
    })
}
