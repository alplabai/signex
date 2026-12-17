use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use signex_types::designator::compare_references;

mod computed;
pub use computed::{
    ComputedCell, ComputedColumn, ComputedColumnError, ComputedIssue, MemberVariables,
    apply_computed_columns, computed_issues, line_fields,
};
pub mod lifecycle;
pub use lifecycle::{LifecycleBook, apply_lifecycles};
mod priced;
mod pricing;
pub mod studio;
pub use priced::{
    BuildOrder, PricedAlternate, PricedBom, PricedLine, ServedBy, Shortfall, apply_alternates,
    line_key, priced_bom,
};
pub use pricing::{
    BomPrice, MPN_FIELDS, PriceBook, PriceQuote, apply_prices, apply_prices_for_boards,
    library_row_key, mpn_key, price_of, price_totals, round_cents,
};

/// Input context for BOM generation.
#[derive(Debug, Clone)]
pub struct BomContext {
    pub components: Vec<BomComponent>,
    pub metadata: BomMetadata,
}

/// Normalized component candidate for BOM processing.
#[derive(Debug, Clone)]
pub struct BomComponent {
    pub reference: String,
    pub name: String,
    pub value: String,
    pub footprint: String,
    pub lib_ref: String,
    pub description: String,
    pub dnp: bool,
    pub in_bom: bool,
    pub on_board: bool,
    /// Fitted state set by the active variant's own override for this part.
    /// `None` means the variant does not override it.
    pub variant_fitted: Option<bool>,
    /// Fitted state from the part's own base fields (`Fitted`, `DNP`, ...),
    /// used when the variant does not override it.
    pub base_fitted: Option<bool>,
    pub custom: BTreeMap<String, String>,
    /// Fields on which the units of one multi-unit part carry different
    /// non-empty values. Empty for a single-unit part. The BOM keeps the first
    /// unit's value; [`BomRule::UnitFieldConflict`] reports each field here.
    pub unit_conflicts: Vec<String>,
    /// The library row the part was placed from ([`library_row_key`]), when
    /// the symbol records one. Not part of the grouping: it only says where
    /// a line's cached price comes from.
    pub library_row: Option<String>,
}

impl BomComponent {
    /// Whether this component passes the DNP filter. Only the active
    /// variant's fitted override lets a DNP part through; base fields do not.
    /// The other BOM inclusion filters still apply.
    pub fn passes_dnp_filter(&self, include_dnp: bool) -> bool {
        include_dnp || !self.dnp || self.variant_fitted == Some(true)
    }

    /// The fitted state, which drives `fitted_qty` and purchasing: never for
    /// a part left out of the BOM or off the board (even with an explicit
    /// fitted field), otherwise the variant override, else the base fields,
    /// else "fitted unless the part is marked DNP". It is only a quantity;
    /// which parts are listed is decided by [`BomEngineOptions::admits`].
    pub fn is_fitted(&self) -> bool {
        self.in_bom && self.on_board && fit_of(self.variant_fitted, self.base_fitted, self.dnp)
    }

    /// Whether a variant override or base field explicitly marks the part as
    /// not fitted (as opposed to only the `dnp` flag, which `include_dnp`
    /// governs).
    fn is_explicitly_not_fitted(&self) -> bool {
        self.variant_fitted.or(self.base_fitted) == Some(false)
    }
}

/// The fit rule before the BOM's in-BOM and on-board gates: the variant's
/// override, else the base fields, else fitted unless the part is DNP. The
/// one place it is decided, for the BOM and the variant matrix.
pub fn fit_of(variant_fitted: Option<bool>, base_fitted: Option<bool>, dnp: bool) -> bool {
    variant_fitted.or(base_fitted).unwrap_or(!dnp)
}

/// Metadata propagated to BOM outputs.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct BomMetadata {
    pub title: String,
    pub revision: String,
    pub date: String,
}

/// How to group components in the BOM.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum BomGrouping {
    /// Group identical parts (same value, footprint, MPN and fields) and
    /// collapse references.
    Grouped,
    /// One row per component in natural component order.
    Ungrouped,
    /// One row per component sorted by reference.
    Flat,
}

/// Engine options for BOM table generation.
#[derive(Debug, Clone)]
pub struct BomEngineOptions {
    pub grouping: BomGrouping,
    pub include_dnp: bool,
    pub include_not_fitted: bool,
    pub include_excluded_from_bom: bool,
    pub include_not_on_board: bool,
}

