//! A `[[zones]]` `blanket` value this build cannot read (#2664): malformed,
//! or a link form a later build writes. The zone reads it as no link
//! (`zone_blanket::lenient`), so the board still opens (read-only when the
//! file is a newer minor), and the raw value is kept in the zone's foreign
//! keys so a save writes it back unchanged.

use serde::Deserialize;

use crate::pcb::Zone;

const BLANKET_KEY: &str = "blanket";

#[derive(Deserialize)]
struct Raw {
    #[serde(default)]
    zones: Vec<RawZone>,
}

#[derive(Deserialize)]
struct RawZone {
    #[serde(default)]
    blanket: Option<toml::Value>,
}

/// Keep, in `zones[i].unknown`, the `blanket` value of the file's i-th
/// `[[zones]]` table when the zone did not read it as a link. `zones`
/// starts with the `[[zones]]` tables in file order.
pub(super) fn keep_unread_links(input: &str, zones: &mut [Zone]) {
    if !input.contains(BLANKET_KEY) {
        return;
    }
    let Ok(raw) = toml::from_str::<Raw>(input) else {
        return;
    };
    for (zone, raw) in zones.iter_mut().zip(raw.zones) {
        if let (None, Some(value)) = (&zone.blanket, raw.blanket) {
            zone.unknown.insert_value(BLANKET_KEY, value);
        }
    }
}
