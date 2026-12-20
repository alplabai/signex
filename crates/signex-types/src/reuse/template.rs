//! What a new sheet or project takes from its template (#1283, #3456). A
//! sheet takes the template's frame (paper size and font, border and title
//! block, page settings, title block values, sheet parameters, its drawings
//! and text with new ids) and its circuit, its parts numbered on from the
//! project's highest designators. A project takes the settings its template
//! sets; its sheets and board are copied by the app
//! (`docs/SNIPPETS_AND_TEMPLATES.md`).

use std::collections::{BTreeMap, HashMap};

use uuid::Uuid;

use crate::designator::{split_reference, take_next};
use crate::object_id::IdSource;
use crate::project::ProjectData;
use crate::schematic::SchematicSheet;

/// Put all of `template` on `sheet`, the new sheet: its frame, as
/// [`apply_sheet_template`] puts it, and its circuit (parts, wires,
/// junctions, labels, no-connects, buses, bus entries, rule directives and
/// the bodies its parts use), every object and pin with a new id from `ids`
/// and no per-placement designators. Sheet symbols, harnesses and unions stay
/// behind: they name objects or files the new sheet does not hold. Each
/// numbered part takes the next free number of its prefix in `counters` (the
/// highest number in use per prefix, `designator::seed_counters`), units of
/// one part one number; `R?` and power ports keep theirs.
pub fn apply_sheet_template_content(
    template: &SchematicSheet,
    sheet: &mut SchematicSheet,
    ids: &mut dyn IdSource,
    counters: &mut HashMap<String, u32>,
) {
    apply_sheet_template(template, sheet, ids);
    sheet.symbols = template.symbols.clone();
    sheet.wires = template.wires.clone();
    sheet.junctions = template.junctions.clone();
    sheet.labels = template.labels.clone();
    sheet.no_connects = template.no_connects.clone();
    sheet.buses = template.buses.clone();
    sheet.bus_entries = template.bus_entries.clone();
    sheet.no_erc_directives = template.no_erc_directives.clone();
    sheet.directives = template.directives.clone();
    sheet.lib_symbols = template.lib_symbols.clone();
    sheet.net_colors = template.net_colors.clone();
    give_circuit_fresh_ids(sheet, ids);
    renumber_parts(sheet, counters);
}

/// A new id for every circuit object of `sheet` and every pin of its parts,
/// so a sheet made from a template (or one template placed twice) never
/// shares an id with its source. Per-placement designators are dropped:
/// their paths name the template's own project. Net colours follow their
/// wire or junction to its new id.
fn give_circuit_fresh_ids(sheet: &mut SchematicSheet, ids: &mut dyn IdSource) {
    let mut renamed: HashMap<Uuid, Uuid> = HashMap::new();
    let mut fresh = |old: Uuid| {
        let new = ids.next_id();
        renamed.insert(old, new);
        new
    };
    for symbol in &mut sheet.symbols {
        symbol.uuid = fresh(symbol.uuid);
        for pin in symbol.pin_uuids.values_mut() {
            *pin = fresh(*pin);
        }
        for text in &mut symbol.field_texts {
            text.uuid = fresh(text.uuid);
        }
        symbol.instances.clear();
    }
    for wire in &mut sheet.wires {
        wire.uuid = fresh(wire.uuid);
    }
    for junction in &mut sheet.junctions {
        junction.uuid = fresh(junction.uuid);
    }
    for label in &mut sheet.labels {
        label.uuid = fresh(label.uuid);
    }
    for no_connect in &mut sheet.no_connects {
        no_connect.uuid = fresh(no_connect.uuid);
    }
    for bus in &mut sheet.buses {
        bus.uuid = fresh(bus.uuid);
    }
    for entry in &mut sheet.bus_entries {
        entry.uuid = fresh(entry.uuid);
    }
    for directive in &mut sheet.no_erc_directives {
        directive.uuid = fresh(directive.uuid);
    }
    for directive in &mut sheet.directives {
        let id = fresh(directive.uuid());
        directive.set_uuid(id);
    }
    sheet.net_colors = std::mem::take(&mut sheet.net_colors)
        .into_iter()
        .filter_map(|(old, color)| renamed.get(&old).map(|new| (*new, color)))
        .collect();
}