impl BomEngineOptions {
    /// Whether `component` is listed. Each exclusion is gated by its own
    /// flag: `dnp` by `include_dnp` (a variant override of "fitted" lets a DNP
    /// part through), an explicit not-fitted state by `include_not_fitted`,
    /// `in_bom == false` by `include_excluded_from_bom` and
    /// `on_board == false` by `include_not_on_board`.
    pub fn admits(&self, component: &BomComponent) -> bool {
        component.passes_dnp_filter(self.include_dnp)
            && (self.include_not_fitted || !component.is_explicitly_not_fitted())
            && (self.include_excluded_from_bom || component.in_bom)
            && (self.include_not_on_board || component.on_board)
    }
}

impl Default for BomEngineOptions {
    fn default() -> Self {
        Self {
            grouping: BomGrouping::Grouped,
            include_dnp: false,
            include_not_fitted: false,
            include_excluded_from_bom: false,
            include_not_on_board: false,
        }
    }
}

/// Supported BOM validation rules.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum BomRule {
    MissingFootprint,
    MissingMpn,
    DuplicateDesignator,
    EmptyOrZeroQty,
    /// The units of one multi-unit part disagree on a field's value.
    UnitFieldConflict,
}

/// Rule-level on/off switches for BOM validation.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct BomRuleOptions {
    pub missing_footprint: bool,
    pub missing_mpn: bool,
    pub duplicate_designator: bool,
    pub empty_or_zero_qty: bool,
    pub unit_field_conflict: bool,
}

impl Default for BomRuleOptions {
    fn default() -> Self {
        Self {
            missing_footprint: true,
            missing_mpn: true,
            duplicate_designator: true,
            empty_or_zero_qty: true,
            unit_field_conflict: true,
        }
    }
}

impl BomRuleOptions {
    pub fn is_enabled(&self, rule: BomRule) -> bool {
        match rule {
            BomRule::MissingFootprint => self.missing_footprint,
            BomRule::MissingMpn => self.missing_mpn,
            BomRule::DuplicateDesignator => self.duplicate_designator,
            BomRule::EmptyOrZeroQty => self.empty_or_zero_qty,
            BomRule::UnitFieldConflict => self.unit_field_conflict,
        }
    }

    /// Turn one rule on or off.
    pub fn set_enabled(&mut self, rule: BomRule, enabled: bool) {
        match rule {
            BomRule::MissingFootprint => self.missing_footprint = enabled,
            BomRule::MissingMpn => self.missing_mpn = enabled,
            BomRule::DuplicateDesignator => self.duplicate_designator = enabled,
            BomRule::EmptyOrZeroQty => self.empty_or_zero_qty = enabled,
            BomRule::UnitFieldConflict => self.unit_field_conflict = enabled,
        }
    }
}

impl BomRule {
    /// Every rule, in the order the UI lists them.
    pub const ALL: [BomRule; 5] = [
        BomRule::MissingFootprint,
        BomRule::MissingMpn,
        BomRule::DuplicateDesignator,
        BomRule::EmptyOrZeroQty,
        BomRule::UnitFieldConflict,
    ];

    /// Short user-facing rule name.
    pub fn label(self) -> &'static str {
        match self {
            BomRule::MissingFootprint => "Missing footprint",
            BomRule::MissingMpn => "Missing MPN",
            BomRule::DuplicateDesignator => "Duplicate designator",
            BomRule::EmptyOrZeroQty => "Empty or zero quantity",
            BomRule::UnitFieldConflict => "Conflicting unit fields",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum BomIssueSeverity {
    Error,
    Warning,
    Info,
}

/// Single validation finding produced by BOM rules.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BomValidationIssue {
    pub rule: BomRule,
    pub severity: BomIssueSeverity,
    pub message: String,
    pub references: Vec<String>,
}

/// Validation report emitted after BOM table generation.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct BomValidationReport {
    pub issues: Vec<BomValidationIssue>,
}

impl BomValidationReport {
    pub fn error_count(&self) -> usize {
        self.issues
            .iter()
            .filter(|issue| issue.severity == BomIssueSeverity::Error)
            .count()
    }

    pub fn warning_count(&self) -> usize {
        self.issues
            .iter()
            .filter(|issue| issue.severity == BomIssueSeverity::Warning)
            .count()
    }

    pub fn has_errors(&self) -> bool {
        self.error_count() > 0
    }

    /// Compact one-line summary, e.g. `2 errors, 5 warnings`; `None` when
    /// the report has no issues.
    pub fn summary(&self) -> Option<String> {
        if self.issues.is_empty() {
            return None;
        }
        let plural = |n: usize, word: &str| format!("{n} {word}{}", if n == 1 { "" } else { "s" });
        let infos = self
            .issues
            .iter()
            .filter(|i| i.severity == BomIssueSeverity::Info)
            .count();
        let mut parts = Vec::new();
        if self.error_count() > 0 {
            parts.push(plural(self.error_count(), "error"));
        }
        if self.warning_count() > 0 {
            parts.push(plural(self.warning_count(), "warning"));
        }
        if infos > 0 {
            parts.push(plural(infos, "note"));
        }
        Some(parts.join(", "))
    }
}

