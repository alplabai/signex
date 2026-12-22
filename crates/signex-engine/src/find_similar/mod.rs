//! Find Similar Objects (#1257): pick a seed object, say which of its
//! properties must match (Same) and which are free (Any), and get every
//! object on a sheet that agrees on the Same ones.
//!
//! Matching works on property *values*, not on the seed's identity, so the
//! same criteria can be run over any other sheet of the project.

use signex_types::designator::alphabetic_prefix;
use signex_types::schematic::{SchematicSheet, SelectedItem, SelectedKind};

/// One comparable property of a schematic object.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum SimilarProperty {
    /// What the object is: a symbol, a wire, a label...
    Kind,
    Value,
    Footprint,
    /// The library symbol the part was placed from.
    LibraryPart,
    /// The letters a designator starts with (`R` for `R12`).
    DesignatorPrefix,
    /// The text of a net, global, hierarchical or power label.
    NetName,
    /// Net, global, hierarchical or power.
    LabelType,
    /// The text of a text note.
    Text,
    /// A sheet symbol's or sheet pin's name.
    Name,
    /// The file a sheet symbol points at.
    FileName,
    /// The board layer a footprint, track or drawn area is on (#2403).
    Layer,
    /// A track's width.
    Width,
    /// A via's diameter or a pad's width by height.
    Size,
    /// A via's or pad's hole diameter.
    Drill,
    /// A pad's shape.
    Shape,
}

impl SimilarProperty {
    /// Every property, in declaration order.
    pub const ALL: [Self; 15] = [
        Self::Kind,
        Self::Value,
        Self::Footprint,
        Self::LibraryPart,
        Self::DesignatorPrefix,
        Self::NetName,
        Self::LabelType,
        Self::Text,
        Self::Name,
        Self::FileName,
        Self::Layer,
        Self::Width,
        Self::Size,
        Self::Drill,
        Self::Shape,
    ];

    /// The name the dialog shows.
    pub fn label(self) -> &'static str {
        match self {
            Self::Kind => "Kind",
            Self::Value => "Value",
            Self::Footprint => "Footprint",
            Self::LibraryPart => "Library part",
            Self::DesignatorPrefix => "Designator prefix",
            Self::NetName => "Net name",
            Self::LabelType => "Label type",
            Self::Text => "Text",
            Self::Name => "Name",
            Self::FileName => "File name",
            Self::Layer => "Layer",
            Self::Width => "Width",
            Self::Size => "Size",
            Self::Drill => "Drill",
            Self::Shape => "Shape",
        }
    }

    /// The snake_case name an agent writes in `find_similar_items fields=`.
    pub fn key(self) -> &'static str {
        match self {
            Self::Kind => "kind",
            Self::Value => "value",
            Self::Footprint => "footprint",
            Self::LibraryPart => "library_part",
            Self::DesignatorPrefix => "designator_prefix",
            Self::NetName => "net_name",
            Self::LabelType => "label_type",
            Self::Text => "text",
            Self::Name => "name",
            Self::FileName => "file_name",
            Self::Layer => "layer",
            Self::Width => "width",
            Self::Size => "size",
            Self::Drill => "drill",
            Self::Shape => "shape",
        }
    }

    /// The property [`Self::key`] names; `None` for an unknown name.
    pub fn from_key(key: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|p| p.key() == key.trim())
    }
}

/// A property and the value it has on one object.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SimilarValue {
    pub property: SimilarProperty,
    pub value: String,
}

fn val(property: SimilarProperty, value: impl Into<String>) -> SimilarValue {
    SimilarValue {
        property,
        value: value.into(),
    }
}

