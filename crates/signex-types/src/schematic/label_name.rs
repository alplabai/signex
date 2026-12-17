//! When a label's text (or a power port's value) names a net, and the key
//! same-named labels join by.

/// The net name `text` gives, or `None` when it is empty or only whitespace:
/// such a label names no net and joins nothing (#3676). A non-blank name is
/// returned unchanged, padding included; joins go by [`net_join_key`]. The
/// one predicate for: `signex-net` joins and net names, the wire and
/// placement intent check, and the ERC rules NetMultipleNames,
/// MissingPowerFlag, PowerPortShort, NetLabelConflict,
/// SheetPinDirectionConflict, PinsTouchNotConnected, the net summary and
/// the ERC blank-label check (`unnamed_label`, #3665).
pub fn net_label_name(text: &str) -> Option<&str> {
    (!text.trim().is_empty()).then_some(text)
}

/// The key a label, power port, sheet port or sheet pin joins by: its text
/// without surrounding whitespace, or `None` when it is blank (#3676). Inner
/// spaces stay significant, so `" VCC "` and `"VCC"` share a key while
/// `"TX _CH1"` and `"TX_CH1"` do not (#3682). Joins and lookups read the
/// key; the stored text keeps its padding.
pub fn net_join_key(text: &str) -> Option<&str> {
    let trimmed = text.trim();
    (!trimmed.is_empty()).then_some(trimmed)
}

/// [`net_join_key`], or `text` itself when it is blank: the key a name
/// that is already known to name a net is compared by.
pub fn join_key_or_self(text: &str) -> &str {
    net_join_key(text).unwrap_or(text)
}

/// Whether two net names are one name for a join or a lookup by name (a net
/// class member, a waiver, a rule's net): equal [`net_join_key`]s.
pub fn same_net_name(a: &str, b: &str) -> bool {
    net_join_key(a) == net_join_key(b)
}

#[cfg(test)]
mod tests {
    use super::{net_join_key, net_label_name, same_net_name};

    #[test]
    fn blank_text_names_no_net_and_padding_is_kept() {
        assert_eq!(net_label_name(""), None);
        assert_eq!(net_label_name(" \t "), None);
        assert_eq!(net_label_name(" VCC "), Some(" VCC "));
        assert_eq!(net_label_name("GND"), Some("GND"));
    }

    #[test]
    fn the_join_key_drops_surrounding_whitespace_only() {
        assert_eq!(net_join_key(" VCC "), Some("VCC"));
        assert_eq!(net_join_key("\tVCC"), Some("VCC"));
        assert_eq!(net_join_key("TX _CH1"), Some("TX _CH1"));
        assert_eq!(net_join_key(" \t "), None);
        assert!(same_net_name(" VCC ", "VCC"));
        assert!(!same_net_name("TX _CH1", "TX_CH1"));
    }
}
