// Ported in part from WaveDrom (github.com/wavedrom/wavedrom @ bba370ba8d56: lib/render-piece-wise.js, `scaled`).
// Copyright (c) 2011-2026 Aliaksei Chapyzhenka. MIT licence; see THIRD_PARTY_NOTICES.md, "WaveDrom and bit-field".

//! SVG path data read into commands and numbers, and written back scaled:
//! the bricks scale y for `vscale`, a piece-wise lane scales both axes and
//! flips y. Absolute and relative commands scale alike; an arc's radii
//! scale with their axis, and a mirrored arc (one axis negative) has its
//! sweep flag flipped and its x-axis rotation negated so it bends the same
//! way on the page. A rotated arc under unequal x and y scales is only
//! approximated (its rotation is kept, not re-derived), as upstream.

use crate::svg::number;

/// A path command letter or one of its numbers.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Token {
    Command(char),
    Number(f64),
}

/// Command letters SVG path data knows.
const COMMANDS: &str = "MmLlHhVvCcSsQqTtAaZz";

/// The largest magnitude a piece-wise path number may have: a path spans
/// cycles and lane heights, so anything bigger is a mistake, and keeping
/// numbers small keeps every scaled value finite and short.
pub(crate) const PATH_NUMBER_MAX: f64 = 1e6;

/// How many numbers one step of `command` takes (0 for `Z`).
pub(crate) fn arity(command: char) -> usize {
    match command.to_ascii_uppercase() {
        'M' | 'L' | 'T' => 2,
        'H' | 'V' => 1,
        'C' => 6,
        'S' | 'Q' => 4,
        'A' => 7,
        _ => 0,
    }
}

/// Whether parameter `index` of `command` is one of an arc's two flags.
fn is_flag(command: char, index: usize) -> bool {
    command.eq_ignore_ascii_case(&'A') && matches!(index % 7, 3 | 4)
}

/// Where the number starting at `start` ends, by SVG's grammar: a sign,
/// digits with at most one point (`.5.5` is two numbers), and an exponent
/// only when digits follow it.
fn number_end(bytes: &[u8], start: usize) -> Option<usize> {
    let digit = |i: usize| bytes.get(i).is_some_and(u8::is_ascii_digit);
    let mut i = start;
    if matches!(bytes.get(i), Some(b'+' | b'-')) {
        i += 1;
    }
    let mut digits = 0;
    while digit(i) {
        i += 1;
        digits += 1;
    }
    if bytes.get(i) == Some(&b'.') {
        i += 1;
        while digit(i) {
            i += 1;
            digits += 1;
        }
    }
    if digits == 0 {
        return None;
    }
    if matches!(bytes.get(i), Some(b'e' | b'E')) {
        let mut j = i + 1;
        if matches!(bytes.get(j), Some(b'+' | b'-')) {
            j += 1;
        }
        if digit(j) {
            while digit(j) {
                j += 1;
            }
            i = j;
        }
    }
    Some(i)
}

/// `d` split into tokens; `None` when it holds anything but command
/// letters, numbers, commas and whitespace. An arc's flags are read as
/// single `0`/`1` characters, so packed flags (`a1 1 0 011 1`) read right.
pub(crate) fn tokens(d: &str) -> Option<Vec<Token>> {
    let bytes = d.as_bytes();
    let mut tokens = Vec::new();
    let (mut command, mut index) = (' ', 0usize);
    let mut i = 0;
    while let Some(&byte) = bytes.get(i) {
        if byte.is_ascii_whitespace() || byte == b',' {
            i += 1;
        } else if byte.is_ascii_alphabetic() {
            command = char::from(byte);
            index = 0;
            tokens.push(Token::Command(command));
            i += 1;
        } else if is_flag(command, index) {
            let flag = match byte {
                b'0' => 0.0,
                b'1' => 1.0,
                _ => return None,
            };
            tokens.push(Token::Number(flag));
            index += 1;
            i += 1;
        } else {
            let end = number_end(bytes, i)?;
            tokens.push(Token::Number(d.get(i..end)?.parse().ok()?));
            index += 1;
            i = end;
        }
    }
    Some(tokens)
}

