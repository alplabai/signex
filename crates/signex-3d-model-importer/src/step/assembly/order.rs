//! Which side of a relationship with transformation is the assembly's.
//! Files list it either way; see docs/RENDERING_RULES.md, "STEP
//! assemblies".

use std::collections::{BTreeSet, HashMap};

/// Whether each relationship lists the assembly's group first, and how
/// many relationships nothing told (taken as listing the part's first).
///
/// `pairs` holds the two groups of each relationship and, when its
/// assembly usage decides it, that order. Every other relationship takes
/// one order for the whole file, as an exporter writes them all alike: the
/// order most usage-decided relationships have, else the side most
/// multi-part groups (several distinct partners) are listed on.
pub(super) fn assembly_first(pairs: &[(u32, u32, Option<bool>)]) -> (Vec<bool>, usize) {
    let known: Vec<bool> = pairs.iter().filter_map(|p| p.2).collect();
    let reversed = known.iter().filter(|&&r| r).count();
    let file_wide = majority(reversed, known.len() - reversed)
        .or_else(|| by_shape(pairs.iter().filter(|p| p.2.is_none())));
    let mut unknown = 0;
    let orders = pairs
        .iter()
        .map(|&(_, _, by_product)| {
            by_product.or(file_wide).unwrap_or_else(|| {
                unknown += 1;
                false
            })
        })
        .collect();
    (orders, unknown)
}

fn majority(first: usize, second: usize) -> Option<bool> {
    match first.cmp(&second) {
        std::cmp::Ordering::Greater => Some(true),
        std::cmp::Ordering::Less => Some(false),
        std::cmp::Ordering::Equal => None,
    }
}

/// Whether the file lists its assemblies first: an assembly of several
/// parts has several distinct partners on its side, and such assemblies
/// outnumber parts shared by several assemblies.
fn by_shape<'a>(pairs: impl Iterator<Item = &'a (u32, u32, Option<bool>)>) -> Option<bool> {
    let (mut firsts, mut seconds) = (HashMap::new(), HashMap::new());
    for &(g1, g2, _) in pairs {
        firsts.entry(g1).or_insert_with(BTreeSet::new).insert(g2);
        seconds.entry(g2).or_insert_with(BTreeSet::new).insert(g1);
    }
    let several =
        |sides: &HashMap<u32, BTreeSet<u32>>| sides.values().filter(|p| p.len() > 1).count();
    majority(several(&firsts), several(&seconds))
}

#[cfg(test)]
mod tests {
    use super::assembly_first;

    #[test]
    fn usage_orders_win_and_set_the_convention() {
        let (orders, unknown) =
            assembly_first(&[(1, 2, Some(true)), (3, 4, None), (5, 6, Some(false))]);
        // One each way: no convention, and nothing else tells for (3, 4).
        assert_eq!((orders, unknown), (vec![true, false, false], 1));
        let (orders, unknown) = assembly_first(&[(1, 2, Some(true)), (3, 4, None)]);
        assert_eq!((orders, unknown), (vec![true, true], 0));
    }

    #[test]
    fn the_side_with_more_multi_part_groups_is_the_assemblies() {
        let (orders, unknown) = assembly_first(&[(9, 1, None), (9, 2, None), (1, 3, None)]);
        assert_eq!((orders, unknown), (vec![true, true, true], 0));
        let (orders, _) = assembly_first(&[(1, 9, None), (2, 9, None)]);
        assert_eq!(orders, vec![false, false]);
        // One part placed twice in one assembly tells nothing.
        let (orders, unknown) = assembly_first(&[(1, 9, None), (1, 9, None)]);
        assert_eq!((orders, unknown), (vec![false, false], 2));
    }

    /// Part first: the root 1 places 2 and 3; 2 places 4 and 5; 3 places
    /// only 4. The part 4 has two partners, but the file's order holds for
    /// its relationships too.
    #[test]
    fn a_part_in_two_assemblies_keeps_the_file_order() {
        let pairs = [
            (2, 1, None),
            (3, 1, None),
            (4, 2, None),
            (5, 2, None),
            (4, 3, None),
        ];
        let (orders, unknown) = assembly_first(&pairs);
        assert_eq!((orders, unknown), (vec![false; 5], 0));
    }
}
