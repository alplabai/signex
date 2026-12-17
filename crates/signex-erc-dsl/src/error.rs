//! Error types for the ERC DSL pipeline.

use thiserror::Error;

/// A span (byte offsets) inside the DSL source string.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Span {
    pub start: usize,
    pub end: usize,
}

impl Span {
    pub fn new(start: usize, end: usize) -> Self {
        Span { start, end }
    }
}

/// All errors the DSL pipeline can produce.
#[derive(Debug, Error)]
pub enum DslError {
    // ── Parser errors ──────────────────────────────────────────────────────
    #[error("parse error at {0}:{1}: {2}")]
    Parse(usize, usize, String),

    // ── Validator errors ───────────────────────────────────────────────────
    #[error("rule '{rule}': predicate '{predicate}' is not valid for target '{target}'")]
    InvalidPredicateForTarget {
        rule: String,
        predicate: String,
        target: String,
    },

    #[error("duplicate rule id '{rule}' at {start}:{end}; rule ids must be unique")]
    DuplicateRuleId {
        rule: String,
        /// Byte span of the second definition's id.
        start: usize,
        end: usize,
    },

    #[error("rule '{rule}': unknown predicate '{predicate}'")]
    UnknownPredicate { rule: String, predicate: String },

    #[error("rule '{rule}': unknown field '{object}.{field}'")]
    UnknownField {
        rule: String,
        object: String,
        field: String,
    },

    #[error("rule '{rule}': '{predicate}' expects {expected} argument(s), got {got}")]
    WrongArgCount {
        rule: String,
        predicate: String,
        expected: usize,
        got: usize,
    },

    #[error("rule '{rule}': unknown pin kind '{value}'")]
    UnknownPinKind { rule: String, value: String },

    /// A boolean field compared with a literal that is not `true` / `false`,
    /// which would otherwise always compare as false.
    #[error("rule '{rule}': '{field}' takes true or false, not {value}")]
    NotABoolean {
        rule: String,
        field: String,
        value: String,
    },

    /// A construct the grammar accepts but the engine cannot honour yet.
    /// Rejected rather than silently ignored, so a scoped rule never runs
    /// everywhere without the author knowing (#835).
    #[error(
        "rule '{rule}': {feature} is not supported yet; remove it or the rule cannot be loaded"
    )]
    Unsupported { rule: String, feature: String },

    // ── Compiler errors ────────────────────────────────────────────────────
    #[error("rule '{rule}': invalid regex pattern '{pattern}': {source}")]
    InvalidRegex {
        rule: String,
        pattern: String,
        #[source]
        source: regex::Error,
    },
}
