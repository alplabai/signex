//! The duplicate pin number rule of a symbol (#2748): a number may appear
//! once per body style. The normal and the De Morgan body reuse the same
//! numbers, so a number on both is fine; twice on one body is not. A common
//! pin (`BODY_COMMON`) is on both bodies, so it clashes with a pin of the
//! same number on either.

use std::collections::HashMap;

use super::{BODY_ALTERNATE, BODY_COMMON, BODY_NORMAL};

/// The bodies a pin with `body_style` is drawn on. A tag that names no body (refused on load) stands for a body of its own.
fn bodies_of(body_style: u8) -> Vec<u8> {
    if body_style == BODY_COMMON {
        vec![BODY_NORMAL, BODY_ALTERNATE]
    } else {
        vec![body_style]
    }
}

/// For each `(number, body_style)` pin, in order: whether another pin has
/// the same trimmed number on a body this pin is on. Pins of every part
/// count. An empty number is never a duplicate (callers flag it apart).
pub fn duplicate_pin_numbers<'a>(pins: impl IntoIterator<Item = (&'a str, u8)>) -> Vec<bool> {
    let pins: Vec<(&str, u8)> = pins.into_iter().map(|(n, b)| (n.trim(), b)).collect();
    let mut seen: HashMap<(u8, &str), usize> = HashMap::new();
    for &(number, body_style) in &pins {
        if number.is_empty() {
            continue;
        }
        for body in bodies_of(body_style) {
            *seen.entry((body, number)).or_default() += 1;
        }
    }
    pins.iter()
        .map(|&(number, body_style)| {
            !number.is_empty()
                && bodies_of(body_style)
                    .into_iter()
                    .any(|body| seen.get(&(body, number)).is_some_and(|n| *n > 1))
        })
        .collect()
}