/// The human name of an object kind.
pub fn kind_label(kind: SelectedKind) -> &'static str {
    match kind {
        SelectedKind::Symbol
        | SelectedKind::SymbolRefField
        | SelectedKind::SymbolValField
        | SelectedKind::SymbolParamField => "Symbol",
        SelectedKind::Wire => "Wire",
        SelectedKind::Bus => "Bus",
        SelectedKind::BusEntry => "Bus entry",
        SelectedKind::Junction => "Junction",
        SelectedKind::NoConnect => "No connect",
        SelectedKind::NoErcDirective => "No ERC directive",
        SelectedKind::Label => "Label",
        SelectedKind::SheetPin => "Sheet pin",
        SelectedKind::TextNote => "Text note",
        SelectedKind::ChildSheet => "Sheet symbol",
        SelectedKind::Drawing => "Drawing",
        SelectedKind::Directive => "Directive",
        SelectedKind::HarnessConnector => "Harness connector",
        SelectedKind::HarnessEntry => "Harness entry",
        SelectedKind::HarnessWire => "Harness wire",
    }
}

/// What to call `item` in the dialog: its designator or text where it has
/// one (`Symbol R1`, `Label VCC`), else its kind.
pub fn describe(sheet: &SchematicSheet, item: &SelectedItem) -> String {
    let kind = kind_label(item.kind);
    let name = match item.kind {
        SelectedKind::Symbol | SelectedKind::SymbolRefField | SelectedKind::SymbolValField => sheet
            .symbols
            .iter()
            .find(|s| s.uuid == item.uuid)
            .map(|s| s.reference.clone()),
        SelectedKind::SymbolParamField => sheet
            .field_text_by_id(item.uuid)
            .map(|(s, _)| s.reference.clone()),
        SelectedKind::Label => sheet
            .labels
            .iter()
            .find(|l| l.uuid == item.uuid)
            .map(|l| l.text.clone()),
        SelectedKind::TextNote => sheet
            .text_notes
            .iter()
            .find(|t| t.uuid == item.uuid)
            .map(|t| t.text.clone()),
        SelectedKind::ChildSheet => sheet
            .child_sheets
            .iter()
            .find(|c| c.uuid == item.uuid)
            .map(|c| c.name.clone()),
        _ => None,
    };
    match name.as_deref().map(str::trim) {
        Some(name) if !name.is_empty() => format!("{kind} {name}"),
        _ => kind.to_owned(),
    }
}

/// Every selectable object on the sheet with its comparable properties,
/// built in one pass over the sheet. File order within each kind.
fn entries(sheet: &SchematicSheet) -> Vec<(SelectedItem, Vec<SimilarValue>)> {
    use SelectedKind as K;
    let mut out = Vec::new();
    let mut push = |uuid, kind, extra: Vec<SimilarValue>| {
        let mut props = vec![val(SimilarProperty::Kind, kind_label(kind))];
        props.extend(extra);
        out.push((SelectedItem::new(uuid, kind), props));
    };
    for s in &sheet.symbols {
        push(
            s.uuid,
            K::Symbol,
            vec![
                val(SimilarProperty::Value, s.value.trim()),
                val(SimilarProperty::Footprint, s.footprint.trim()),
                val(SimilarProperty::LibraryPart, s.lib_id.as_str()),
                val(
                    SimilarProperty::DesignatorPrefix,
                    alphabetic_prefix(&s.reference),
                ),
            ],
        );
    }
    for w in &sheet.wires {
        push(w.uuid, K::Wire, Vec::new());
    }
    for b in &sheet.buses {
        push(b.uuid, K::Bus, Vec::new());
    }
    for e in &sheet.bus_entries {
        push(e.uuid, K::BusEntry, Vec::new());
    }
    for j in &sheet.junctions {
        push(j.uuid, K::Junction, Vec::new());
    }
    for n in &sheet.no_connects {
        push(n.uuid, K::NoConnect, Vec::new());
    }
    for n in &sheet.no_erc_directives {
        push(n.uuid, K::NoErcDirective, Vec::new());
    }
    for l in &sheet.labels {
        push(
            l.uuid,
            K::Label,
            vec![
                val(SimilarProperty::NetName, l.text.trim()),
                val(SimilarProperty::LabelType, format!("{:?}", l.label_type)),
            ],
        );
    }
    for t in &sheet.text_notes {
        push(
            t.uuid,
            K::TextNote,
            vec![val(SimilarProperty::Text, t.text.trim())],
        );
    }
    for c in &sheet.child_sheets {
        push(
            c.uuid,
            K::ChildSheet,
            vec![
                val(SimilarProperty::Name, c.name.trim()),
                val(SimilarProperty::FileName, c.filename.as_str()),
            ],
        );
        for p in &c.pins {
            push(
                p.uuid,
                K::SheetPin,
                vec![val(SimilarProperty::Name, p.name.trim())],
            );
        }
    }
    for d in &sheet.drawings {
        push(d.uuid(), K::Drawing, Vec::new());
    }
    // #1280: a connector is compared by its harness type, an entry by name.
    for c in &sheet.harness.connectors {
        push(
            c.uuid,
            K::HarnessConnector,
            vec![val(SimilarProperty::Name, c.harness_type.trim())],
        );
        for e in &c.entries {
            push(
                e.uuid,
                K::HarnessEntry,
                vec![val(SimilarProperty::Name, e.name.trim())],
            );
        }
    }
    for w in &sheet.harness.wires {
        push(w.uuid, K::HarnessWire, Vec::new());
    }
    out
}

