//! The FPGA constraint script (`.xdc`): Tcl commands, one per logical line.
//!
//! Read:
//!
//! - `set_property PACKAGE_PIN <pin> [get_ports <port>]`;
//! - `set_property -dict { PACKAGE_PIN <pin> IOSTANDARD … } [get_ports <port>]`.
//!
//! The port is written `{name}`, `name`, `"name"` or `{bus[3]}`; it is kept
//! as written (`d[3]` stays). The pin is the key ([`PinKey::Number`]), the
//! port the net. A line ending in `\` continues on the next, and the
//! assignment names the first line. A `#` that starts a word begins a comment.
//! Every other command, and a `set_property` without `PACKAGE_PIN`
//! (`IOSTANDARD`, `PULLUP`, …), is ignored. A `PACKAGE_PIN` without exactly
//! one port, or a line with unbalanced braces, brackets or quotes, is a
//! [`PinFileError::BadLine`]; one pin on two ports is a
//! [`PinFileError::DuplicatePin`].

use super::{PinAssignment, PinFile, PinFileError, PinFormat, PinKey, finish, text};

/// How a word was written.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Form {
    Plain,
    /// `{…}` or `"…"`: one word, the delimiters dropped.
    Group,
    /// `[…]`: a command, the brackets dropped.
    Command,
}

struct Word {
    text: String,
    form: Form,
}

pub(super) fn parse(bytes: &[u8]) -> Result<PinFile, PinFileError> {
    let text = text(bytes)?;
    let mut assignments = Vec::new();
    let mut lines = text.lines().enumerate();
    while let Some((at, first)) = lines.next() {
        // Continuation lines are appended in place, so a long run of them
        // stays linear in the file's size.
        let mut logical = first.trim_end().to_string();
        while logical.ends_with('\\') {
            logical.pop();
            let Some((_, next)) = lines.next() else {
                break;
            };
            logical.push(' ');
            logical.push_str(next.trim_end());
        }
        let line = at + 1;
        let stripped = strip_comment(&logical);
        if stripped.trim().is_empty() {
            continue;
        }
        let bad = |expected| PinFileError::BadLine { line, expected };
        let all = tcl_words(stripped.trim())
            .ok_or_else(|| bad("unbalanced braces, brackets or quotes"))?;
        if all.first().is_none_or(|w| w.text != "set_property") {
            continue;
        }
        let args = &all[1..];
        let pin = match args
            .iter()
            .position(|w| w.form == Form::Plain && w.text == "-dict")
        {
            Some(at) => match args.get(at + 1) {
                Some(dict) => {
                    let inner = tcl_words(&dict.text)
                        .ok_or_else(|| bad("unbalanced braces, brackets or quotes"))?;
                    package_pin(&inner)
                }
                None => None,
            },
            None => package_pin(args),
        };
        let Some(pin) = pin else {
            continue;
        };
        if pin.is_empty() {
            return Err(bad("PACKAGE_PIN has no pin"));
        }
        let port = args
            .iter()
            .rev()
            .find(|w| w.form == Form::Command)
            .ok_or_else(|| bad("PACKAGE_PIN without [get_ports <port>]"))?;
        let inner = tcl_words(&port.text).ok_or_else(|| bad("unbalanced [get_ports …]"))?;
        if inner.first().is_none_or(|w| w.text != "get_ports") {
            return Err(bad("PACKAGE_PIN without [get_ports <port>]"));
        }
        let mut ports = inner[1..]
            .iter()
            .filter(|w| w.form != Form::Plain || !w.text.starts_with('-'));
        let (Some(port), None) = (ports.next(), ports.next()) else {
            return Err(bad("expected exactly one port in [get_ports …]"));
        };
        if port.text.is_empty() || port.text.contains(char::is_whitespace) {
            return Err(bad("expected exactly one port in [get_ports …]"));
        }
        assignments.push(PinAssignment {
            key: PinKey::Number(pin),
            net: port.text.clone(),
            line,
        });
    }
    finish(PinFormat::Xdc, assignments, Vec::new())
}

/// The word after `PACKAGE_PIN` among `words`.
fn package_pin(words: &[Word]) -> Option<String> {
    let at = words
        .iter()
        .position(|w| w.form != Form::Command && w.text == "PACKAGE_PIN")?;
    let pin = words.get(at + 1).filter(|w| w.form != Form::Command)?;
    Some(pin.text.clone())
}

/// `line` up to a `#` that starts a word outside braces, quotes and brackets.
fn strip_comment(line: &str) -> &str {
    let (mut depth, mut quoted, mut previous) = (0_i32, false, ' ');
    for (at, c) in line.char_indices() {
        match c {
            '"' => quoted = !quoted,
            '{' | '[' if !quoted => depth += 1,
            '}' | ']' if !quoted => depth -= 1,
            '#' if !quoted && depth <= 0 && (previous.is_whitespace() || previous == ';') => {
                return &line[..at];
            }
            _ => {}
        }
        previous = c;
    }
    line
}

/// Split `s` into Tcl words; `None` when a group is left open.
fn tcl_words(s: &str) -> Option<Vec<Word>> {
    let chars: Vec<char> = s.chars().collect();
    let mut out = Vec::new();
    let mut i = 0;
    while i < chars.len() {
        if chars[i].is_whitespace() {
            i += 1;
            continue;
        }
        let (form, start, end, next) = match chars[i] {
            '{' => {
                let end = close(&chars, i, '{', '}')?;
                (Form::Group, i + 1, end, end + 1)
            }
            '[' => {
                let end = close(&chars, i, '[', ']')?;
                (Form::Command, i + 1, end, end + 1)
            }
            '"' => {
                let end = chars[i + 1..].iter().position(|&c| c == '"')? + i + 1;
                (Form::Group, i + 1, end, end + 1)
            }
            _ => {
                let end = chars[i..]
                    .iter()
                    .position(|c| c.is_whitespace())
                    .map_or(chars.len(), |p| p + i);
                (Form::Plain, i, end, end)
            }
        };
        out.push(Word {
            text: chars[start..end].iter().collect(),
            form,
        });
        i = next;
    }
    Some(out)
}

/// The index of the `close` matching the `open` at `from`; braces inside a
/// bracketed command are skipped whole.
fn close(chars: &[char], from: usize, open: char, closer: char) -> Option<usize> {
    let mut depth = 0_i32;
    let mut i = from;
    while i < chars.len() {
        let c = chars[i];
        if c == open {
            depth += 1;
        } else if c == closer {
            depth -= 1;
            if depth == 0 {
                return Some(i);
            }
        } else if open == '[' && c == '{' {
            i = close(chars, i, '{', '}')?;
        }
        i += 1;
    }
    None
}
