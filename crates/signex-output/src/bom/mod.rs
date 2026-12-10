//! BOM (Bill of Materials) export — CSV, HTML, XLSX formats.
//!
//! See `OUTPUT_PLAN.md` §8. Walks every sheet in an ExportContext, aggregates
//! components, skips power ports and DNP symbols, and emits in one of three formats.

use std::path::Path;

use signex_bom::{
    BomComponent, BomContext, BomEngineOptions, build_table_with_members, validate_table,
};
use signex_types::schematic::{
    InstancePath, PartKey, SchematicSheet, Symbol, group_into_parts, normalized_lib_id,
};
use thiserror::Error;

// The BOM tests below still pin the lookup the resolver uses.
#[cfg(test)]
use crate::variant_fit::field_value_ci;
use crate::variant_fit::{
    is_fit_state_field, merge_fit_states, resolve_active_variant_fitted,
    resolve_base_variant_fitted,
};
use crate::{ExportContext, Exporter};

#[cfg(test)]
mod alternates_tests;
mod board;
mod cells;
#[cfg(test)]
mod computed_tests;
pub(crate) mod csv;
#[cfg(test)]
mod expression_tests;
mod html;
mod library_names;
#[cfg(test)]
mod library_names_tests;
#[cfg(test)]
mod lifecycle_tests;
#[cfg(test)]
mod pricing_tests;
mod template;
#[cfg(test)]
mod template_tests;
mod units;
mod xlsx;

pub use board::board_left_out;
pub use cells::{MEMBERS_DIFFER, cell_number, cell_text, money, total_lines, unit_money};
pub use csv::emit as csv_emit;
pub use html::emit as html_emit;
pub use signex_bom::lifecycle;
pub use signex_bom::studio;
pub use signex_bom::{
    BomGrouping, BomIssueSeverity, BomMetadata, BomPrice, BomRow, BomRule, BomRuleOptions,
    BomTable, BomValidationIssue, BomValidationReport, BuildOrder, ComputedCell, ComputedColumn,
    ComputedIssue, LifecycleBook, PriceBook, PriceQuote, PricedBom, Shortfall, library_row_key,
    line_fields, line_key, mpn_key, price_of, price_totals, priced_bom,
};
pub use template::{columns_of_template, template_of_columns};
pub use xlsx::emit as xlsx_emit;

// ============================================================================
// Public API
// ============================================================================

pub struct BomExporter;

/// Configuration for BOM export.
#[derive(Debug, Clone)]
pub struct BomOptions {
    pub columns: Vec<BomColumn>,
    pub grouping: BomGrouping,
    pub format: BomFormat,
    pub include_dnp: bool,
    pub include_not_fitted: bool,
    pub active_variant: Option<String>,
    pub rule_options: BomRuleOptions,
    /// Cached library prices the rows are priced from (#1023). Empty: no
    /// row is priced and the price columns stay blank.
    pub price_book: signex_bom::PriceBook,
    /// The schematic parts whose board footprint is of a type the BOM leaves
    /// out (Standard (No BOM), Mechanical, Graphical, Net Tie), read from the
    /// project's board (#2365). Such a part is listed only with the
    /// not-fitted parts, like one marked out of the BOM on the schematic.
    pub board_left_out: Vec<signex_types::pcb::SymbolLink>,
    /// The project's alternates per BOM line (#2938), shown in the
    /// Alternates column. Empty: the column stays blank.
    pub alternates: Vec<signex_types::project::BomLineAlternates>,
    /// The library state of each part (#1297), shown in the Lifecycle
    /// column. Empty: every part reads Unknown.
    pub lifecycle_book: signex_bom::LifecycleBook,
    /// Boards built (#3463): Buy Qty and Ext. Price are priced for this
    /// many boards (`signex_bom::apply_prices_for_boards`); Qty stays per
    /// board. 0 reads as 1.
    pub boards: u32,
    /// The readable `Library/Symbol` name of each mounted library symbol,
    /// by `lib_id` (#912): the LibRef of a part no unit gives a LibRef or
    /// Part Number. Empty: such a part shows its raw `lib_id`.
    pub library_names: std::collections::HashMap<String, String>,
}

impl Default for BomOptions {
    fn default() -> Self {
        Self {
            columns: vec![
                BomColumn::Name,
                BomColumn::Description,
                BomColumn::Designator,
                BomColumn::Footprint,
                BomColumn::LibRef,
                BomColumn::Qty,
            ],
            grouping: BomGrouping::Grouped,
            format: BomFormat::Csv,
            include_dnp: false,
            include_not_fitted: false,
            active_variant: None,
            rule_options: BomRuleOptions::default(),
            price_book: signex_bom::PriceBook::default(),
            board_left_out: Vec::new(),
            alternates: Vec::new(),
            lifecycle_book: signex_bom::LifecycleBook::default(),
            boards: 1,
            library_names: std::collections::HashMap::new(),
        }
    }
}

/// Column identifiers for the BOM.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum BomColumn {
    Name,
    Designator,
    LibRef,
    /// Legacy alias kept for compatibility.
    Reference,
    Qty,
    Value,
    Footprint,
    Description,
    Custom(String),
    /// Cached unit price at the quantity bought (#1023).
    UnitPrice,
    /// The quantity priced: the fitted quantity, raised to the
    /// distributor's minimum order.
    BuyQty,
    /// Unit price × the quantity bought, rounded to cents.
    ExtendedPrice,
    Currency,
    /// Distributor stock when the price was cached.
    Stock,
    /// The distributor the price comes from.
    Distributor,
    /// How old the cached price is.
    PriceAge,
    /// An `=` expression over the line's fields and the project variables
    /// (#1988), shown with its derived unit.
    Computed(signex_bom::ComputedColumn),
    /// The line's alternate parts, most preferred first (#2938).
    Alternates,
    /// The line's library lifecycle: Active, NRND, EOL, Draft, In review or
    /// Unknown; the worst among a grouped line's parts (#1297).
    Lifecycle,
}

impl BomColumn {
    /// The price columns, in the order the BOM offers them.
    pub const PRICES: [BomColumn; 7] = [
        BomColumn::UnitPrice,
        BomColumn::BuyQty,
        BomColumn::ExtendedPrice,
        BomColumn::Currency,
        BomColumn::Stock,
        BomColumn::Distributor,
        BomColumn::PriceAge,
    ];

    pub fn header(&self) -> &str {
        match self {
            Self::Name => "Name",
            Self::Designator => "Designator",
            Self::LibRef => "LibRef",
            Self::Reference => "Reference",
            Self::Qty => "Qty",
            Self::Value => "Value",
            Self::Footprint => "Footprint",
            Self::Description => "Description",
            Self::Custom(name) => name,
            Self::UnitPrice => "Unit Price",
            Self::BuyQty => "Buy Qty",
            Self::ExtendedPrice => "Ext. Price",
            Self::Currency => "Currency",
            Self::Stock => "Stock",
            Self::Distributor => "Distributor",
            Self::PriceAge => "Price Age",
            Self::Computed(column) => column.name(),
            Self::Alternates => "Alternates",
            Self::Lifecycle => "Lifecycle",
        }
    }
}

