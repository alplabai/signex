// Ported from WaveDrom (github.com/wavedrom/wavedrom @ bba370ba8d56: lib/gen-brick.js, lib/gen-first-wave-brick.js, lib/gen-wave-brick.js).
// Copyright (c) 2011-2026 Aliaksei Chapyzhenka. MIT licence; see THIRD_PARTY_NOTICES.md, "WaveDrom and bit-field".

//! Which half-cycle bricks a wave character, or a pair of them, draws.
//! Brick ids are the skin's: `000`, `0m1`, `vvv-3`, `vmv-3-2`, `pclk`, …

use crate::limits::MAX_BRICKS_PER_LANE;

/// The brick list of a lane went over its cap.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct TooManyBricks;

/// How many times a JavaScript `for (i = 0; i < x; i++)` loop runs.
pub(crate) fn loops(x: f64) -> usize {
    if x > 0.0 {
        let count = x.ceil();
        if count >= MAX_BRICKS_PER_LANE as f64 {
            MAX_BRICKS_PER_LANE + 1
        } else {
            count as usize
        }
    } else {
        0
    }
}

/// Appends `times` repetitions of `texts`, each stretched by `extra` half
/// bricks (gen-brick.js).
pub(crate) fn gen_brick(
    texts: &[String],
    extra: f64,
    times: f64,
    out: &mut Vec<String>,
) -> Result<(), TooManyBricks> {
    let (count, four) = match texts {
        [_, _, _, _] => (loops(times).saturating_mul(2 + 2 * loops(extra)), true),
        _ => (1 + loops(times * (2.0 * (extra + 1.0)) - 1.0), false),
    };
    if out.len().saturating_add(count) > MAX_BRICKS_PER_LANE {
        return Err(TooManyBricks);
    }
    let first = texts.first().cloned().unwrap_or_default();
    let second = texts.get(1).cloned().unwrap_or_else(|| first.clone());
    if four {
        let third = texts.get(2).cloned().unwrap_or_default();
        let fourth = texts.get(3).cloned().unwrap_or_default();
        for _ in 0..loops(times) {
            out.push(first.clone());
            out.extend(std::iter::repeat_n(second.clone(), loops(extra)));
            out.push(third.clone());
            out.extend(std::iter::repeat_n(fourth.clone(), loops(extra)));
        }
    } else {
        out.push(first);
        out.extend(std::iter::repeat_n(second, count - 1));
    }
    Ok(())
}

fn ids(texts: &[&str]) -> Vec<String> {
    texts.iter().map(|text| (*text).to_string()).collect()
}

/// The data colour suffix of a bus character: `=` and `2` are `-2`.
fn data_suffix(c: char) -> Option<&'static str> {
    Some(match c {
        '=' | '2' => "-2",
        '3' => "-3",
        '4' => "-4",
        '5' => "-5",
        '6' => "-6",
        '7' => "-7",
        '8' => "-8",
        '9' => "-9",
        _ => return None,
    })
}

/// The steady brick of a level character (table x4).
fn steady(c: char) -> Option<String> {
    Some(match c {
        'p' | 'P' | 'h' | 'H' | '1' => "111".to_string(),
        'n' | 'N' | 'l' | 'L' | '0' => "000".to_string(),
        'x' => "xxx".to_string(),
        'd' => "ddd".to_string(),
        'u' => "uuu".to_string(),
        'z' => "zzz".to_string(),
        _ => format!("vvv{}", data_suffix(c)?),
    })
}

/// The bricks of the first character of a wave.
pub(crate) fn first_bricks(c: Option<char>) -> Vec<String> {
    match c {
        Some('p') => ids(&["pclk", "111", "nclk", "000"]),
        Some('n') => ids(&["nclk", "000", "pclk", "111"]),
        Some('P') => ids(&["Pclk", "111", "nclk", "000"]),
        Some('N') => ids(&["Nclk", "000", "pclk", "111"]),
        Some(c) => vec![steady(c).unwrap_or_else(|| "xxx".to_string())],
        None => ids(&["xxx"]),
    }
}

/// The edge brick of a clock-like character (table x1).
fn clock_edge(c: char) -> Option<&'static str> {
    Some(match c {
        'p' | 'h' => "pclk",
        'n' | 'l' => "nclk",
        'P' | 'H' => "Pclk",
        'N' | 'L' => "Nclk",
        _ => return None,
    })
}

