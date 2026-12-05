//! Pin Map "Match by name" (#3507): pair each symbol pin with the footprint
//! pad whose number reads as the pin's name.
//!
//! Exact matches are for the caller to apply; near matches are only
//! suggested, and a name that points at several pins or pads is reported,
//! never guessed. The rule set and its order are written down in
//! `docs/USER_GUIDE.md`, "The component editor".

use std::collections::BTreeSet;

use crate::component::PinPadOverride;

/// Characters a near match ignores, and the ones that end a name segment.
const SEPARATORS: [char; 4] = ['_', '-', '.', '/'];

/// The outcome of [`match_pins_by_name`]. Pins are named by their number and
/// listed in the symbol's pin order.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct NameMatch {
    /// Pins whose name equals exactly one pad's, a pad no other pin stays
    /// on: the override each gets. Only pins whose pad changes are listed.
    pub exact: Vec<PinPadOverride>,
    /// Pins already on the pad their name equals.
    pub in_place: Vec<String>,
    /// Overrides the user typed that the run left as they were.
    pub kept: Vec<PinPadOverride>,
    /// Near matches, offered and not applied.
    pub suggestions: Vec<PinPadSuggestion>,
    /// Names that point at more than one pin or pad, or at a pad another
    /// pin stays on.
    pub ambiguous: Vec<AmbiguousName>,
    /// Pins that land on no pad once the exact matches are applied.
    pub left: Vec<String>,
}

impl NameMatch {
    /// Did the run find nothing to apply?
    pub fn changes_nothing(&self) -> bool {
        self.exact.is_empty()
    }

    /// Take the suggestion for `pin` out of the run, if one waits. The run
    /// was made against an older map, so the suggestion is returned only
    /// while no other of `pins` (numbers) is on its pad under `overrides`;
    /// otherwise it moves to `ambiguous` as [`Ambiguity::SuggestionTaken`]
    /// and `None` is returned, so an Accept never puts two pins on one pad.
    pub fn take_suggestion(
        &mut self,
        pin: &str,
        pins: &[&str],
        overrides: &[PinPadOverride],
    ) -> Option<PinPadSuggestion> {
        let at = self.suggestions.iter().position(|s| s.pin == pin)?;
        let suggestion = self.suggestions.remove(at);
        let others = pins_on_pad(pins, overrides, &suggestion.pad, pin);
        if others.is_empty() {
            return Some(suggestion);
        }
        let mut involved = vec![suggestion.pin];
        involved.extend(others);
        self.ambiguous.push(AmbiguousName {
            name: suggestion.name,
            pins: involved,
            pads: vec![suggestion.pad],
            why: Ambiguity::SuggestionTaken,
        });
        None
    }
}

/// The pins of `pins` other than `except` that are on `pad` under
/// `overrides` (a pin with no override is on the pad of its own number),
/// each once, in `pins` order.
fn pins_on_pad(
    pins: &[&str],
    overrides: &[PinPadOverride],
    pad: &str,
    except: &str,
) -> Vec<String> {
    let mut on: Vec<String> = Vec::new();
    for &number in pins {
        let is_on = PinPadOverride::pad_for_pin(overrides, number).0 == pad;
        if number != except && is_on && !on.iter().any(|p| p == number) {
            on.push(number.to_string());
        }
    }
    on
}

/// A near match offered for one pin.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PinPadSuggestion {
    /// The symbol pin's number.
    pub pin: String,
    /// The symbol pin's name.
    pub name: String,
    /// The pad number offered.
    pub pad: String,
    pub why: NearMatch,
}

/// Why a pad is near a pin's name, strongest first. Each rule compares the
/// names with case and whitespace ignored.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum NearMatch {
    /// Equal once `_ - . /` are dropped (`V_BUS` and `VBUS`).
    Punctuation,
    /// Equal once leading zeros of each number are dropped (`PA01` and `PA1`).
    LeadingZero,
    /// One is the other followed by a separator and more (`SBU1_A` and
    /// `SBU1`).
    Prefix,
    /// The shorter (two characters or more) starts with the same letter, its
    /// characters appear in order in the longer, and both carry the same
    /// digits (`SH` and `SHIELD`, `GND` and `GROUND`).
    Abbreviation,
}

