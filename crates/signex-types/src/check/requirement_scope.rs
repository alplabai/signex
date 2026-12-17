//! What a requirement report knows about which requirement a warning is
//! about (#3937), kept beside `warnings` and out of the JSON: the Design
//! Checklist reads it so one requirement's note does not hold up another.

/// An entry of a requirement report's `warnings` that only requirements
/// read: one of the requirement checks' own notes, or what the BOM could
/// not prepare.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RequirementNote {
    /// The entry of `warnings`, as written.
    pub text: String,
    /// The requirement it is about, by id; `None`: every requirement
    /// ("The project lists no requirements", or a BOM warning).
    pub requirement: Option<String>,
    /// Whether the BOM could not be prepared: it is about the requirements
    /// that read the BOM.
    pub from_bom: bool,
}

impl RequirementNote {
    /// The requirement checks' own note `text` about requirement
    /// `requirement` (`None`: every requirement).
    pub fn own(text: impl Into<String>, requirement: Option<&str>) -> Self {
        Self {
            text: text.into(),
            requirement: requirement.map(str::to_string),
            from_bom: false,
        }
    }

    /// What the BOM could not prepare, `text`.
    pub fn bom(text: impl Into<String>) -> Self {
        Self {
            text: text.into(),
            requirement: None,
            from_bom: true,
        }
    }
}

/// What one requirement the report checked reads beyond the project: the
/// runs it uses (`ERC_RUN`, `DRC_RUN`) and the BOM (`BOM_RUN`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RequirementReads {
    /// The requirement, by id.
    pub id: String,
    pub runs: Vec<String>,
}
