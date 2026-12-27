//! Forward-compatible capture of JSON keys this build does not recognise in
//! a `.snxprj` (#788).
//!
//! The `.snxsch` / `.snxpcb` TOML formats use
//! [`UnknownFields`](crate::format::UnknownFields) (raw TOML values) for the
//! same job. `.snxprj` is JSON, which has `null` — a value TOML cannot
//! represent — so it needs its own bag of [`serde_json::Value`]s.
//!
//! Placed on a struct as `#[serde(flatten)]`, serde routes every key the
//! struct does not declare into the bag and writes it back beside the known
//! fields on save, so `load -> save` keeps keys written by a newer build.
//! `BTreeMap` keeps the key order deterministic so saves stay diff-stable.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::unread::{UnreadSetting, UnreadValue};

/// Keys a build does not recognise, keyed by name, values kept as raw JSON.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct UnknownJson {
    keys: BTreeMap<String, Value>,
    /// On a project's bag only: the newer minor token the file was read as,
    /// which makes the project read-only (as `BoardUnknown` does for a
    /// board). Never written.
    #[serde(skip)]
    pub newer_minor_source: Option<String>,
    /// On a project's bag only: SHA-256 of the exact bytes the project was
    /// parsed from, so a later write can tell whether the file still holds
    /// them (as `SheetUnknown` does for a sheet). Never written.
    #[serde(skip)]
    pub source_hash: Option<Box<[u8; 32]>>,
    /// Known settings whose stored value this build could not read (#4210),
    /// kept apart from foreign keys; the owner's encoder writes them back.
    #[serde(skip)]
    unread: BTreeMap<UnreadSetting, UnreadValue>,
}

impl UnknownJson {
    /// `true` when no foreign keys were captured.
    pub fn is_empty(&self) -> bool {
        self.keys.is_empty()
    }

    /// Read-only view of a captured key.
    pub fn get(&self, key: &str) -> Option<&Value> {
        self.keys.get(key)
    }

    /// Every captured key with its raw value, in key order.
    pub fn iter(&self) -> impl Iterator<Item = (&String, &Value)> {
        self.keys.iter()
    }

    /// Take every key of `other` this bag lacks, so a replacement section can
    /// keep what the section it replaces held from a newer build.
    pub fn fill_missing_from(&mut self, other: &UnknownJson) {
        for (key, value) in &other.keys {
            self.keys
                .entry(key.clone())
                .or_insert_with(|| value.clone());
        }
    }

    /// Keep `value` under `key`, for a known key whose value this build
    /// cannot interpret.
    pub(crate) fn insert(&mut self, key: String, value: Value) {
        self.keys.insert(key, value);
    }

    /// Drop a captured key, for a section an explicit edit now replaces.
    pub(crate) fn remove(&mut self, key: &str) {
        self.keys.remove(key);
    }

    /// The unread stored value of `setting`, when one is kept.
    pub(crate) fn unread(&self, setting: UnreadSetting) -> Option<&UnreadValue> {
        self.unread.get(&setting)
    }

    /// Keep `value` as `setting`'s unread stored value, or drop it (`None`).
    pub(crate) fn set_unread(&mut self, setting: UnreadSetting, value: Option<UnreadValue>) {
        match value {
            Some(value) => self.unread.insert(setting, value),
            None => self.unread.remove(&setting),
        };
    }
}
