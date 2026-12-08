//! The key a store names a document by (ADR-0006, "Native IO", `StoreKey`):
//! a root plus name components, held as bytes so a name that is not UTF-8
//! (or a WTF-16 name carried as WTF-8) survives. The core applies only
//! lexical operations to a key and never resolves it against a file system;
//! `Path` conversion lives in the `signex-io-<env>` adapters.

use std::fmt;

use serde::{Deserialize, Serialize};

/// A lossless store key. Equality and order compare the exact bytes; there
/// is no case fold here (the one fold lands next to this type with the order
/// key, #3651).
///
/// Serde form: `{"root": [bytes], "names": [[bytes], ...]}`, every part a
/// byte array, so a key that is not UTF-8 round-trips unchanged.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(try_from = "StoreKeyParts", into = "StoreKeyParts")]
pub struct StoreKey {
    root: Vec<u8>,
    names: Vec<Vec<u8>>,
}

/// Why bytes cannot be part of a [`StoreKey`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StoreKeyError {
    /// The root is empty or holds a NUL byte.
    InvalidRoot,
    /// A name component is empty, `.`, `..`, or holds `/` or NUL.
    InvalidName(Vec<u8>),
}

impl fmt::Display for StoreKeyError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidRoot => f.write_str("a store key root is non-empty and holds no NUL"),
            Self::InvalidName(name) => write!(
                f,
                "store key name {:?} is empty, `.`, `..`, or holds `/` or NUL",
                String::from_utf8_lossy(name)
            ),
        }
    }
}

impl std::error::Error for StoreKeyError {}

impl StoreKey {
    /// The key of a store root: whatever the platform addresses the root by,
    /// as bytes. Refuses an empty root and a NUL byte.
    pub fn root(root: impl Into<Vec<u8>>) -> Result<Self, StoreKeyError> {
        let root = root.into();
        if root.is_empty() || root.contains(&0) {
            return Err(StoreKeyError::InvalidRoot);
        }
        Ok(Self {
            root,
            names: Vec::new(),
        })
    }

    /// A new key one name below this one. Refuses an empty name, `.`, `..`,
    /// and a name holding `/` or NUL, so a key never climbs out of its root.
    pub fn join(&self, name: impl Into<Vec<u8>>) -> Result<Self, StoreKeyError> {
        let name = name.into();
        if !is_name(&name) {
            return Err(StoreKeyError::InvalidName(name));
        }
        let mut names = self.names.clone();
        names.push(name);
        Ok(Self {
            root: self.root.clone(),
            names,
        })
    }

    /// The root's bytes.
    pub fn root_bytes(&self) -> &[u8] {
        &self.root
    }

    /// The name components below the root, in order.
    pub fn names(&self) -> impl ExactSizeIterator<Item = &[u8]> {
        self.names.iter().map(Vec::as_slice)
    }

    /// Is `prefix` this key or one of its ancestors? Compared by whole
    /// components, so `sheets/a` is not a prefix of `sheets/ab`.
    pub fn starts_with(&self, prefix: &StoreKey) -> bool {
        self.root == prefix.root && self.names.starts_with(&prefix.names)
    }
}

fn is_name(name: &[u8]) -> bool {
    !name.is_empty()
        && name != b"."
        && name != b".."
        && !name.iter().any(|&byte| byte == b'/' || byte == 0)
}

/// The serde form; deserializing goes through the same checks as `join`.
#[derive(Serialize, Deserialize)]
struct StoreKeyParts {
    root: Vec<u8>,
    names: Vec<Vec<u8>>,
}

impl TryFrom<StoreKeyParts> for StoreKey {
    type Error = StoreKeyError;

    fn try_from(parts: StoreKeyParts) -> Result<Self, Self::Error> {
        parts
            .names
            .into_iter()
            .try_fold(Self::root(parts.root)?, |key, name| key.join(name))
    }
}

impl From<StoreKey> for StoreKeyParts {
    fn from(key: StoreKey) -> Self {
        Self {
            root: key.root,
            names: key.names,
        }
    }
}

#[cfg(test)]
mod tests;