/// A single row in the generated BOM table.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct BomRow {
    pub references: Vec<String>,
    pub name: String,
    pub qty: u32,
    pub fitted_qty: u32,
    pub not_fitted_qty: u32,
    pub value: String,
    pub footprint: String,
    pub lib_ref: String,
    pub description: String,
    pub custom: BTreeMap<String, String>,
    /// The library row the line's parts were placed from, when every one of
    /// them records the same row; otherwise `None` and the line is priced by
    /// MPN.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub library_row: Option<String>,
    /// The cached price, once [`apply_prices`] has run and found one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub price: Option<BomPrice>,
    /// The cells of the computed columns (#1988), by column name, once
    /// [`apply_computed_columns`] has run.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub computed: BTreeMap<String, ComputedCell>,
    /// The line's alternate parts (library row keys, most preferred first),
    /// once [`apply_alternates`] has run (#2938).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub alternates: Vec<String>,
    /// The line's lifecycle word once [`apply_lifecycles`] has run (#1297):
    /// the worst among the line's parts, EOL > NRND > Unknown > Draft and
    /// In review > Active.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lifecycle: Option<String>,
}

/// Generated BOM table.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct BomTable {
    pub rows: Vec<BomRow>,
    pub metadata: BomMetadata,
}

fn first_reference(row: &BomRow) -> &str {
    row.references.first().map(String::as_str).unwrap_or("")
}

/// Identity of a purchasable part. Parts merge into one grouped row only
/// when every field matches; `custom` carries MPN, manufacturer and the
/// rest, so a differing field keeps the parts on separate rows. A field
/// whose value is empty or whitespace counts as absent.
#[derive(Debug, PartialEq, Eq, PartialOrd, Ord)]
struct GroupKey {
    name: String,
    value: String,
    footprint: String,
    lib_ref: String,
    description: String,
    custom: BTreeMap<String, String>,
}

impl GroupKey {
    fn of(component: &BomComponent) -> Self {
        Self {
            name: component.name.clone(),
            value: component.value.clone(),
            footprint: component.footprint.clone(),
            lib_ref: component.lib_ref.clone(),
            description: component.description.clone(),
            custom: component
                .custom
                .iter()
                .filter(|(_, value)| !value.trim().is_empty())
                .map(|(key, value)| (key.clone(), value.clone()))
                .collect(),
        }
    }
}

/// The library row shared by every part of a line, or `None` when they
/// record none or differ (#1023).
fn shared_library_row(components: &[&BomComponent]) -> Option<String> {
    let (first, rest) = components.split_first()?;
    let row = first.library_row.as_ref()?;
    rest.iter()
        .all(|c| c.library_row.as_ref() == Some(row))
        .then(|| row.clone())
}

/// Build a BOM table from a normalized BOM context.
pub fn build_table(ctx: &BomContext, opts: &BomEngineOptions) -> BomTable {
    build_table_with_members(ctx, opts).0
}

/// [`build_table`], with the members of each row: the indices into
/// `ctx.components` of the parts it lists, in its designator order. The
/// computed columns evaluate per member ([`apply_computed_columns`]).
pub fn build_table_with_members(
    ctx: &BomContext,
    opts: &BomEngineOptions,
) -> (BomTable, Vec<Vec<usize>>) {
    let components = &ctx.components;
    let mut admitted: Vec<usize> = (0..components.len())
        .filter(|&index| opts.admits(&components[index]))
        .collect();
    admitted
        .sort_by(|&a, &b| compare_references(&components[a].reference, &components[b].reference));

    let mut lines: Vec<(BomRow, Vec<usize>)> = match opts.grouping {
        BomGrouping::Grouped => {
            // Key order, kept by the stable sort below, breaks a tie on the
            // first designator.
            let mut grouped: BTreeMap<GroupKey, Vec<usize>> = BTreeMap::new();
            for &index in &admitted {
                grouped
                    .entry(GroupKey::of(&components[index]))
                    .or_default()
                    .push(index);
            }
            grouped
                .into_iter()
                .map(|(key, members)| {
                    let parts: Vec<&BomComponent> =
                        members.iter().map(|&index| &components[index]).collect();
                    (grouped_row(key, &parts), members)
                })
                .collect()
        }
        BomGrouping::Ungrouped | BomGrouping::Flat => admitted
            .iter()
            .map(|&index| (single_row(&components[index]), vec![index]))
            .collect(),
    };
    // Ungrouped keeps the designator order of `admitted`.
    if opts.grouping != BomGrouping::Ungrouped {
        lines.sort_by(|a, b| compare_references(first_reference(&a.0), first_reference(&b.0)));
    }
    let (rows, members): (Vec<BomRow>, Vec<Vec<usize>>) = lines.into_iter().unzip();
    (
        BomTable {
            rows,
            metadata: ctx.metadata.clone(),
        },
        members,
    )
}

