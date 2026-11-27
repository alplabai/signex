//! What a Calculation's inputs table prints (#3098, mockup row 198): the
//! package reads `derived/design.json`, which holds
//!
//! - `read`: whether the design's part values were read at all;
//! - `values`: the value of each part an input reads, by designator;
//! - `readings`: the value of each Measurement an input reads, by id;
//! - `changed`: each input whose part holds another value than the one the
//!   result was computed with (`was:`), with both values;
//! - `computed`: the time of a preview compile, `14:02`, or none.
//!
//! A compile with no time (the PDF export, the command line) prints none,
//! so the same notebook exports to the same file. The rules are in
//! `docs/NOTEBOOK_ANNOTATIONS.md`, "Calculation inputs".

use std::collections::BTreeMap;

use serde_json::json;

use crate::attachment::changes;
use crate::bench::NotebookRecord;
use crate::measurement::quantity_text;
use crate::record::{InputSource, Record};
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
    let notebook_files = sources
        .paths()
        .filter(|path| path.ends_with(&format!(".{}", crate::NOTEBOOK_EXTENSION)))
        .filter_map(|path| sources.get(path));
    let blocks = notebook_files.flat_map(|bytes| crate::scan(&String::from_utf8_lossy(bytes)).0);
    for block in blocks {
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
    })
    .to_string()
    .into_bytes()
}
