//! Scaling SVG path data vertically, for `vscale`: every y coordinate (and
//! every arc's y radius) is multiplied, x is kept, absolute and relative
//! commands alike. Text is never scaled, so labels stay upright.

use crate::svg::number;

enum Token {
    Command(char),
    Number(f64),
}

/// `d` with its y values multiplied by `factor`; `d` itself when the
/// factor is 1 or the data cannot be read.
pub(crate) fn scale_y(d: &str, factor: f64) -> String {
    if (factor - 1.0).abs() < f64::EPSILON {
        return d.to_string();
    }
    let Some(tokens) = tokens(d) else {
        return d.to_string();
    };
    let mut out = String::with_capacity(d.len());
    let mut command = 'M';
    let mut index = 0usize;
    for token in tokens {
        match token {
            Token::Command(c) => {
                if !out.is_empty() {
                    out.push(' ');
                }
                out.push(c);
                command = c;
                index = 0;
            }
            Token::Number(value) => {
                let value = if is_y(command, index) {
                    value * factor
                } else {
                    value
                };
                out.push(if index == 0 { ' ' } else { ',' });
                out.push_str(&number(value));
                index += 1;
            }
        }
    }
    out
}

/// Whether parameter `index` of `command` is a y value.
fn is_y(command: char, index: usize) -> bool {
    match command.to_ascii_uppercase() {
        'M' | 'L' | 'T' | 'C' | 'S' | 'Q' => index % 2 == 1,
        'V' => true,
        'A' => matches!(index % 7, 1 | 6),
        _ => false,
    }
}

fn tokens(d: &str) -> Option<Vec<Token>> {
    let mut tokens = Vec::new();
    let mut chars = d.char_indices().peekable();
    while let Some(&(start, c)) = chars.peek() {
        if c.is_ascii_alphabetic() && !matches!(c, 'e' | 'E') {
            tokens.push(Token::Command(c));
            chars.next();
        } else if c.is_whitespace() || c == ',' {
            chars.next();
        } else if c.is_ascii_digit() || matches!(c, '-' | '+' | '.') {
            let mut end = start + c.len_utf8();
            chars.next();
            while let Some(&(at, next)) = chars.peek() {
                let previous = d.get(..at).and_then(|head| head.chars().last());
                let in_exponent = matches!(next, '-' | '+') && matches!(previous, Some('e' | 'E'));
                if next.is_ascii_digit() || matches!(next, '.' | 'e' | 'E') || in_exponent {
                    end = at + next.len_utf8();
                    chars.next();
                } else {
                    break;
                }
            }
            tokens.push(Token::Number(d.get(start..end)?.parse().ok()?));
        } else {
            return None;
        }
    }
    Some(tokens)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scaling_by_one_keeps_the_text() {
        assert_eq!(scale_y("m0,20 20,0", 1.0), "m0,20 20,0");
    }

    #[test]
    fn y_values_are_scaled_and_x_kept() {
        assert_eq!(scale_y("m0,20 3,-10", 2.0), "m 0,40,3,-20");
        assert_eq!(
            scale_y("M0,20 C 10,10 15,10 20,10 z", 0.5),
            "M 0,10 C 10,5,15,5,20,5 z"
        );
        assert_eq!(scale_y("v 4 h 3", 2.0), "v 8 h 3");
    }

    #[test]
    fn arcs_scale_the_y_radius_and_end() {
        assert_eq!(scale_y("a 4 4 0 0 0 -4 4", 2.0), "a 4,8,0,0,0,-4,8");
    }
}
