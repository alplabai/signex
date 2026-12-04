//! A character cursor over the source that tracks line, column and byte
//! offset, and skips JSON5 whitespace and comments.

use crate::error::{Error, ErrorKind, Position, Span};

pub(super) struct Cursor<'a> {
    source: &'a str,
    position: Position,
}

/// JSON5 line terminators: LF, CR, LS, PS. CR LF counts once (the CR is
/// treated as an ordinary character and the LF breaks the line).
fn breaks_line(c: char, next: Option<char>) -> bool {
    match c {
        '\n' | '\u{2028}' | '\u{2029}' => true,
        '\r' => next != Some('\n'),
        _ => false,
    }
}

impl<'a> Cursor<'a> {
    pub fn new(source: &'a str) -> Cursor<'a> {
        Cursor {
            source,
            position: Position::START,
        }
    }

    pub fn position(&self) -> Position {
        self.position
    }

    fn rest(&self) -> &'a str {
        self.source.get(self.position.offset..).unwrap_or("")
    }

    pub fn peek(&self) -> Option<char> {
        self.rest().chars().next()
    }

    pub fn peek_second(&self) -> Option<char> {
        self.rest().chars().nth(1)
    }

    pub fn starts_with(&self, text: &str) -> bool {
        self.rest().starts_with(text)
    }

    /// Takes one character, moving the position past it.
    pub fn bump(&mut self) -> Option<char> {
        let c = self.peek()?;
        let next = self.peek_second();
        self.position.offset += c.len_utf8();
        if breaks_line(c, next) {
            self.position.line = self.position.line.saturating_add(1);
            self.position.column = 1;
        } else {
            self.position.column = self.position.column.saturating_add(1);
        }
        Some(c)
    }

    /// The span of the next character (empty at the end of the source).
    pub fn char_span(&self) -> Span {
        let start = self.position;
        match self.peek() {
            Some(c) => {
                let mut end = start;
                end.offset += c.len_utf8();
                end.column = end.column.saturating_add(1);
                Span::new(start, end)
            }
            None => Span::at(start),
        }
    }

    /// Skips whitespace and comments. An unclosed `/* … ` is an error.
    pub fn skip_trivia(&mut self) -> Result<(), Error> {
        loop {
            match self.peek() {
                Some(c) if c.is_whitespace() || c == '\u{FEFF}' => {
                    self.bump();
                }
                Some('/') if self.peek_second() == Some('/') => self.skip_line_comment(),
                Some('/') if self.peek_second() == Some('*') => self.skip_block_comment()?,
                _ => return Ok(()),
            }
        }
    }

    fn skip_line_comment(&mut self) {
        while let Some(c) = self.peek() {
            if matches!(c, '\n' | '\r' | '\u{2028}' | '\u{2029}') {
                return;
            }
            self.bump();
        }
    }

    fn skip_block_comment(&mut self) -> Result<(), Error> {
        let start = self.position;
        self.bump();
        self.bump();
        loop {
            if self.starts_with("*/") {
                self.bump();
                self.bump();
                return Ok(());
            }
            if self.bump().is_none() {
                return Err(Error::new(
                    ErrorKind::UnterminatedComment,
                    Span::new(start, self.position),
                ));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn columns_count_chars_not_bytes() {
        let mut cursor = Cursor::new("éa");
        cursor.bump();
        assert_eq!(cursor.position().column, 2);
        assert_eq!(cursor.position().offset, 2);
    }

    #[test]
    fn crlf_is_one_line_break() {
        let mut cursor = Cursor::new("a\r\nb");
        for _ in 0..3 {
            cursor.bump();
        }
        assert_eq!(cursor.position().line, 2);
        assert_eq!(cursor.position().column, 1);
    }

    #[test]
    fn a_lone_cr_breaks_the_line() {
        let mut cursor = Cursor::new("a\rb");
        cursor.bump();
        cursor.bump();
        assert_eq!(cursor.position().line, 2);
    }

    #[test]
    fn comments_are_skipped() {
        let mut cursor = Cursor::new("  // note\n /* x */ 1");
        assert!(cursor.skip_trivia().is_ok());
        assert_eq!(cursor.peek(), Some('1'));
    }

    #[test]
    fn an_unclosed_block_comment_is_an_error() {
        let mut cursor = Cursor::new("/* open");
        let error = cursor.skip_trivia().err();
        assert_eq!(
            error.map(|error| error.kind),
            Some(ErrorKind::UnterminatedComment)
        );
    }
}
