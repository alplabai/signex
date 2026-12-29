//! `resolve` and `find_items`: from a name a person knows to the uuid an agent acts
//! on, and back.

use std::collections::HashMap;
use std::path::PathBuf;

use serde_json::{Value, json};
use uuid::Uuid;

use super::documents::DocumentFilter;
use super::elements::{Located, located_elements};
use super::sheet_view::{ELEMENT_KINDS, elements_on_net, net_name_of_wire};
use super::{CallContext, DocumentState, OperandValue, OperandValues, QueryAnswer, text};
use crate::app::document::DocumentKey;
use crate::app::document_ids::DocumentEntry;

/// The element filters of a `find`; every one given must hold.
struct ElementFilter {
    kind: Option<String>,
    designator: Option<String>,
    value: Option<String>,
    net: Option<String>,
    text: Option<String>,
}

impl ElementFilter {
    fn from_operands(operands: &OperandValues) -> Self {
        let lowered = |name| text(operands, name).map(str::to_lowercase);
        Self {
            kind: lowered("kind"),
            designator: lowered("designator"),
            value: lowered("value"),
            net: lowered("net"),
            text: lowered("text"),
        }
    }

    /// Whether the query asks about elements: an element filter is given, or
    /// `kind` names an element kind and no document kind.
    fn is_asked(&self) -> bool {
        self.designator.is_some()
            || self.value.is_some()
            || self.net.is_some()
            || self.text.is_some()
            || self
                .kind
                .as_deref()
                .is_some_and(|kind| ELEMENT_KINDS.contains(&kind) || is_board_kind(kind))
    }

    /// Whether `located` passes; `on_net` holds the ids on the net asked
    /// for, by sheet.
    fn matches(&self, located: &Located, on_net: &HashMap<PathBuf, Vec<Uuid>>) -> bool {
        let element = &located.element;
        self.kind.as_deref().is_none_or(|k| element.kind == k)
            && (self.designator.as_ref()).is_none_or(|d| equals(&element.designator, d))
            && (self.value.as_ref()).is_none_or(|v| contains(&element.value, v))
            && (self.text.as_ref()).is_none_or(|t| contains(&element.text, t))
            && self.net.as_ref().is_none_or(|_| {
                (located.document.path.as_ref())
                    .and_then(|path| on_net.get(path))
                    .is_some_and(|ids| ids.contains(&element.id))
            })
    }
}

fn is_board_kind(kind: &str) -> bool {
    matches!(kind, "footprint" | "track" | "via" | "zone")
}

fn contains(field: &Option<String>, wanted: &str) -> bool {
    field
        .as_deref()
        .is_some_and(|text| text.to_lowercase().contains(wanted))
}

fn equals(field: &Option<String>, wanted: &str) -> bool {
    field
        .as_deref()
        .is_some_and(|text| text.to_lowercase() == wanted)
}

/// `resolve id=<uuid>`: what a uuid points to, a document or an element.
pub(super) fn resolve_id(
    docs: &DocumentState,
    call: &CallContext<()>,
    operands: &OperandValues,
) -> QueryAnswer {
    let given = text(operands, "id").unwrap_or_default();
    let uuid = Uuid::parse_str(given)
        .ok()
        .filter(|_| given.len() == 36)
        .ok_or_else(|| format!("`{given}` is not an id (a hyphenated uuid)"))?;
    let entries = docs.document_entries(call);
    if let Some(entry) = entries
        .iter()
        .find(|e| e.id.map(|id| id.as_uuid()) == Some(uuid))
    {
        return Ok(
            json!({ "found": true, "what": "document", "document": entry.to_json() }).into(),
        );
    }
    let (located, _) = located_elements(docs, call, |_| true);
    let Some(hit) = located.iter().find(|l| l.element.id == uuid) else {
        return Ok(json!({ "found": false, "what": "unknown", "id": uuid.to_string() }).into());
    };
    let mut element = hit.to_json(docs);
    // A wire has no name of its own: the net it is on does.
    if hit.element.kind == "wire"
        && let Some(DocumentKey::Schematic(path)) = &hit.document.key
        && let Some(engine) = docs.engines.get(path)
        && let Some(net) = net_name_of_wire(engine.document(), uuid)
        && let Value::Object(map) = &mut element
    {
        map.insert("net".into(), json!(net));
    }
    Ok(json!({ "found": true, "what": "element", "element": element }).into())
}

/// `find_items`: documents by `kind`, `project`, `name`, `dirty`; elements by
/// `kind`, `designator`, `value`, `net`, `text`, in `document` or in
/// `project` or in every open document.
pub(super) fn find_items(
    docs: &DocumentState,
    call: &CallContext<()>,
    operands: &OperandValues,
) -> QueryAnswer {
    let elements = ElementFilter::from_operands(operands);
    if !elements.is_asked() {
        return find_documents(docs, call, operands);
    }
    let scope_document = match operands.get("document") {
        Some(OperandValue::Document(target)) => Some(docs.resolve_document_target(call, target)?),
        _ => None,
    };
    let project = text(operands, "project").map(str::to_lowercase);
    let in_scope = |entry: &DocumentEntry| {
        scope_document.as_ref().is_none_or(|d| d.path == entry.path)
            && project.as_ref().is_none_or(|wanted| {
                entry.project.as_ref().is_some_and(|p| {
                    p.name.to_lowercase() == *wanted
                        || p.id.is_some_and(|id| id.to_string() == *wanted)
                        || p.path.display().to_string().to_lowercase() == *wanted
                })
            })
    };
    let (located, unloaded) = located_elements(docs, call, in_scope);
    let on_net = match &elements.net {
        Some(net) => net_members(docs, &located, net),
        None => HashMap::new(),
    };
    let hits: Vec<Value> = located
        .iter()
        .filter(|l| elements.matches(l, &on_net))
        .map(|l| l.to_json(docs))
        .collect();
    let not_loaded: Vec<String> = unloaded
        .iter()
        .filter_map(|e| e.path.as_ref().map(|p| p.display().to_string()))
        .collect();
    Ok(json!({ "count": hits.len(), "elements": hits, "not_loaded": not_loaded }).into())
}

/// For each loaded sheet in `located`, the element ids on the net `net`.
fn net_members(
    docs: &DocumentState,
    located: &[Located],
    net: &str,
) -> HashMap<PathBuf, Vec<Uuid>> {
    let mut by_path = HashMap::new();
    for l in located {
        let Some(DocumentKey::Schematic(path)) = &l.document.key else {
            continue;
        };
        let Some(engine) = docs.engines.get(path) else {
            continue;
        };
        by_path
            .entry(path.clone())
            .or_insert_with(|| elements_on_net(engine.document(), net));
    }
    by_path
}

fn find_documents(
    docs: &DocumentState,
    call: &CallContext<()>,
    operands: &OperandValues,
) -> QueryAnswer {
    let filter = DocumentFilter::from_operands(operands)?;
    let documents: Vec<Value> = docs
        .document_entries(call)
        .iter()
        .filter(|entry| filter.matches(entry))
        .map(DocumentEntry::to_json)
        .collect();
    Ok(json!({ "count": documents.len(), "documents": documents }).into())
}
