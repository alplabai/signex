//! The version a store gives a stored document (`docs/architecture/write-ledger.md`,
//! B4). Opaque and adapter-defined: the core only holds and compares it. The
//! native store has no token of its own, so its token is the content hash.

/// One version of one stored document, as the store that holds it names it.
/// Equal tokens from one store mean the same version.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct VersionToken(Vec<u8>);

impl VersionToken {
    /// The token an adapter made from its own version bytes.
    pub fn new(bytes: impl Into<Vec<u8>>) -> Self {
        Self(bytes.into())
    }

    /// The adapter's bytes, for the adapter that made the token.
    pub fn as_bytes(&self) -> &[u8] {
        &self.0
    }
}

#[cfg(test)]
mod tests {
    use super::VersionToken;

    #[test]
    fn a_token_keeps_its_bytes_and_compares_by_them() {
        let token = VersionToken::new(*b"v1");
        assert_eq!(token.as_bytes(), b"v1");
        assert_eq!(token, VersionToken::new(b"v1".to_vec()));
        assert_ne!(token, VersionToken::new(*b"v2"));
    }
}
