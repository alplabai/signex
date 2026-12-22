//! Library Browser — grid column model + derivation.
//!
//! The `GridColumn` / `ColumnKind` types, the numeric-aware cell
//! comparator, `derive_columns` (always-on + template-derived +
//! most-common parametric columns), the lifecycle dot colour and the
//! search-filter predicate. Extracted verbatim from the former
//! single-file `browser` module.

use super::names::PrimitiveNames;
use super::sort::CellSortKey;
use super::*;
use signex_types::object_id::short_id;

#[derive(Debug, Clone)]
pub(super) struct GridColumn {
    pub(super) label: String,
    pub(super) kind: ColumnKind,
    pub(super) width: f32,
}

impl GridColumn {
    /// The column's header text: a parameter name with a capital first
    /// letter ("Value"), the narrow Sym and Fpt, else the label.
    pub(super) fn caption(&self, i18n: &I18n) -> String {
        match &self.kind {
            ColumnKind::Parameter(_) => {
                crate::library::range_filter::parameter_caption(i18n, &self.label)
            }
            ColumnKind::Symbol => t!(i18n, ids::LIBRARY_BROWSER_COLUMN_SYM).into_string(),
            ColumnKind::Footprint => t!(i18n, ids::LIBRARY_BROWSER_COLUMN_FPT).into_string(),
            _ => self.label.clone(),
        }
    }
}

#[derive(Debug, Clone)]
pub(super) enum ColumnKind {
    InternalPn,
    Manufacturer,
    Mpn,
    /// Stage 14 — combined version + released indicator. Renders as
    /// `🔒 1.2.3` for released rows, `1.2.3` for unreleased. Sorts
    /// against the row's `version` cell so semver patterns sort
    /// numerically (1.0.2 vs 1.0.10 — `CellSortKey` handles the
    /// pure-number case; mixed `1.0.2` strings fall back to lexical
    /// which still works for short major.minor.patch strings).
    Rev,
    /// Read-only column showing the row's bound symbol primitive.
    /// Empty cell (`—`) when the row's `symbol_ref` is `Uuid::nil()`
    /// (the sentinel for an unbound row). The actual binding edit
    /// surface is the Properties panel's "Pick Symbol…" button — the
    /// column gives an at-a-glance status across the whole table.
    /// F16 of the 2026-05-03 library polish ("the relevant columns
    /// must be there by default").
    Symbol,
    /// Read-only column showing the row's bound footprint primitive.
    /// Empty cell (`—`) when `footprint_ref` is `None` or its UUID is
    /// `Uuid::nil()`. Edited via Properties panel "Pick Footprint…".
    Footprint,
    /// Stage 18 — read-only column reading from `parameters["tags"]`.
    /// Inline-editable through the leftmost cell-edit buffer pattern
    /// is deferred to a polish pass; for now the canonical edit point
    /// is the Edit Component Details modal.
    Tags,
    /// Read-only cached distributor price (qty-1 break, currency, age).
    /// Present only when some row of the table has a cached price.
    Price,
    /// Read-only free-text description. Shown on Graphite themes only.
    Description,
    /// Read-only date the row was last updated. Shown on Graphite themes only.
    Updated,
    Parameter(String),
}

impl ColumnKind {
    /// Columns drawn on Graphite themes only; legacy themes keep their set.
    pub(super) fn graphite_only(&self) -> bool {
        matches!(self, ColumnKind::Description | ColumnKind::Updated)
    }

    /// Stable sort key matching `LibraryMessage::BrowserSortColumn`'s
    /// `column_key` field. Ties columns to their cell-edit buffers
    /// and to the [`super::super::state::BrowserSort`] state.
    pub(super) fn sort_key(&self) -> String {
        match self {
            ColumnKind::InternalPn => "internal_pn".to_string(),
            ColumnKind::Manufacturer => "manufacturer".to_string(),
            ColumnKind::Mpn => "mpn".to_string(),
            ColumnKind::Rev => "version".to_string(),
            ColumnKind::Symbol => "symbol_ref".to_string(),
            ColumnKind::Footprint => "footprint_ref".to_string(),
            ColumnKind::Tags => "parameters.tags".to_string(),
            ColumnKind::Price => "price".to_string(),
            ColumnKind::Description => "description".to_string(),
            ColumnKind::Updated => "updated".to_string(),
            ColumnKind::Parameter(key) => format!("parameters.{key}"),
        }
    }