/// Number the parts of `sheet` on from `counters`.
fn renumber_parts(sheet: &mut SchematicSheet, counters: &mut HashMap<String, u32>) {
    let mut given: HashMap<String, String> = HashMap::new();
    for symbol in sheet.symbols.iter_mut().filter(|symbol| !symbol.is_power) {
        let old = symbol.reference.trim().to_string();
        let (prefix, number) = split_reference(&old);
        if prefix.is_empty() || number.is_none() {
            continue;
        }
        let prefix = prefix.to_string();
        let new = match given.get(&old) {
            Some(new) => new.clone(),
            None => {
                let Some(new) = take_next(&prefix, counters) else {
                    continue;
                };
                given.insert(old, new.clone());
                new
            }
        };
        symbol.reference = new;
    }
}

/// Put the frame of `template` on `sheet`, the new sheet, replacing its own
/// frame. The drawings and text notes get ids from `ids`.
pub fn apply_sheet_template(
    template: &SchematicSheet,
    sheet: &mut SchematicSheet,
    ids: &mut dyn IdSource,
) {
    sheet.paper_size = template.paper_size.clone();
    sheet.font_family = template.font_family.clone();
    sheet.frame = template.frame;
    sheet.page = template.page;
    sheet.title_block = template.title_block.clone();
    sheet.variables = template.variables.clone();
    let mut renamed: HashMap<Uuid, Uuid> = HashMap::new();
    sheet.drawings = template
        .drawings
        .iter()
        .map(|drawing| {
            let mut drawing = drawing.clone();
            let id = ids.next_id();
            renamed.insert(drawing.uuid(), id);
            drawing.set_uuid(id);
            drawing
        })
        .collect();
    sheet.drawing_placements = template
        .drawing_placements
        .iter()
        .filter_map(|(old, placement)| renamed.get(old).map(|new| (*new, *placement)))
        .collect::<BTreeMap<_, _>>();
    sheet.text_notes = template
        .text_notes
        .iter()
        .map(|note| {
            let mut note = note.clone();
            note.uuid = ids.next_id();
            note
        })
        .collect();
}

/// Put the settings `template` sets on `data`, a new project: its parameters
/// (over any of the same name), net classes, designator standard, schematic
/// defaults, channel naming, harness and differential pair classes, and the
/// sheet, board and profile defaults it sets. Everything it leaves unset
/// stays as the new project has it; its sheets, rules, variants and
/// libraries are not taken.
pub fn apply_project_template(template: &ProjectData, data: &mut ProjectData) {
    data.parameters.extend(
        template
            .parameters
            .iter()
            .map(|(name, value)| (name.clone(), value.clone())),
    );
    if !template.net_classes.is_empty() {
        data.net_classes = template.net_classes.clone();
    }
    if template.annotation.is_some() {
        data.annotation = template.annotation.clone();
    }
    if !template.schematic_defaults.is_empty() {
        data.schematic_defaults = template.schematic_defaults.clone();
    }
    if !template.schematic_design.is_default() {
        data.schematic_design = template.schematic_design.clone();
    }
    let defaults = &template.project_defaults;
    let into = &mut data.project_defaults;
    if defaults.pcb.is_some() {
        into.pcb = defaults.pcb.clone();
    }
    if defaults.sheet.is_some() {
        into.sheet = defaults.sheet.clone();
    }
    if defaults.profile.is_some() {
        into.profile = defaults.profile.clone();
    }
    if defaults.dimension.is_some() {
        into.dimension = defaults.dimension.clone();
    }
}
