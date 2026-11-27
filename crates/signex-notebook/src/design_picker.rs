//! The reference picker that typing `@` opens in the source editor
//! (mockup row 196): the parts, pins and nets of the design that match
//! what is typed after the `@`. Picking one inserts the Typst call; the
//! `@` itself is never written (it is a label reference in Typst).

use crate::design::{DesignIndex, DesignPart, natural_order};
use crate::reference::Reference;

/// The most entries the picker lists.
pub const PICKER_LIMIT: usize = 12;

/// One entry of the picker.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct PickerEntry {
    pub reference: Reference,
    /// The second line: a part's value, a pin's name, a net's pin count.
    pub detail: String,
    /// A part's footprint name; empty for a pin, a net, or a part with
    /// none (mockup row 195, "R7 100 kΩ 1 % · 0402 · power").
    pub footprint: String,
    /// The sheet a part is on, without its extension (`power`); empty for
    /// a pin or a net.
    pub sheet: String,
    /// What picking it inserts in markup: `#component("R7")`.
    pub insert: String,
}

impl PickerEntry {
    fn new(reference: Reference, detail: String) -> Self {
        Self {
            insert: reference.to_markup(),
            reference,
            detail,
            footprint: String::new(),
            sheet: String::new(),
        }
    }

    fn of_part(part: &DesignPart) -> Self {
        let sheet = std::path::Path::new(&part.sheet)
            .file_stem()
            .map_or_else(String::new, |stem| stem.to_string_lossy().into_owned());
        Self {
            footprint: part.footprint.clone(),
            sheet,
            ..Self::new(
                Reference::Component(part.designator.clone()),
                part.value.clone(),
            )
        }
    }

    /// True for a part; the picker lists pins and nets in a group after
    /// the parts.
    pub fn is_part(&self) -> bool {
        matches!(self.reference, Reference::Component(_))
    }
}

/// The entries matching `query`, the text typed after `@`, any case.
/// `U3.` lists the pins of U3 (by number or name); other text lists the
/// parts, then the nets, each those whose name starts with it before those
/// that only contain it. An empty query lists the parts, then the nets. At
/// most `limit` entries.
pub fn picker_entries(design: &DesignIndex, query: &str, limit: usize) -> Vec<PickerEntry> {
    let query = query.trim();
    if let Some((part, pin)) = query.split_once('.') {
        return pin_entries(design, part, pin, limit);
    }
    let needle = query.to_lowercase();
    let mut starts = Vec::new();
    let mut contains = Vec::new();
    let mut take = |name: &str, entry: PickerEntry| {
        let lower = name.to_lowercase();
        if lower.starts_with(&needle) {
            starts.push(entry);
        } else if lower.contains(&needle) {
            contains.push(entry);
        }
    };
    for part in design.parts() {
        take(&part.designator, PickerEntry::of_part(part));
    }
    for net in design.nets() {
        let entry = PickerEntry::new(Reference::Net(net.name.clone()), net.pins.len().to_string());
        take(&net.name, entry);
    }
    starts.extend(contains);
    // The parts first, then the pins and nets group (mockup row 195); the
    // sort is stable, so each group keeps "starts with" before "contains".
    starts.sort_by_key(|entry| !entry.is_part());
    starts.truncate(limit);
    starts
}

/// The pins of the part named `part` (exact designator, any case) whose
/// number or name starts with `pin`.
fn pin_entries(design: &DesignIndex, part: &str, pin: &str, limit: usize) -> Vec<PickerEntry> {
    let Some(found) = design
        .parts()
        .iter()
        .find(|p| p.designator.eq_ignore_ascii_case(part))
    else {
        return Vec::new();
    };
    let needle = pin.to_lowercase();
    let mut pins: Vec<_> = found
        .pins
        .iter()
        .filter(|p| {
            p.number.to_lowercase().starts_with(&needle)
                || p.name.to_lowercase().starts_with(&needle)
        })
        .collect();
    pins.sort_by(|a, b| natural_order(&a.number, &b.number));
    pins.into_iter()
        .take(limit)
        .map(|p| {
            PickerEntry::new(
                Reference::Pin {
                    component: found.designator.clone(),
                    pin: p.number.clone(),
                },
                p.name.clone(),
            )
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::design::{DesignNet, DesignPin, PinName};

    fn design() -> DesignIndex {
        let part = |designator: &str, value: &str, footprint: &str, sheet: &str| DesignPart {
            designator: designator.into(),
            id: uuid::Uuid::nil(),
            value: value.into(),
            description: String::new(),
            footprint: footprint.into(),
            sheet: sheet.into(),
            fitted_in: Vec::new(),
            variant_count: 0,
            pins: vec![DesignPin {
                number: "1".into(),
                name: String::new(),
                net: Some("R7_NET".into()),
            }],
        };
        DesignIndex::new(
            vec![
                part("R7", "100 kΩ 1 %", "0402", "power.snxsch"),
                part("XR7", "10 k", "", "io/sense.snxsch"),
            ],
            vec![DesignNet {
                name: "R7_NET".into(),
                pins: vec![PinName {
                    component: "R7".into(),
                    pin: "1".into(),
                }],
                sheets: vec!["power.snxsch".into()],
            }],
        )
    }

    #[test]
    fn a_part_entry_carries_its_footprint_and_its_sheet_without_the_extension() {
        let entries = picker_entries(&design(), "R7", 10);
        let r7 = &entries[0];
        assert_eq!(r7.reference, Reference::Component("R7".into()));
        assert_eq!(
            (r7.detail.as_str(), r7.footprint.as_str(), r7.sheet.as_str()),
            ("100 kΩ 1 %", "0402", "power")
        );
        let xr7 = entries
            .iter()
            .find(|e| e.reference.name() == "XR7")
            .unwrap();
        assert_eq!((xr7.footprint.as_str(), xr7.sheet.as_str()), ("", "sense"));
        let net = entries.iter().find(|e| !e.is_part()).unwrap();
        assert_eq!((net.footprint.as_str(), net.sheet.as_str()), ("", ""));
    }

    #[test]
    fn the_parts_come_before_the_pins_and_nets_group() {
        // R7_NET starts with "r7"; XR7 only contains it: still a part first.
        let names: Vec<String> = picker_entries(&design(), "r7", 10)
            .iter()
            .map(|e| e.reference.name())
            .collect();
        assert_eq!(names, ["R7", "XR7", "R7_NET"]);
    }
}
