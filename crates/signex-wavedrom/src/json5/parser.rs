//! Recursive descent over the cursor, with a nesting cap so deep input is
//! an error and never a stack overflow.

use std::collections::BTreeSet;

use super::cursor::Cursor;
use super::{Member, Node, Value, number, string};
use crate::error::{Error, ErrorKind, Expected, Limit, Position, Span, Warning, WarningKind};
use crate::limits::{MAX_DEPTH, MAX_SOURCE_BYTES};

pub(super) struct Parser<'a, 'w> {
    cursor: Cursor<'a>,
    source_len: usize,
    warnings: &'w mut Vec<Warning>,
}

fn is_identifier_start(c: char) -> bool {
    c.is_alphabetic() || c == '$' || c == '_'
}

fn is_identifier_part(c: char) -> bool {
    c.is_alphanumeric() || matches!(c, '$' | '_' | '\u{200C}' | '\u{200D}')
}

impl<'a, 'w> Parser<'a, 'w> {
    pub fn new(source: &'a str, warnings: &'w mut Vec<Warning>) -> Parser<'a, 'w> {
        Parser {
            cursor: Cursor::new(source),
            source_len: source.len(),
            warnings,
        }
    }

    /// The whole source as one value, with nothing but trivia after it.
    pub fn document(mut self) -> Result<Node, Error> {
        if self.source_len > MAX_SOURCE_BYTES {
            return Err(Error::new(
                ErrorKind::TooLarge {
                    what: Limit::SourceBytes,
                    limit: MAX_SOURCE_BYTES,
                },
                Span::at(Position::START),
            ));
        }
        self.cursor.skip_trivia()?;
        let node = self.value(0)?;
        self.cursor.skip_trivia()?;
        if self.cursor.peek().is_some() {
            return Err(Error::new(
                ErrorKind::TrailingContent,
                self.cursor.char_span(),
            ));
        }
        Ok(node)
    }

    fn unexpected(&self, expected: Expected) -> Error {
        match self.cursor.peek() {
            Some(found) => Error::new(
                ErrorKind::UnexpectedChar { found, expected },
                self.cursor.char_span(),
            ),
            None => Error::new(
                ErrorKind::UnexpectedEnd { expected },
                self.cursor.char_span(),
            ),
        }
    }

    fn value(&mut self, depth: usize) -> Result<Node, Error> {
        let start = self.cursor.position();
        let value = match self.cursor.peek() {
            Some('{') => self.object(depth + 1)?,
            Some('[') => self.array(depth + 1)?,
            Some('"' | '\'') => Value::String(string::read(&mut self.cursor)?),
            Some('0'..='9' | '-' | '+' | '.') => Value::Number(number::read(&mut self.cursor)?),
            Some(c) if is_identifier_start(c) => self.word(start)?,
            _ => return Err(self.unexpected(Expected::Value)),
        };
        Ok(Node {
            value,
            span: Span::new(start, self.cursor.position()),
        })
    }

    /// `true`, `false`, `null`, `Infinity`, `NaN`; any other word is an
    /// error (WaveJSON is data, not code).
    fn word(&mut self, start: Position) -> Result<Value, Error> {
        if self.cursor.starts_with("Infinity") || self.cursor.starts_with("NaN") {
            return number::read(&mut self.cursor).map(Value::Number);
        }
        let mut word = String::new();
        while let Some(c) = self.cursor.peek().filter(|c| is_identifier_part(*c)) {
            self.cursor.bump();
            word.push(c);
        }
        match word.as_str() {
            "true" => Ok(Value::Bool(true)),
            "false" => Ok(Value::Bool(false)),
            "null" => Ok(Value::Null),
            _ => Err(Error::new(
                ErrorKind::UnknownWord { word },
                Span::new(start, self.cursor.position()),
            )),
        }
    }

    fn check_depth(&self, depth: usize) -> Result<(), Error> {
        if depth > MAX_DEPTH {
            return Err(Error::new(
                ErrorKind::TooDeep { limit: MAX_DEPTH },
                self.cursor.char_span(),
            ));
        }
        Ok(())
    }

    fn array(&mut self, depth: usize) -> Result<Value, Error> {
        self.check_depth(depth)?;
        self.cursor.bump();
        let mut items = Vec::new();
        loop {
            self.cursor.skip_trivia()?;
            if self.cursor.peek() == Some(']') {
                self.cursor.bump();
                return Ok(Value::Array(items));
            }
            items.push(self.value(depth)?);
            self.cursor.skip_trivia()?;
            match self.cursor.peek() {
                Some(',') => {
                    self.cursor.bump();
                }
                Some(']') => {}
                _ => return Err(self.unexpected(Expected::CommaOrCloseBracket)),
            }
        }
    }

    fn object(&mut self, depth: usize) -> Result<Value, Error> {
        self.check_depth(depth)?;
        self.cursor.bump();
        let mut members: Vec<Member> = Vec::new();
        let mut seen: BTreeSet<String> = BTreeSet::new();
        loop {
            self.cursor.skip_trivia()?;
            if self.cursor.peek() == Some('}') {
                self.cursor.bump();
                return Ok(Value::Object(members));
            }
            let member = self.member(depth)?;
            if !seen.insert(member.key.clone()) {
                self.warnings.push(Warning {
                    kind: WarningKind::DuplicateKey(member.key.clone()),
                    span: member.key_span,
                });
            }
            members.push(member);
            self.cursor.skip_trivia()?;
            match self.cursor.peek() {
                Some(',') => {
                    self.cursor.bump();
                }
                Some('}') => {}
                _ => return Err(self.unexpected(Expected::CommaOrCloseBrace)),
            }
        }
    }

    fn member(&mut self, depth: usize) -> Result<Member, Error> {
        let key_start = self.cursor.position();
        let key = self.key()?;
        let key_span = Span::new(key_start, self.cursor.position());
        self.cursor.skip_trivia()?;
        if self.cursor.peek() != Some(':') {
            return Err(self.unexpected(Expected::Colon));
        }
        self.cursor.bump();
        self.cursor.skip_trivia()?;
        let node = self.value(depth)?;
        Ok(Member {
            key,
            key_span,
            node,
        })
    }

    fn key(&mut self) -> Result<String, Error> {
        match self.cursor.peek() {
            Some('"' | '\'') => string::read(&mut self.cursor),
            Some(c) if is_identifier_start(c) => {
                let mut key = String::new();
                while let Some(c) = self.cursor.peek().filter(|c| is_identifier_part(*c)) {
                    self.cursor.bump();
                    key.push(c);
                }
                Ok(key)
            }
            _ => Err(self.unexpected(Expected::Key)),
        }
    }
}
