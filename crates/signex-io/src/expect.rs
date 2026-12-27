//! What a write expects to find at its key (`docs/architecture/write-ledger.md`,
//! B4): every write carries one, so there is no unconditional write.
//! `SameFileAs`, `Empty` and `Inventory` land with the slices that need them
//! (write-ledger.md, B4 and section F).

use crate::VersionToken;

/// The expectation a write is checked against right before it lands.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Expect {
    /// Replace only this version: refused when the document changed or is
    /// gone (today's `DiskCheck::Compare`).
    Version(VersionToken),
    /// This version, or the document is gone (today's
    /// `DiskCheck::CompareWritingMissing`). A missing folder is still refused
    /// by the adapter.
    VersionOrAbsent(VersionToken),
    /// Nothing is at the key: a new document never replaces one another
    /// program put there, even between the check and the landing.
    Absent,
}

impl Expect {
    /// Whether the store's current state allows the write: `observed` is the
    /// version at the key, `None` when nothing is there.
    pub fn admits(&self, observed: Option<&VersionToken>) -> bool {
        match (self, observed) {
            (Self::Version(want) | Self::VersionOrAbsent(want), Some(seen)) => want == seen,
            (Self::Version(_), None) => false,
            (Self::VersionOrAbsent(_) | Self::Absent, None) => true,
            (Self::Absent, Some(_)) => false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::Expect;
    use crate::VersionToken;

    fn token(bytes: &[u8]) -> VersionToken {
        VersionToken::new(bytes)
    }

    #[test]
    fn version_admits_only_that_version() {
        let expect = Expect::Version(token(b"v1"));
        assert!(expect.admits(Some(&token(b"v1"))));
        assert!(!expect.admits(Some(&token(b"v2"))));
        assert!(!expect.admits(None));
    }

    #[test]
    fn version_or_absent_admits_that_version_or_nothing() {
        let expect = Expect::VersionOrAbsent(token(b"v1"));
        assert!(expect.admits(Some(&token(b"v1"))));
        assert!(!expect.admits(Some(&token(b"v2"))));
        assert!(expect.admits(None));
    }

    #[test]
    fn absent_admits_only_nothing() {
        assert!(Expect::Absent.admits(None));
        assert!(!Expect::Absent.admits(Some(&token(b"v1"))));
    }
}
