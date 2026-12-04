//! JSON5 with a span on every value. WaveJSON is written as a JavaScript
//! literal in practice (unquoted keys, single quotes, trailing commas,
//! comments, hex numbers), and every semantic error must point at the value
//! it is about, so neither a strict JSON reader nor a span-less one will do.
//! Only literal data is read: expressions and functions are a syntax error.

mod cursor;
mod number;
mod parser;
mod string;

use crate::error::{Error, Span, Warning};

/// A JSON5 value.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Value {
    Null,
    Bool(bool),
    Number(f64),
    String(String),
    Array(Vec<Node>),
    Object(Vec<Member>),
}

/// A value and where it is in the source.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Node {
    pub value: Value,
    pub span: Span,
}

/// One `key: value` of an object, in source order.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Member {
    pub key: String,
    pub key_span: Span,
    pub node: Node,
}

impl Node {
    /// The value of `key`; the last one wins when a key is repeated, as in
    /// JavaScript.
    pub fn get(&self, key: &str) -> Option<&Node> {
        match &self.value {
            Value::Object(members) => members
                .iter()
                .rev()
                .find(|member| member.key == key)
                .map(|member| &member.node),
            _ => None,
        }
    }

    pub fn members(&self) -> &[Member] {
        match &self.value {
            Value::Object(members) => members,
            _ => &[],
        }
    }

    pub fn as_array(&self) -> Option<&[Node]> {
        match &self.value {
            Value::Array(items) => Some(items),
            _ => None,
        }
    }

    pub fn as_str(&self) -> Option<&str> {
        match &self.value {
            Value::String(text) => Some(text),
            _ => None,
        }
    }

    pub fn as_f64(&self) -> Option<f64> {
        match self.value {
            Value::Number(number) => Some(number),
            _ => None,
        }
    }

    pub fn is_object(&self) -> bool {
        matches!(self.value, Value::Object(_))
    }
}

/// Reads `source` as one JSON5 value. A repeated key is kept (the last one
/// wins on lookup) and reported in `warnings`.
pub(crate) fn parse(source: &str, warnings: &mut Vec<Warning>) -> Result<Node, Error> {
    parser::Parser::new(source, warnings).document()
}

#[cfg(test)]
mod tests;
