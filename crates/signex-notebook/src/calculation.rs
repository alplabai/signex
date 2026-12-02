//! What a Calculation's inputs table prints (#3098, mockup row 198): the
//! package reads `derived/design.json`, which holds
//!
//! - `read`: whether the design's part values were read at all;
//! - `values`: the value of each part an input reads, by designator;
//! - `readings`: the value of each Measurement an input reads, by id;
//! - `changed`: each input whose part holds another value than the one the
//!   result was computed with (`was:`), with both values;
//! - `computed`: the time of a preview compile, `14:02`, or none;
//! - `results`: by block id, the result each `compute:` gives, `value` and
//!   the sources it `reads`, or its `error` (#3219).
//!
//! A compile with no time (the PDF export, the command line) prints none,
//! so the same notebook exports to the same file. The rules are in
//! `docs/NOTEBOOK_ANNOTATIONS.md`, "Calculation inputs" and "Computed
//! results".

use std::collections::BTreeMap;

use serde_json::{Value, json};

use crate::annotation::Annotation;
use crate::attachment::{DesignValues, changes};
use crate::bench::NotebookRecord;
use crate::compile::{Diagnostic, DiagnosticSeverity};
use crate::compute::{ComputeInput, Computed, compute_result, source_names};
use crate::measurement::quantity_text;
use crate::record::{CalculationInput, CalculationRecord, InputSource, Record};
use crate::sources::NotebookSources;

/// The file's path in the package root.
pub(crate) const DESIGN_FILE: &str = "derived/design.json";

/// `derived/design.json` for `sources`, whose readings are `found`, and the
/// compile time `computed`.
pub(crate) fn design_file(
    sources: &NotebookSources,
    found: &NotebookRecord,
    computed: Option<&str>,
) -> Vec<u8> {
    let design = sources.design_values();
    let mut values = BTreeMap::new();
    let mut readings = BTreeMap::new();
    let mut changed = Vec::new();
    for (_, block) in calculations(sources) {
        let Record::Calculation(calculation) = &block.record else {
            continue;
        };
        for input in &calculation.input_rows {
            match &input.source {
                InputSource::Part {
                    designator,
                    param: None,
                } => {
                    if let Some(value) = design.get(designator) {
                        values.insert(designator.clone(), value.to_string());
                    }
                    if let Some(was) = &input.was {
                        changed.extend(changes(&[(designator.clone(), was.clone())], design));
                    }
                }
                InputSource::Block { id } => {
                    let reading = found.readings.iter().find(|r| r.id.as_ref() == Some(id));
                    if let Some(reading) = reading.filter(|r| r.value.is_some()) {
                        let text = quantity_text(&reading.value_text, &reading.unit);
                        readings.insert(id.to_string(), text);
                    }
                }
                InputSource::Part { .. } | InputSource::Requirement { .. } => {}
            }
        }
    }
    json!({
        "read": !design.is_empty(),
        "values": values,
        "readings": readings,
        "changed": changed,
        "computed": computed,
        "results": results(sources, found),
    })
    .to_string()
    .into_bytes()
}

/// What each `compute:` of `sources` gives, by block id. Two blocks with
/// one id share the key, so their entry is an error rather than either
/// block's number.
fn results(sources: &NotebookSources, found: &NotebookRecord) -> BTreeMap<String, Value> {
    let mut results = BTreeMap::new();
    for computed in computed_blocks(sources, found) {
        let Some(id) = computed.id else {
            continue;
        };
        let entry = if results.contains_key(&id) {
            json!({ "error": format!("two blocks have the id {id}") })
        } else {
            match computed.outcome {
                Ok(Computed { value, reads }) => json!({ "value": value, "reads": reads }),
                Err(error) => json!({ "error": error }),
            }
        };
        results.insert(id, entry);
    }
    results
}