/// A name that points at more than one pin or pad.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AmbiguousName {
    /// The pin name in question, or for [`Ambiguity::SharedNearPad`] the pad.
    pub name: String,
    /// The pins involved, by number.
    pub pins: Vec<String>,
    /// The pads involved.
    pub pads: Vec<String>,
    pub why: Ambiguity,
}

/// Why a name is not matched.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ambiguity {
    /// Several pins carry a name a pad has.
    SharedPinName,
    /// Several pads have the pin's name (differing in case or spacing).
    SeveralPads,
    /// Several pads are equally near the pin's name.
    SeveralNearPads,
    /// One pad is the near match of several pins.
    SharedNearPad,
    /// The pin's name equals one pad, but another pin stays on that pad.
    /// `pins` lists the pin first, then the pins on the pad.
    PadTaken,
    /// The pin's suggestion was accepted after another pin was put on its
    /// pad, so it was not applied. `pins` lists the pin first, then the
    /// pins on the pad.
    SuggestionTaken,
}

/// An exact match held until no other pin is known to stay on its pad.
struct Proposal<'p> {
    /// The pin's index in the run's pin-to-pad list.
    slot: usize,
    number: &'p str,
    name: &'p str,
    pad: String,
    /// The pad the pin stays on if the match is not applied.
    current: String,
}

/// Match `pins` (number, name) to `pads` (pad numbers; a number repeated on
/// several pads is one pad identifier) by name. A pin with an override in
/// `overrides` keeps it unless `replace_overrides`; a replaced override only
/// changes where the pin's name has an exact match.
pub fn match_pins_by_name(
    pins: &[(&str, &str)],
    pads: &[&str],
    overrides: &[PinPadOverride],
    replace_overrides: bool,
) -> NameMatch {
    let pad_ids = distinct_pads(pads);
    let mut out = NameMatch::default();
    let mut shared: Vec<AmbiguousName> = Vec::new();
    // The pad each pin is on after the run, and the pins still open for a
    // near match.
    let mut after: Vec<(&str, String)> = Vec::new();
    let mut open: Vec<Open<'_>> = Vec::new();
    let mut proposed: Vec<Proposal<'_>> = Vec::new();
    for &(number, name) in pins {
        let (current, is_override) = PinPadOverride::pad_for_pin(overrides, number);
        let key = name_key(name);
        let exact: Vec<&str> = key.as_ref().map_or_else(Vec::new, |k| {
            pad_ids
                .iter()
                .copied()
                .filter(|p| name_key(p).as_ref() == Some(k))
                .collect()
        });
        let named_alike =
            key.is_some() && pins.iter().filter(|(_, n)| name_key(n) == key).count() > 1;
        let unique = match exact.as_slice() {
            [pad] if !named_alike => Some(*pad),
            _ => None,
        };
        if unique == Some(current) {
            out.in_place.push(number.to_string());
            after.push((number, current.to_string()));
            continue;
        }
        if is_override && (!replace_overrides || unique.is_none()) {
            out.kept.push(PinPadOverride::new(number, current));
            after.push((number, current.to_string()));
            continue;
        }
        if let Some(pad) = unique {
            proposed.push(Proposal {
                slot: after.len(),
                number,
                name,
                pad: pad.to_string(),
                current: current.to_string(),
            });
            after.push((number, pad.to_string()));
            continue;
        }
        after.push((number, current.to_string()));
        if exact.is_empty() {
            if let Some(key) = key
                && !pad_ids.contains(&current)
            {
                open.push((number, name, key));
            }
        } else if named_alike {
            add_shared(&mut shared, name, number, &exact);
        } else {
            out.ambiguous.push(AmbiguousName {
                name: name.to_string(),
                pins: vec![number.to_string()],
                pads: exact.iter().map(|p| p.to_string()).collect(),
                why: Ambiguity::SeveralPads,
            });
        }
    }
    shared.append(&mut out.ambiguous);
    out.ambiguous = shared;
    apply_untaken(&mut out, proposed, &mut after);
    settle(&mut out, &pad_ids, &after, &open);
    out
}