    /// The row's sort key for this column. A parameter orders by its
    /// `ParamValue` (a measurement by base-unit quantity); every other
    /// column orders by its cell text.
    pub(super) fn sort_key_for_in<'a>(
        &self,
        i18n: &'a signex_i18n::I18n,
        r: &ComponentRow,
        names: &PrimitiveNames,
    ) -> CellSortKey<'a> {
        match self {
            ColumnKind::Parameter(key) => match r.parameters.get(key) {
                Some(value) => CellSortKey::from_param_in(i18n, value),
                None => CellSortKey::from_cell_in(i18n, ""),
            },
            _ => CellSortKey::from_cell_in(i18n, &self.cell_value_named(r, names)),
        }
    }

    /// [`Self::sort_key_for_in`] under en-US.
    #[cfg(test)]
    pub(super) fn sort_key_for(
        &self,
        r: &ComponentRow,
        names: &PrimitiveNames,
    ) -> CellSortKey<'static> {
        self.sort_key_for_in(signex_i18n::I18n::en_us_ref(), r, names)
    }

    /// What pressing this column's cell does for `r`: a measurement opens
    /// the Edit Component Details modal (it needs the unit menu for the
    /// prefix and unit, which a grid cell has no room for), so the cell is a
    /// button and never a raw text input. `None` for every other cell.
    pub(super) fn measurement_press(
        &self,
        r: &ComponentRow,
        library_path: &std::path::Path,
        table: &str,
    ) -> Option<LibraryMessage> {
        let ColumnKind::Parameter(key) = self else {
            return None;
        };
        matches!(
            r.parameters.get(key),
            Some(signex_library::ParamValue::Measurement { .. })
        )
        .then(|| LibraryMessage::BrowserOpenEditModal {
            library_path: library_path.to_path_buf(),
            table: table.to_string(),
            row_id: RowId::from_uuid(r.row_id),
        })
    }

    /// Whether this column's cell of `r` holds a plain number (a `Number`
    /// parameter), which its commit reads with a `.` decimal only.
    pub(super) fn holds_number(&self, r: &ComponentRow) -> bool {
        let ColumnKind::Parameter(key) = self else {
            return false;
        };
        matches!(
            r.parameters.get(key),
            Some(signex_library::ParamValue::Number(_))
        )
    }

    /// Extract the row's cell value for this column. Empty string when
    /// the row has no value for the underlying field. For
    /// [`ColumnKind::Rev`], the value is the bare semver string (the
    /// 🔒/🔓 badge is added at render time, not in the sort key, so
    /// released and unreleased rows still sort by version order).
    #[cfg(test)]
    pub(super) fn cell_value(&self, r: &ComponentRow) -> String {
        self.cell_value_named(r, &PrimitiveNames::none())
    }

    /// [`Self::cell_value`] with the Symbol and Footprint cells showing the
    /// bound primitive's name; the short id stands in when it is not listed.
    pub(super) fn cell_value_named(&self, r: &ComponentRow, names: &PrimitiveNames) -> String {
        match self {
            ColumnKind::InternalPn => r.internal_pn.as_str().to_string(),
            ColumnKind::Manufacturer => r.primary_mpn.manufacturer.clone(),
            ColumnKind::Mpn => r.primary_mpn.mpn.clone(),
            ColumnKind::Rev => r.version.clone(),
            ColumnKind::Symbol => {
                if r.is_symbol_unbound() {
                    "—".to_string()
                } else {
                    names
                        .symbol(&r.symbol_ref)
                        .map(str::to_string)
                        .unwrap_or_else(|| format!("• {}", short_id(&r.symbol_ref.uuid)))
                }
            }
            ColumnKind::Footprint => match &r.footprint_ref {
                Some(fp) if !r.is_footprint_unbound() => names
                    .footprint(fp)
                    .map(str::to_string)
                    .unwrap_or_else(|| format!("• {}", short_id(&fp.uuid))),
                _ => "—".to_string(),
            },
            ColumnKind::Tags => match r.parameters.get("tags") {
                Some(v) => v.display(),
                None => String::new(),
            },
            // The price lives in the pricing cache, not on the row; see
            // `PriceView`.
            ColumnKind::Price => String::new(),
            ColumnKind::Description => r.description.clone(),
            ColumnKind::Updated => r.updated.format("%Y-%m-%d").to_string(),
            ColumnKind::Parameter(key) => match r.parameters.get(key) {
                Some(v) => v.display(),
                None => String::new(),
            },
        }
    }
}

