//! The readable text of a footprint file for diffs (#3109): each embedded
//! model's `data` value becomes one summary, so a changed model shows as its
//! `hash` line and this line instead of thousands of base64 lines.
//! `signex-textconv` and `signex-cli library textconv` print it for git's
//! `textconv` driver, and the History panel diffs it (`repo_diff`).
//!
//! The summary must not hide a change: only a value the TOML parser reads as
//! the `data` string of a `[[models]]` entry is summarised, its hash and size
//! are those of the bytes the data inflates to (the rule `library check`
//! uses), and a declared `hash` or `size` the data does not match is named.
//! Data that does not decode shows the SHA-256 of its text instead.

use std::ops::Range;

use serde::Deserialize;
use toml::Spanned;

use super::models::{MODEL_ENCODING, inflate_data, step_model_hash};

/// Hex digits of a hash the summary shows.
const SUMMARY_HASH_DIGITS: usize = 12;

/// The part of a footprint file the summary reads.
#[derive(Deserialize)]
struct ModelsOnly {
    #[serde(default)]
    models: Vec<ModelEntry>,
}

/// One `[[models]]` entry as written, whatever its values' types.
#[derive(Deserialize)]
struct ModelEntry {
    hash: Option<toml::Value>,
    encoding: Option<toml::Value>,
    size: Option<toml::Value>,
    data: Option<Spanned<toml::Value>>,
}

/// A value as text: a string without its quotes, anything else as TOML.
fn shown(value: Option<&toml::Value>) -> Option<String> {
    value.map(|v| match v {
        toml::Value::String(s) => s.clone(),
        other => other.to_string(),
    })
}

/// The first [`SUMMARY_HASH_DIGITS`] of `hash`, `…` when cut.
fn short(hash: &str) -> String {
    let short: String = hash.chars().take(SUMMARY_HASH_DIGITS).collect();
    let ellipsis = if short.len() < hash.len() { "…" } else { "" };
    format!("{short}{ellipsis}")
}

impl ModelEntry {
    /// What stands in for `data` (the whole quoted value).
    fn summary(&self, data: &str) -> String {
        let encoding = shown(self.encoding.as_ref()).unwrap_or_else(|| "?".to_owned());
        let text_hash = || short(&step_model_hash(data.as_bytes()));
        if encoding != MODEL_ENCODING {
            return format!(
                "<{encoding}, {} text bytes, text sha256 {}>",
                data.len(),
                text_hash()
            );
        }
        let raw = match inflate_data(data) {
            Ok(raw) => raw,
            Err(fault) => {
                return format!(
                    "<{encoding}, does not decode: {fault}, text sha256 {}>",
                    text_hash()
                );
            }
        };
        let actual = step_model_hash(&raw);
        let mut line = format!(
            "<{encoding}, {} bytes, sha256 {}",
            raw.len(),
            short(&actual)
        );
        let size = raw.len().to_string();
        match shown(self.size.as_ref()) {
            Some(declared) if declared == size => {}
            declared => line.push_str(&format!(
                ", declared size {} does not match the data",
                declared.as_deref().unwrap_or("(none)")
            )),
        }
        match shown(self.hash.as_ref()) {
            Some(declared) if declared == actual => {}
            declared => line.push_str(&format!(
                ", declared hash {} does not match the data",
                declared
                    .as_deref()
                    .map(short)
                    .unwrap_or_else(|| "(none)".into())
            )),
        }
        line.push('>');
        line
    }
}

/// `text` with every `[[models]]` `data` value replaced by a summary like
/// `<deflate+base64, 482113 bytes, sha256 ab12cd34ef56…>`; every other byte
/// is kept. `None` when `text` is not TOML a footprint file could be (it
/// does not parse, or `models` is not a list of tables).
pub fn summarise_footprint_text(text: &str) -> Option<String> {
    let doc: ModelsOnly = toml::from_str(text).ok()?;
    let mut spans: Vec<(Range<usize>, String)> = doc
        .models
        .iter()
        .filter_map(|entry| {
            let data = entry.data.as_ref()?;
            let value = data.get_ref().as_str()?;
            Some((data.span(), entry.summary(value)))
        })
        .collect();
    spans.sort_by_key(|(span, _)| span.start);
    let mut out = String::with_capacity(text.len().min(1 << 20));
    let mut at = 0;
    for (span, summary) in spans {
        // The span is the quoted value; anything else is not trusted.
        let quoted = text
            .get(span.clone())
            .is_some_and(|v| v.starts_with(['\'', '"']));
        if span.start < at || !quoted {
            return None;
        }
        out.push_str(&text[at..span.start]);
        out.push_str(&summary);
        at = span.end;
    }
    out.push_str(&text[at..]);
    Some(out)
}

/// [`summarise_footprint_text`], or `text` unchanged when it is not a
/// footprint file's TOML: git's `textconv` driver needs text either way.
pub fn textconv_footprint_text(text: &str) -> String {
    summarise_footprint_text(text).unwrap_or_else(|| text.to_owned())
}

/// [`textconv_footprint_text`] of a file's bytes. A file that is not text is
/// printed as it is: git still diffs it.
pub fn textconv_footprint_bytes(bytes: Vec<u8>) -> Vec<u8> {
    match std::str::from_utf8(&bytes) {
        Ok(text) => textconv_footprint_text(text).into_bytes(),
        Err(_) => bytes,
    }
}
