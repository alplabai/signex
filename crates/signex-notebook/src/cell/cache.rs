//! The cell result cache: the last result of each cell with the source it
//! ran, the values it read and the runtime it ran in. A cell runs again only
//! when one of those changes, so reopening a notebook runs nothing.
//!
//! The project keeps it in [`CELL_CACHE_PATH`], a JSON file with the format
//! token [`CELL_CACHE_FORMAT`]. It is a cache, not a document: a file this
//! build cannot read is set aside and the cells show as never run.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use super::inputs::InputValue;
use super::runner::RunOutput;

/// The cache file, inside the project folder, beside the other files
/// Signex keeps for a project.
pub const CELL_CACHE_PATH: &str = ".signex/notebook-cells.json";
/// The format token of the cache file.
pub const CELL_CACHE_FORMAT: &str = "notebook-cells/1";

/// The last result of one cell.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CachedCell {
    /// [`source_hash`] of the source it ran.
    pub source_hash: String,
    /// The runtime it ran in, as [`super::RuntimeStatus::Ready`] names it.
    pub runtime: String,
    /// The values it read, as they were.
    pub inputs: Vec<InputValue>,
    pub output: RunOutput,
    /// When it ran, as the caller's clock wrote it (`2026-11-24T14:02`).
    pub ran_at: String,
}

/// Every cell's last result, by label.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct CellCache {
    cells: BTreeMap<String, CachedCell>,
}

/// Why a cache file was set aside.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum CacheNote {
    /// Not JSON this build reads; `reason` says why.
    Unreadable { reason: String },
    /// Written with another token, a newer Signex's or none.
    OtherFormat { format: String },
}

#[derive(Serialize, Deserialize)]
struct CacheFile {
    format: String,
    #[serde(default)]
    cells: BTreeMap<String, CachedCell>,
}

/// [`CacheFile`] as written: borrowing the results, so none is copied.
#[derive(Serialize)]
struct CacheFileRef<'a> {
    format: &'a str,
    cells: &'a BTreeMap<String, CachedCell>,
}

/// The hash a cached result keeps of the source it ran: SHA-256, in hex.
pub fn source_hash(source: &str) -> String {
    sha256_hex(source.as_bytes())
}

/// SHA-256 of `bytes`, in lower-case hex.
pub fn sha256_hex(bytes: &[u8]) -> String {
    hex_lower(&Sha256::digest(bytes))
}

/// `bytes` as lower-case hex, in one string.
pub(super) fn hex_lower(bytes: &[u8]) -> String {
    const DIGITS: &[u8; 16] = b"0123456789abcdef";
    let mut hex = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        hex.push(char::from(DIGITS[usize::from(byte >> 4)]));
        hex.push(char::from(DIGITS[usize::from(byte & 0x0f)]));
    }
    hex
}

impl CellCache {
    /// The cache in the bytes of a cache file. A file that is not one this
    /// build reads gives an empty cache and says why.
    pub fn read(bytes: &[u8]) -> (Self, Option<CacheNote>) {
        let file: CacheFile = match serde_json::from_slice(bytes) {
            Ok(file) => file,
            Err(error) => {
                let reason = error.to_string();
                return (Self::default(), Some(CacheNote::Unreadable { reason }));
            }
        };
        if file.format != CELL_CACHE_FORMAT {
            let format = file.format;
            return (Self::default(), Some(CacheNote::OtherFormat { format }));
        }
        (Self { cells: file.cells }, None)
    }

    /// The cache as the bytes of its file: keys sorted, so the same results
    /// write the same file.
    pub fn to_bytes(&self) -> Result<Vec<u8>, serde_json::Error> {
        let file = CacheFileRef {
            format: CELL_CACHE_FORMAT,
            cells: &self.cells,
        };
        let mut bytes = serde_json::to_vec_pretty(&file)?;
        bytes.push(b'\n');
        Ok(bytes)
    }

    /// The last result of the cell labelled `label`.
    pub fn get(&self, label: &str) -> Option<&CachedCell> {
        self.cells.get(label)
    }

    /// Keep `cached` as the last result of `label`.
    pub fn insert(&mut self, label: &str, cached: CachedCell) {
        self.cells.insert(label.to_string(), cached);
    }

    /// Drop the results of cells whose label is not in `labels`, so a
    /// deleted cell's result does not stay in the file.
    pub fn retain_labels<'a>(&mut self, labels: impl IntoIterator<Item = &'a str>) {
        let keep: std::collections::BTreeSet<&str> = labels.into_iter().collect();
        self.cells.retain(|label, _| keep.contains(label.as_str()));
    }

    /// How many results it holds.
    pub fn len(&self) -> usize {
        self.cells.len()
    }

    pub fn is_empty(&self) -> bool {
        self.cells.is_empty()
    }
}

/// What the app keeps, outside the project (its own data folder), of the
/// cache file it last wrote for a project: the file's hash and the helper
/// files' hash it ran with (Caner, 2026-11-28, trust scope (a)). A cache
/// file that does not match it was not written by this app as it is now
/// (edited on disk, or brought by a pull or an unzip): it is never printed
/// nor reused, and the run's question asks again.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct CacheRecord {
    pub cache: String,
    pub helpers: String,
}

/// The hash of a cache file's bytes.
pub fn cache_file_hash(bytes: &[u8]) -> String {
    sha256_hex(bytes)
}

impl CacheRecord {
    /// The record of the cache file `bytes`, written with the helper files
    /// whose hash is `helpers`.
    pub fn of(bytes: &[u8], helpers: &str) -> Self {
        CacheRecord {
            cache: cache_file_hash(bytes),
            helpers: helpers.to_string(),
        }
    }
}

/// The cache's part of a run's [`super::RunInputs`]: empty for no cache
/// file or the one `record` names, else the hash of the foreign file.
pub fn cache_state(bytes: Option<&[u8]>, record: Option<&CacheRecord>) -> String {
    match bytes {
        None => String::new(),
        Some(bytes) => {
            let hash = cache_file_hash(bytes);
            if record.is_some_and(|record| record.cache == hash) {
                String::new()
            } else {
                hash
            }
        }
    }
}

/// The results in the cache file `bytes` that may be printed and reused:
/// all of them when `record` names this very file and it was written with
/// the helper files `helpers` hash to now; none otherwise (a foreign or
/// stale cache is dropped, and its cells run again).
pub fn trusted_cache(
    bytes: Option<&[u8]>,
    record: Option<&CacheRecord>,
    helpers: &str,
) -> CellCache {
    match (bytes, record) {
        (Some(bytes), Some(record))
            if record.cache == cache_file_hash(bytes) && record.helpers == helpers =>
        {
            CellCache::read(bytes).0
        }
        _ => CellCache::default(),
    }
}