/// Output format for the BOM.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BomFormat {
    Csv,
    Html,
    Xlsx,
}

impl BomFormat {
    /// Resolve BOM format from output file extension.
    /// Falls back to CSV when extension is missing or unknown.
    pub fn from_output_path(path: &Path) -> Self {
        match path
            .extension()
            .and_then(|e| e.to_str())
            .map(str::to_ascii_lowercase)
            .as_deref()
        {
            Some("xlsx") => Self::Xlsx,
            Some("html") | Some("htm") => Self::Html,
            _ => Self::Csv,
        }
    }
}

/// The output of a BOM export.
#[derive(Debug, Clone)]
pub struct BomOutput {
    pub bytes: Vec<u8>,
    pub validation_report: BomValidationReport,
    /// The computed cells that failed and were written empty (#1988).
    pub computed_issues: Vec<signex_bom::ComputedIssue>,
}

#[derive(Debug, Error)]
pub enum BomError {
    #[error("io: {0}")]
    Io(String),
    #[error("xlsx: {0}")]
    Xlsx(String),
}

impl From<rust_xlsxwriter::XlsxError> for BomError {
    fn from(err: rust_xlsxwriter::XlsxError) -> Self {
        BomError::Xlsx(err.to_string())
    }
}

// ============================================================================
// Rollup logic
// ============================================================================

/// Walks every sheet in the ExportContext, aggregates components according
/// to the BomOptions, and returns a BomTable ready to emit.
pub fn rollup(ctx: &ExportContext, opts: &BomOptions) -> BomTable {
    rolled_up(ctx, opts).1
}

/// The components and the priced table, with the computed columns of
/// `opts.columns` evaluated after the prices (#1988).
fn rolled_up(ctx: &ExportContext, opts: &BomOptions) -> (BomContext, BomTable) {
    let (bom_ctx, variables) = build_bom_context(ctx, opts);
    let (mut table, members) = build_table_with_members(&bom_ctx, &engine_options_from_opts(opts));
    signex_bom::apply_prices_for_boards(&mut table, &opts.price_book, opts.boards);
    signex_bom::apply_alternates(&mut table, &opts.alternates);
    signex_bom::apply_lifecycles(
        &mut table,
        &members,
        &bom_ctx.components,
        &opts.lifecycle_book,
    );
    signex_bom::apply_computed_columns(
        &mut table,
        &members,
        &bom_ctx.components,
        &variables,
        &computed_columns(&opts.columns),
    );
    (bom_ctx, table)
}

/// The computed columns among `columns`, in their order.
pub fn computed_columns(columns: &[BomColumn]) -> Vec<signex_bom::ComputedColumn> {
    columns
        .iter()
        .filter_map(|column| match column {
            BomColumn::Computed(computed) => Some(computed.clone()),
            _ => None,
        })
        .collect()
}

/// The failed cells of the computed columns among `columns` in `table`: one
/// Messages line each (#1988).
pub fn computed_issues(table: &BomTable, columns: &[BomColumn]) -> Vec<signex_bom::ComputedIssue> {
    signex_bom::computed_issues(table, &computed_columns(columns))
}

/// Roll up and validate in one pass — the same table + report
/// [`BomExporter::export`] produces, without emitting any bytes. The BOM
/// preview calls this so the Rules tab can never disagree with the export.
pub fn rollup_with_validation(
    ctx: &ExportContext,
    opts: &BomOptions,
) -> (BomTable, BomValidationReport) {
    let (bom_ctx, table) = rolled_up(ctx, opts);
    let report = validate_table(
        &build_validation_context(&bom_ctx, opts),
        &table,
        &opts.rule_options,
    );
    (table, report)
}

/// Re-validate an already rolled-up `table` (e.g. after a rule toggle,
/// which does not change the table). Uses the same exported-rows filter as
/// [`BomExporter::export`].
pub fn validate(ctx: &ExportContext, opts: &BomOptions, table: &BomTable) -> BomValidationReport {
    let (bom_ctx, _) = build_bom_context(ctx, opts);
    validate_table(
        &build_validation_context(&bom_ctx, opts),
        table,
        &opts.rule_options,
    )
}

fn engine_options_from_opts(opts: &BomOptions) -> BomEngineOptions {
    BomEngineOptions {
        grouping: opts.grouping,
        include_dnp: opts.include_dnp,
        include_not_fitted: opts.include_not_fitted,
        // A part marked out of the BOM or off the board has always been
        // listed only together with the not-fitted parts (it used to be folded
        // into the fitted state), so the one export toggle keeps governing it.
        include_excluded_from_bom: opts.include_not_fitted,
        include_not_on_board: opts.include_not_fitted,
    }
}

/// The BOM's components, one per part, and the variables each part's
/// computed cells read: those of the sheet its first unit sits on (#1988).
fn build_bom_context(
    ctx: &ExportContext,
    opts: &BomOptions,
) -> (BomContext, Vec<signex_bom::MemberVariables>) {
    // One ordered symbol list over every sheet placement, grouped once: the
    // units of a multi-unit part are bought and fitted once even when they sit
    // on different pages (#691). A sheet placed N times contributes its symbols
    // N times, each copy under the designator it resolves to at that placement
    // (`Symbol::designator_in`), so a child placed twice with per-placement
    // entries lists R1 and R101, the same designators the netlist names. The
    // same unit appearing twice under one designator is two parts, so without
    // entries a child placed N times still yields N parts.
    let shown = shown_parts(ctx);
    // Per entry of `shown`: whether the board's footprint of its part is of
    // a type the BOM leaves out (#2365).
    let left_out: Vec<bool> = shown
        .iter()
        .map(|part| {
            opts.board_left_out
                .iter()
                .any(|link| link.names_part(&part.path, &[part.symbol.uuid]))
        })
        .collect();
    let placed: Vec<(&Symbol, &str)> = shown
        .iter()
        .map(|part| (&part.symbol, part.designator.as_str()))
        .collect();
    let paths: Vec<&InstancePath> = shown.iter().map(|part| &part.path).collect();
    let parts = placed_parts(&placed, &paths);
    let components = placed_components(
        &placed,
        &parts,
        &left_out,
        opts,
        &ctx.metadata.variant_settings,
    );
    let variables = parts
        .iter()
        .map(|part| shown[part.members[0]].variables.clone())
        .collect();

    let bom_ctx = BomContext {
        components,
        metadata: BomMetadata {
            title: ctx.metadata.title.clone(),
            revision: ctx.metadata.revision.clone(),
            date: ctx.metadata.date.clone(),
        },
    };
    (bom_ctx, variables)
}

