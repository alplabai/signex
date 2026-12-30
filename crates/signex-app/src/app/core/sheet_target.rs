//! What one entry of an `ids` list names on a sheet (#2326): an object by its
//! uuid, or a text of a part by the part's uuid and which text it is. A
//! designator and a value have no uuid of their own.

use std::collections::HashSet;
use std::fmt;

use serde::{Serialize, Serializer};
use uuid::Uuid;

/// Which text of a part.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum PartText {
    Designator,
    Value,
    /// A parameter by its name, as the part's fields name it.
    Parameter(String),
}

impl PartText {
    /// `designator`, `value`, or else a parameter's name.
    pub(crate) fn from_word(word: &str) -> Self {
        match word.trim() {
            "designator" => Self::Designator,
            "value" => Self::Value,
            name => Self::Parameter(name.to_string()),
        }
    }
}

impl fmt::Display for PartText {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Designator => "designator",
            Self::Value => "value",
            Self::Parameter(name) => name,
        })
    }
}

/// One entry of an `ids` list: `<uuid>`, or `<part uuid>/<text>`.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum SheetTarget {
    Object(Uuid),
    PartText { part: Uuid, which: PartText },
}

impl SheetTarget {
    /// `entry` read as one target; `None` when it is neither form.
    pub(crate) fn from_text(entry: &str) -> Option<Self> {
        let Some((part, which)) = entry.split_once('/') else {
            return Uuid::parse_str(entry.trim()).ok().map(Self::Object);
        };
        let part = Uuid::parse_str(part.trim()).ok()?;
        let named = !which.trim().is_empty() && !which.chars().any(char::is_control);
        named.then(|| Self::PartText {
            part,
            which: PartText::from_word(which),
        })
    }
}

impl fmt::Display for SheetTarget {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Object(id) => id.fmt(f),
            Self::PartText { part, which } => write!(f, "{part}/{which}"),
        }
    }
}

impl Serialize for SheetTarget {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.collect_str(self)
    }
}

/// The targets of the list `text`: entries apart by commas, empty ones
/// skipped, a repeated one kept at its first place. The name of a parameter
/// may hold a comma, so one starts a new entry only when a uuid follows. The
/// error is the entry that names nothing.
pub(crate) fn sheet_targets(text: &str) -> Result<Vec<SheetTarget>, String> {
    let mut entries: Vec<String> = Vec::new();
    for piece in text.split(',') {
        match entries.last_mut() {
            Some(entry) if !starts_an_entry(piece) => {
                entry.push(',');
                entry.push_str(piece);
            }
            _ => entries.push(piece.to_string()),
        }
    }
    let mut seen = HashSet::new();
    let mut targets = Vec::with_capacity(entries.len());
    for entry in &entries {
        let entry = entry.trim_matches(|c: char| c == ',' || c.is_whitespace());
        if entry.is_empty() {
            continue;
        }
        let target = SheetTarget::from_text(entry).ok_or_else(|| entry.to_string())?;
        if seen.insert(target.clone()) {
            targets.push(target);
        }
    }
    Ok(targets)
}

fn starts_an_entry(piece: &str) -> bool {
    let id = piece.split_once('/').map_or(piece, |(id, _)| id);
    Uuid::parse_str(id.trim()).is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    const A: Uuid = Uuid::from_u128(0xa);
    const B: Uuid = Uuid::from_u128(0xb);

    fn text_of(part: Uuid, which: PartText) -> SheetTarget {
        SheetTarget::PartText { part, which }
    }

    #[test]
    fn a_list_names_objects_and_the_texts_of_parts() {
        let list = format!("{A}, {B}/designator,{B}/value,{A},{A}/Tolerance");
        let wanted = vec![
            SheetTarget::Object(A),
            text_of(B, PartText::Designator),
            text_of(B, PartText::Value),
            text_of(A, PartText::Parameter("Tolerance".into())),
        ];
        assert_eq!(sheet_targets(&list), Ok(wanted));
    }

    #[test]
    fn a_comma_or_a_slash_in_the_name_of_a_parameter_belongs_to_it() {
        let name = PartText::Parameter("Rds(on), max / 25C".into());
        let target = text_of(A, name);
        let list = format!("{target},{B},");
        assert_eq!(
            sheet_targets(&list),
            Ok(vec![target, SheetTarget::Object(B)])
        );
    }

    #[test]
    fn what_a_target_writes_reads_back_as_it() {
        for target in [
            SheetTarget::Object(A),
            text_of(A, PartText::Designator),
            text_of(A, PartText::Value),
            text_of(A, PartText::Parameter("Voltage Rating".into())),
        ] {
            assert_eq!(SheetTarget::from_text(&target.to_string()), Some(target));
        }
    }

    #[test]
    fn an_entry_that_names_nothing_is_the_error() {
        for wrong in ["R1", "R1/designator"] {
            assert_eq!(sheet_targets(wrong), Err(wrong.to_string()));
        }
        assert_eq!(sheet_targets(&format!("{A}/")), Err(format!("{A}/")));
        assert_eq!(sheet_targets(&format!("{A},R1")), Err(format!("{A},R1")));
        assert_eq!(sheet_targets(" , "), Ok(Vec::new()));
    }
}
