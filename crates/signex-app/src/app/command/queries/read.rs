//! `read_document`: a loaded document's data as JSON, read through the
//! engine and in the domain model its file uses (the same serialisation the
//! types carry), narrowed by filters and paged. The answer carries the
//! document's revision, so an agent can tell whether what it read is still
//! current. Reading changes nothing: not the UI, not the dirty mark.

use serde_json::{Map, Value, json};
use signex_types::listed_files::{may_read_as_board, may_read_as_sheet};
use signex_types::pcb::PcbBoard;
use signex_types::pcb_edit_frame::board_in_edit_frame;

use super::{Answer, text_operand};
use crate::app::Signex;
use crate::app::command::CommandArgs;
use crate::app::document_ids::{DocumentContent, DocumentKind};

/// Elements returned when the call names no `limit`.
const DEFAULT_LIMIT: usize = 500;

/// The element arrays of a sheet or board, by the `kinds=` word that selects
/// each, in the order paging walks them.
const SHEET_ARRAYS: &[(&str, &str)] = &[
    ("symbol", "symbols"),
    ("wire", "wires"),
    ("bus", "buses"),
    ("bus_entry", "bus_entries"),
    ("junction", "junctions"),
    ("label", "labels"),
    ("no_connect", "no_connects"),
    ("text", "text_notes"),
    ("sheet_entry", "child_sheets"),
    ("drawing", "drawings"),
    ("no_erc", "no_erc_directives"),
    ("directive", "directives"),
];
const BOARD_ARRAYS: &[(&str, &str)] = &[
    ("footprint", "footprints"),
    ("track", "segments"),
    ("via", "vias"),
    ("zone", "zones"),
    ("graphic", "graphics"),
    ("text", "texts"),
];

/// Whether a `kinds=` word names `kind`: the word itself or its plural
/// (`labels`, `buses`, `bus_entries`), which selects the same array.
fn names_kind(word: &str, kind: &str) -> bool {
    word == kind || word == plural(kind)
}

fn plural(kind: &str) -> String {
    if let Some(stem) = kind.strip_suffix('y') {
        format!("{stem}ies")
    } else if kind.ends_with('s') || kind.ends_with('x') {
        format!("{kind}es")
    } else {
        format!("{kind}s")
    }
}

/// A rectangle in mm: `x1,y1,x2,y2`, corners in any order. `render_view`
/// reads its `region` with it too.
#[derive(Debug, Clone, Copy)]
pub(super) struct Region {
    pub(super) min: (f64, f64),
    pub(super) max: (f64, f64),
}

impl Region {
    pub(super) fn parse(text: &str) -> Result<Self, String> {
        let parts: Vec<f64> = text
            .split(',')
            .map(|p| p.trim().parse::<f64>().ok().filter(|n| n.is_finite()))
            .collect::<Option<_>>()
            .filter(|p: &Vec<f64>| p.len() == 4)
            .ok_or_else(|| format!("`{text}` is not a region (x1,y1,x2,y2 in mm)"))?;
        Ok(Self {
            min: (parts[0].min(parts[2]), parts[1].min(parts[3])),
            max: (parts[0].max(parts[2]), parts[1].max(parts[3])),
        })
    }

    fn holds(&self, x: f64, y: f64) -> bool {
        (self.min.0..=self.max.0).contains(&x) && (self.min.1..=self.max.1).contains(&y)
    }

    /// Whether an element has an anchor inside: its `position`, or either end.
    fn touches(&self, element: &Value) -> bool {
        ["position", "start", "end"].iter().any(|key| {
            element.get(key).is_some_and(|p| {
                matches!((p.get("x").and_then(Value::as_f64), p.get("y").and_then(Value::as_f64)),
                    (Some(x), Some(y)) if self.holds(x, y))
            })
        })
    }
}

/// The uuid of an element: its own `uuid`, or the one inside a tagged
/// variant (`{"Line": {"uuid": ...}}`).
fn uuid_of(element: &Value) -> Option<String> {
    let direct = element.get("uuid").and_then(Value::as_str);
    let nested = element
        .as_object()
        .and_then(|map| map.values().find_map(|v| v.get("uuid")?.as_str()));
    direct.or(nested).map(str::to_lowercase)
}

/// The narrowing a call asked for.
struct Narrowing {
    ids: Option<Vec<String>>,
    kinds: Option<Vec<String>>,
    region: Option<Region>,
    fields: Option<Vec<String>>,
    offset: usize,
    limit: usize,
}