/// Resolve the column list. Always: Internal PN / Manufacturer / MPN /
/// Rev / Symbol / Footprint. Then template-derived columns from the
/// `TemplateRegistry`: every `required_param` slot from the templates
/// resolved for the table's classes (de-duplicated across classes).
/// Then a Tags column (Stage 18) when *any* row carries a non-empty
/// `parameters["tags"]`. Finally up to [`MAX_PARAM_COLUMNS`] of the
/// most-common other parametric keys across `rows` — `tags` and any
/// already-shown template params are excluded so columns don't render
/// twice.
///
/// Template resolution sources `class` from the rows when present;
/// for an empty table it strips a trailing "s" off `table_name` and
/// uses that as the implicit class (works for the default
/// pluralisation `resistor` → `resistors` etc.). F19 / F20 of the
/// 2026-05-03 library polish: the user wanted basic params per table
/// to appear by default, AND they want Tables to be the only
/// user-facing concept (Classes are now derived purely from the
/// table name, never edited directly).
pub(super) fn derive_columns(
    rows: &[ComponentRow],
    library_id: uuid::Uuid,
    registry: &signex_library::TemplateRegistry,
    table_name: &str,
    prices: &super::price::PriceView<'_>,
) -> Vec<GridColumn> {
    let mut columns: Vec<GridColumn> = Vec::with_capacity(4 + MAX_PARAM_COLUMNS);
    columns.push(GridColumn {
        label: "Internal PN".to_string(),
        kind: ColumnKind::InternalPn,
        width: 130.0,
    });
    columns.push(GridColumn {
        label: "Manufacturer".to_string(),
        kind: ColumnKind::Manufacturer,
        width: 120.0,
    });
    columns.push(GridColumn {
        label: "MPN".to_string(),
        kind: ColumnKind::Mpn,
        width: 130.0,
    });
    // Graphite only (the grid skips it elsewhere).
    columns.push(GridColumn {
        label: "Description".to_string(),
        kind: ColumnKind::Description,
        width: 200.0,
    });

    // Stage 14: surface row revision + released-flag as a single
    // column. Rendered with a 🔒 prefix on released rows. Always
    // present so the user has a stable place to spot drift even
    // when no rows are flagged released yet.
    columns.push(GridColumn {
        label: "Rev".to_string(),
        kind: ColumnKind::Rev,
        width: 80.0,
    });

    // F16 (2026-05-03 library polish) — Symbol + Footprint binding
    // status is shown by default. `—` means unbound; short uuid
    // prefix means bound. Full primitive path/name + the Pick…
    // affordance live in the Properties panel for the selected row.
    columns.push(GridColumn {
        label: "Symbol".to_string(),
        kind: ColumnKind::Symbol,
        width: 140.0,
    });
    columns.push(GridColumn {
        label: "Footprint".to_string(),
        kind: ColumnKind::Footprint,
        width: 140.0,
    });
    columns.push(GridColumn {
        label: "Updated".to_string(),
        kind: ColumnKind::Updated,
        width: 90.0,
    });

    // Cached distributor price, once Refresh All Pricing has stored one.
    if prices.any(rows) {
        columns.push(GridColumn {
            label: "Price".to_string(),
            kind: ColumnKind::Price,
            width: 210.0,
        });
    }

    // F19 — template-derived basic-parameter columns. Resolve unique
    // classes from the rows; for empty tables, strip a trailing "s"
    // off the table name to derive an implicit class (works for the
    // default pluralisation, falls through harmlessly otherwise).
    // Each template's `required_params` becomes a column with
    // "<name> (<unit>)" label so users see the canonical units up
    // front. Already-added param keys are skipped to dedupe across
    // classes.
    let mut classes: std::collections::BTreeSet<String> =
        rows.iter().map(|r| r.class.as_str().to_string()).collect();
    if classes.is_empty()
        && let Some(stem) = table_name.strip_suffix('s')
    {
        classes.insert(stem.to_string());
    }
    for class in &classes {
        if let Some(tmpl) = registry.resolve(library_id, class) {
            for slot in &tmpl.required_params {
                let already = columns.iter().any(
                    |c| matches!(&c.kind, ColumnKind::Parameter(k) if same_key(k, &slot.name)),
                );
                if already {
                    continue;
                }
                // The rows' own spelling ("Value"), so the cells read them.
                let key = row_spelling(rows, &slot.name);
                // Label is the slot name only — no `(unit)` suffix.
                // Units vary per row (a "value" column holds 10kΩ in
                // resistors, 4.7µF in capacitors), so the column
                // header must be unit-agnostic; the cell renders the
                // unit inline via `ParamValue::Measurement.display()`.
                // Views capitalise it ("value" shows as "Value") with
                // `range_filter::parameter_caption`.
                columns.push(GridColumn {
                    label: slot.name.clone(),
                    kind: ColumnKind::Parameter(key),
                    width: 110.0,
                });
            }
        }
    }

    // Surface tags as a first-class column whenever the table has at
    // least one tagged row. Saves the user from having to scroll
    // sideways through the auto-derived parameter columns to find them.
    let any_tagged = rows
        .iter()
        .any(|r| matches!(r.parameters.get("tags"), Some(v) if !v.display().is_empty()));
    if any_tagged {
        columns.push(GridColumn {
            label: "Tags".to_string(),
            kind: ColumnKind::Tags,
            width: 160.0,
        });
    }

    let mut counts: BTreeMap<String, usize> = BTreeMap::new();
    for row in rows {
        for k in row.parameters.keys() {
            if k == "tags" {
                // Already surfaced via the dedicated Tags column.
                continue;
            }
            *counts.entry(k.clone()).or_insert(0) += 1;
        }
    }
    let mut sorted: Vec<(String, usize)> = counts.into_iter().collect();
    sorted.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    // A key the class template already gave a column keeps that one, in
    // any letter case: "Value" and "value" are one Value column.
    let templated: Vec<String> = columns
        .iter()
        .filter_map(|c| match &c.kind {
            ColumnKind::Parameter(key) => Some(key.clone()),
            _ => None,
        })
        .collect();
    let extra = sorted
        .into_iter()
        .filter(|(key, _)| !templated.iter().any(|t| same_key(t, key)));
    for (key, _) in extra.take(MAX_PARAM_COLUMNS) {
        columns.push(GridColumn {
            label: crate::library::range_filter::parameter_label(&key),
            kind: ColumnKind::Parameter(key),
            width: 90.0,
        });
    }
    columns
}