/// One placed part symbol as the BOM and the variant matrix list it.
pub(crate) struct ShownPart {
    /// A copy of the placed symbol whose value is the one it shows: an `=`
    /// value evaluated on its sheet, so `20kΩ` rather than the expression
    /// (#1986). One that does not evaluate keeps its source text.
    pub symbol: Symbol,
    /// The symbol's value as written: an `=` value's expression.
    pub source_value: String,
    /// The designator the symbol resolves to at its placement.
    pub designator: String,
    /// The sheet placement the symbol sits in.
    pub path: signex_types::schematic::InstancePath,
    /// Its sheet's variables and the project's, which a computed BOM column
    /// reads (#1988).
    pub variables: signex_bom::MemberVariables,
}

/// Every part symbol of every [`bom_sheets`] placement, in sheet order, each
/// with the value it shows (`crate::shown_value` on its sheet).
pub(crate) fn shown_parts(ctx: &ExportContext) -> Vec<ShownPart> {
    let mut shown = Vec::new();
    for (sheet, path) in bom_sheets(ctx) {
        let metadata = ctx.metadata.for_schematic(sheet);
        let special = crate::field_value::sheet_context(&metadata);
        let scope = crate::ValueScope::of_sheet(&sheet.symbols, Some(&special));
        let variables = signex_bom::MemberVariables {
            sheet: metadata.sheet_variables.clone(),
            project: metadata.custom_fields.clone(),
        };
        for sym in sheet.symbols.iter().filter(|sym| is_part_symbol(sym)) {
            let mut symbol = sym.clone();
            symbol.value = crate::shown_value(&scope, sym).text;
            shown.push(ShownPart {
                symbol,
                source_value: sym.value.clone(),
                designator: sym.designator_in(&path).trim().to_string(),
                path: path.clone(),
                variables: variables.clone(),
            });
        }
    }
    shown
}

/// The sheet placements a BOM is built from. When the app derived the project
/// hierarchy (`netlist_sheets`) that is every placement of every sheet the
/// netlist uses -- including hierarchical children that are not printed pages
/// -- so a child placed N times appears N times and a sheet the walk never
/// reached not at all. Otherwise (a caller with no hierarchy, or a loose
/// document) it is the exported pages, once each, as root pages.
pub(crate) fn bom_sheets(
    ctx: &ExportContext,
) -> Vec<(&SchematicSheet, signex_types::schematic::InstancePath)> {
    if ctx.netlist_sheets.is_empty() {
        return ctx
            .sheets
            .iter()
            .map(|s| (&s.schematic, signex_types::schematic::InstancePath::root()))
            .collect();
    }
    ctx.sheet_placements()
}

/// Whether a placed symbol is a part: power ports are not, so neither the BOM,
/// the variant matrix nor a channel card lists them.
pub fn is_part_symbol(sym: &Symbol) -> bool {
    !(sym.reference.starts_with("#PWR") || sym.is_power)
}

/// One physical part of a placed-symbol list: its units (indices into the
/// list, in list order, at least one) and the placed part the variant
/// settings name it by (`variant_fit::part_link`).
pub(crate) struct PlacedPartUnits {
    pub members: Vec<usize>,
    pub link: Option<signex_types::pcb::SymbolLink>,
}

/// The parts of `placed` (each symbol with its designator at its placement
/// `paths[i]`), grouped across every sheet by designator, library symbol and
/// unit. The one grouping the BOM and the not-fitted drawing share, so a part
/// whose units sit on several sheets is one part in both.
pub(crate) fn placed_parts(
    placed: &[(&Symbol, &str)],
    paths: &[&InstancePath],
) -> Vec<PlacedPartUnits> {
    group_into_parts(placed.iter().map(|(sym, designator)| PartKey {
        reference: designator,
        lib_id: normalized_lib_id(&sym.lib_id),
        unit: sym.unit,
    }))
    .into_iter()
    .map(|members| {
        let link = crate::variant_fit::part_link(
            members
                .iter()
                .map(|&member| (paths[member], placed[member].0.uuid)),
        );
        PlacedPartUnits { members, link }
    })
    .collect()
}

/// The components of a placed-symbol list, one per physical part of `parts`
/// ([`placed_parts`] of `placed`). A part takes what ANY of its units sets
/// (see `units`), so an MPN typed on unit 2 or a DNP flag on unit 2 is not
/// lost to unit 1.
fn placed_components(
    placed: &[(&Symbol, &str)],
    parts: &[PlacedPartUnits],
    left_out: &[bool],
    opts: &BomOptions,
    settings: &signex_types::project::VariantSettings,
) -> Vec<BomComponent> {
    let variant = opts.active_variant.as_deref();
    let mut components = Vec::new();

    for PlacedPartUnits {
        members: part,
        link,
    } in parts
    {
        let units: Vec<&Symbol> = part.iter().map(|&member| placed[member].0).collect();
        let sym = units[0];
        let designator = placed[part[0]].1;
        let own = signex_types::project::PlacedPart::new(designator, link.as_ref());
        let mut merged = units::merge_units(&units, is_fit_state_field);
        // The variant's own values (mockup row 32) before any column reads them.
        crate::variant_fit::apply_parameters(
            settings,
            variant,
            own,
            &mut merged.value,
            &mut merged.footprint,
            &mut merged.fields,
        );

        let name = merged
            .fields
            .get("Name")
            .cloned()
            .filter(|value| !value.trim().is_empty())
            .unwrap_or_else(|| merged.value.clone());
        let description = merged
            .fields
            .get("Description")
            .cloned()
            .unwrap_or_default();
        let lib_ref = library_names::lib_ref(&merged.fields, &sym.lib_id, &opts.library_names);

        let variant_fitted =
            crate::variant_fit::project_fit(settings, variant, own).or_else(|| {
                merge_fit_states(
                    units
                        .iter()
                        .map(|unit| resolve_active_variant_fitted(unit, variant)),
                )
            });
        let base_fitted =
            merge_fit_states(units.iter().map(|unit| resolve_base_variant_fitted(unit)));

        let mut custom = merged.fields;
        custom.remove("Name");
        custom.remove("Description");
        custom.remove("LibRef");

        components.push(BomComponent {
            reference: designator.to_string(),
            name,
            value: merged.value,
            footprint: merged.footprint,
            lib_ref,
            description,
            dnp: units.iter().any(|unit| unit.dnp),
            in_bom: units.iter().any(|unit| unit.in_bom)
                && !part.iter().any(|&member| left_out[member]),
            on_board: units.iter().any(|unit| unit.on_board),
            variant_fitted,
            base_fitted,
            custom,
            unit_conflicts: merged.conflicts,
            library_row: sym.library_id.zip(sym.row_id).map(|(library, row)| {
                signex_bom::library_row_key(&library.to_string(), &row.to_string())
            }),
        });
    }
    components
}

fn component_is_exported(component: &BomComponent, opts: &BomOptions) -> bool {
    engine_options_from_opts(opts).admits(component)
}