/// Apply each exact match whose pad no other pin is on once the run is
/// done. A match whose pad is taken is reported, never applied, and its pin
/// stays where it was, which can take another match's pad in turn.
/// `after` is each pin's pad with every match applied; it is left with the
/// applied ones only.
fn apply_untaken(
    out: &mut NameMatch,
    mut proposed: Vec<Proposal<'_>>,
    after: &mut [(&str, String)],
) {
    let mut taken: Vec<(Proposal<'_>, Vec<String>)> = Vec::new();
    while let Some(i) = proposed
        .iter()
        .position(|p| !others_on(after, p.slot, &p.pad).is_empty())
    {
        let p = proposed.remove(i);
        let others = others_on(after, p.slot, &p.pad);
        after[p.slot].1.clone_from(&p.current);
        taken.push((p, others));
    }
    taken.sort_by_key(|(p, _)| p.slot);
    out.exact = proposed
        .iter()
        .map(|p| PinPadOverride::new(p.number, p.pad.as_str()))
        .collect();
    out.ambiguous.extend(taken.into_iter().map(|(p, others)| {
        let mut pins = vec![p.number.to_string()];
        pins.extend(others);
        AmbiguousName {
            name: p.name.to_string(),
            pins,
            pads: vec![p.pad],
            why: Ambiguity::PadTaken,
        }
    }));
}

/// The pins other than the one at `slot` that are on `pad`.
fn others_on(after: &[(&str, String)], slot: usize, pad: &str) -> Vec<String> {
    after
        .iter()
        .enumerate()
        .filter(|(j, (_, on))| *j != slot && on == pad)
        .map(|(_, (pin, _))| pin.to_string())
        .collect()
}

/// Offer the open pins the pads nobody is on, and list the pins that land
/// on no pad. `after` is each pin's pad once the exact matches are applied.
fn settle(out: &mut NameMatch, pad_ids: &[&str], after: &[(&str, String)], open: &[Open<'_>]) {
    let taken: BTreeSet<&str> = after.iter().map(|(_, pad)| pad.as_str()).collect();
    let free: Vec<&str> = pad_ids
        .iter()
        .copied()
        .filter(|p| !taken.contains(p))
        .collect();
    suggest(out, open, &free);
    out.left = after
        .iter()
        .filter(|(_, pad)| !pad_ids.contains(&pad.as_str()))
        .map(|(pin, _)| pin.to_string())
        .collect();
}

/// A pin open for a near match: its number, its name and its name's key.
type Open<'p> = (&'p str, &'p str, String);

/// Pad numbers once each, in first-seen order; a blank one is no pad.
fn distinct_pads<'p>(pads: &[&'p str]) -> Vec<&'p str> {
    let mut seen = BTreeSet::new();
    pads.iter()
        .copied()
        .filter(|p| !p.trim().is_empty() && seen.insert(*p))
        .collect()
}

/// Add pin `number` to the shared-name report of `name`.
fn add_shared(shared: &mut Vec<AmbiguousName>, name: &str, number: &str, pads: &[&str]) {
    let key = name_key(name);
    if let Some(entry) = shared.iter_mut().find(|a| name_key(&a.name) == key) {
        entry.pins.push(number.to_string());
        return;
    }
    shared.push(AmbiguousName {
        name: name.to_string(),
        pins: vec![number.to_string()],
        pads: pads.iter().map(|p| p.to_string()).collect(),
        why: Ambiguity::SharedPinName,
    });
}

