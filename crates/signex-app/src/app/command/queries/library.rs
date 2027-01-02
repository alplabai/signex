//! `query_library library=<id or path> [part=<row id or part number>]
//! [text=<text>]` (#2944): the rows of an open library as the app holds
//! them, every table in name order, narrowed to one row or to the rows whose
//! part numbers, manufacturer, class or description hold `text` (case
//! folded). `part` may be a JSON list of strings, a placed part's id
//! (`placed`) or a library symbol's id (`symbol`).
//! Reads no file. Shape: `docs/CLI.md`, "Library rows".

use std::path::Path;

use serde_json::{Map, Value, json};
use signex_library::ComponentRow;
use uuid::Uuid;

use super::{Answer, json_list, text_operand};
use crate::app::Signex;
use crate::app::command::CommandArgs;
use crate::app::command::part_operands::library_row;
use crate::library::state::OpenLibrary;

mod placed;
mod symbol;
use placed::{NAME_THE_SHEET, Placed, placed_part_row};
use symbol::symbol_rows;

impl Signex {
    pub(super) fn query_library(&self, args: &CommandArgs) -> Answer {
        query_library(self, args)
    }
}

fn query_library(app: &Signex, args: &CommandArgs) -> Answer {
    let Some(named) = text_operand(args, "library") else {
        return Err("`query_library` needs the operand `library`".to_string());
    };
    // On the agent channel `document` names the project whose libraries
    // may be read, and is needed (#3571).
    if app.agent.serving && args.operand("document").is_none() {
        return Err(
            "`query_library` needs the operand `document` on the agent channel: it reads \
                 only the libraries of that document's project"
                .to_string(),
        );
    }
    let library = app.open_library_scoped(named, args)?;
    let Some(part) = text_operand(args, "part") else {
        let search = text_operand(args, "text").map(str::to_lowercase);
        let rows = library_rows(library, None, search.as_deref());
        return Ok(rows_answer(library_json(library), rows));
    };
    let in_view = app.sheet_in_view();
    let Some(parts) = json_list(part) else {
        // A library symbol used by several rows answers them as a list
        // (#4096); every other part answers its one row.
        let mut answers = part_answers(app, args, in_view, library, part)?;
        if answers.len() == 1 {
            return Ok(answers.remove(0));
        }
        return Ok(json!({ "library": library_json(library), "parts": answers }));
    };
    // A JSON list: one answer per part; a part not found is said in its
    // entry and does not refuse the call. The library stays a top-level key
    // so an attached run's path scrub judges it (#3568).
    let answers: Vec<Value> = parts
        .into_iter()
        .flat_map(|part| {
            part_answers(app, args, in_view, library, &part)
                .unwrap_or_else(|error| vec![json!({ "part": part, "error": error })])
        })
        .collect();
    Ok(json!({ "library": library_json(library), "parts": answers }))
}

/// The answers for one `part`: its row, or, for the id of a placed part on
/// the call's sheet, that part's row with `resolved_from`, or, for the id of
/// a symbol of `library`, one answer per row that uses it (#4096). `in_view`
/// is the call's sheet when it names no `document`.
fn part_answers(
    app: &Signex,
    args: &CommandArgs,
    in_view: Option<&Path>,
    library: &OpenLibrary,
    part: &str,
) -> Result<Vec<Value>, String> {
    let (found, resolved_from) = match library_row(library, part) {
        Ok(found) => (found, None),
        Err(refusal) => match placed_part_row(app, args, in_view, library, part) {
            Placed::Row(resolved) => {
                let (found, from) = resolved?;
                (found, Some(from))
            }
            Placed::NoSheet => {
                let refusal = format!("{refusal}; {NAME_THE_SHEET}");
                return symbol_answers(library, part).unwrap_or(Err(refusal));
            }
            Placed::Absent => return symbol_answers(library, part).unwrap_or(Err(refusal)),
        },
    };
    Ok(vec![one_row_answer(library, &found, resolved_from)])
}