fn build_validation_context(ctx: &BomContext, opts: &BomOptions) -> BomContext {
    BomContext {
        components: ctx
            .components
            .iter()
            .filter(|component| component_is_exported(component, opts))
            .cloned()
            .collect(),
        metadata: ctx.metadata.clone(),
    }
}

// ============================================================================
// Exporter impl
// ============================================================================

impl Exporter for BomExporter {
    type Options = BomOptions;
    type Output = BomOutput;
    type Error = BomError;

    fn export(
        &self,
        ctx: &ExportContext,
        opts: &Self::Options,
    ) -> Result<Self::Output, Self::Error> {
        let (table, validation_report) = rollup_with_validation(ctx, opts);

        let bytes = match opts.format {
            BomFormat::Csv => csv_emit(&table, &opts.columns)?,
            BomFormat::Html => html_emit(&table, &opts.columns)?,
            BomFormat::Xlsx => xlsx_emit(&table, &opts.columns)?,
        };

        Ok(BomOutput {
            bytes,
            validation_report,
            computed_issues: computed_issues(&table, &opts.columns),
        })
    }
}

// ============================================================================
// Tests
// ============================================================================

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{ProjectMetadata, SheetSnapshot};
    use signex_types::property::SchematicProperty;
    use signex_types::schematic::{SchematicSheet, Symbol};
    use std::collections::BTreeMap;
    use uuid::Uuid;

    /// One placement per count unit for each sheet, with distinct paths.
    fn placements_of(counts: &[usize]) -> Vec<signex_types::net::SheetPlacement> {
        let mut out = Vec::new();
        for (sheet_index, &count) in counts.iter().enumerate() {
            for n in 0..count {
                out.push(signex_types::net::SheetPlacement {
                    sheet_index,
                    instance_path: signex_types::schematic::InstancePath::from_chain(vec![
                        uuid::Uuid::from_u128((sheet_index * 100 + n + 1) as u128),
                    ]),
                });
            }
        }
        out
    }

    /// The fit override `BomComponent::is_fitted` applies: the active
    /// variant's, else the base fields'.
    fn resolve_variant_fitted(symbol: &Symbol, active_variant: Option<&str>) -> Option<bool> {
        resolve_active_variant_fitted(symbol, active_variant)
            .or_else(|| resolve_base_variant_fitted(symbol))
    }

    fn test_symbol() -> Symbol {
        Symbol {
            uuid: Uuid::now_v7(),
            lib_id: "Device:R".to_string(),
            reference: "R1".to_string(),
            value: "10k".to_string(),
            footprint: "R_0603".to_string(),
            ..Default::default()
        }
    }

    fn base_dnp_variant_context(property_override: bool) -> ExportContext {
        let mut symbol = test_symbol();
        symbol.reference = "R5".to_string();
        symbol.dnp = true;
        symbol.footprint.clear();
        if property_override {
            symbol.custom_properties.push(SchematicProperty {
                key: "VariantFitted".to_string(),
                value: "0".to_string(),
                variant_overrides: BTreeMap::from([("ProA".to_string(), "1".to_string())]),
                ..Default::default()
            });
        } else {
            symbol
                .fields
                .insert("Fitted@ProA".to_string(), "yes".to_string());
        }
        ExportContext {
            sheets: vec![SheetSnapshot {
                path: "variant.snxsch".into(),
                schematic: SchematicSheet {
                    paper_size: "A4".to_string(),
                    symbols: vec![symbol],
                    ..Default::default()
                },
                sheet_name: "Main".to_string(),
                sheet_number: 1,
                sheet_count: 1,
                placement: Default::default(),
            }],
            metadata: ProjectMetadata::default(),
            netlist: None,
            netlist_sheets: Vec::new(),
            current_sheet: None,
            netlist_placements: Vec::new(),
        }
    }

    pub(super) fn unit_of(reference: &str, lib_id: &str, unit: u32) -> Symbol {
        Symbol {
            lib_id: lib_id.to_string(),
            reference: reference.to_string(),
            unit,
            ..test_symbol()
        }
    }

    pub(super) fn context_with(symbols: Vec<Symbol>) -> ExportContext {
        let mut ctx = base_dnp_variant_context(false);
        ctx.sheets[0].schematic.symbols = symbols;
        ctx
    }

    #[test]
    fn units_of_one_part_are_one_row_with_quantity_one() {
        let ctx = context_with(vec![
            unit_of("U1", "Amplifier:LM358", 1),
            unit_of("U1", "Amplifier:LM358", 2),
        ]);
        let table = rollup(&ctx, &BomOptions::default());
        assert_eq!(table.rows.len(), 1);
        assert_eq!(table.rows[0].qty, 1);
        assert_eq!(table.rows[0].references, vec!["U1"]);
    }

    #[test]
    fn a_part_whose_board_footprint_type_leaves_the_bom_is_left_out() {
        use signex_types::pcb::SymbolLink;
        use signex_types::schematic::InstancePath;
        let r1 = uuid::Uuid::from_u128(0x2365_0001);
        let r2 = uuid::Uuid::from_u128(0x2365_0002);
        let ctx = context_with(vec![
            Symbol {
                uuid: r1,
                ..unit_of("R1", "Device:R", 1)
            },
            Symbol {
                uuid: r2,
                ..unit_of("R2", "Mech:Standoff", 1)
            },
        ]);
        let opts = BomOptions {
            board_left_out: vec![SymbolLink::new(InstancePath::root(), [r2])],
            ..BomOptions::default()
        };
        let table = rollup(&ctx, &opts);
        let listed: Vec<&str> = table
            .rows
            .iter()
            .flat_map(|row| row.references.iter().map(String::as_str))
            .collect();
        assert_eq!(listed, ["R1"]);
        let all = BomOptions {
            include_not_fitted: true,
            ..opts
        };
        assert_eq!(rollup(&ctx, &all).rows.len(), 2);
    }

    #[test]
    fn units_of_one_part_do_not_raise_duplicate_designator() {
        let ctx = context_with(vec![
            unit_of("U1", "Amplifier:LM358", 1),
            unit_of("U1", "Amplifier:LM358", 2),
        ]);
        let (_, report) = rollup_with_validation(&ctx, &BomOptions::default());
        assert!(
            !report
                .issues
                .iter()
                .any(|i| i.rule == BomRule::DuplicateDesignator)
        );
    }

    fn second_sheet_with(symbols: Vec<Symbol>) -> SheetSnapshot {
        SheetSnapshot {
            path: "power.snxsch".into(),
            schematic: SchematicSheet {
                paper_size: "A4".to_string(),
                symbols,
                ..Default::default()
            },
            sheet_name: "Power".to_string(),
            sheet_number: 2,
            sheet_count: 2,
            placement: Default::default(),
        }
    }

    fn assert_one_lm358(ctx: &ExportContext) {
        let (table, report) = rollup_with_validation(ctx, &BomOptions::default());
        assert_eq!(table.rows.len(), 1);
        assert_eq!(table.rows[0].qty, 1);
        assert!(
            !report
                .issues
                .iter()
                .any(|i| i.rule == BomRule::DuplicateDesignator)
        );
    }

    #[test]
    fn units_of_one_part_split_across_two_pages_are_one_part() {
        let mut ctx = context_with(vec![unit_of("U1", "Amplifier:LM358", 1)]);
        ctx.sheets
            .push(second_sheet_with(vec![unit_of("U1", "Amplifier:LM358", 2)]));
        assert_one_lm358(&ctx);
    }

    #[test]
    fn units_split_across_hierarchy_sheets_are_one_part() {
        let mut ctx = context_with(vec![unit_of("U1", "Amplifier:LM358", 1)]);
        ctx.netlist_sheets = vec![
            ctx.sheets[0].schematic.clone(),
            SchematicSheet {
                symbols: vec![unit_of("U1", "Amplifier:LM358", 2)],
                ..Default::default()
            },
        ];
        ctx.netlist_placements = placements_of(&[1, 1]);
        assert_one_lm358(&ctx);
    }

    #[test]
    fn a_sheet_with_no_placement_counts_zero_and_placements_resolve_designators() {
        use signex_types::schematic::InstancePath;
        let mut ctx = context_with(vec![]);
        let at = |n: u128| InstancePath::from_chain(vec![uuid::Uuid::from_u128(n)]);
        let entry = |n: u128, reference: &str| signex_types::schematic::SymbolInstance {
            project: String::new(),
            path: at(n).to_string(),
            reference: reference.to_string(),
            unit: 1,
        };
        let mut part = part_with_fields("R1", &[]);
        part.instances = vec![entry(1, "R1"), entry(2, "R101")];
        let child = SchematicSheet {
            symbols: vec![part],
            ..Default::default()
        };
        let orphan = SchematicSheet {
            symbols: vec![part_with_fields("C9", &[])],
            ..Default::default()
        };
        ctx.netlist_sheets = vec![child, orphan];
        ctx.netlist_placements = vec![
            signex_types::net::SheetPlacement {
                sheet_index: 0,
                instance_path: at(1),
            },
            signex_types::net::SheetPlacement {
                sheet_index: 0,
                instance_path: at(2),
            },
        ];
        let table = rollup(&ctx, &BomOptions::default());
        let mut refs: Vec<_> = table
            .rows
            .iter()
            .flat_map(|r| r.references.clone())
            .collect();
        refs.sort();
        assert_eq!(refs, ["R1", "R101"], "C9 is on an unreached sheet");
    }

    fn with_field(mut sym: Symbol, key: &str, value: &str) -> Symbol {
        sym.fields.insert(key.to_string(), value.to_string());
        sym
    }

    fn issues_for(ctx: &ExportContext) -> Vec<signex_bom::BomValidationIssue> {
        rollup_with_validation(ctx, &BomOptions::default()).1.issues
    }

    #[test]
    fn a_field_set_on_any_unit_applies_to_the_part() {
        let ctx = context_with(vec![
            unit_of("U1", "Amplifier:LM358", 1),
            with_field(unit_of("U1", "Amplifier:LM358", 2), "MPN", "LM358DR"),
        ]);
        let opts = BomOptions {
            columns: vec![BomColumn::Designator, BomColumn::Custom("MPN".to_string())],
            ..BomOptions::default()
        };
        let output = BomExporter.export(&ctx, &opts).unwrap();
        let csv = String::from_utf8(output.bytes).unwrap();
        assert!(csv.contains("U1,LM358DR"), "{csv}");
        assert!(
            !output
                .validation_report
                .issues
                .iter()
                .any(|i| i.rule == BomRule::MissingMpn),
            "MPN lives on unit 2 only"
        );
    }

    #[test]
    fn dnp_on_any_unit_makes_the_part_dnp() {
        let mut unit2 = unit_of("U1", "Amplifier:LM358", 2);
        unit2.dnp = true;
        let ctx = context_with(vec![unit_of("U1", "Amplifier:LM358", 1), unit2]);
        assert!(rollup(&ctx, &BomOptions::default()).rows.is_empty());
    }

    #[test]
    fn conflicting_unit_fields_are_reported_by_part_and_field() {
        let ctx = context_with(vec![
            with_field(unit_of("U1", "Amplifier:LM358", 1), "MPN", "LM358DR"),
            with_field(unit_of("U1", "Amplifier:LM358", 2), "MPN", "LM358P"),
        ]);
        let issues = issues_for(&ctx);
        assert!(
            issues.iter().any(|i| i.message.contains("U1")
                && i.message.contains("MPN")
                && i.message.contains("differ")),
            "{issues:?}"
        );
    }

    #[test]
    fn one_included_unit_keeps_the_part_in_the_bom_and_warns() {
        let mut excluded = unit_of("U1", "Amplifier:LM358", 2);
        excluded.in_bom = false;
        let ctx = context_with(vec![unit_of("U1", "Amplifier:LM358", 1), excluded]);
        assert_eq!(rollup(&ctx, &BomOptions::default()).rows.len(), 1);
        let issues = issues_for(&ctx);
        assert!(
            issues.iter().any(|i| i.message.contains("U1")
                && i.message.contains("In BOM")
                && i.message.contains("differ")),
            "{issues:?}"
        );
    }

    #[test]
    fn include_dnp_alone_exports_dnp_parts_but_not_excluded_ones() {
        let mut dnp = unit_of("R2", "Device:R", 1);
        dnp.dnp = true;
        let mut excluded = unit_of("R3", "Device:R", 1);
        excluded.in_bom = false;
        let ctx = context_with(vec![unit_of("R1", "Device:R", 1), dnp, excluded]);
        let qty = |opts: &BomOptions| rollup(&ctx, opts).rows.iter().map(|r| r.qty).sum::<u32>();
        assert_eq!(qty(&BomOptions::default()), 1);
        let dnp_only = BomOptions {
            include_dnp: true,
            ..BomOptions::default()
        };
        assert_eq!(qty(&dnp_only), 2);
    }

    #[test]
    fn a_part_outside_the_bom_listed_by_include_not_fitted_is_not_fitted() {
        let mut test_point = unit_of("TP1", "Device:TestPoint", 1);
        test_point.in_bom = false;
        let ctx = context_with(vec![unit_of("R1", "Device:R", 1), test_point]);
        let opts = BomOptions {
            include_not_fitted: true,
            ..BomOptions::default()
        };
        let rows = rollup(&ctx, &opts).rows;
        let row = rows
            .iter()
            .find(|r| r.references.iter().any(|x| x == "TP1"))
            .expect("listed");
        assert_eq!((row.qty, row.fitted_qty, row.not_fitted_qty), (1, 0, 1));
        let r1 = rows
            .iter()
            .find(|r| r.references.iter().any(|x| x == "R1"))
            .unwrap();
        assert_eq!((r1.fitted_qty, r1.not_fitted_qty), (1, 0));
        // Without the toggle it stays out of the BOM.
        assert!(
            !rollup(&ctx, &BomOptions::default())
                .rows
                .iter()
                .any(|r| r.references.iter().any(|x| x == "TP1"))
        );
    }

    #[test]
    fn matching_unit_fields_raise_no_conflict() {
        let ctx = context_with(vec![
            with_field(unit_of("U1", "Amplifier:LM358", 1), "MPN", "LM358DR"),
            with_field(unit_of("U1", "Amplifier:LM358", 2), "MPN", "LM358DR"),
        ]);
        assert!(
            !issues_for(&ctx)
                .iter()
                .any(|i| i.message.contains("differ"))
        );
    }

    #[test]
    fn two_parts_of_the_same_kind_stay_two_parts() {
        let ctx = context_with(vec![
            unit_of("U1", "Amplifier:LM358", 1),
            unit_of("U1", "Amplifier:LM358", 2),
            unit_of("U2", "Amplifier:LM358", 1),
            unit_of("U2", "Amplifier:LM358", 2),
        ]);
        let table = rollup(&ctx, &BomOptions::default());
        let qty: u32 = table.rows.iter().map(|r| r.qty).sum();
        assert_eq!(qty, 2);
    }

    #[test]
    fn variant_fitted_base_dnp_is_included_in_rollup_and_csv() -> Result<(), BomError> {
        for property_override in [false, true] {
            let ctx = base_dnp_variant_context(property_override);
            let opts = BomOptions {
                active_variant: Some("ProA".to_string()),
                columns: vec![BomColumn::Designator, BomColumn::Qty],
                ..BomOptions::default()
            };
            let table = rollup(&ctx, &opts);
            assert_eq!(table.rows.len(), 1);
            assert_eq!(table.rows[0].references, vec!["R5"]);
            assert_eq!(table.rows[0].qty, 1);
            assert_eq!(table.rows[0].fitted_qty, 1);
            assert_eq!(table.rows[0].not_fitted_qty, 0);
            let output = BomExporter.export(&ctx, &opts)?;
            assert_eq!(output.bytes, b"\xef\xbb\xbfDesignator,Qty\r\nR5,1\r\n");

            for active_variant in [None, Some("Other".to_string())] {
                let opts = BomOptions {
                    active_variant,
                    ..opts.clone()
                };
                assert!(rollup(&ctx, &opts).rows.is_empty());
                let output = BomExporter.export(&ctx, &opts)?;
                assert_eq!(output.bytes, b"\xef\xbb\xbfDesignator,Qty\r\n");
                assert!(output.validation_report.issues.is_empty());
            }
        }
        Ok(())
    }

    #[test]
    fn variant_fitted_base_dnp_receives_export_validation() -> Result<(), BomError> {
        for property_override in [false, true] {
            let ctx = base_dnp_variant_context(property_override);
            let opts = BomOptions {
                active_variant: Some("ProA".to_string()),
                ..BomOptions::default()
            };
            let output = BomExporter.export(&ctx, &opts)?;
            let issues = output.validation_report.issues;
            assert_eq!(issues.len(), 2);
            for rule in [BomRule::MissingFootprint, BomRule::MissingMpn] {
                assert!(
                    issues
                        .iter()
                        .any(|issue| { issue.rule == rule && issue.references == vec!["R5"] })
                );
            }
        }
        Ok(())
    }

    /// Fit state read from the symbol's own base fields must not override its
    /// DNP flag; only the active variant's override may (#674 review).
    #[test]
    fn base_fit_fields_do_not_bypass_dnp() -> Result<(), BomError> {
        let base_fit_fields = [
            ("Fitted", "yes", false),
            ("VariantFitted", "1", false),
            ("DNP", "No", false),
            ("VariantFitted", "1", true),
        ];
        for (key, value, as_property) in base_fit_fields {
            let mut ctx = base_dnp_variant_context(false);
            let symbol = &mut ctx.sheets[0].schematic.symbols[0];
            symbol.fields.remove("Fitted@ProA");
            if as_property {
                symbol.custom_properties.push(SchematicProperty {
                    key: key.to_string(),
                    value: value.to_string(),
                    ..Default::default()
                });
            } else {
                symbol.fields.insert(key.to_string(), value.to_string());
            }

            for active_variant in [None, Some("ProA".to_string())] {
                let opts = BomOptions {
                    active_variant,
                    ..BomOptions::default()
                };
                let case = format!("{key}={value} (property: {as_property}), {opts:?}");
                assert!(rollup(&ctx, &opts).rows.is_empty(), "{case}");
                let output = BomExporter.export(&ctx, &opts)?;
                assert!(output.validation_report.issues.is_empty(), "{case}");

                // Including DNP parts still counts the base fit state, as before.
                let opts = BomOptions {
                    include_dnp: true,
                    ..opts
                };
                let table = rollup(&ctx, &opts);
                assert_eq!(table.rows.len(), 1, "{case}");
                assert_eq!(table.rows[0].fitted_qty, 1, "{case}");
            }
        }
        Ok(())
    }

    #[test]
    fn variant_fitted_prefers_property_override() {
        let mut symbol = test_symbol();
        symbol
            .fields
            .insert("Fitted".to_string(), "yes".to_string());

        let mut fitted_property = SchematicProperty {
            key: "Fitted".to_string(),
            value: "yes".to_string(),
            ..Default::default()
        };
        fitted_property
            .variant_overrides
            .insert("LITE".to_string(), "no".to_string());
        symbol.custom_properties.push(fitted_property);

        assert_eq!(resolve_variant_fitted(&symbol, Some("LITE")), Some(false));
        assert_eq!(resolve_variant_fitted(&symbol, Some("PRO")), Some(true));
        assert_eq!(resolve_variant_fitted(&symbol, None), Some(true));
    }

    #[test]
    fn variant_fitted_falls_back_to_base_when_variant_value_unparseable() {
        let mut symbol = test_symbol();
        symbol
            .fields
            .insert("Fitted@LITE".to_string(), "maybe".to_string());
        symbol
            .fields
            .insert("Fitted".to_string(), "yes".to_string());

        assert_eq!(resolve_variant_fitted(&symbol, Some("LITE")), Some(true));

        // A parseable sibling variant field must still be reached after the
        // unparseable one is skipped.
        symbol
            .fields
            .insert("DNP@LITE".to_string(), "no".to_string());
        assert_eq!(resolve_variant_fitted(&symbol, Some("LITE")), Some(true));
    }

    /// `symbol.fields` is a `HashMap`, so a symbol carrying contradictory
    /// variant entries used to resolve by whichever key the allocator handed
    /// over first — the same file could export a different fit state run to
    /// run. Fitted wins over DNP, deterministically. Rebuilt per iteration
    /// because `RandomState` re-seeds per map, not per process.
    #[test]
    fn contradictory_variant_fields_resolve_deterministically() {
        for _ in 0..64 {
            let mut symbol = test_symbol();
            symbol
                .fields
                .insert("Fitted@LITE".to_string(), "no".to_string());
            symbol
                .fields
                .insert("DNP@LITE".to_string(), "no".to_string());
            // Fitted@LITE=no → not fitted; DNP@LITE=no → fitted. Fitted wins.
            assert_eq!(resolve_variant_fitted(&symbol, Some("LITE")), Some(false));
        }
    }

    /// A symbol carrying both `Fitted` and `fitted` used to resolve by
    /// whichever key the `HashMap` handed back first. The exact-case match
    /// must win, deterministically. Rebuilt per iteration because
    /// `RandomState` re-seeds per map, not per process.
    #[test]
    fn field_value_ci_prefers_exact_case_on_collision() {
        for _ in 0..64 {
            let mut fields = std::collections::HashMap::new();
            fields.insert("Fitted".to_string(), "yes".to_string());
            fields.insert("fitted".to_string(), "no".to_string());
            assert_eq!(field_value_ci(&fields, "Fitted"), Some("yes"));
        }
    }

    /// With no exact-case match, the fallback must still be a pure function
    /// of the map's contents (lexicographically smallest key), not of hash
    /// order.
    #[test]
    fn field_value_ci_falls_back_to_smallest_key_without_exact_match() {
        for _ in 0..64 {
            let mut fields = std::collections::HashMap::new();
            fields.insert("FITTED".to_string(), "no".to_string());
            fields.insert("fitted".to_string(), "yes".to_string());
            assert_eq!(field_value_ci(&fields, "Fitted"), Some("no"));
        }
    }

    /// `resolve_base_variant_fitted`'s `custom_properties` loop used to return
    /// on the first parseable match with no ranking, so a symbol listing DNP
    /// before Fitted resolved as DNP — disagreeing with the variant path,
    /// which always ranks Fitted ahead of DNP. Both orderings must now agree.
    #[test]
    fn base_custom_properties_prefers_fitted_over_dnp_regardless_of_order() {
        let mut dnp_first = test_symbol();
        dnp_first.custom_properties.push(SchematicProperty {
            key: "DNP".to_string(),
            value: "no".to_string(), // DNP=no -> fitted
            ..Default::default()
        });
        dnp_first.custom_properties.push(SchematicProperty {
            key: "Fitted".to_string(),
            value: "no".to_string(), // Fitted=no -> not fitted
            ..Default::default()
        });
        assert_eq!(resolve_variant_fitted(&dnp_first, None), Some(false));

        let mut fitted_first = test_symbol();
        fitted_first.custom_properties.push(SchematicProperty {
            key: "Fitted".to_string(),
            value: "no".to_string(),
            ..Default::default()
        });
        fitted_first.custom_properties.push(SchematicProperty {
            key: "DNP".to_string(),
            value: "no".to_string(),
            ..Default::default()
        });
        assert_eq!(resolve_variant_fitted(&fitted_first, None), Some(false));
    }

    #[test]
    fn csv_emits_rfc4180() -> Result<(), BomError> {
        let table = BomTable {
            rows: vec![BomRow {
                references: vec!["R1".to_string()],
                name: "10k".to_string(),
                qty: 1,
                fitted_qty: 1,
                not_fitted_qty: 0,
                value: "10k".to_string(),
                footprint: "R_0603".to_string(),
                lib_ref: "Device:R".to_string(),
                description: "Resistor".to_string(),
                custom: BTreeMap::new(),
                ..Default::default()
            }],
            metadata: BomMetadata {
                title: "Test".to_string(),
                revision: "1".to_string(),
                date: "2026-04-22".to_string(),
            },
        };

        let opts = BomOptions::default();
        let bytes = csv_emit(&table, &opts.columns)?;

        // Check for UTF-8 BOM
        assert!(bytes.starts_with(b"\xef\xbb\xbf"), "Missing UTF-8 BOM");

        // Check for \r\n line endings
        let text = String::from_utf8_lossy(&bytes);
        assert!(text.contains("\r\n"), "Missing CRLF line endings");

        Ok(())
    }

    #[test]
    fn html_self_contained() -> Result<(), BomError> {
        let table = BomTable {
            rows: vec![BomRow {
                references: vec!["R1".to_string()],
                name: "10k".to_string(),
                qty: 1,
                fitted_qty: 1,
                not_fitted_qty: 0,
                value: "10k".to_string(),
                footprint: "R_0603".to_string(),
                lib_ref: "Device:R".to_string(),
                description: "Resistor".to_string(),
                custom: BTreeMap::new(),
                ..Default::default()
            }],
            metadata: BomMetadata {
                title: "Test".to_string(),
                revision: "1".to_string(),
                date: "2026-04-22".to_string(),
            },
        };

        let opts = BomOptions::default();
        let bytes = html_emit(&table, &opts.columns)?;
        let text = String::from_utf8_lossy(&bytes);

        assert!(text.contains("<html"), "Missing <html tag");
        assert!(text.contains("<style"), "Missing <style tag");
        assert!(text.contains("</html>"), "Missing closing </html> tag");
        assert!(text.contains("<table"), "Missing <table tag");

        Ok(())
    }

    #[test]
    fn xlsx_produces_nonempty_bytes() -> Result<(), BomError> {
        let table = BomTable {
            rows: vec![BomRow {
                references: vec!["R1".to_string()],
                name: "10k".to_string(),
                qty: 1,
                fitted_qty: 1,
                not_fitted_qty: 0,
                value: "10k".to_string(),
                footprint: "R_0603".to_string(),
                lib_ref: "Device:R".to_string(),
                description: "Resistor".to_string(),
                custom: BTreeMap::new(),
                ..Default::default()
            }],
            metadata: BomMetadata {
                title: "Test".to_string(),
                revision: "1".to_string(),
                date: "2026-04-22".to_string(),
            },
        };

        let opts = BomOptions::default();
        let bytes = xlsx_emit(&table, &opts.columns)?;

        // XLSX is a ZIP file, so it should start with PK
        assert!(
            bytes.starts_with(b"PK"),
            "XLSX should start with PK (ZIP magic)"
        );
        assert!(!bytes.is_empty(), "XLSX output should not be empty");

        Ok(())
    }

    #[test]
    fn bom_format_resolves_from_output_path() {
        assert_eq!(
            BomFormat::from_output_path(Path::new("bom.csv")),
            BomFormat::Csv
        );
        assert_eq!(
            BomFormat::from_output_path(Path::new("bom.xlsx")),
            BomFormat::Xlsx
        );
        assert_eq!(
            BomFormat::from_output_path(Path::new("bom.html")),
            BomFormat::Html
        );
        assert_eq!(
            BomFormat::from_output_path(Path::new("bom.htm")),
            BomFormat::Html
        );
        assert_eq!(
            BomFormat::from_output_path(Path::new("bom.unknown")),
            BomFormat::Csv
        );
        assert_eq!(
            BomFormat::from_output_path(Path::new("bom")),
            BomFormat::Csv
        );
    }

    // ---- validation surface (#355) ----

    fn export_ctx(symbols: Vec<Symbol>) -> ExportContext {
        use crate::{ProjectMetadata, SheetSnapshot};
        use signex_types::schematic::SchematicSheet;
        let schematic = SchematicSheet {
            uuid: Uuid::now_v7(),
            paper_size: "A4".to_string(),
            symbols,
            ..Default::default()
        };
        ExportContext {
            sheets: vec![SheetSnapshot {
                path: "a.snxsch".into(),
                schematic,
                sheet_name: "a".to_string(),
                sheet_number: 1,
                sheet_count: 1,
                placement: Default::default(),
            }],
            metadata: ProjectMetadata::default(),
            netlist: None,
            netlist_sheets: Vec::new(),
            current_sheet: None,
            netlist_placements: Vec::new(),
        }
    }

    /// R1 without a footprint + a second R1 (duplicate designator). MPN
    /// rule off so exactly the two rules under test can fire.
    fn faulty_fixture() -> (ExportContext, BomOptions) {
        let mut no_fp = test_symbol();
        no_fp.footprint = String::new();
        let dup = test_symbol();
        let mut opts = BomOptions::default();
        opts.rule_options.missing_mpn = false;
        (export_ctx(vec![no_fp, dup]), opts)
    }

    #[test]
    fn missing_footprint_plus_duplicate_designator_is_exactly_two_issues() {
        let (ctx, opts) = faulty_fixture();
        let (_table, report) = rollup_with_validation(&ctx, &opts);
        assert_eq!(report.issues.len(), 2, "{:?}", report.issues);
        assert!(
            report
                .issues
                .iter()
                .any(|i| i.rule == BomRule::MissingFootprint)
        );
        assert!(
            report
                .issues
                .iter()
                .any(|i| i.rule == BomRule::DuplicateDesignator)
        );
    }

    #[test]
    fn disabling_duplicate_designator_drops_it_to_one_issue() {
        let (ctx, mut opts) = faulty_fixture();
        let (table, _) = rollup_with_validation(&ctx, &opts);
        opts.rule_options
            .set_enabled(BomRule::DuplicateDesignator, false);
        let report = validate(&ctx, &opts, &table);
        assert_eq!(report.issues.len(), 1, "{:?}", report.issues);
        assert_eq!(report.issues[0].rule, BomRule::MissingFootprint);
    }

    #[test]
    fn exporter_report_matches_the_preview_report() {
        let (ctx, opts) = faulty_fixture();
        let out = BomExporter.export(&ctx, &opts).expect("export");
        let (_t, preview) = rollup_with_validation(&ctx, &opts);
        assert_eq!(out.validation_report.issues, preview.issues);
    }

    #[test]
    fn issues_respect_include_dnp() {
        let mut dnp = test_symbol();
        dnp.reference = "R9".to_string();
        dnp.footprint = String::new();
        dnp.dnp = true;
        let ctx = export_ctx(vec![dnp]);
        let mut opts = BomOptions::default();
        opts.rule_options.missing_mpn = false;
        let (_t, report) = rollup_with_validation(&ctx, &opts);
        assert!(report.issues.is_empty(), "{:?}", report.issues);
        opts.include_dnp = true;
        opts.include_not_fitted = true;
        let (_t, report) = rollup_with_validation(&ctx, &opts);
        assert_eq!(report.issues.len(), 1, "{:?}", report.issues);
    }

    // ---- grouping identity (#673) ----

    fn part_with_fields(reference: &str, fields: &[(&str, &str)]) -> Symbol {
        let mut symbol = test_symbol();
        symbol.reference = reference.to_string();
        for (key, value) in fields {
            symbol
                .fields
                .insert((*key).to_string(), (*value).to_string());
        }
        symbol
    }

    #[test]
    fn identical_parts_with_mpn_and_manufacturer_merge() {
        let part = [("MPN", "RC0603FR-0710KL"), ("Manufacturer", "Yageo")];
        let ctx = export_ctx(vec![
            part_with_fields("R1", &part),
            part_with_fields("R2", &part),
        ]);
        let table = rollup(&ctx, &BomOptions::default());
        assert_eq!(table.rows.len(), 1);
        assert_eq!(table.rows[0].references, vec!["R1", "R2"]);
    }

    #[test]
    fn variant_fit_fields_do_not_split_identical_parts() {
        let variant_keys = [
            "DNP",
            "fitted",
            "Fitted@Lite",
            "dnp@Lite",
            "Lite.DNP",
            "lite.fitted",
            "Variant:Lite:Fitted",
            "VARIANT:Lite:dnp",
        ];
        for key in variant_keys {
            let ctx = export_ctx(vec![
                part_with_fields("R1", &[("MPN", "RC0603FR-0710KL")]),
                part_with_fields("R2", &[("MPN", "RC0603FR-0710KL"), (key, "no")]),
            ]);
            let opts = BomOptions {
                include_not_fitted: true,
                include_dnp: true,
                ..BomOptions::default()
            };
            let table = rollup(&ctx, &opts);
            assert_eq!(table.rows.len(), 1, "{key} split identical parts");
            assert_eq!(table.rows[0].references, vec!["R1", "R2"], "{key}");
            assert!(
                table.rows[0].custom.keys().all(|k| k == "MPN"),
                "{key} leaked into custom: {:?}",
                table.rows[0].custom
            );
        }
    }

    #[test]
    fn part_level_fields_still_split_parts() {
        let ctx = export_ctx(vec![
            part_with_fields("R1", &[("Tolerance", "1%")]),
            part_with_fields("R2", &[("Tolerance", "5%")]),
        ]);
        assert_eq!(rollup(&ctx, &BomOptions::default()).rows.len(), 2);
    }

    #[test]
    fn hierarchy_sheets_are_counted_once_per_placement_and_skip_power() {
        let mut ctx = export_ctx(vec![part_with_fields("R1", &[])]);
        let mut child = ctx.sheets[0].schematic.clone();
        child.symbols = vec![part_with_fields("C1", &[])];
        let mut power = part_with_fields("#PWR01", &[]);
        power.is_power = true;
        child.symbols.push(power);
        ctx.netlist_sheets = vec![ctx.sheets[0].schematic.clone(), child];
        ctx.netlist_placements = placements_of(&[1, 3]);

        let table = rollup(&ctx, &BomOptions::default());
        let mut refs: Vec<_> = table
            .rows
            .iter()
            .flat_map(|r| r.references.clone())
            .collect();
        refs.sort();
        assert_eq!(refs, ["C1", "C1", "C1", "R1"]);

        // No hierarchy derived: the exported pages count once, as before.
        ctx.netlist_sheets.clear();
        ctx.netlist_placements.clear();
        let table = rollup(&ctx, &BomOptions::default());
        let refs: Vec<_> = table
            .rows
            .iter()
            .flat_map(|r| r.references.clone())
            .collect();
        assert_eq!(refs, ["R1"]);
    }
}
