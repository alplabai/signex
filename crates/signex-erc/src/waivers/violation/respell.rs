//! A net waiver saved under another spelling of its net's name (#3682).
//!
//! A net-level waiver names its net as shown (`net:<name>@<sheet>`) and
//! hashes that name into its fingerprint. Names that differ only by
//! surrounding whitespace are one net, and the shown spelling of a net can
//! change (`" VCC "` before #3682, `VCC` after), so a waiver saved under one
//! spelling is the same waiver for the other: it is matched by join key and
//! its fingerprint is checked with the spelling it was saved under.

use signex_types::project::ErcWaiver;
use signex_types::schematic::join_key_or_self;

use super::{WaiverKey, fingerprint_of};

/// The `(name, sheet)` of a `net:<name>@<sheet>` identity object.
fn net_object(object: &str) -> Option<(&str, &str)> {
    object.strip_prefix("net:")?.rsplit_once('@')
}

/// Whether two identity objects are one: equal, or the same sheet's net
/// spelled two ways with one join key. An all-padded spelling is its own
/// key, so it matches itself as before.
fn same_object(saved: &str, found: &str) -> bool {
    if saved == found {
        return true;
    }
    match (net_object(saved), net_object(found)) {
        (Some((a, at)), Some((b, bt))) => at == bt && join_key_or_self(a) == join_key_or_self(b),
        _ => false,
    }
}

/// Whether `waiver` is the finding (`rule_id`, `objects`) with its net
/// spelled another way (or exactly the same).
pub(super) fn same_identity_respelled(
    waiver: &ErcWaiver,
    rule_id: &str,
    objects: &[String],
) -> bool {
    waiver.rule_id == rule_id
        && waiver.objects.len() == objects.len()
        && (waiver.objects.iter().zip(objects)).all(|(s, f)| same_object(s, f))
}

/// The complete waiver of `waivers` whose identity is exactly `key`'s.
pub(super) fn exact_waiver(waivers: &[ErcWaiver], key: &WaiverKey) -> Option<usize> {
    (waivers.iter()).position(|w| w.is_complete() && w.same_identity(&key.rule_id, &key.objects))
}

/// The complete waiver of `waivers` whose identity is `key`'s with the net
/// spelled another way, leaving out the waivers in `taken` (matched exactly
/// by a finding of the run): two nets of one sheet can share a key without
/// joining (hierarchical `" X"` and `X`).
pub(super) fn respelled_waiver<'w>(
    waivers: &'w [ErcWaiver],
    key: &WaiverKey,
    taken: &std::collections::BTreeSet<usize>,
) -> Option<(usize, &'w ErcWaiver)> {
    (waivers.iter().enumerate()).find(|(i, w)| {
        !taken.contains(i)
            && w.is_complete()
            && same_identity_respelled(w, &key.rule_id, &key.objects)
    })
}

/// Whether `waiver`'s fingerprint is `key`'s: equal, or `key`'s content
/// hashed with the net spelled as the waiver saved it.
pub(super) fn fingerprint_holds(waiver: &ErcWaiver, key: &WaiverKey) -> bool {
    if waiver.fingerprint == key.fingerprint {
        return true;
    }
    let Some(tail) = &key.net_tail else {
        return false;
    };
    let saved = waiver.objects.iter().find_map(|o| net_object(o));
    saved.is_some_and(|(name, _)| {
        fingerprint_of(&key.rule_id, Some(name), tail) == waiver.fingerprint
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_net_object_matches_another_spelling_of_its_net_only() {
        assert!(same_object("net: VCC @s1", "net:VCC@s1"));
        assert!(same_object("net: VCC @s1", "net: VCC @s1"));
        assert!(!same_object("net: VCC @s1", "net:VCC@s2"));
        assert!(!same_object("net:VDD@s1", "net:VCC@s1"));
        assert!(!same_object("net:TX _CH1@s1", "net:TX_CH1@s1"));
    }
}