/// The grouped row of the parts that share `key`.
fn grouped_row(key: GroupKey, parts: &[&BomComponent]) -> BomRow {
    let GroupKey {
        name,
        value,
        footprint,
        lib_ref,
        description,
        custom,
    } = key;
    let fitted_qty = parts.iter().filter(|part| part.is_fitted()).count() as u32;
    let qty = parts.len() as u32;
    BomRow {
        references: parts.iter().map(|part| part.reference.clone()).collect(),
        name,
        qty,
        fitted_qty,
        not_fitted_qty: qty.saturating_sub(fitted_qty),
        value,
        footprint,
        lib_ref,
        description,
        custom,
        library_row: shared_library_row(parts),
        price: None,
        computed: BTreeMap::new(),
        alternates: Vec::new(),
        lifecycle: None,
    }
}

/// The row of one part, as Ungrouped and Flat list it.
fn single_row(component: &BomComponent) -> BomRow {
    let fitted = component.is_fitted();
    BomRow {
        references: vec![component.reference.clone()],
        name: component.name.clone(),
        qty: 1,
        fitted_qty: u32::from(fitted),
        not_fitted_qty: u32::from(!fitted),
        value: component.value.clone(),
        footprint: component.footprint.clone(),
        lib_ref: component.lib_ref.clone(),
        description: component.description.clone(),
        custom: component.custom.clone(),
        library_row: component.library_row.clone(),
        price: None,
        computed: BTreeMap::new(),
        alternates: Vec::new(),
        lifecycle: None,
    }
}

fn has_populated_field(component: &BomComponent, candidates: &[&str]) -> bool {
    component.custom.iter().any(|(key, value)| {
        candidates
            .iter()
            .any(|candidate| key.eq_ignore_ascii_case(candidate))
            && !value.trim().is_empty()
    })
}

