//! A pour Update PCB made from a Net Blanket (#2664): the zone names the
//! blanket it came from, so a later Update PCB follows the blanket's edits
//! and removes the pour once the blanket no longer asks for it. Stored as the
//! zone's `blanket` key, `<sheet path>#<directive uuid>` (`/#<uuid>` on a
//! root sheet), written only when set. Design note:
//! `docs/SCHEMATIC_DIRECTIVES.md`, "Board pours".

use std::fmt;

use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::pcb::Zone;
use crate::schematic::InstancePath;

/// The Net Blanket a pour came from: the sheet occurrence and the directive.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct BlanketPourLink {
    pub sheet: InstancePath,
    pub directive: Uuid,
}

impl BlanketPourLink {
    pub fn new(sheet: InstancePath, directive: Uuid) -> Self {
        Self { sheet, directive }
    }

    /// Parse the stored `<sheet path>#<directive uuid>` form.
    pub fn parse(text: &str) -> Option<Self> {
        let (sheet, directive) = text.trim().rsplit_once('#')?;
        Some(Self {
            sheet: InstancePath::parse(sheet)?,
            directive: Uuid::parse_str(directive).ok()?,
        })
    }
}

impl fmt::Display for BlanketPourLink {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}#{}", self.sheet, self.directive)
    }
}

impl From<BlanketPourLink> for String {
    fn from(link: BlanketPourLink) -> Self {
        link.to_string()
    }
}

impl TryFrom<String> for BlanketPourLink {
    type Error = String;

    fn try_from(text: String) -> Result<Self, Self::Error> {
        Self::parse(&text).ok_or_else(|| format!("not a Net Blanket link: {text:?}"))
    }
}

/// Read a zone's `blanket` key, a value this build cannot read as `None`:
/// a malformed link, or one a later build writes in a wider form, leaves the
/// pour a plain one here instead of failing the board's load. The `.snxpcb`
/// reader keeps that value in the zone's foreign keys
/// (`format::foreign_blanket`), so a save writes it back.
pub(crate) fn lenient<'de, D>(deserializer: D) -> Result<Option<BlanketPourLink>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Stored {
        Text(String),
        Other(serde::de::IgnoredAny),
    }
    Ok(match Option::<Stored>::deserialize(deserializer)? {
        Some(Stored::Text(text)) => BlanketPourLink::parse(&text),
        Some(Stored::Other(_)) | None => None,
    })
}

/// The zone's key that holds the link, also when it is kept unread as a
/// foreign key (`format::foreign_blanket`).
pub(crate) const BLANKET_KEY: &str = "blanket";

impl Zone {
    /// Whether Update PCB made this pour from a Net Blanket.
    pub fn is_blanket_pour(&self) -> bool {
        self.blanket.is_some()
    }

    /// Whether this pour may follow a Net Blanket: it names one, or it
    /// holds a `blanket` value this build cannot read, which a build that
    /// reads it takes as a link (#3549).
    pub fn may_follow_a_blanket(&self) -> bool {
        self.is_blanket_pour() || self.unknown.contains_key(BLANKET_KEY)
    }
}

#[cfg(test)]
#[path = "zone_blanket_tests.rs"]
mod tests;
