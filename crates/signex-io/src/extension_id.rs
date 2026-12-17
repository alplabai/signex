//! The id an extension acts under, carried by `OriginClass::Extension`
//! (ADR-0008 SS-0a). Text form `@registry/<name>` or `@local/<name>`.

use std::fmt;
use std::str::FromStr;

use serde::{Deserialize, Serialize};

/// The longest name an [`ExtensionId`] accepts, in bytes.
pub const EXTENSION_NAME_MAX_LEN: usize = 64;

/// Where an extension comes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ExtensionNamespace {
    /// Installed from the extension registry.
    Registry,
    /// Installed from a local folder.
    Local,
}

impl ExtensionNamespace {
    fn as_str(self) -> &'static str {
        match self {
            Self::Registry => "registry",
            Self::Local => "local",
        }
    }
}

/// A validated extension id: a namespace plus a name of lowercase ASCII
/// letters, digits and `-` that starts with a letter, at most
/// [`EXTENSION_NAME_MAX_LEN`] long. Serializes as its text form.
///
/// Trunk's installed-extension name rule (`signex_commands::is_extension_name`:
/// `_`, no length limit) still differs; converging the two is #3708.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct ExtensionId {
    namespace: ExtensionNamespace,
    name: String,
}

/// Why text is not an [`ExtensionId`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ExtensionIdError {
    /// The text does not start with `@registry/` or `@local/`.
    UnknownNamespace(String),
    /// The name breaks the name rule.
    InvalidName(String),
}

impl fmt::Display for ExtensionIdError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnknownNamespace(text) => write!(
                f,
                "extension id {text:?} must start with `@registry/` or `@local/`"
            ),
            Self::InvalidName(name) => write!(
                f,
                "extension name {name:?} must start with a lowercase ASCII letter, use only \
                 lowercase ASCII letters, digits and '-', and be at most \
                 {EXTENSION_NAME_MAX_LEN} long"
            ),
        }
    }
}

impl std::error::Error for ExtensionIdError {}

impl ExtensionId {
    pub fn new(namespace: ExtensionNamespace, name: &str) -> Result<Self, ExtensionIdError> {
        if !is_name(name) {
            return Err(ExtensionIdError::InvalidName(name.to_owned()));
        }
        Ok(Self {
            namespace,
            name: name.to_owned(),
        })
    }

    pub fn namespace(&self) -> ExtensionNamespace {
        self.namespace
    }

    pub fn name(&self) -> &str {
        &self.name
    }
}

fn is_name(name: &str) -> bool {
    let bytes = name.as_bytes();
    bytes.len() <= EXTENSION_NAME_MAX_LEN
        && bytes.first().is_some_and(u8::is_ascii_lowercase)
        && bytes
            .iter()
            .all(|&b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}

impl FromStr for ExtensionId {
    type Err = ExtensionIdError;

    fn from_str(text: &str) -> Result<Self, Self::Err> {
        let (namespace, name) = if let Some(name) = text.strip_prefix("@registry/") {
            (ExtensionNamespace::Registry, name)
        } else if let Some(name) = text.strip_prefix("@local/") {
            (ExtensionNamespace::Local, name)
        } else {
            return Err(ExtensionIdError::UnknownNamespace(text.to_owned()));
        };
        Self::new(namespace, name)
    }
}

impl fmt::Display for ExtensionId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "@{}/{}", self.namespace.as_str(), self.name)
    }
}

impl TryFrom<String> for ExtensionId {
    type Error = ExtensionIdError;

    fn try_from(text: String) -> Result<Self, Self::Error> {
        text.parse()
    }
}

impl From<ExtensionId> for String {
    fn from(id: ExtensionId) -> Self {
        id.to_string()
    }
}

#[cfg(test)]
mod tests;