/// The Problems entry of each `compute:` that gives no result, at its
/// block, naming the block's id. A warning: the notebook still compiles and
/// prints the block with the error line.
pub(crate) fn compute_problems(sources: &NotebookSources) -> Vec<Diagnostic> {
    let found = crate::bench::record(sources);
    computed_blocks(sources, &found)
        .into_iter()
        .filter_map(|computed| {
            let error = computed.outcome.err()?;
            let named = computed
                .id
                .unwrap_or_else(|| format!("the Calculation on line {}", computed.line));
            Some(Diagnostic {
                severity: DiagnosticSeverity::Warning,
                file: computed.file,
                line: computed.line,
                column: 1,
                message: format!("{named}: compute: {error}"),
                hints: Vec::new(),
            })
        })
        .collect()
}

/// One Calculation with `compute:`, where it is and what it gave.
struct ComputedBlock {
    file: String,
    line: u32,
    id: Option<String>,
    outcome: Result<Computed, String>,
}

/// Every Calculation with `compute:` in the notebook files of `sources`,
/// files in path order, blocks in source order.
fn computed_blocks(sources: &NotebookSources, found: &NotebookRecord) -> Vec<ComputedBlock> {
    let design = sources.design_values();
    calculations(sources)
        .into_iter()
        .filter_map(|(file, block)| {
            let Record::Calculation(calculation) = &block.record else {
                return None;
            };
            let expression = calculation.compute.as_deref()?;
            let id = block.id.as_ref().map(ToString::to_string);
            let outcome = match id {
                Some(_) => compute(expression, calculation, design, found),
                None => Err("needs an id: to print its result".to_string()),
            };
            Some(ComputedBlock {
                file,
                line: block.line,
                id,
                outcome,
            })
        })
        .collect()
}

/// The blocks of every notebook file of `sources`, with their file.
fn calculations(sources: &NotebookSources) -> Vec<(String, Annotation)> {
    sources
        .paths()
        .filter(|path| path.ends_with(&format!(".{}", crate::NOTEBOOK_EXTENSION)))
        .filter_map(|path| Some((path.to_string(), sources.get(path)?)))
        .flat_map(|(path, bytes)| {
            let blocks = crate::scan(&String::from_utf8_lossy(bytes)).0;
            blocks.into_iter().map(move |block| (path.clone(), block))
        })
        .collect()
}

/// `expression` over the inputs of `calculation` as the design and the
/// readings hold them now.
fn compute(
    expression: &str,
    calculation: &CalculationRecord,
    design: &DesignValues,
    found: &NotebookRecord,
) -> Result<Computed, String> {
    let inputs: Vec<ComputeInput> = calculation
        .input_rows
        .iter()
        .map(|input| compute_input(input, design, found))
        .collect();
    compute_result(expression, calculation.unit.as_deref(), &inputs)
}

/// One input with the names it is read by and its value now.
fn compute_input(
    input: &CalculationInput,
    design: &DesignValues,
    found: &NotebookRecord,
) -> ComputeInput {
    let mut names: Vec<String> = input.name.iter().cloned().collect();
    let value = match &input.source {
        InputSource::Part { designator, param } => {
            names.extend(source_names(designator, param.as_deref()));
            match (param, design.get(designator)) {
                (Some(_), _) => Err("part parameters are not read from the design yet".into()),
                (None, _) if design.is_empty() => Err("the design was not read".into()),
                (None, None) => Err(format!("the design has no {designator}")),
                (None, Some(text)) => quantity(text),
            }
        }
        InputSource::Block { id } => {
            let reading = found.readings.iter().find(|r| r.id.as_ref() == Some(id));
            match reading.filter(|r| r.value.is_some()) {
                Some(reading) => quantity(&format!("{} {}", reading.value_text, reading.unit)),
                None => Err(format!("{id} has no reading")),
            }
        }
        InputSource::Requirement { id } => Err(format!("{id} is a requirement")),
    };
    ComputeInput {
        names,
        source: input.source.name(),
        value,
    }
}

/// `text` read as a quantity: `100k`, `4k7`, `4.7 µH`, `2.0 A`.
fn quantity(text: &str) -> Result<signex_expr::Quantity, String> {
    signex_expr::parse_quantity(text).map_err(|_| format!("\"{}\" is not a value", text.trim()))
}
