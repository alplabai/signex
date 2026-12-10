//! Computed BOM columns (#1988): a column whose cells are an `=` expression
//! over a line's fields and the project variables (`= Quantity * UnitPrice`,
//! `= VCC^2 / Value`), evaluated with the one expression engine
//! (`signex-expr`, through `signex_types::variables`).
//!
//! A name in the expression is looked up, first match wins:
//! 1. the line's own columns: `Quantity` (and `Qty`), `FittedQty`, and, on a
//!    priced line, `UnitPrice`, `BuyQty`, `ExtendedPrice` and `Stock`;
//! 2. the part's fields: its user fields, `Value`, `Footprint`, `Name`,
//!    `Description`, `LibRef` and `Designator`;
//! 3. the variables of the sheet the part is placed on;
//! 4. the project variables.
//!
//! A name is written in braces (`{Unit Cost}`, any text but `{` and `}`) or
//! bare (`Qty`, an identifier); both read the same lookup
//! (`signex_types::bom_expression`, #3463).
//!
//! A name matches exactly, then ignoring ASCII case. A grouped line is
//! evaluated once per part: it shows the result when every part gives the
//! same one, else [`ComputedCell::Differs`]. A part whose evaluation fails
//! makes the cell [`ComputedCell::Error`], which shows empty and is reported
//! once ([`computed_issues`]). See `docs/BOM_COLUMNS.md`.

use std::collections::BTreeMap;
use std::fmt;

use serde::{Deserialize, Serialize};
use signex_types::bom_expression::{Unbraced, unbrace};
use signex_types::variables::{Binding, CompiledText, ExprError, Layered, Resolver, TextTable};

use crate::{BomComponent, BomRow, BomTable};

/// A computed column: its name (the header) and its `=` expression, checked
/// to parse when made.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct ComputedColumn {
    name: String,
    expression: String,
}

/// Why a computed column could not be made.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ComputedColumnError(pub String);

impl fmt::Display for ComputedColumnError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for ComputedColumnError {}

impl ComputedColumn {
    /// A computed column named `name` that evaluates `expression`. Refused
    /// for an empty name, or an expression that does not start with `=` or
    /// does not parse (`signex_types::bom_template::check_computed`).
    pub fn new(
        name: impl Into<String>,
        expression: impl Into<String>,
    ) -> Result<Self, ComputedColumnError> {
        let (name, expression) = (name.into(), expression.into());
        signex_types::bom_template::check_computed(&name, &expression)
            .map_err(ComputedColumnError)?;
        Ok(Self { name, expression })
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    pub fn expression(&self) -> &str {
        &self.expression
    }
}

/// One cell of a computed column.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum ComputedCell {
    /// The result, with its derived unit (`2.5mW`).
    Value { text: String },
    /// The parts of a grouped line give different results.
    Differs,
    /// The expression failed: the cell shows empty. `member` names the part
    /// it failed for on a grouped line of several parts.
    Error {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        member: Option<String>,
        error: String,
    },
}

/// The variables a part's expressions read besides its fields: those of the
/// sheet it is placed on, then the project's.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MemberVariables {
    pub sheet: BTreeMap<String, String>,
    pub project: BTreeMap<String, String>,
}

