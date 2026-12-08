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
/// Serde form: `{"root": part, "names": [part, ...]}`, a part a string when it
/// is UTF-8 and `{"hex": "..."}` otherwise, one encoding per key (see `wire`).
/// `Display` is lossy and for people only.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(try_from = "wire::StoreKeyParts", into = "wire::StoreKeyParts")]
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
    /// A serialized `{"hex": ..}` part is not lowercase hex, two digits a byte.
    InvalidHex(String),
    /// A serialized `{"hex": ..}` part holds UTF-8, which is written as a string.
    HexOfUtf8(String),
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
            Self::InvalidHex(hex) => {
                write!(f, "store key part {hex:?} is not lowercase hex bytes")
            }
            Self::HexOfUtf8(hex) => write!(
                f,
                "store key part {hex:?} is UTF-8 and must be written as a string"
            ),
        }
    }
}

impl fmt::Display for StoreKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&String::from_utf8_lossy(&self.root))?;
        let mut ends_with_slash = self.root.ends_with(b"/");
        for name in &self.names {
            if !ends_with_slash {
                f.write_str("/")?;
            }
            f.write_str(&String::from_utf8_lossy(name))?;
            ends_with_slash = false;
        }
        Ok(())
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
    /// and a name holding `/` or NUL. Only `/` is a separator here: the host's
    /// separator rule is configurator data, so the Windows `Path`→`StoreKey`
    /// conversion must refuse `\` inside a name (#3707), and the adapters'
    /// on-disk confine check (ADR-0006, "Admission and confine") stays the
    /// backstop.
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

#[cfg(test)]
mod tests;
mod wire;
