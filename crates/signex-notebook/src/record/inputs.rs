//! A Calculation's `inputs:` (#3098, mockup row 198): one entry per symbol,
//! `($R_1$, [Upper divider], (part: "R3"))`, whose value the page reads
//! from the design at compile, or a block id, `"MEAS-3.2"`, that the
//! Calculation cites. The fields are in `docs/NOTEBOOK_ANNOTATIONS.md`,
//! "Calculation inputs".

use super::kinds::Reader;
use super::value::FieldValue;
use crate::id::BlockId;

/// The prefix of a requirement id, `REQ-004`.
const REQUIREMENT_PREFIX: &str = "REQ-";

/// Where an input's value comes from.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum InputSource {
    /// A part's value, `(part: "R3")`, or one of its parameters, `(part:
    /// "U1", param: "Vref")`.
    Part {
        designator: String,
        param: Option<String>,
    },
    /// A block, `"MEAS-3.2"`; the Calculation cites it.
    Block { id: BlockId },
    /// A requirement, `"REQ-004"`.
    Requirement { id: String },
}

impl InputSource {
    /// The name the page gives the source: `R3 value`, `U1 Vref`,
    /// `MEAS-3.2`.
    pub fn name(&self) -> String {
        match self {
            InputSource::Part {
                designator,
                param: None,
            } => format!("{designator} value"),
            InputSource::Part {
                designator,
                param: Some(param),
            } => format!("{designator} {param}"),
            InputSource::Block { id } => id.to_string(),
            InputSource::Requirement { id } => id.clone(),
        }
    }
}

/// One input of a Calculation.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct CalculationInput {
    /// The name `compute:` reads it by (#3219): its symbol without the
    /// dollars, spaces and quotes, `$V_"ref"$` is `V_ref`; `None` when the
    /// symbol is not a plain name or not written.
    pub name: Option<String>,
    /// What it is, `Upper divider`; `None` when not written.
    pub quantity: Option<String>,
    pub source: InputSource,
    /// The part value the result was computed with, `(part: "R4", was:
    /// "31.6k")`: the block prints as out of date while the design holds
    /// another.
    pub was: Option<String>,
}

/// The `inputs:` of a Calculation, in the order written; a field that is
/// not a list of inputs is reported and read as none.
pub(super) fn read_inputs(reader: &mut Reader) -> Vec<CalculationInput> {
    let Some(value) = reader.value("inputs") else {
        return Vec::new();
    };
    let read: Option<Vec<CalculationInput>> = value.items().into_iter().map(input_of).collect();
    read.unwrap_or_else(|| {
        reader.bad("inputs");
        Vec::new()
    })
}

/// `"MEAS-3.2"`, or `(symbol, quantity, source)`.
fn input_of(item: &FieldValue) -> Option<CalculationInput> {
    match item {
        FieldValue::Array(cells) => match cells.as_slice() {
            [symbol, quantity, source] => {
                let (source, was) = source_of(source)?;
                Some(CalculationInput {
                    name: symbol_name(symbol),
                    quantity: quantity.as_text().map(|t| t.trim().to_string()),
                    source,
                    was,
                })
            }
            _ => None,
        },
        other => Some(CalculationInput {
            name: None,
            quantity: None,
            source: id_source(other)?,
            was: None,
        }),
    }
}

/// The name an input's symbol gives `compute:`: `$R_1$` is `R_1`,
/// `$V_"ref"$` is `V_ref`. None for a symbol that is not an equation, or
/// one that does not come down to a plain name (`$1/R$`).
fn symbol_name(symbol: &FieldValue) -> Option<String> {
    let FieldValue::Math(math) = symbol else {
        return None;
    };
    let name: String = math
        .chars()
        .filter(|c| !matches!(c, '"' | '(' | ')') && !c.is_whitespace())
        .collect();
    (signex_expr::is_identifier(&name) && !signex_expr::is_reserved_constant(&name)).then_some(name)
}

/// A source and the value it was computed with.
fn source_of(value: &FieldValue) -> Option<(InputSource, Option<String>)> {
    let FieldValue::Dict(entries) = value else {
        return Some((id_source(value)?, None));
    };
    let mut designator = None;
    let mut param = None;
    let mut was = None;
    for (key, value) in entries {
        let text = value.as_text()?.trim().to_string();
        match key.as_str() {
            "part" => designator = Some(text),
            "param" => param = Some(text),
            "was" => was = Some(text),
            _ => return None,
        }
    }
    let designator = designator.filter(|d| !d.is_empty())?;
    Some((InputSource::Part { designator, param }, was))
}

/// A block id or a requirement id, as a string.
fn id_source(value: &FieldValue) -> Option<InputSource> {
    let text = value.as_text()?.trim();
    if let Some(id) = BlockId::parse(text) {
        return Some(InputSource::Block { id });
    }
    let serial = text.strip_prefix(REQUIREMENT_PREFIX)?;
    (!serial.is_empty()).then(|| InputSource::Requirement {
        id: text.to_string(),
    })
}
