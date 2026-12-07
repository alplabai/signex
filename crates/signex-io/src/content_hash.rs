//! The fingerprint of a document's exact bytes (#1826). A save compares the
//! file with it right before it writes; see
//! `docs/architecture/external-change.md`.

use sha2::{Digest, Sha256};

/// Fingerprint of the exact bytes of a file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ContentHash([u8; 32]);

impl ContentHash {
    pub fn of(bytes: &[u8]) -> Self {
        Self(Sha256::digest(bytes).into())
    }

    /// The digest as a sheet read carries it across the crate boundary.
    pub fn to_raw(self) -> [u8; 32] {
        self.0
    }

    pub fn from_raw(raw: [u8; 32]) -> Self {
        Self(raw)
    }
}

#[cfg(test)]
mod tests {
    use super::ContentHash;

    /// The bytes the hash had in `signex-app` persist before it moved here:
    /// SHA-256 of `signex`. A changed digest would mark every open document
    /// as changed on disk.
    #[test]
    fn digest_is_unchanged_by_the_move() {
        let golden = [
            0xc2, 0xd9, 0xb4, 0x49, 0x6d, 0x75, 0x0c, 0x8c, 0xf1, 0x6c, 0x4c, 0xab, 0xca, 0x56,
            0x07, 0x98, 0x30, 0x1f, 0x8b, 0xbe, 0x81, 0xf6, 0x9b, 0x2a, 0x3e, 0xb3, 0xb5, 0xaf,
            0xa9, 0x56, 0x8d, 0x0e,
        ];
        assert_eq!(ContentHash::of(b"signex").to_raw(), golden);
        assert_eq!(ContentHash::from_raw(golden), ContentHash::of(b"signex"));
    }
}
