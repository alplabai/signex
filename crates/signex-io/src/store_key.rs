//! The key a store names a document by (ADR-0006, "Native IO", `StoreKey`):
//! a root plus name components, held as bytes so a name that is not UTF-8
//! (or a WTF-16 name carried as WTF-8) survives. The core applies only
//! lexical operations to a key and never resolves it against a file system.
//! The one `Path` conversion, [`StoreKey::join_path`], is lexical too: the
//! host's separator rule comes in as data (ADR-0006, host facts, #3707).

use std::fmt;
use std::path::Path;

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
    /// A host name holds a byte the host's [`SeparatorRule`] splits at (`/`
    /// on every host, `\` on a Windows host).
    SeparatorInName(Vec<u8>),
    /// Under the Windows rule, a host name that is drive-relative (`C:x`),
    /// which the host reads against that drive's current folder.
    DriveRelativeName(Vec<u8>),
    /// Under the Windows rule, a host name holding `:`, which the host reads
    /// as an alternate data stream (`a.snxsch:stream`).
    StreamName(Vec<u8>),
    /// Under the Windows rule, a reserved device name (`CON`, `NUL`, `COM1`,
    /// `LPT1`, ...), with or without an extension.
    ReservedDeviceName(Vec<u8>),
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
            Self::SeparatorInName(name) => write!(
                f,
                "store key name {:?} holds a path separator of this host",
                String::from_utf8_lossy(name)
            ),
            Self::DriveRelativeName(name) => write!(
                f,
                "store key name {:?} names a drive, which a Windows host reads against that drive's current folder",
                String::from_utf8_lossy(name)
            ),
            Self::StreamName(name) => write!(
                f,
                "store key name {:?} holds `:`, which a Windows host reads as a data stream",
                String::from_utf8_lossy(name)
            ),
            Self::ReservedDeviceName(name) => write!(
                f,
                "store key name {:?} is a device name a Windows host reserves",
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
    /// and a name holding `/` or NUL. Only `/` is a separator here, so `\` is
    /// a name byte as on POSIX. A path or name from a host goes through
    /// [`StoreKey::join_path`] or [`StoreKey::join_host_name`], which apply the
    /// host's [`SeparatorRule`] (#3707); the adapters' on-disk confine check
    /// (ADR-0006, "Admission and confine") stays the backstop.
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

    /// A new key one host name below this one: [`StoreKey::join`], and on top
    /// a name holding a byte `separators` splits at is refused, so on a
    /// Windows host `..\..\x` cannot pass as one name. Under the Windows rule
    /// a drive-relative name, a `:` stream name and a reserved device name
    /// are refused too (#4031).
    pub fn join_host_name(
        &self,
        name: impl Into<Vec<u8>>,
        separators: SeparatorRule,
    ) -> Result<Self, StoreKeyError> {
        let name = name.into();
        if name.iter().any(|&byte| separators.is_separator(byte)) {
            return Err(StoreKeyError::SeparatorInName(name));
        }
        if !is_name(&name) {
            return Err(StoreKeyError::InvalidName(name));
        }
        if separators == SeparatorRule::SlashAndBackslash
            && let Some(refusal) = windows_names::refusal(&name)
        {
            return Err(refusal);
        }
        self.join(name)
    }

    /// The one `Path` → `StoreKey` conversion: `relative` below this key,
    /// split at every byte `separators` names. An empty path is this key; an
    /// empty, `.` or `..` component (a leading, doubled or trailing
    /// separator included) is refused, as [`StoreKey::join`] refuses it.
    /// Pure bytes: the path is never resolved against a file system.
    pub fn join_path(
        &self,
        relative: &Path,
        separators: SeparatorRule,
    ) -> Result<Self, StoreKeyError> {
        let bytes = relative.as_os_str().as_encoded_bytes();
        if bytes.is_empty() {
            return Ok(self.clone());
        }
        bytes
            .split(|&byte| separators.is_separator(byte))
            .try_fold(self.clone(), |key, name| {
                key.join_host_name(name, separators)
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

/// The bytes a host splits a path at (ADR-0006, host facts). The configurator
/// supplies it; it is never read from the build target, so a test on any OS
/// can name either rule.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SeparatorRule {
    /// Only `/` separates; `\` is a name byte (POSIX hosts).
    Slash,
    /// `/` and `\` both separate (Windows hosts).
    SlashAndBackslash,
}

impl SeparatorRule {
    /// Does this host split a path at `byte`?
    pub fn is_separator(self, byte: u8) -> bool {
        byte == b'/' || (self == Self::SlashAndBackslash && byte == b'\\')
    }
}

fn is_name(name: &[u8]) -> bool {
    !name.is_empty()
        && name != b"."
        && name != b".."
        && !name.iter().any(|&byte| byte == b'/' || byte == 0)
}

#[cfg(test)]
mod host_path_tests;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod windows_name_tests;
mod windows_names;
mod wire;
