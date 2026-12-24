//! Which side of a relationship with transformation is the assembly's.
//! Files list it either way; see docs/RENDERING_RULES.md, "STEP
//! assemblies".

/// Whether each relationship lists the assembly's group first; `None` when
/// nothing decides it (then the standard order holds: the part's first).
///
/// `pairs` holds the two groups of each relationship and, when its
/// assembly usage decides it, that order. Every other relationship takes
/// the order most usage-decided relationships of the file have, as an
/// exporter writes them all alike.
pub(super) fn assembly_first(pairs: &[(u32, u32, Option<bool>)]) -> Vec<Option<bool>> {
    let reversed = pairs.iter().filter(|p| p.2 == Some(true)).count();
    let standard = pairs.iter().filter(|p| p.2 == Some(false)).count();
    let file_wide = match reversed.cmp(&standard) {
        std::cmp::Ordering::Greater => Some(true),
        std::cmp::Ordering::Less => Some(false),
        std::cmp::Ordering::Equal => None,
    };
    pairs.iter().map(|p| p.2.or(file_wide)).collect()
}

#[cfg(test)]
mod tests {
    use super::assembly_first;

    #[test]
    fn usage_orders_win_and_set_the_file_order() {
        let orders = assembly_first(&[(1, 2, Some(true)), (3, 4, None), (5, 6, Some(false))]);
        // One each way: nothing decides (3, 4).
        assert_eq!(orders, vec![Some(true), None, Some(false)]);
        let orders = assembly_first(&[(1, 2, Some(true)), (3, 4, None)]);
        assert_eq!(orders, vec![Some(true), Some(true)]);
    }

    /// Without usage nothing is guessed from the graph: the root 1 places
    /// 2 and 3, 2 places 4 and 5, 3 places only 4 (part first).
    #[test]
    fn without_usage_nothing_decides_the_order() {
        let pairs = [
            (2, 1, None),
            (3, 1, None),
            (4, 2, None),
            (5, 2, None),
            (4, 3, None),
        ];
        assert_eq!(assembly_first(&pairs), vec![None; 5]);
    }
}
