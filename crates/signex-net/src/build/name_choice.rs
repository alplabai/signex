//! Which spelling a net shows when its names differ only by surrounding
//! whitespace (#3682). Rule: `docs/NET_NAMING.md`, "Which name wins".

use signex_types::schematic::join_key_or_self;

use super::name_outranks;

/// The spelling of `key` among `among` when `chosen` is padded and `among`
/// holds the key itself unpadded: `VCC` for a chosen `" VCC "` beside `VCC`.
/// `None` for an unpadded `chosen`, or when no unpadded twin is there.
fn unpadded_twin<'a>(
    chosen: &str,
    key: &str,
    among: impl IntoIterator<Item = &'a str>,
) -> Option<&'a str> {
    if chosen == key {
        return None;
    }
    among.into_iter().find(|s| *s == key)
}

/// `chosen`, or its unpadded twin among `among` (names of the same kind):
/// the one step the #3682 ruling adds after a net's name is chosen, used
/// alone where the choice is by port order (`net_signatures`, the
/// incremental derive) and by `net_name_choice` after the #1060 order.
pub fn unpadded_or<'a>(chosen: &'a str, among: impl IntoIterator<Item = &'a str>) -> &'a str {
    unpadded_twin(chosen, join_key_or_self(chosen), among).unwrap_or(chosen)
}

/// The name a net shows, as an index into `names` of `(priority, text, join
/// key)`, or `None` for no names. The #1060 order picks the winner, as it
/// always has: the higher priority, then the smallest text in byte order.
/// When the winner is padded and a name of the same priority spells its key
/// unpadded, that name shows instead. So the shown key is always the
/// winner's, and the answer is a function of the set, never of its order.
pub(crate) fn net_name_choice(names: &[(u8, &str, &str)]) -> Option<usize> {
    let mut best: Option<usize> = None;
    for (at, name) in names.iter().enumerate() {
        if name_outranks(name.0, name.1, best.map(|b| (names[b].0, names[b].1))) {
            best = Some(at);
        }
    }
    let (p, text, key) = names[best?];
    let same_rank = names.iter().filter(|n| n.0 == p && n.2 == key);
    let twin = unpadded_twin(text, key, same_rank.map(|n| n.1));
    let twin_at = twin.and_then(|t| names.iter().position(|n| n.0 == p && n.1 == t));
    twin_at.or(best)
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
        // #1060 picks " VCC " over VCA by byte order, as on trunk; the net
        // then shows its unpadded twin VCC, so the shown key stays VCC.
        let names = [(2, " VCC ", "VCC"), (2, "VCC", "VCC"), (2, "VCA", "VCA")];
        assert_eq!(pick(&names), Some("VCC"));
        // An unpadded winner stays: VCA beats "VCC " by byte order.
        let names = [(2, "VCC ", "VCC"), (2, "VCC", "VCC"), (2, "VCA", "VCA")];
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

    #[test]
    fn the_port_order_step_is_the_same_twin_rule() {
        assert_eq!(unpadded_or(" VCC ", [" VCC ", "VCC"]), "VCC");
        assert_eq!(unpadded_or(" VCC ", [" VCC ", "VCC "]), " VCC ");
        assert_eq!(unpadded_or("VCA", ["VCA", "VCC"]), "VCA");
    }
}
