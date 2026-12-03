//! The Annotate Example line's designators (#3457): what a new R, C and U on
//! each numbering unit would be numbered, from the counters a run starts
//! from, so it reads R43 where R1 to R42 exist and PWR_R6 after PWR_R5.

use std::collections::HashMap;

use signex_types::designator::{NumberBlocks, SheetPrefixes, counted_prefix};

/// The classes the Example line names, as the mockup does.
const EXAMPLE_CLASSES: [&str; 3] = ["R", "C", "U"];

/// Per unit, "R43, C4, U1": each class's next number from `seed` (the
/// highest held per counted prefix), the unit's page block when `blocks` is
/// given, and the unit's sheet prefix under the sheet prefix scheme. `None`
/// for a unit with no block, or a counter at its limit.
pub(super) fn unit_examples(
    seed: &HashMap<String, u32>,
    blocks: Option<&NumberBlocks>,
    prefixes: Option<&SheetPrefixes>,
    units: usize,
) -> Vec<Option<String>> {
    (0..units)
        .map(|unit| {
            let firsts = EXAMPLE_CLASSES
                .iter()
                .map(|class| first_of(seed, blocks, prefixes, unit, class))
                .collect::<Option<Vec<_>>>()?;
            Some(firsts.join(", "))
        })
        .collect()
}

/// The designator a new `class` part on `unit` gets first.
fn first_of(
    seed: &HashMap<String, u32>,
    blocks: Option<&NumberBlocks>,
    prefixes: Option<&SheetPrefixes>,
    unit: usize,
    class: &str,
) -> Option<String> {
    if let Some(blocks) = blocks {
        let number = blocks.issue(unit, class, &mut HashMap::new()).ok()?;
        return Some(format!("{class}{number}"));
    }
    let prefix = match prefixes {
        Some(prefixes) => counted_prefix(prefixes.of_unit(unit), class),
        None => class.to_owned(),
    };
    let number = seed.get(&prefix).copied().unwrap_or(0).checked_add(1)?;
    Some(format!("{prefix}{number}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use signex_types::designator::{NumberingScheme, seed_counted_prefixes};

    /// Continuous: one past the highest the project holds.
    #[test]
    fn continuous_examples_follow_the_highest_number_held() {
        let refs: Vec<String> = (1..=42).map(|n| format!("R{n}")).collect();
        let mut held: Vec<&str> = refs.iter().map(String::as_str).collect();
        held.push("C3");
        let seed = seed_counted_prefixes(held, None);
        assert_eq!(
            unit_examples(&seed, None, None, 1),
            [Some("R43, C4, U1".to_owned())]
        );
    }

    /// Sheet prefix: the unit's own prefix and counter; a unit without one
    /// numbers on the plain counters.
    #[test]
    fn sheet_prefix_examples_follow_the_prefix_counter() {
        let prefixes = SheetPrefixes::new(["PWR".to_owned()])
            .with_units(vec!["PWR".to_owned(), String::new()]);
        let seed = seed_counted_prefixes(["PWR_R5", "R9"], Some(&prefixes));
        assert_eq!(
            unit_examples(&seed, None, Some(&prefixes), 2),
            [
                Some("PWR_R6, PWR_C1, PWR_U1".to_owned()),
                Some("R10, C1, U1".to_owned())
            ]
        );
    }

    /// Page scheme: the next free number of the unit's block; a unit with no
    /// block has no example.
    #[test]
    fn page_examples_follow_the_block() {
        let blocks = NumberBlocks::new(NumberingScheme::PageHundreds, &[Some(2), None], ["R201"])
            .unwrap()
            .unwrap();
        assert_eq!(
            unit_examples(&HashMap::new(), Some(&blocks), None, 2),
            [Some("R202, C201, U201".to_owned()), None]
        );
    }
}