/// The comparable properties of `item` on `sheet`, `Kind` first. Empty when
/// the item is not on the sheet. A symbol's reference and value fields stand
/// for the symbol.
pub fn properties_of(sheet: &SchematicSheet, item: &SelectedItem) -> Vec<SimilarValue> {
    let wanted = match item.kind {
        SelectedKind::SymbolRefField | SelectedKind::SymbolValField => {
            SelectedItem::new(item.uuid, SelectedKind::Symbol)
        }
        SelectedKind::SymbolParamField => match sheet.part_of_item(item) {
            Some(part) => SelectedItem::new(part, SelectedKind::Symbol),
            None => return Vec::new(),
        },
        _ => *item,
    };
    entries(sheet)
        .into_iter()
        .find_map(|(i, props)| (i == wanted).then_some(props))
        .unwrap_or_default()
}

/// The object of `sheet` whose uuid is `id`, as a seed for [`properties_of`]:
/// a script's or agent's way to name one, where the dialog hit-tests. `None`
/// when nothing on the sheet has that uuid.
pub fn item_by_id(sheet: &SchematicSheet, id: uuid::Uuid) -> Option<SelectedItem> {
    entries(sheet)
        .into_iter()
        .find_map(|(item, _)| (item.uuid == id).then_some(item))
}

/// The seed's values for the properties `fields` lists, comma separated
/// (`kind` when none is given): the Same choices of the dialog, where every
/// other property is Any. A name that is no property, or one the seed lacks,
/// is refused with the reason.
pub fn criteria_for_fields(
    values: &[SimilarValue],
    fields: Option<&str>,
) -> Result<Vec<SimilarValue>, String> {
    let mut criteria = Vec::new();
    for key in fields.unwrap_or(SimilarProperty::Kind.key()).split(',') {
        let property = SimilarProperty::from_key(key)
            .ok_or_else(|| format!("`{}` is not a property", key.trim()))?;
        let value = values
            .iter()
            .find(|v| v.property == property)
            .ok_or_else(|| format!("the seed has no `{}`", property.key()))?;
        criteria.push(value.clone());
    }
    Ok(criteria)
}

/// Every object on `sheet` whose value for each of `criteria` equals the
/// criterion's. An object that has no such property does not match. Empty
/// criteria match everything on the sheet. One pass over the sheet.
pub fn find_similar(sheet: &SchematicSheet, criteria: &[SimilarValue]) -> Vec<SelectedItem> {
    entries(sheet)
        .into_iter()
        .filter(|(_, have)| criteria.iter().all(|c| have.contains(c)))
        .map(|(item, _)| item)
        .collect()
}

#[cfg(test)]
mod id_tests;
#[cfg(test)]
mod tests;
