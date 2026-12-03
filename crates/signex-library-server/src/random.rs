//! OS randomness for secrets: user tokens and lock ids (#3411).
//!
//! Object ids are UUID v7 (`clippy.toml`, CONTRIBUTING "Object ids"). A secret
//! needs every bit random instead, so it is drawn from the OS here.

/// `N` bytes from the OS random source; an error when it has none.
pub(crate) fn random_bytes<const N: usize>() -> std::io::Result<[u8; N]> {
    let mut raw = [0u8; N];
    getrandom::fill(&mut raw).map_err(std::io::Error::other)?;
    Ok(raw)
}

/// A fresh lock id: 128 bits from the OS random source, written in the UUID
/// form the client already parses (version 4 layout, so 122 bits are random).
pub(crate) fn lock_id() -> std::io::Result<String> {
    let raw = random_bytes::<16>()?;
    Ok(uuid::Builder::from_random_bytes(raw)
        .into_uuid()
        .to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn two_lock_ids_differ_and_parse_as_uuids() {
        let a = lock_id().expect("randomness");
        let b = lock_id().expect("randomness");
        assert_ne!(a, b);
        assert!(uuid::Uuid::parse_str(&a).is_ok(), "{a}");
    }
}