/// Whether two parameter keys name one parameter: keys compare without
/// letter case, so a template's "value" and a row's "Value" share a column.
pub(super) fn same_key(a: &str, b: &str) -> bool {
    a.eq_ignore_ascii_case(b)
}

/// The spelling of the template key `name` the rows use: an exact match
/// first, then one differing only in letter case, else `name` itself.
fn row_spelling(rows: &[ComponentRow], name: &str) -> String {
    let mut found: Option<&String> = None;
    for key in rows.iter().flat_map(|r| r.parameters.keys()) {
        if key == name {
            return name.to_string();
        }
        if found.is_none() && same_key(key, name) {
            found = Some(key);
        }
    }
    found.cloned().unwrap_or_else(|| name.to_string())
}

/// Whether `r` matches `needle`, already folded with `i18n.fold_for_search`:
/// the bound symbol or footprint name, internal part number, manufacturer or
/// MPN, each folded the same way.
pub(super) fn row_matches_filter(
    i18n: &signex_i18n::I18n,
    r: &ComponentRow,
    needle: &str,
    names: &PrimitiveNames,
) -> bool {
    let bound = [
        names.symbol(&r.symbol_ref),
        r.footprint_ref.as_ref().and_then(|fp| names.footprint(fp)),
    ];
    let has = |text: &str| i18n.fold_for_search(text).contains(needle);
    bound.into_iter().flatten().any(&has)
        || has(r.internal_pn.as_str())
        || has(&r.primary_mpn.manufacturer)
        || has(&r.primary_mpn.mpn)
}