/// Evaluate `columns` on every row of `table` into `BomRow::computed`.
/// `members[i]` lists the parts of row `i` as indices into `components`
/// (`crate::build_table_with_members`), and `variables[j]` holds the
/// variables of `components[j]` (none when it is missing). Run after the
/// prices are applied, so `UnitPrice` reads the cached price.
pub fn apply_computed_columns(
    table: &mut BomTable,
    members: &[Vec<usize>],
    components: &[BomComponent],
    variables: &[MemberVariables],
    columns: &[ComputedColumn],
) {
    let none = MemberVariables::default();
    // Parsed once per column, the line's names once per row and each part's
    // fields once per part: only the evaluation runs per cell.
    let compiled: Vec<(&ComputedColumn, Result<CompiledColumn, String>)> = columns
        .iter()
        .map(|column| (column, CompiledColumn::of(column.expression())))
        .collect();
    for (row, parts) in table.rows.iter_mut().zip(members) {
        let line = line_names(row);
        let line = TextTable(&line);
        let parts_fields: Vec<(&str, BTreeMap<String, String>, &MemberVariables)> = parts
            .iter()
            .filter_map(|&index| {
                let component = components.get(index)?;
                let vars = variables.get(index).unwrap_or(&none);
                Some((component.reference.as_str(), part_fields(component), vars))
            })
            .collect();
        for (column, expression) in &compiled {
            let results = parts_fields.iter().map(|(reference, fields, vars)| {
                (*reference, evaluate(&line, fields, vars, expression))
            });
            if let Some(cell) = group_cell(results, parts.len() > 1) {
                row.computed.insert(column.name.clone(), cell);
            }
        }
    }
}

/// A column's expression with its braced fields unbraced and its source
/// parsed, done once for every cell of the column.
struct CompiledColumn {
    unbraced: Unbraced,
    text: CompiledText,
}

impl CompiledColumn {
    fn of(expression: &str) -> Result<Self, String> {
        let unbraced = unbrace(expression)?;
        let text = CompiledText::of(&unbraced.source)
            .map_err(|error| unbraced.explain(&error.to_string()))?;
        Ok(Self { unbraced, text })
    }
}

/// What a line shows from its parts' results: the first failure, else the
/// one result they share, else [`ComputedCell::Differs`]. `None` for a line
/// with no part.
fn group_cell<'a>(
    results: impl Iterator<Item = (&'a str, Result<String, String>)>,
    several: bool,
) -> Option<ComputedCell> {
    let mut shared: Option<String> = None;
    let mut differs = false;
    for (reference, result) in results {
        match result {
            Err(error) => {
                return Some(ComputedCell::Error {
                    member: several.then(|| reference.to_string()),
                    error,
                });
            }
            Ok(text) => match &shared {
                None => shared = Some(text),
                Some(first) => differs |= *first != text,
            },
        }
    }
    let text = shared?;
    Some(if differs {
        ComputedCell::Differs
    } else {
        ComputedCell::Value { text }
    })
}

/// `expression` evaluated for one part of a line, shown with its unit:
/// `line` reads the line's own columns, `fields` the part's.
fn evaluate(
    line: &dyn Resolver,
    fields: &BTreeMap<String, String>,
    variables: &MemberVariables,
    expression: &Result<CompiledColumn, String>,
) -> Result<String, String> {
    let expression = expression.as_ref().map_err(String::clone)?;
    let fields = TextTable(fields);
    let (sheet, project) = (TextTable(&variables.sheet), TextTable(&variables.project));
    let scope = Layered::new(vec![line, &fields, &sheet, &project]);
    let unbraced = &expression.unbraced;
    let scope = BracedFields {
        unbraced,
        scope: &scope,
    };
    let shown = expression.text.display(&scope);
    shown.map_err(|error| unbraced.explain(&error.to_string()))
}

/// `scope` read with each braced-field stand-in of `unbraced` as its field.
struct BracedFields<'a> {
    unbraced: &'a Unbraced,
    scope: &'a dyn Resolver,
}

impl Resolver for BracedFields<'_> {
    fn resolve(&self, name: &str) -> Result<Option<Binding<'_>>, ExprError> {
        self.scope.resolve(self.unbraced.field(name))
    }

    fn resolve_within(
        &self,
        name: &str,
        frames_left: usize,
    ) -> Result<Option<Binding<'_>>, ExprError> {
        self.scope
            .resolve_within(self.unbraced.field(name), frames_left)
    }
}

