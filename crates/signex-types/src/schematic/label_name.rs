//! When a label's text (or a power port's value) names a net.

/// The net name `text` gives, or `None` when it is empty or only whitespace:
/// such a label names no net and joins nothing (#3676). A non-blank name is
/// returned unchanged, padding included, so `" VCC "` and `"VCC"` stay two
/// names. Connectivity (`signex-net`) and the ERC `unnamed_label` check both
/// decide with this one predicate.
pub fn net_label_name(text: &str) -> Option<&str> {
    (!text.trim().is_empty()).then_some(text)
}

#[cfg(test)]
mod tests {
    use super::net_label_name;

    #[test]
    fn blank_text_names_no_net_and_padding_is_kept() {
        assert_eq!(net_label_name(""), None);
        assert_eq!(net_label_name(" \t "), None);
        assert_eq!(net_label_name(" VCC "), Some(" VCC "));
        assert_eq!(net_label_name("GND"), Some("GND"));
    }
}
