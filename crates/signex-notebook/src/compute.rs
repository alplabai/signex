//! A Calculation's `compute:` (#3219, mockup row 198): an expression over
//! its inputs that gives its result, `compute: "V_ref * (1 + R_1 / R_2)"`,
//! evaluated by the one unit-checked expression engine (`signex-expr`), so
//! `3.3V / 10mA` is `330Ω` and a length where a voltage is wanted is an
//! error. The rules are in `docs/NOTEBOOK_ANNOTATIONS.md`, "Computed
//! results".

use std::collections::BTreeMap;

use signex_expr::{Quantity, eval, parse, parse_quantity, references};

/// One input as `compute:` sees it.
#[derive(Debug, Clone, PartialEq)]
pub struct ComputeInput {
    /// The names it is read by: its symbol's (`R_1`), then its source's
    /// (`R3`, `U1.Vref`).
    pub names: Vec<String>,
    /// Where it comes from, as the page names it: `R3 value`.
    pub source: String,
    /// Its value now, or why it has none.
    pub value: Result<Quantity, String>,
}

/// A computed result.
#[derive(Debug, Clone, PartialEq)]
pub struct Computed {
    /// The result in the block's `unit:` (`3.332` for `unit: "V"`), else
    /// the plain number.
    pub value: f64,
    /// The sources the expression reads, in input order: the footer's
    /// "Recomputed when … changes".
    pub reads: Vec<String>,
}

/// `expression` evaluated over `inputs` and given in `unit`. A leading `=`
/// is allowed, as in a field. The error says what went wrong, without the
/// block's id: an unreadable expression, a name that is no input, an input
/// with no value, a unit mismatch in the expression, or a result that is
/// not in `unit` (with no `unit:`, a result that is not a plain number).
pub fn compute_result(
    expression: &str,
    unit: Option<&str>,
    inputs: &[ComputeInput],
) -> Result<Computed, String> {
    let body = expression.trim();
    let body = body.strip_prefix('=').unwrap_or(body);
    let tree = parse(body).map_err(|e| format!("cannot read \"{body}\": {e}"))?;
    let read = references(&tree);
    let mut values: BTreeMap<String, Quantity> = BTreeMap::new();
    for name in &read {
        let input = inputs
            .iter()
            .find(|input| input.names.iter().any(|n| n == name))
            .ok_or_else(|| format!("{name} is not one of the inputs"))?;
        let value = input
            .value
            .as_ref()
            .map_err(|why| format!("{name} ({}) has no value: {why}", input.source))?;
        values.insert(name.clone(), *value);
    }
    let result = eval(&tree, &values).map_err(|e| e.to_string())?;
    let value = in_unit(result, unit)?;
    let reads = inputs
        .iter()
        .filter(|input| input.names.iter().any(|n| read.contains(n)))
        .map(|input| input.source.clone())
        .collect();
    Ok(Computed { value, reads })
}

/// `result` as a number of `unit`, or why it is not one.
fn in_unit(result: Quantity, unit: Option<&str>) -> Result<f64, String> {
    let (value, dimension) = result.to_base();
    let Some(unit) = unit.map(str::trim).filter(|u| !u.is_empty()) else {
        return if dimension.is_none() {
            Ok(value)
        } else {
            Err(format!("gives {result}, but the block has no unit:"))
        };
    };
    let one = parse_quantity(&format!("1{unit}"))
        .map_err(|_| format!("the unit {unit} is not one compute: can check"))?;
    let (scale, wanted) = one.to_base();
    if dimension != wanted {
        return Err(format!("gives {result}, not a value in {unit}"));
    }
    Ok(value / scale)
}

/// The names an input's source gives `compute:`: a part's value is read
/// by its designator (`R3`), a part parameter by `U1.Vref`; a block or a
/// requirement by none.
pub(crate) fn source_names(designator: &str, param: Option<&str>) -> Vec<String> {
    let name = match param {
        None => designator.to_string(),
        Some(param) => format!("{designator}.{param}"),
    };
    let plain = name.split('.').all(signex_expr::is_identifier)
        && !signex_expr::is_reserved_constant(&name);
    if plain { vec![name] } else { Vec::new() }
}
