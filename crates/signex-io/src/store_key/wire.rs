//! The serde form of a [`StoreKey`]: `{"root": part, "names": [part, ...]}`.
//! A part is a JSON string when its bytes are UTF-8, and `{"hex": "<lowercase
//! hex>"}` otherwise. The decoder refuses the hex form of UTF-8 bytes and
//! uppercase hex, so every key has exactly one encoding.

use serde::{Deserialize, Serialize};

use super::{StoreKey, StoreKeyError};

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct StoreKeyParts {
    root: Part,
    names: Vec<Part>,
}

#[derive(Serialize, Deserialize)]
#[serde(untagged)]
enum Part {
    Text(String),
    Hex(HexPart),
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct HexPart {
    hex: String,
}

impl From<Vec<u8>> for Part {
    fn from(bytes: Vec<u8>) -> Self {
        match String::from_utf8(bytes) {
            Ok(text) => Self::Text(text),
            Err(not_utf8) => Self::Hex(HexPart {
                hex: encode_hex(not_utf8.as_bytes()),
            }),
        }
    }
}

const HEX_DIGITS: &[u8; 16] = b"0123456789abcdef";

fn encode_hex(bytes: &[u8]) -> String {
    let mut hex = String::with_capacity(bytes.len() * 2);
    for &byte in bytes {
        hex.push(char::from(HEX_DIGITS[usize::from(byte >> 4)]));
        hex.push(char::from(HEX_DIGITS[usize::from(byte & 0x0f)]));
    }
    hex
}

impl TryFrom<Part> for Vec<u8> {
    type Error = StoreKeyError;

    fn try_from(part: Part) -> Result<Self, Self::Error> {
        let hex = match part {
            Part::Text(text) => return Ok(text.into_bytes()),
            Part::Hex(HexPart { hex }) => hex,
        };
        let bytes = decode_hex(&hex).ok_or_else(|| StoreKeyError::InvalidHex(hex.clone()))?;
        if std::str::from_utf8(&bytes).is_ok() {
            return Err(StoreKeyError::HexOfUtf8(hex));
        }
        Ok(bytes)
    }
}

/// Lowercase hex, two digits a byte; `None` for anything else.
fn decode_hex(hex: &str) -> Option<Vec<u8>> {
    fn digit(c: u8) -> Option<u8> {
        HEX_DIGITS
            .iter()
            .position(|&d| d == c)
            .and_then(|v| u8::try_from(v).ok())
    }
    let (pairs, rest) = hex.as_bytes().as_chunks::<2>();
    if !rest.is_empty() {
        return None;
    }
    pairs
        .iter()
        .map(|&[high, low]| Some((digit(high)? << 4) | digit(low)?))
        .collect()
}

impl TryFrom<StoreKeyParts> for StoreKey {
    type Error = StoreKeyError;

    fn try_from(parts: StoreKeyParts) -> Result<Self, Self::Error> {
        let root = StoreKey::root(Vec::try_from(parts.root)?)?;
        parts
            .names
            .into_iter()
            .try_fold(root, |key, name| key.join(Vec::try_from(name)?))
    }
}

impl From<StoreKey> for StoreKeyParts {
    fn from(key: StoreKey) -> Self {
        Self {
            root: key.root.into(),
            names: key.names.into_iter().map(Part::from).collect(),
        }
    }
}