/// Whether `tokens` are path data a reader accepts: a move-to first (SVG
/// path data must begin with `M` or `m`), known commands, each followed by
/// whole steps of numbers (none after `Z`), arc flags 0 or 1, and numbers
/// no larger than `PATH_NUMBER_MAX`.
pub(crate) fn is_valid(tokens: &[Token]) -> bool {
    if !matches!(tokens.first(), Some(Token::Command('M' | 'm'))) {
        return false;
    }
    // Before the first token nothing is open: `Z` takes no numbers, so the
    // leading move-to is checked against an empty, complete step.
    let mut command = 'Z';
    let mut count = 0usize;
    let whole = |command: char, count: usize| match arity(command) {
        0 => count == 0,
        step => count > 0 && count.is_multiple_of(step),
    };
    for token in tokens {
        match *token {
            Token::Command(c) => {
                if !whole(command, count) || !COMMANDS.contains(c) {
                    return false;
                }
                command = c;
                count = 0;
            }
            Token::Number(value) => {
                let is_bit = value == 0.0 || (value - 1.0).abs() < f64::EPSILON;
                let flag_ok = !is_flag(command, count) || is_bit;
                if !value.is_finite() || value.abs() > PATH_NUMBER_MAX || !flag_ok {
                    return false;
                }
                count += 1;
            }
        }
    }
    whole(command, count)
}

/// Whether parameter `index` of `command` is an x value (or x radius).
fn is_x(command: char, index: usize) -> bool {
    match command.to_ascii_uppercase() {
        'M' | 'L' | 'T' | 'C' | 'S' | 'Q' => index.is_multiple_of(2),
        'H' => true,
        'A' => matches!(index % 7, 0 | 5),
        _ => false,
    }
}

/// Whether parameter `index` of `command` is a y value (or y radius).
fn is_y(command: char, index: usize) -> bool {
    match command.to_ascii_uppercase() {
        'M' | 'L' | 'T' | 'C' | 'S' | 'Q' => index % 2 == 1,
        'V' => true,
        'A' => matches!(index % 7, 1 | 6),
        _ => false,
    }
}

/// Whether parameter `index` of `command` is an arc's x-axis rotation.
fn is_rotation(command: char, index: usize) -> bool {
    command.eq_ignore_ascii_case(&'A') && index % 7 == 2
}

/// Whether parameter `index` of `command` is an arc's sweep flag.
fn is_sweep(command: char, index: usize) -> bool {
    command.eq_ignore_ascii_case(&'A') && index % 7 == 4
}

/// One number of `command` at `index`, scaled.
fn scale_number(command: char, index: usize, value: f64, sx: f64, sy: f64) -> f64 {
    let mirrored = (sx < 0.0) != (sy < 0.0);
    if is_x(command, index) {
        value * sx
    } else if is_y(command, index) {
        value * sy
    } else if mirrored && is_sweep(command, index) {
        if value == 0.0 { 1.0 } else { 0.0 }
    } else if mirrored && is_rotation(command, index) {
        -value
    } else {
        value
    }
}