/// The answers for the rows using the library symbol `part`; `None` when
/// `part` names no symbol of `library`.
fn symbol_answers(library: &OpenLibrary, part: &str) -> Option<Result<Vec<Value>, String>> {
    let rows = symbol_rows(library, part)?;
    Some(rows.map(|rows| {
        rows.into_iter()
            .map(|(found, from)| one_row_answer(library, &found, Some(from)))
            .collect()
    }))
}

/// The answer naming the one row `found`, with `resolved_from` when given.
fn one_row_answer(
    library: &OpenLibrary,
    found: &(String, Uuid),
    resolved_from: Option<Value>,
) -> Value {
    let rows = library_rows(library, Some(found), None);
    let mut answer = rows_answer(library_json(library), rows);
    if let (Some(from), Value::Object(map)) = (resolved_from, &mut answer) {
        map.insert("resolved_from".into(), from);
    }
    answer
}

/// The rows of `library`, tables in name order: the one row `one` names,
/// else those holding `search` (every row without it).
fn library_rows(
    library: &OpenLibrary,
    one: Option<&(String, Uuid)>,
    search: Option<&str>,
) -> Vec<Value> {
    let mut tables: Vec<&String> = library.tables.keys().collect();
    tables.sort_unstable();
    let mut rows = Vec::new();
    for table in tables {
        for row in &library.tables[table] {
            let wanted = match one {
                Some((t, id)) => t == table && *id == row.row_id,
                None => search.is_none_or(|text| matches(row, text)),
            };
            if wanted {
                rows.push(row_json(table, row));
            }
        }
    }
    rows
}

/// The library as an answer names it.
pub(crate) fn library_json(library: &OpenLibrary) -> Value {
    json!({
        "id": library.library_id.to_string(),
        "name": library.display_name,
        "path": library.root.display().to_string(),
    })
}

/// The answer of `query_library`, and of a library edit command, which
/// answers the one row it left. `library` is [`library_json`].
pub(crate) fn rows_answer(library: Value, rows: Vec<Value>) -> Value {
    json!({ "library": library, "count": rows.len(), "rows": rows })
}

/// Whether `row` holds `text` (already lower case) in a part number, its
/// manufacturer, its class or its description.
fn matches(row: &ComponentRow, text: &str) -> bool {
    [
        row.internal_pn.as_str(),
        row.primary_mpn.mpn.as_str(),
        row.primary_mpn.manufacturer.as_str(),
        row.class.as_str(),
        row.description.as_str(),
    ]
    .iter()
    .any(|field| field.to_lowercase().contains(text))
}

/// One row as `query_library` answers it, and as a library edit command
/// answers the row it left.
pub(crate) fn row_json(table: &str, row: &ComponentRow) -> Value {
    let primitive = |library: uuid::Uuid, id: uuid::Uuid, version: &str| json!({ "library": library.to_string(), "id": id.to_string(), "version": version });
    let parameters: Map<String, Value> = row
        .parameters
        .iter()
        .map(|(key, value)| {
            let value = serde_json::to_value(value).unwrap_or(Value::Null);
            (key.clone(), value)
        })
        .collect();
    let alternates: Vec<Value> = row
        .alternates
        .iter()
        .map(|part| json!({ "manufacturer": part.manufacturer, "mpn": part.mpn }))
        .collect();
    json!({
        "id": row.row_id.to_string(),
        "table": table,
        "internal_pn": row.internal_pn.as_str(),
        "class": row.class.as_str(),
        "description": row.description,
        "state": row.state.as_str(),
        "version": row.version,
        "released": row.released,
        "manufacturer": row.primary_mpn.manufacturer,
        "mpn": row.primary_mpn.mpn,
        "alternates": alternates,
        "symbol": primitive(row.symbol_ref.library_id, row.symbol_ref.uuid, &row.symbol_version),
        "footprint": row
            .footprint_ref
            .as_ref()
            .map(|f| primitive(f.library_id, f.uuid, &row.footprint_version)),
        "parameters": parameters,
        "revision": row.server_revision,
    })
}