#[cfg(test)]
mod sort_tests {
    use super::*;
    use signex_library::{
        ComponentClass, DatasheetRef, InternalPn, LifecycleState, ManufacturerPart, ParamMap,
        ParamValue, PlmReserved, PrimitiveRef,
    };

    fn row_with(value: f64, unit: &str) -> ComponentRow {
        let now = chrono::Utc::now();
        let mut parameters = ParamMap::new();
        parameters.insert(
            "value".into(),
            ParamValue::Measurement {
                value,
                unit: unit.into(),
            },
        );
        ComponentRow {
            alternate_symbols: Vec::new(),
            row_id: uuid::Uuid::now_v7(),
            internal_pn: InternalPn::new("R1"),
            class: ComponentClass::generic(),
            datasheet: DatasheetRef::default(),
            datasheet_label: String::new(),
            description: String::new(),
            more_datasheets: Vec::new(),
            state: LifecycleState::Draft,
            symbol_ref: PrimitiveRef::new(uuid::Uuid::nil(), uuid::Uuid::nil()),
            footprint_ref: None,
            alternate_footprints: Vec::new(),
            sim_ref: None,
            pin_map_overrides: Vec::new(),
            primary_mpn: ManufacturerPart::draft("Acme", "MPN"),
            alternates: Vec::new(),
            supply: Vec::new(),
            parameters,
            plm: PlmReserved::default(),
            version: "0.0.1".into(),
            released: false,
            symbol_version: String::new(),
            footprint_version: String::new(),
            sim_version: String::new(),
            created: now,
            updated: now,
            content_hash: [0u8; 32],
            server_revision: None,
        }
    }

    /// Mockup row 118: a parameter of the class template and of the rows
    /// gets one column.
    #[test]
    fn a_template_parameter_held_by_the_rows_gets_one_column() {
        let mut rows = vec![row_with(10.0, "ohm")];
        rows[0].class = ComponentClass::new("resistor");
        let registry = signex_library::TemplateRegistry::new_with_builtins();
        let pricing = std::collections::HashMap::new();
        let prices = super::super::price::PriceView::new(&pricing, chrono::Utc::now(), &rows);
        let columns = derive_columns(&rows, uuid::Uuid::nil(), &registry, "resistors", &prices);
        let values = columns
            .iter()
            .filter(|c| matches!(&c.kind, ColumnKind::Parameter(k) if k == "value"))
            .count();
        assert_eq!(values, 1);
    }

    /// Mockup row 118: the template's "value" and the rows' "Value" are one
    /// Value column, and it reads the rows' cells.
    #[test]
    fn a_value_key_in_another_letter_case_shares_the_template_column() {
        let mut rows = vec![row_with(10.0, "kΩ")];
        rows[0].class = ComponentClass::new("resistor");
        let value = rows[0].parameters.remove("value").expect("value");
        rows[0].parameters.insert("Value".into(), value);
        let registry = signex_library::TemplateRegistry::new_with_builtins();
        let pricing = std::collections::HashMap::new();
        let prices = super::super::price::PriceView::new(&pricing, chrono::Utc::now(), &rows);
        let columns = derive_columns(&rows, uuid::Uuid::nil(), &registry, "resistors", &prices);
        let values: Vec<&ColumnKind> = columns
            .iter()
            .map(|c| &c.kind)
            .filter(|k| matches!(k, ColumnKind::Parameter(key) if same_key(key, "value")))
            .collect();
        assert_eq!(values.len(), 1, "{values:?}");
        assert_eq!(values[0].cell_value(&rows[0]), "10 kΩ");
    }