/// A level for a soft transition (tables y1 for the left, x2 for the right).
fn soft_level(c: char) -> Option<char> {
    Some(match c {
        'p' | 'P' | 'l' | 'L' | '0' => '0',
        'n' | 'N' | 'h' | 'H' | '1' => '1',
        'x' | 'd' | 'u' | 'z' => c,
        _ => {
            data_suffix(c)?;
            'v'
        }
    })
}

/// The bricks of the transition from `top` to `next`.
pub(crate) fn transition_bricks(top: char, next: char) -> Vec<String> {
    let Some(after) = steady(next) else {
        return ids(&["xxx"]);
    };
    let Some(edge) = clock_edge(next) else {
        return soft_transition(top, next, after);
    };
    let edge = match (top, next) {
        ('h' | 'H', 'p') | ('n' | 'N', 'h') => "111",
        ('l' | 'L', 'n') | ('p' | 'P', 'l') => "000",
        _ => edge,
    };
    match next {
        'p' | 'P' => ids(&[edge, &after, "nclk", "000"]),
        'n' | 'N' => ids(&[edge, &after, "pclk", "111"]),
        _ => vec![edge.to_string(), after],
    }
}

/// `0m1`, `xmv-3`, `vm0-5`, `vmv-3-2`: a soft curve from one level to the
/// next.
fn soft_transition(top: char, next: char, after: String) -> Vec<String> {
    let (Some(from), Some(to)) = (soft_level(top), soft_level(next)) else {
        return ids(&["xxx"]);
    };
    let from_suffix = data_suffix(top).unwrap_or("");
    let to_suffix = data_suffix(next).unwrap_or("");
    vec![format!("{from}m{to}{from_suffix}{to_suffix}"), after]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn stretched(texts: &[&str], extra: f64, times: f64) -> Vec<String> {
        let mut out = Vec::new();
        assert!(gen_brick(&ids(texts), extra, times, &mut out).is_ok());
        out
    }

    #[test]
    fn a_single_brick_repeats_to_fill_the_cycles() {
        assert_eq!(stretched(&["000"], 0.0, 2.0), vec!["000"; 4]);
        assert_eq!(
            stretched(&["0m1", "111"], 1.0, 1.0),
            vec!["0m1", "111", "111", "111"]
        );
    }

    #[test]
    fn a_clock_cycle_is_four_bricks() {
        assert_eq!(
            stretched(&["pclk", "111", "nclk", "000"], 0.0, 2.0),
            vec!["pclk", "nclk", "pclk", "nclk"]
        );
        assert_eq!(
            stretched(&["pclk", "111", "nclk", "000"], 2.0, 1.0),
            vec!["pclk", "111", "111", "nclk", "000", "000"]
        );
    }

    #[test]
    fn transitions_follow_the_tables() {
        assert_eq!(transition_bricks('0', '1'), vec!["0m1", "111"]);
        assert_eq!(transition_bricks('3', '2'), vec!["vmv-3-2", "vvv-2"]);
        assert_eq!(transition_bricks('x', '='), vec!["xmv-2", "vvv-2"]);
        assert_eq!(transition_bricks('5', 'z'), vec!["vmz-5", "zzz"]);
        assert_eq!(transition_bricks('0', 'h'), vec!["pclk", "111"]);
        assert_eq!(
            transition_bricks('h', 'p'),
            vec!["111", "111", "nclk", "000"]
        );
        assert_eq!(
            transition_bricks('l', 'n'),
            vec!["000", "000", "pclk", "111"]
        );
        assert_eq!(transition_bricks('p', '1'), vec!["0m1", "111"]);
        assert_eq!(transition_bricks('n', '0'), vec!["1m0", "000"]);
        assert_eq!(transition_bricks('q', '1'), vec!["xxx"]);
        assert_eq!(transition_bricks('1', 'q'), vec!["xxx"]);
    }

    #[test]
    fn first_bricks_follow_the_table() {
        assert_eq!(first_bricks(Some('=')), vec!["vvv-2"]);
        assert_eq!(first_bricks(Some('L')), vec!["000"]);
        assert_eq!(first_bricks(Some('?')), vec!["xxx"]);
        assert_eq!(first_bricks(Some('N')), vec!["Nclk", "000", "pclk", "111"]);
    }

    #[test]
    fn the_brick_cap_is_an_error() {
        let mut out = Vec::new();
        let result = gen_brick(&ids(&["000"]), 99.0, 1e9, &mut out);
        assert_eq!(result, Err(TooManyBricks));
        assert!(out.is_empty());
    }
}