impl Narrowing {
    fn from_args(args: &CommandArgs) -> Result<Self, String> {
        let list = |name| {
            text_operand(args, name).map(|text| {
                text.split(',')
                    .map(|part| part.trim().to_lowercase())
                    .filter(|part| !part.is_empty())
                    .collect::<Vec<_>>()
            })
        };
        let count = |name: &str, default: usize| -> Result<usize, String> {
            text_operand(args, name).map_or(Ok(default), |text| {
                text.trim()
                    .parse::<usize>()
                    .map_err(|_| format!("`{name}` must be a whole number, got `{text}`"))
            })
        };
        let limit = count("limit", DEFAULT_LIMIT)?;
        if limit == 0 {
            return Err("`limit` must be at least 1".into());
        }
        Ok(Self {
            ids: list("ids"),
            kinds: list("kinds"),
            region: text_operand(args, "region")
                .map(Region::parse)
                .transpose()?,
            fields: list("fields"),
            offset: count("offset", 0)?,
            limit,
        })
    }

    /// Refuses a `kinds` list that names no kind (`kinds=,`) or a word that
    /// selects none of `arrays`, so neither is answered as "none there"
    /// (#4047).
    fn check_kinds(&self, arrays: &[(&str, &str)], document: &str) -> Result<(), String> {
        let Some(kinds) = &self.kinds else {
            return Ok(());
        };
        if arrays.is_empty() {
            return Err(format!(
                "`kinds`: a {document} has no element kinds; `kinds` narrows a sheet or a board"
            ));
        }
        let valid = || {
            let words: Vec<&str> = arrays.iter().map(|(kind, _)| *kind).collect();
            words.join(", ")
        };
        if kinds.is_empty() {
            return Err(format!(
                "`kinds` names no kind; a {document} takes {}",
                valid()
            ));
        }
        match kinds
            .iter()
            .find(|word| !arrays.iter().any(|(kind, _)| names_kind(word, kind)))
        {
            Some(word) if document == "board" && names_kind(word, "outline") => Err(format!(
                "`kinds`: `{word}` is not a kind of board element: the board outline is \
                 `header.outline`, in the header every read answers with; \
                 ask for a kind the board takes ({}) or leave `kinds` out",
                valid()
            )),
            // #4107, bench B5: a footprint's pads are read inside it, one pad
            // by its reference with `measure_board`, and the outline in the
            // header.
            Some(word) if document == "board" && names_kind(word, "pad") => Err(format!(
                "`kinds`: `{word}` is not a kind of board element: a pad is part of its \
                 footprint, listed in the footprint's `pads` inside `kinds=footprint`, \
                 `measure_board ids=<designator>.<pad>` (`J1.A6`) reads one pad's place, \
                 and the board outline is `header.outline`, in the header every read \
                 answers with; ask for a kind the board takes ({}) or leave `kinds` out",
                valid()
            )),
            Some(word) => Err(format!(
                "`kinds`: `{word}` is not a kind of {document} element; a {document} takes {}",
                valid()
            )),
            None => Ok(()),
        }
    }

    fn is_narrowed(&self) -> bool {
        self.ids.is_some() || self.kinds.is_some() || self.region.is_some() || self.fields.is_some()
    }

    fn keeps(&self, element: &Value) -> bool {
        self.ids
            .as_ref()
            .is_none_or(|ids| uuid_of(element).is_some_and(|id| ids.contains(&id)))
            && self.region.is_none_or(|region| region.touches(element))
    }

    fn project(&self, element: &Value) -> Value {
        let (Some(fields), Value::Object(map)) = (&self.fields, element) else {
            return element.clone();
        };
        let kept: Map<String, Value> = map
            .iter()
            .filter(|(key, _)| key.as_str() == "uuid" || fields.contains(&key.to_lowercase()))
            .map(|(key, value)| (key.clone(), value.clone()))
            .collect();
        Value::Object(kept)
    }
}

/// How many elements of each kind of `arrays` the whole document holds, by
/// the `kinds=` word (#4129): before any narrowing or paging, so a count is
/// the row count of a full read of that kind. A kind with none is left out.
fn element_counts(map: &Map<String, Value>, arrays: &[(&str, &str)]) -> Map<String, Value> {
    arrays
        .iter()
        .filter_map(|(kind, key)| {
            let count = map.get(*key)?.as_array()?.len();
            (count > 0).then(|| ((*kind).to_string(), json!(count)))
        })
        .collect()
}