    fn param_row(value: ParamValue) -> ComponentRow {
        let mut r = row_with(0.0, "ohm");
        r.parameters.insert("value".into(), value);
        r
    }

    fn measured(value: f64, unit: &str) -> ParamValue {
        ParamValue::Measurement {
            value,
            unit: unit.into(),
        }
    }

    /// Sort `values` through the browser's own key path and return the
    /// display text of each, in order.
    fn sorted_display(values: Vec<ParamValue>) -> Vec<String> {
        let column = ColumnKind::Parameter("value".into());
        let mut rows: Vec<ComponentRow> = values.into_iter().map(param_row).collect();
        super::super::sort::sort_by_cell_key(
            &mut rows,
            |r| column.sort_key_for(r, &PrimitiveNames::none()),
            false,
        );
        rows.iter().map(|r| column.cell_value(r)).collect()
    }

    #[test]
    fn two_kilohm_sorts_before_ten_kilohm() {
        let out = sorted_display(vec![
            measured(10.0, "kΩ"),
            measured(900.0, "ohm"),
            measured(2000.0, "ohm"),
        ]);
        assert_eq!(out, ["900 Ω", "2 kΩ", "10 kΩ"]);
    }

    #[test]
    fn a_hundred_nanofarad_sorts_before_a_microfarad() {
        let out = sorted_display(vec![measured(1.0, "µF"), measured(100.0, "nF")]);
        assert_eq!(out, ["100 nF", "1 µF"]);
        let out = sorted_display(vec![measured(1.0, "µF"), measured(10.0, "nF")]);
        assert_eq!(out, ["10 nF", "1 µF"]);
    }

    #[test]
    fn legacy_and_canonical_measurements_sit_together() {
        let out = sorted_display(vec![
            measured(10_000.0, "ohm"),
            measured(4700.0, "ohm"),
            measured(4.7, "kΩ"),
            measured(900.0, "ohm"),
        ]);
        assert_eq!(out, ["900 Ω", "4.7 kΩ", "4.7 kΩ", "10 kΩ"]);
    }

    #[test]
    fn numbers_precede_measurements_and_text_comes_last() {
        let out = sorted_display(vec![
            ParamValue::Text("R10".into()),
            measured(5.0, "V"),
            ParamValue::Text("R2".into()),
            ParamValue::Number(100.0),
        ]);
        assert_eq!(out, ["100", "5 V", "R2", "R10"]);
    }

    #[test]
    fn mixed_unit_families_cluster() {
        let out = sorted_display(vec![
            measured(1.0, "µF"),
            measured(10.0, "kΩ"),
            measured(100.0, "nF"),
            measured(900.0, "ohm"),
        ]);
        assert_eq!(out, ["900 Ω", "10 kΩ", "100 nF", "1 µF"]);
    }

    /// A measurement cell is a button that opens the Edit Component
    /// Details modal for its row; it is never a raw text input.
    #[test]
    fn a_measurement_cell_opens_the_edit_modal() {
        let key = ColumnKind::Parameter("value".into());
        let r = row_with(4700.0, "ohm");
        let msg = key.measurement_press(&r, std::path::Path::new("lib.snxlib"), "Resistors");
        match msg {
            Some(LibraryMessage::BrowserOpenEditModal { table, row_id, .. }) => {
                assert_eq!(table, "Resistors");
                assert_eq!(row_id, RowId::from_uuid(r.row_id));
            }
            other => panic!("expected the edit modal to open, got {other:?}"),
        }
    }

    #[test]
    fn text_and_fixed_cells_stay_inline() {
        let r = param_row(ParamValue::Text("X7R".into()));
        let path = std::path::Path::new("lib.snxlib");
        assert!(
            ColumnKind::Parameter("value".into())
                .measurement_press(&r, path, "T")
                .is_none()
        );
        assert!(ColumnKind::Mpn.measurement_press(&r, path, "T").is_none());
    }
}