/// `tokens` written as path data with x multiplied by `sx` and y by `sy`.
pub(crate) fn scaled(tokens: &[Token], sx: f64, sy: f64) -> String {
    let mut out = String::new();
    let mut command = 'M';
    let mut index = 0usize;
    for token in tokens {
        match *token {
            Token::Command(c) => {
                if !out.is_empty() {
                    out.push(' ');
                }
                out.push(c);
                command = c;
                index = 0;
            }
            Token::Number(value) => {
                out.push(if index == 0 { ' ' } else { ',' });
                out.push_str(&number(scale_number(command, index, value, sx, sy)));
                index += 1;
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scale(d: &str, sx: f64, sy: f64) -> Option<String> {
        tokens(d).map(|tokens| scaled(&tokens, sx, sy))
    }

    fn valid(d: &str) -> bool {
        tokens(d).is_some_and(|tokens| is_valid(&tokens))
    }

    #[test]
    fn both_axes_scale_and_arcs_keep_their_bend_when_mirrored() {
        assert_eq!(
            scale("m 0 0 l 1 1 h 2 v 3", 40.0, -20.0).as_deref(),
            Some("m 0,0 l 40,-20 h 80 v -60")
        );
        assert_eq!(
            scale("a 1 1 0 0 1 2 0", 40.0, -20.0).as_deref(),
            Some("a 40,-20,0,0,0,80,0")
        );
    }

    #[test]
    fn a_mirrored_arc_negates_its_rotation() {
        assert_eq!(
            scale("a 2 1 30 0 1 4 0", 40.0, -20.0).as_deref(),
            Some("a 80,-20,-30,0,0,160,0")
        );
        assert_eq!(
            scale("a 2 1 30 0 1 4 0", 40.0, 20.0).as_deref(),
            Some("a 80,20,30,0,1,160,0")
        );
    }

    #[test]
    fn glued_commands_and_exponents_read() {
        assert_eq!(
            tokens("M0,1e1L-2.5-3"),
            Some(vec![
                Token::Command('M'),
                Token::Number(0.0),
                Token::Number(10.0),
                Token::Command('L'),
                Token::Number(-2.5),
                Token::Number(-3.0),
            ])
        );
    }

    #[test]
    fn packed_numbers_and_flags_read() {
        assert_eq!(
            tokens("l.5.5"),
            Some(vec![
                Token::Command('l'),
                Token::Number(0.5),
                Token::Number(0.5)
            ])
        );
        assert_eq!(
            tokens("a1 1 0 011 1"),
            Some(vec![
                Token::Command('a'),
                Token::Number(1.0),
                Token::Number(1.0),
                Token::Number(0.0),
                Token::Number(0.0),
                Token::Number(1.0),
                Token::Number(1.0),
                Token::Number(1.0),
            ])
        );
        assert!(valid("m 0 0 l.5.5"));
        assert!(valid("m0 0a1 1 0 011 1"));
        // `1e` without digits is the number 1 and an `e`, which is not path
        // data.
        assert!(!valid("m 0 0 l 1e 1"));
    }

    #[test]
    fn only_path_data_is_valid() {
        assert!(valid("m 0 0 l 1 1 z"));
        assert!(valid("m 0 0 1 1 2 2"));
        assert!(!valid("0 0 l 1 1"));
        assert!(!valid("m 0 0 x 1"));
        assert!(!valid("m 0 0 l 1e400 1"));
        assert!(!valid("m 0 0 ; 1"));
        assert!(!valid(""));
    }

    #[test]
    fn every_command_needs_whole_steps() {
        assert!(!valid("m 0 0 q"));
        assert!(!valid("m 0 0 l 1"));
        assert!(!valid("m 0 0 c 1 2 3 4 5"));
        assert!(!valid("m 0 0 z 1"));
        assert!(!valid("m 0"));
        assert!(valid("m 0 0 q 1 1 2 2 3 3 4 4"));
    }

    #[test]
    fn arc_flags_are_zero_or_one() {
        assert!(valid("m 0 0 a 1 1 0 1 0 2 0"));
        assert!(!valid("m 0 0 a 1 1 0 2 0 2 0"));
        assert!(!valid("m 0 0 a 1 1 0 0 0.5 2 0"));
    }

    #[test]
    fn numbers_past_the_bound_are_invalid() {
        assert!(valid("m 0 0 l 1000000 -1000000"));
        assert!(!valid("m 0 0 l 1000001 0"));
        assert!(!valid("m 0 0 l 1e306 0"));
    }
}
