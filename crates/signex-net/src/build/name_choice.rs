//! Which spelling a net shows when its names differ only by surrounding
//! whitespace (#3682): the unpadded one. Rule: `docs/NET_NAMING.md`, "Which
//! name wins".

use super::name_outranks;

/// The spelling of `text`'s join key among `among` when `text` is padded
/// and `among` holds the key itself: `VCC` for `" VCC "` beside `VCC`.
/// `None` for an unpadded `text`, or when no unpadded twin is there.
pub(crate) fn unpadded_twin<'a>(
    text: &str,
    key: &str,
    among: impl IntoIterator<Item = &'a str>,
) -> Option<&'a str> {
    if text == key {
        return None;
    }
    among.into_iter().find(|s| *s == key)
}

/// `chosen`, or its unpadded twin among `among` (all of one priority): the
/// name a net named only by power ports shows when it is picked by port
/// order, not by `net_name_choice` (#3682).
pub fn unpadded_or<'a>(chosen: &'a str, among: impl IntoIterator<Item = &'a str>) -> &'a str {
    let key = signex_types::schematic::net_join_key(chosen).unwrap_or(chosen);
    unpadded_twin(chosen, key, among).unwrap_or(chosen)
}

/// The name a net shows, as an index into `names` of `(priority, text, join
/// key)`, or `None` for no names. A padded spelling gives way when a name of
/// the same priority spells its key unpadded; over the rest the #1060 order
/// applies: the higher priority, then the smallest text in byte order. The
/// answer is a function of the set, never of its order.
pub(crate) fn net_name_choice(names: &[(u8, &str, &str)]) -> Option<usize> {
    let gives_way = |&(p, text, key): &(u8, &str, &str)| {
        let same_rank = names.iter().filter(|n| n.0 == p && n.2 == key);
        unpadded_twin(text, key, same_rank.map(|n| n.1)).is_some()
    };
    let mut best: Option<usize> = None;
    for (at, name) in names.iter().enumerate() {
        if gives_way(name) {
            continue;
        }
        if name_outranks(name.0, name.1, best.map(|b| (names[b].0, names[b].1))) {
            best = Some(at);
        }
    }
    best
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pick<'a>(names: &[(u8, &'a str, &'a str)]) -> Option<&'a str> {
        net_name_choice(names).map(|at| names[at].1)
    }

    #[test]
    fn the_unpadded_spelling_of_one_key_wins_in_either_order() {
        let a = [(2, " VCC ", "VCC"), (2, "VCC", "VCC")];
        let b = [(2, "VCC", "VCC"), (2, " VCC ", "VCC")];
        assert_eq!(pick(&a), Some("VCC"));
        assert_eq!(pick(&b), Some("VCC"));
    }

    #[test]
    fn kind_still_comes_first_and_other_keys_keep_byte_order() {
        // A padded Power name outranks an unpadded Global one.
        assert_eq!(
            pick(&[(3, " VCC ", "VCC"), (2, "VCC", "VCC")]),
            Some(" VCC ")
        );
        // " VCC " gives way to VCC, then VCA beats VCC by byte order.
        let names = [(2, " VCC ", "VCC"), (2, "VCC", "VCC"), (2, "VCA", "VCA")];
        assert_eq!(pick(&names), Some("VCA"));
    }

    #[test]
    fn an_all_padded_net_keeps_its_padding() {
        assert_eq!(
            pick(&[(2, "VCC ", "VCC"), (2, " VCC", "VCC")]),
            Some(" VCC")
        );
        assert_eq!(pick(&[]), None);
    }
}