/// Offer each open pin the free pad nearest its name: the strongest rule
/// that finds any pad must find exactly one, and that pad must be no other
/// pin's near match.
fn suggest(out: &mut NameMatch, open: &[Open<'_>], free: &[&str]) {
    let mut offered: Vec<PinPadSuggestion> = Vec::new();
    for (number, name, key) in open {
        let near: Vec<(NearMatch, &str)> = free
            .iter()
            .filter_map(|pad| {
                let pad_key = name_key(pad)?;
                near_rule(key, &pad_key).map(|why| (why, *pad))
            })
            .collect();
        let Some(best) = near.iter().map(|(why, _)| *why).min() else {
            continue;
        };
        let pads: Vec<&str> = near
            .iter()
            .filter(|(why, _)| *why == best)
            .map(|(_, pad)| *pad)
            .collect();
        if let [pad] = pads.as_slice() {
            offered.push(PinPadSuggestion {
                pin: number.to_string(),
                name: name.to_string(),
                pad: pad.to_string(),
                why: best,
            });
        } else {
            out.ambiguous.push(AmbiguousName {
                name: name.to_string(),
                pins: vec![number.to_string()],
                pads: pads.iter().map(|p| p.to_string()).collect(),
                why: Ambiguity::SeveralNearPads,
            });
        }
    }
    for suggestion in &offered {
        let rivals: Vec<&PinPadSuggestion> =
            offered.iter().filter(|s| s.pad == suggestion.pad).collect();
        if rivals.len() == 1 {
            out.suggestions.push(suggestion.clone());
        } else if !out
            .ambiguous
            .iter()
            .any(|a| a.why == Ambiguity::SharedNearPad && a.pads.first() == Some(&suggestion.pad))
        {
            out.ambiguous.push(AmbiguousName {
                name: suggestion.pad.clone(),
                pins: rivals.iter().map(|s| s.pin.clone()).collect(),
                pads: vec![suggestion.pad.clone()],
                why: Ambiguity::SharedNearPad,
            });
        }
    }
}

/// A name as the matcher compares it: whitespace dropped, upper case.
/// `None` for no name (blank, or the `~` placeholder).
fn name_key(name: &str) -> Option<String> {
    let key: String = name
        .chars()
        .filter(|c| !c.is_whitespace())
        .flat_map(char::to_uppercase)
        .collect();
    (!key.is_empty() && key != "~").then_some(key)
}

/// The strongest rule that finds `pad` near `pin` (both [`name_key`]s), if
/// any. Equal keys are an exact match, not a near one.
fn near_rule(pin: &str, pad: &str) -> Option<NearMatch> {
    if pin == pad {
        return None;
    }
    let (p, q) = (without_separators(pin), without_separators(pad));
    if p.is_empty() || q.is_empty() {
        return None;
    }
    if p == q {
        return Some(NearMatch::Punctuation);
    }
    if without_leading_zeros(&p) == without_leading_zeros(&q) {
        return Some(NearMatch::LeadingZero);
    }
    if is_segment_prefix(pin, pad) || is_segment_prefix(pad, pin) {
        return Some(NearMatch::Prefix);
    }
    if is_abbreviation(&p, &q) || is_abbreviation(&q, &p) {
        return Some(NearMatch::Abbreviation);
    }
    None
}

fn without_separators(key: &str) -> String {
    key.chars().filter(|c| !SEPARATORS.contains(c)).collect()
}

/// `key` with each number's leading zeros dropped; a lone `0` stays.
fn without_leading_zeros(key: &str) -> String {
    let chars: Vec<char> = key.chars().collect();
    let mut out = String::with_capacity(key.len());
    for (i, &c) in chars.iter().enumerate() {
        let in_number = out.ends_with(|d: char| d.is_ascii_digit());
        let more_digits = chars.get(i + 1).is_some_and(char::is_ascii_digit);
        if c == '0' && !in_number && more_digits {
            continue;
        }
        out.push(c);
    }
    out
}

/// Is `long` the name `short` followed by a separator and more?
fn is_segment_prefix(short: &str, long: &str) -> bool {
    long.len() > short.len()
        && long.starts_with(short)
        && long[short.len()..].starts_with(SEPARATORS)
}

/// Is `short` an abbreviation of `long` ([`NearMatch::Abbreviation`])?
fn is_abbreviation(short: &str, long: &str) -> bool {
    let digits = |s: &str| -> String { s.chars().filter(char::is_ascii_digit).collect() };
    if short.chars().count() < 2 || short.len() >= long.len() {
        return false;
    }
    if short.chars().next() != long.chars().next() || digits(short) != digits(long) {
        return false;
    }
    let mut rest = long.chars();
    short.chars().all(|c| rest.any(|l| l == c))
}

#[cfg(test)]
#[path = "pin_name_match_tests.rs"]
mod tests;