/// Run quality rules against BOM input/output and return a validation report.
pub fn validate_table(
    ctx: &BomContext,
    table: &BomTable,
    options: &BomRuleOptions,
) -> BomValidationReport {
    let mut issues = Vec::new();

    if options.is_enabled(BomRule::MissingFootprint) {
        for component in &ctx.components {
            if component.footprint.trim().is_empty() {
                issues.push(BomValidationIssue {
                    rule: BomRule::MissingFootprint,
                    severity: BomIssueSeverity::Warning,
                    message: format!(
                        "Component {} is missing footprint assignment",
                        component.reference
                    ),
                    references: vec![component.reference.clone()],
                });
            }
        }
    }

    if options.is_enabled(BomRule::MissingMpn) {
        for component in &ctx.components {
            if !has_populated_field(component, &MPN_FIELDS) {
                issues.push(BomValidationIssue {
                    rule: BomRule::MissingMpn,
                    severity: BomIssueSeverity::Warning,
                    message: format!("Component {} is missing MPN", component.reference),
                    references: vec![component.reference.clone()],
                });
            }
        }
    }

    if options.is_enabled(BomRule::UnitFieldConflict) {
        for component in &ctx.components {
            for field in &component.unit_conflicts {
                issues.push(BomValidationIssue {
                    rule: BomRule::UnitFieldConflict,
                    severity: BomIssueSeverity::Warning,
                    message: format!(
                        "Units of {} carry differing values for {field}; the BOM uses the first unit's value (or lists the part if any unit includes it)",
                        component.reference
                    ),
                    references: vec![component.reference.clone()],
                });
            }
        }
    }

    if options.is_enabled(BomRule::DuplicateDesignator) {
        let mut refs: BTreeMap<String, Vec<String>> = BTreeMap::new();
        for component in &ctx.components {
            let normalized = component.reference.trim().to_ascii_uppercase();
            refs.entry(normalized)
                .or_default()
                .push(component.reference.clone());
        }
        for duplicates in refs.into_values().filter(|entries| entries.len() > 1) {
            issues.push(BomValidationIssue {
                rule: BomRule::DuplicateDesignator,
                severity: BomIssueSeverity::Error,
                message: format!("Duplicate designator detected: {}", duplicates[0]),
                references: duplicates,
            });
        }
    }

    if options.is_enabled(BomRule::EmptyOrZeroQty) {
        for row in &table.rows {
            if row.qty == 0 {
                issues.push(BomValidationIssue {
                    rule: BomRule::EmptyOrZeroQty,
                    severity: BomIssueSeverity::Error,
                    message: "BOM row has empty or zero quantity".to_string(),
                    references: row.references.clone(),
                });
            }
        }
    }

    BomValidationReport { issues }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn component(reference: &str, value: &str, footprint: &str) -> BomComponent {
        BomComponent {
            reference: reference.to_string(),
            name: value.to_string(),
            value: value.to_string(),
            footprint: footprint.to_string(),
            lib_ref: "Device".to_string(),
            description: "component".to_string(),
            dnp: false,
            in_bom: true,
            on_board: true,
            variant_fitted: None,
            base_fitted: None,
            custom: BTreeMap::new(),
            unit_conflicts: Vec::new(),
            library_row: None,
        }
    }

    /// #1023 — the library row a part was placed from does not split a line
    /// (it is not a visible column); a line keeps a row only when every part
    /// on it shares that row, and is priced by MPN otherwise.
    #[test]
    fn library_rows_do_not_split_lines_and_a_line_keeps_only_a_shared_row() {
        let mut a = component("R1", "10k", "R_0603");
        let mut b = component("R2", "10k", "R_0603");
        let mut c = component("R3", "22k", "R_0603");
        let mut d = component("R4", "22k", "R_0603");
        a.library_row = Some("lib/row-a".into());
        b.library_row = Some("lib/row-b".into());
        c.library_row = Some("lib/row-c".into());
        d.library_row = Some("lib/row-c".into());
        let ctx = BomContext {
            components: vec![a, b, c, d],
            metadata: BomMetadata::default(),
        };
        let table = build_table(&ctx, &BomEngineOptions::default());
        assert_eq!(table.rows.len(), 2);
        assert_eq!(table.rows[0].references, vec!["R1", "R2"]);
        assert_eq!(table.rows[0].library_row, None, "two rows: price by MPN");
        assert_eq!(table.rows[1].library_row.as_deref(), Some("lib/row-c"));
    }

    #[test]
    fn groups_by_value_and_footprint() {
        let ctx = BomContext {
            components: vec![
                component("R2", "10k", "R_0603"),
                component("R1", "10k", "R_0603"),
                component("C1", "100n", "C_0603"),
            ],
            metadata: BomMetadata::default(),
        };

        let table = build_table(&ctx, &BomEngineOptions::default());

        assert_eq!(table.rows.len(), 2);
        assert_eq!(table.rows[0].references, vec!["C1".to_string()]);
        assert_eq!(
            table.rows[1].references,
            vec!["R1".to_string(), "R2".to_string()]
        );
        assert_eq!(table.rows[1].qty, 2);
        assert_eq!(table.rows[1].fitted_qty, 2);
        assert_eq!(table.rows[1].not_fitted_qty, 0);
    }

    #[test]
    fn parts_with_different_mpns_stay_separate_rows() {
        let part = |reference: &str, mpn: &str, desc: &str| {
            let mut c = component(reference, "10k", "R_0603");
            c.description = desc.to_string();
            c.custom.insert("MPN".to_string(), mpn.to_string());
            c
        };
        let ctx = BomContext {
            components: vec![
                part("R1", "RC0603FR-0710KL", "1%"),
                part("R2", "ERA-3AEB103V", "0.1%"),
                part("R3", "RC0603FR-0710KL", "1%"),
            ],
            metadata: BomMetadata::default(),
        };

        let table = build_table(&ctx, &BomEngineOptions::default());

        assert_eq!(table.rows.len(), 2);
        assert_eq!(table.rows[0].references, vec!["R1", "R3"]);
        assert_eq!(table.rows[0].custom["MPN"], "RC0603FR-0710KL");
        assert_eq!(table.rows[1].references, vec!["R2"]);
        assert_eq!(table.rows[1].custom["MPN"], "ERA-3AEB103V");
        assert_eq!(table.rows[1].description, "0.1%");
    }

    #[test]
    fn identical_parts_with_mpn_and_manufacturer_merge() {
        let part = |reference: &str| {
            let mut c = component(reference, "10k", "R_0603");
            c.custom
                .insert("MPN".to_string(), "RC0603FR-0710KL".to_string());
            c.custom
                .insert("Manufacturer".to_string(), "Yageo".to_string());
            c
        };
        let ctx = BomContext {
            components: vec![part("R1"), part("R2")],
            metadata: BomMetadata::default(),
        };

        let table = build_table(&ctx, &BomEngineOptions::default());

        assert_eq!(table.rows.len(), 1);
        assert_eq!(table.rows[0].references, vec!["R1", "R2"]);
    }

    #[test]
    fn empty_or_whitespace_field_equals_absent_field() {
        let mut empty = component("R1", "10k", "R_0603");
        empty.custom.insert("MPN".to_string(), "X1".to_string());
        empty.custom.insert("Tolerance".to_string(), String::new());
        let mut blank = component("R2", "10k", "R_0603");
        blank.custom.insert("MPN".to_string(), "X1".to_string());
        blank
            .custom
            .insert("Tolerance".to_string(), "  ".to_string());
        let mut missing = component("R3", "10k", "R_0603");
        missing.custom.insert("MPN".to_string(), "X1".to_string());
        let ctx = BomContext {
            components: vec![empty, blank, missing],
            metadata: BomMetadata::default(),
        };

        let table = build_table(&ctx, &BomEngineOptions::default());

        assert_eq!(table.rows.len(), 1);
        assert_eq!(table.rows[0].references, vec!["R1", "R2", "R3"]);
    }

    #[test]
    fn sorts_references_naturally_when_grouped() {
        let ctx = BomContext {
            components: vec![
                component("R1", "10k", "R_0603"),
                component("R10", "10k", "R_0603"),
                component("R2", "10k", "R_0603"),
                component("R9", "10k", "R_0603"),
            ],
            metadata: BomMetadata::default(),
        };

        let table = build_table(&ctx, &BomEngineOptions::default());

        assert_eq!(table.rows.len(), 1);
        assert_eq!(table.rows[0].references, vec!["R1", "R2", "R9", "R10"]);
    }

    #[test]
    fn sorts_rows_naturally_when_flat() {
        let ctx = BomContext {
            components: vec![
                component("R1", "1k", "R_0603"),
                component("R10", "10k", "R_0603"),
                component("R2", "2k", "R_0603"),
                component("R9", "9k", "R_0603"),
            ],
            metadata: BomMetadata::default(),
        };

        let table = build_table(
            &ctx,
            &BomEngineOptions {
                grouping: BomGrouping::Flat,
                ..BomEngineOptions::default()
            },
        );

        let order = table
            .rows
            .iter()
            .map(|row| row.references[0].as_str())
            .collect::<Vec<_>>();
        assert_eq!(order, vec!["R1", "R2", "R9", "R10"]);
    }

    #[test]
    fn sorts_rows_naturally_when_grouped_across_rows() {
        let ctx = BomContext {
            components: vec![
                component("R10", "10k", "R_0805"),
                component("R2", "2k", "R_0603"),
            ],
            metadata: BomMetadata::default(),
        };

        let table = build_table(&ctx, &BomEngineOptions::default());

        let order = table
            .rows
            .iter()
            .map(|row| row.references[0].as_str())
            .collect::<Vec<_>>();
        assert_eq!(order, vec!["R2", "R10"]);
    }

    #[test]
    fn sorts_references_without_or_with_oversized_numeric_tails() {
        let huge = "R99999999999999999999999";
        let ctx = BomContext {
            components: vec![
                component("VR", "reg", "SOT23"),
                component(huge, "huge", "R_0603"),
                component("R10", "10k", "R_0603"),
                component("R", "bare", "R_0603"),
                component("R2", "2k", "R_0603"),
            ],
            metadata: BomMetadata::default(),
        };

        let table = build_table(
            &ctx,
            &BomEngineOptions {
                grouping: BomGrouping::Flat,
                ..BomEngineOptions::default()
            },
        );

        let order = table
            .rows
            .iter()
            .map(|row| row.references[0].as_str())
            .collect::<Vec<_>>();
        assert_eq!(order, vec!["R", "R2", "R10", huge, "VR"]);
    }

    #[test]
    fn filters_dnp_by_default() {
        let mut dnp = component("R2", "10k", "R_0603");
        dnp.dnp = true;

        let ctx = BomContext {
            components: vec![component("R1", "10k", "R_0603"), dnp],
            metadata: BomMetadata::default(),
        };

        let table = build_table(&ctx, &BomEngineOptions::default());
        assert_eq!(table.rows.len(), 1);
        assert_eq!(table.rows[0].references, vec!["R1".to_string()]);
    }

    #[test]
    fn variant_fitting_respects_bom_inclusion_options() {
        let ctx = BomContext {
            components: [
                ("R1", false, None),
                ("R2", true, None),
                ("R3", false, Some(false)),
                ("R4", true, Some(false)),
                ("R5", false, Some(true)),
                ("R6", true, Some(true)),
            ]
            .into_iter()
            .map(|(reference, dnp, variant_fitted)| BomComponent {
                dnp,
                variant_fitted,
                ..component(reference, "10k", "R_0603")
            })
            .collect(),
            metadata: BomMetadata::default(),
        };

        for (include_dnp, include_not_fitted, expected_refs, not_fitted_qty) in [
            (false, false, vec!["R1", "R5", "R6"], 0),
            (true, false, vec!["R1", "R2", "R5", "R6"], 1),
            (false, true, vec!["R1", "R3", "R5", "R6"], 1),
            (true, true, vec!["R1", "R2", "R3", "R4", "R5", "R6"], 3),
        ] {
            for grouping in [
                BomGrouping::Grouped,
                BomGrouping::Ungrouped,
                BomGrouping::Flat,
            ] {
                let opts = BomEngineOptions {
                    grouping,
                    include_dnp,
                    include_not_fitted,
                    ..BomEngineOptions::default()
                };
                let table = build_table(&ctx, &opts);
                let references = table
                    .rows
                    .iter()
                    .flat_map(|row| row.references.iter().map(String::as_str))
                    .collect::<Vec<_>>();
                assert_eq!(references, expected_refs, "{opts:?}");
                let expected_rows = if grouping == BomGrouping::Grouped {
                    1
                } else {
                    expected_refs.len()
                };
                assert_eq!(table.rows.len(), expected_rows);
                assert_eq!(
                    table.rows.iter().map(|row| row.qty).sum::<u32>(),
                    3 + not_fitted_qty
                );
                assert_eq!(table.rows.iter().map(|row| row.fitted_qty).sum::<u32>(), 3);
                assert_eq!(
                    table.rows.iter().map(|row| row.not_fitted_qty).sum::<u32>(),
                    not_fitted_qty
                );
            }
        }
    }

    #[test]
    fn include_dnp_alone_lists_dnp_parts() {
        let mut dnp = component("R2", "10k", "R_0603");
        dnp.dnp = true;
        let ctx = BomContext {
            components: vec![component("R1", "10k", "R_0603"), dnp],
            metadata: BomMetadata::default(),
        };
        let table = build_table(
            &ctx,
            &BomEngineOptions {
                grouping: BomGrouping::Flat,
                include_dnp: true,
                ..BomEngineOptions::default()
            },
        );
        let rows = table
            .rows
            .iter()
            .map(|row| {
                (
                    row.references[0].as_str(),
                    row.fitted_qty,
                    row.not_fitted_qty,
                )
            })
            .collect::<Vec<_>>();
        assert_eq!(rows, vec![("R1", 1, 0), ("R2", 0, 1)]);
    }

    #[test]
    fn only_the_variant_override_bypasses_dnp() {
        let dnp = |variant_fitted, base_fitted| BomComponent {
            dnp: true,
            variant_fitted,
            base_fitted,
            ..component("R5", "10k", "R_0603")
        };
        assert!(dnp(Some(true), None).passes_dnp_filter(false));
        assert!(dnp(Some(true), Some(false)).passes_dnp_filter(false));
        assert!(!dnp(None, Some(true)).passes_dnp_filter(false));
        assert!(!dnp(Some(false), Some(true)).passes_dnp_filter(false));

        // The fitted state itself still takes the variant, then the base fields.
        assert!(dnp(None, Some(true)).is_fitted());
        assert!(!dnp(Some(false), Some(true)).is_fitted());
        assert!(!dnp(None, None).is_fitted());
    }

    #[test]
    fn variant_fitting_preserves_bom_and_board_exclusions() {
        for (in_bom, on_board) in [(false, true), (true, false), (false, false)] {
            let ctx = BomContext {
                components: vec![BomComponent {
                    dnp: true,
                    variant_fitted: Some(true),
                    in_bom,
                    on_board,
                    ..component("R5", "10k", "R_0603")
                }],
                metadata: BomMetadata::default(),
            };
            assert!(
                build_table(&ctx, &BomEngineOptions::default())
                    .rows
                    .is_empty()
            );

            let table = build_table(
                &ctx,
                &BomEngineOptions {
                    include_excluded_from_bom: !in_bom,
                    include_not_on_board: !on_board,
                    ..BomEngineOptions::default()
                },
            );
            assert_eq!(table.rows.len(), 1);
            assert_eq!(table.rows[0].references, vec!["R5"]);
            // Listed, but never fitted (so never purchased) despite the
            // explicit variant override.
            assert_eq!(table.rows[0].fitted_qty, 0);
            assert_eq!(table.rows[0].not_fitted_qty, 1);
        }
    }

    #[test]
    fn can_include_excluded_from_bom_and_not_on_board() {
        let mut excluded = component("U1", "MCU", "QFN32");
        excluded.in_bom = false;
        excluded.on_board = false;

        let ctx = BomContext {
            components: vec![excluded],
            metadata: BomMetadata::default(),
        };

        let table_default = build_table(&ctx, &BomEngineOptions::default());
        assert!(table_default.rows.is_empty());

        let table_all = build_table(
            &ctx,
            &BomEngineOptions {
                include_not_fitted: true,
                include_excluded_from_bom: true,
                include_not_on_board: true,
                ..BomEngineOptions::default()
            },
        );

        assert_eq!(table_all.rows.len(), 1);
        assert_eq!(table_all.rows[0].references, vec!["U1".to_string()]);
    }

    #[test]
    fn validation_reports_duplicate_designators() {
        let ctx = BomContext {
            components: vec![
                component("R1", "10k", "R_0603"),
                component("R1", "10k", "R_0603"),
            ],
            metadata: BomMetadata::default(),
        };

        let table = build_table(&ctx, &BomEngineOptions::default());
        let report = validate_table(&ctx, &table, &BomRuleOptions::default());

        assert!(
            report
                .issues
                .iter()
                .any(|issue| issue.rule == BomRule::DuplicateDesignator)
        );
        assert!(report.has_errors());
    }

    /// #3758: duplicate-designator issues come out in designator order, not
    /// hash order, on every run.
    #[test]
    fn duplicate_designator_issues_come_out_in_a_stable_order() {
        let components = (1..=8)
            .flat_map(|n| {
                let reference = format!("R{n}");
                [
                    component(&reference, "10k", "R_0603"),
                    component(&reference, "10k", "R_0603"),
                ]
            })
            .collect();
        let ctx = BomContext {
            components,
            metadata: BomMetadata::default(),
        };
        let table = build_table(&ctx, &BomEngineOptions::default());
        let expected: Vec<String> = (1..=8).map(|n| format!("R{n}")).collect();
        for _ in 0..16 {
            let report = validate_table(&ctx, &table, &BomRuleOptions::default());
            let order: Vec<String> = report
                .issues
                .iter()
                .filter(|issue| issue.rule == BomRule::DuplicateDesignator)
                .map(|issue| issue.references[0].clone())
                .collect();
            assert_eq!(order, expected);
        }
    }

    /// #3758: grouped rows that tie on their first designator keep one
    /// order (by group key) on every run.
    #[test]
    fn grouped_rows_tying_on_the_first_designator_keep_a_stable_order() {
        let ctx = BomContext {
            components: vec![
                component("R1", "22k", "R_0603"),
                component("R1", "10k", "R_0603"),
            ],
            metadata: BomMetadata::default(),
        };
        for _ in 0..32 {
            let table = build_table(&ctx, &BomEngineOptions::default());
            let values: Vec<&str> = table.rows.iter().map(|row| row.value.as_str()).collect();
            assert_eq!(values, ["10k", "22k"]);
        }
    }

    #[test]
    fn validation_can_disable_missing_footprint_rule() {
        let ctx = BomContext {
            components: vec![component("R1", "10k", "")],
            metadata: BomMetadata::default(),
        };

        let table = build_table(&ctx, &BomEngineOptions::default());
        let report = validate_table(
            &ctx,
            &table,
            &BomRuleOptions {
                missing_footprint: false,
                ..BomRuleOptions::default()
            },
        );

        assert!(
            !report
                .issues
                .iter()
                .any(|issue| issue.rule == BomRule::MissingFootprint)
        );
    }

    #[test]
    fn set_enabled_round_trips_every_rule() {
        let mut opts = BomRuleOptions::default();
        for rule in BomRule::ALL {
            assert!(opts.is_enabled(rule));
            opts.set_enabled(rule, false);
            assert!(!opts.is_enabled(rule));
        }
    }

    #[test]
    fn summary_counts_by_severity() {
        let issue = |severity| BomValidationIssue {
            rule: BomRule::MissingMpn,
            severity,
            message: String::new(),
            references: Vec::new(),
        };
        assert_eq!(BomValidationReport::default().summary(), None);
        let report = BomValidationReport {
            issues: vec![
                issue(BomIssueSeverity::Error),
                issue(BomIssueSeverity::Error),
                issue(BomIssueSeverity::Warning),
            ],
        };
        assert_eq!(report.summary().as_deref(), Some("2 errors, 1 warning"));
    }
}