/// The line's own columns an expression can read.
fn line_names(row: &BomRow) -> BTreeMap<String, String> {
    let mut names = BTreeMap::from([
        ("Quantity".to_string(), row.qty.to_string()),
        ("Qty".to_string(), row.qty.to_string()),
        ("FittedQty".to_string(), row.fitted_qty.to_string()),
    ]);
    if let Some(price) = &row.price {
        names.insert("UnitPrice".into(), price.unit_price.to_string());
        names.insert("BuyQty".into(), price.buy_qty.to_string());
        names.insert("ExtendedPrice".into(), price.extended_price.to_string());
        if let Some(stock) = price.stock {
            names.insert("Stock".into(), stock.to_string());
        }
    }
    names
}

/// The part's fields an expression can read: its user fields, then the
/// standard ones, which win over a user field of the same name.
fn part_fields(component: &BomComponent) -> BTreeMap<String, String> {
    let mut fields = component.custom.clone();
    for (key, value) in [
        ("Value", &component.value),
        ("Footprint", &component.footprint),
        ("Name", &component.name),
        ("Description", &component.description),
        ("LibRef", &component.lib_ref),
        ("Designator", &component.reference),
    ] {
        fields.insert(key.to_string(), value.clone());
    }
    fields
}

/// The names an expression on `row` reads from the line and its part, with
/// the line's value, in lookup order: the line's own columns, then the part
/// fields (`Designator` is the line's first part). A user field named like
/// one before it, ignoring ASCII case, is left out so no name is listed
/// twice. The field list of the BOM dialog's computed-column form (#3164).
pub fn line_fields(row: &BomRow) -> Vec<(String, String)> {
    let line = line_names(row);
    let mut fields: Vec<(String, String)> = Vec::new();
    // The quantities first, as a reader looks for them; the rest by name.
    for key in ["Qty", "Quantity", "FittedQty"] {
        if let Some(value) = line.get(key) {
            fields.push((key.to_string(), value.clone()));
        }
    }
    for (key, value) in &line {
        if !fields.iter().any(|(known, _)| known == key) {
            fields.push((key.clone(), value.clone()));
        }
    }
    let designator = row.references.first().cloned().unwrap_or_default();
    for (key, value) in [
        ("Value", &row.value),
        ("Footprint", &row.footprint),
        ("Name", &row.name),
        ("Description", &row.description),
        ("LibRef", &row.lib_ref),
        ("Designator", &designator),
    ] {
        fields.push((key.to_string(), value.clone()));
    }
    for (key, value) in &row.custom {
        let covered = fields
            .iter()
            .any(|(known, _)| known.eq_ignore_ascii_case(key));
        if !covered {
            fields.push((key.clone(), value.clone()));
        }
    }
    fields
}

/// A computed cell that failed: the line, its designators, the column, the
/// part it failed for (on a grouped line) and the error.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ComputedIssue {
    /// 1-based line in table (export) order.
    pub line: usize,
    pub references: Vec<String>,
    pub column: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub member: Option<String>,
    pub error: String,
}

impl fmt::Display for ComputedIssue {
    /// The Messages line: one per failed cell, naming the line by its
    /// designators.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "BOM line {} ({}): column {}",
            self.line,
            self.references.join(", "),
            self.column
        )?;
        if let Some(member) = &self.member {
            write!(f, " for {member}")?;
        }
        write!(f, ": {}", self.error)
    }
}

/// Every failed cell of `columns` in `table`, by line then column order.
pub fn computed_issues(table: &BomTable, columns: &[ComputedColumn]) -> Vec<ComputedIssue> {
    let mut issues = Vec::new();
    for (index, row) in table.rows.iter().enumerate() {
        for column in columns {
            if let Some(ComputedCell::Error { member, error }) = row.computed.get(column.name()) {
                issues.push(ComputedIssue {
                    line: index + 1,
                    references: row.references.clone(),
                    column: column.name.clone(),
                    member: member.clone(),
                    error: error.clone(),
                });
            }
        }
    }
    issues
}

#[cfg(test)]
#[path = "computed_tests.rs"]
mod tests;
