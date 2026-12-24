//! Which side of a relationship with transformation is the assembly's.
//! Files list it either way; see docs/RENDERING_RULES.md, "STEP
//! assemblies".

use std::collections::{BTreeSet, HashMap};

/// Whether each relationship lists the assembly's group first, and how
/// many relationships nothing told (taken as listing the part's first).
///
/// `pairs` holds the two groups of each relationship and, when an assembly
/// usage orders it, that order. A relationship no usage orders follows, in
/// turn: the order most usage-ordered relationships of the file have; the
/// side that holds several distinct partners (an assembly of several
/// parts); the side the file's other multi-part groups are on.
pub(super) fn assembly_first(pairs: &[(u32, u32, Option<bool>)]) -> (Vec<bool>, usize) {
    let known: Vec<bool> = pairs.iter().filter_map(|p| p.2).collect();
    let reversed = known.iter().filter(|&&r| r).count();
    let convention = majority(reversed, known.len() - reversed);
    let shape = Shape::of(pairs.iter().filter(|p| p.2.is_none()));
    let mut unknown = 0;
    let orders = pairs
        .iter()
        .map(|&(g1, g2, by_product)| {
            by_product
                .or(convention)
                .or_else(|| shape.order(g1, g2))
                .unwrap_or_else(|| {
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

/// The distinct partners of each group listed first, and listed second.
struct Shape {
    firsts: HashMap<u32, BTreeSet<u32>>,
    seconds: HashMap<u32, BTreeSet<u32>>,
    file_wide: Option<bool>,
}

impl<'a> Shape {
    fn of(pairs: impl Iterator<Item = &'a (u32, u32, Option<bool>)>) -> Shape {
        let (mut firsts, mut seconds) = (HashMap::new(), HashMap::new());
        for &(g1, g2, _) in pairs {
            firsts.entry(g1).or_insert_with(BTreeSet::new).insert(g2);
            seconds.entry(g2).or_insert_with(BTreeSet::new).insert(g1);
        }
        let several =
            |sides: &HashMap<u32, BTreeSet<u32>>| sides.values().filter(|p| p.len() > 1).count();
        let file_wide = majority(several(&firsts), several(&seconds));
        Shape {
            firsts,
            seconds,
            file_wide,
        }
    }

    fn order(&self, g1: u32, g2: u32) -> Option<bool> {
        let several =
            |sides: &HashMap<u32, BTreeSet<u32>>, g| sides.get(&g).is_some_and(|p| p.len() > 1);
        match (several(&self.firsts, g1), several(&self.seconds, g2)) {
            (true, false) => Some(true),
            (false, true) => Some(false),
            _ => self.file_wide,
        }
    }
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
    fn the_side_with_several_parts_is_the_assembly() {
        let (orders, unknown) = assembly_first(&[(9, 1, None), (9, 2, None), (1, 3, None)]);
        // 9 holds two parts listed first; so does the file, and (1, 3)
        // follows it.
        assert_eq!((orders, unknown), (vec![true, true, true], 0));
        let (orders, _) = assembly_first(&[(1, 9, None), (2, 9, None)]);
        assert_eq!(orders, vec![false, false]);
        // One part placed twice in one assembly tells nothing.
        let (orders, unknown) = assembly_first(&[(1, 9, None), (1, 9, None)]);
        assert_eq!((orders, unknown), (vec![false, false], 2));
    }
}