/// `data` split into its header (everything that is not an element array)
/// and the narrowed, paged element arrays, with the whole document's count
/// of each kind.
fn narrow(mut data: Value, arrays: &[(&str, &str)], narrowing: &Narrowing) -> Value {
    let Value::Object(map) = &mut data else {
        return data;
    };
    let counts = element_counts(map, arrays);
    let mut elements = Map::new();
    let mut total = 0usize;
    let mut skipped = 0usize;
    let mut taken = 0usize;
    for (kind, key) in arrays {
        let Some(Value::Array(items)) = map.remove(*key) else {
            continue;
        };
        if narrowing
            .kinds
            .as_ref()
            .is_some_and(|kinds| !kinds.iter().any(|k| names_kind(k, kind)))
        {
            continue;
        }
        let mut page = Vec::new();
        for item in items.iter().filter(|item| narrowing.keeps(item)) {
            total += 1;
            if skipped < narrowing.offset {
                skipped += 1;
            } else if taken < narrowing.limit {
                taken += 1;
                page.push(narrowing.project(item));
            }
        }
        elements.insert((*key).to_string(), Value::Array(page));
    }
    // A narrowed read is about the elements; the shared library table is
    // heavy and is part of the page only in a whole read.
    if narrowing.is_narrowed() {
        map.remove("lib_symbols");
    }
    let next = (narrowing.offset + taken < total).then_some(narrowing.offset + taken);
    json!({
        "header": data,
        "elements": elements,
        "counts": counts,
        "total": total,
        "offset": narrowing.offset,
        "limit": narrowing.limit,
        "next_offset": next,
    })
}

/// A board as `read_document` answers it: every board point in the edit
/// frame (`docs/CLI.md`, "Board coordinates"), so `region` reads it there
/// too.
fn board_json(board: &PcbBoard) -> Result<Value, serde_json::Error> {
    serde_json::to_value(board_in_edit_frame(board))
}

impl Signex {
    pub(super) fn read_document(&self, args: &CommandArgs) -> Answer {
        read_document(self, args)
    }
}

fn read_document(app: &Signex, args: &CommandArgs) -> Answer {
    let entry = app.document_operand(args)?;
    let narrowing = Narrowing::from_args(args)?;
    let docs = &app.document_state;
    let (data, arrays, revision): (Value, &[(&str, &str)], Value) = match &entry.key {
        // The data an extension view reads too (#3891); the revision is
        // `null` for every kind but a sheet and a board.
        Some(key) => {
            let content = app.held_document_content(key)?;
            let (arrays, document): (&[(&str, &str)], &str) = match content {
                DocumentContent::Sheet(_) => (SHEET_ARRAYS, "sheet"),
                DocumentContent::Board(_) => (BOARD_ARRAYS, "board"),
                DocumentContent::Symbol(_) => (&[], "symbol"),
                DocumentContent::Footprint(_) => (&[], "footprint"),
                DocumentContent::Project(_) => (&[], "project"),
            };
            narrowing.check_kinds(arrays, document)?;
            let data = match content {
                DocumentContent::Board(board) => board_json(board),
                other => other.to_json(),
            };
            (
                data.map_err(|e| e.to_string())?,
                arrays,
                json!(app.document_revision(&entry)),
            )
        }
        // A board a project names that is not open: read from its file,
        // no tab made and nothing kept; it has no revision.
        None if entry.kind == DocumentKind::Pcb => {
            narrowing.check_kinds(BOARD_ARRAYS, "board")?;
            let path = entry.path.as_deref().ok_or("the board has no file")?;
            if let Some(project) = entry
                .project
                .as_ref()
                .and_then(|named| docs.projects.iter().find(|p| p.path == named.path))
                && !app.may_read_referenced(project, path)
            {
                return Err(format!(
                    "{} is outside the project folder; a headless run does not read it",
                    path.display()
                ));
            }
            may_read_as_board(path).map_err(|why| format!("{} {why}", path.display()))?;
            let text = std::fs::read_to_string(path)
                .map_err(|e| format!("{} could not be read: {e}", path.display()))?;
            let board = signex_types::format::SnxPcb::parse(&text)
                .map_err(|e| format!("{} could not be read: {e}", path.display()))?
                .board;
            (
                board_json(&board).map_err(|e| e.to_string())?,
                BOARD_ARRAYS,
                Value::Null,
            )
        }
        None => {
            if let (DocumentKind::Schematic, Some(path)) = (entry.kind, &entry.path) {
                may_read_as_sheet(path).map_err(|why| format!("{} {why}", path.display()))?;
            }
            return Err(format!(
                "{} is referenced by a project but could not be read",
                entry
                    .path
                    .as_ref()
                    .map_or_else(String::new, |p| p.display().to_string())
            ));
        }
    };
    let mut answer = narrow(data, arrays, &narrowing);
    if let Value::Object(map) = &mut answer {
        map.insert("document".into(), entry.to_json());
        map.insert("revision".into(), revision);
    }
    Ok(answer)
}

#[cfg(test)]
#[path = "read_outline_tests.rs"]
mod outline_tests;

#[cfg(test)]
#[path = "read_counts_tests.rs"]
mod counts_tests;
