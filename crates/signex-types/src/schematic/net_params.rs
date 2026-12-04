//! Name/value parameters of a net (#3482). A sheet keeps them per net name in
//! `SchematicSheet::net_parameters`, saved in `[extras.sheet.net_parameters]`
//! under `snxsch/1.11` (`docs/FORMAT_VERSIONS.md`). A net spans sheets by its
//! name, so a project reads the lists of every sheet through
//! `signex_net::net_parameter_rows`.

use serde::{Deserialize, Serialize};

/// One parameter of a net.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NetParameter {
    pub name: String,
    pub value: String,
}

impl NetParameter {
    /// Whether `name` can name a parameter: not blank, no space at either
    /// end, no control character.
    pub fn is_valid_name(name: &str) -> bool {
        !name.is_empty() && name.trim() == name && !name.chars().any(char::is_control)
    }

    /// Whether `value` can be stored: any text without a control character,
    /// blank included.
    pub fn is_valid_value(value: &str) -> bool {
        !value.chars().any(char::is_control)
    }
}

/// Add the rows of `from` to `into`. A name `into` already has keeps its
/// value; the others follow in order.
pub fn merge_net_parameters(into: &mut Vec<NetParameter>, from: Vec<NetParameter>) {
    for row in from {
        if !into.iter().any(|have| have.name == row.name) {
            into.push(row);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(name: &str, value: &str) -> NetParameter {
        NetParameter {
            name: name.to_string(),
            value: value.to_string(),
        }
    }

    #[test]
    fn a_name_is_not_blank_padded_or_a_control() {
        assert!(NetParameter::is_valid_name("Voltage"));
        for bad in ["", " ", " V", "V ", "V\tx", "V\n"] {
            assert!(!NetParameter::is_valid_name(bad), "{bad:?}");
        }
        assert!(NetParameter::is_valid_value(""));
        assert!(!NetParameter::is_valid_value("a\nb"));
    }

    #[test]
    fn merging_keeps_the_values_already_there() {
        let mut into = vec![row("V", "3.3"), row("I", "1")];
        merge_net_parameters(&mut into, vec![row("V", "5"), row("Z", "50")]);
        assert_eq!(into, [row("V", "3.3"), row("I", "1"), row("Z", "50")]);
    }
}
