// Ported from WaveDrom (github.com/wavedrom/wavedrom @ bba370ba8d56: lib/parse-wave-lane.js, lib/parse-wave-lanes.js).
// Copyright (c) 2011-2026 Aliaksei Chapyzhenka. MIT licence; see THIRD_PARTY_NOTICES.md, "WaveDrom and bit-field".

//! A wave string turned into its half-cycle bricks: `.` and `|` repeat the
//! previous character, `<…>` squeezes characters into sub-cycles, and a
//! phase hides the first bricks.

pub(crate) mod brick;
mod markers;

pub(crate) use markers::data_markers;

use crate::error::{Error, ErrorKind, Limit, Span, Warning, WarningKind};
use crate::limits::{MAX_BRICKS, MAX_BRICKS_PER_LANE};
use crate::source::text::RichText;
use crate::source::{Config, Lane};
use brick::{TooManyBricks, gen_brick, loops};

/// The bricks of one lane, ready to draw.
#[derive(Debug, Clone, PartialEq, Default)]
pub(crate) struct LaneBricks {
    pub bricks: Vec<String>,
    /// Data labels after those hidden by the phase.
    pub data: Vec<RichText>,
    /// Shift right, in bricks, left over from a fractional phase.
    pub x_offset: f64,
    /// Break marks the wave's `|` characters draw.
    pub gap_marks: usize,
}

/// Characters a wave may hold.
fn is_wave_char(c: char) -> bool {
    matches!(
        c,
        '0'..='9' | 'x' | 'z' | 'p' | 'P' | 'n' | 'N' | 'h' | 'H' | 'l' | 'L'
    ) || matches!(c, 'u' | 'd' | '=' | '.' | '|' | '<' | '>')
}

/// Turns every lane's wave into bricks.
pub(crate) fn lanes(
    lanes: &[Lane],
    config: &Config,
    warnings: &mut Vec<Warning>,
) -> Result<Vec<LaneBricks>, Error> {
    let mut total = 0usize;
    let mut result = Vec::with_capacity(lanes.len());
    for lane in lanes {
        let bricks = lane_bricks(lane, config, warnings)?;
        total = total
            .saturating_add(bricks.bricks.len())
            .saturating_add(bricks.gap_marks);
        if total > MAX_BRICKS {
            return Err(too_large(Limit::Bricks, MAX_BRICKS, lane.span));
        }
        result.push(bricks);
    }
    Ok(result)
}

fn too_large(what: Limit, limit: usize, span: Span) -> Error {
    Error::new(ErrorKind::TooLarge { what, limit }, span)
}

fn lane_bricks(
    lane: &Lane,
    config: &Config,
    warnings: &mut Vec<Warning>,
) -> Result<LaneBricks, Error> {
    let phase = lane.phase * 2.0 + config.xmin;
    let shift = lane.phase + config.xmin / 2.0;
    let x_offset = if shift > 0.0 {
        (2.0 * shift).ceil() - 2.0 * shift
    } else {
        -2.0 * shift
    };
    let Some(wave) = &lane.wave else {
        return Ok(LaneBricks {
            bricks: Vec::new(),
            data: lane.data.clone(),
            x_offset,
            gap_marks: 0,
        });
    };
    if let Some(c) = wave.value.chars().find(|c| !is_wave_char(*c)) {
        warnings.push(Warning {
            kind: WarningKind::UnknownWaveChar(c),
            span: wave.span,
        });
    }
    let per_lane = || too_large(Limit::BricksPerLane, MAX_BRICKS_PER_LANE, wave.span);
    // Each `|` also draws a break mark, which counts against the same caps.
    let gap_marks = wave.value.chars().filter(|c| *c == '|').count();
    if gap_marks > MAX_BRICKS_PER_LANE {
        return Err(per_lane());
    }
    let extra = lane.period * config.hscale - 1.0;
    let (bricks, hidden_markers) =
        parse_wave(&wave.value, extra, lane.period, phase).map_err(|TooManyBricks| per_lane())?;
    if bricks.len().saturating_add(gap_marks) > MAX_BRICKS_PER_LANE {
        return Err(per_lane());
    }
    Ok(LaneBricks {
        bricks,
        data: lane.data.iter().skip(hidden_markers).cloned().collect(),
        x_offset,
        gap_marks,
    })
}

/// Counts the `.` and `|` repeaters at `chars[*index..]`, moving past them.
fn repeats(chars: &[char], index: &mut usize) -> f64 {
    let mut count = 1.0;
    while matches!(chars.get(*index), Some('.' | '|')) {
        *index += 1;
        count += 1.0;
    }
    count
}

/// The bricks of a wave and how many data markers the phase hid.
fn parse_wave(
    wave: &str,
    extra: f64,
    period: f64,
    phase: f64,
) -> Result<(Vec<String>, usize), TooManyBricks> {
    let chars: Vec<char> = wave.chars().collect();
    let mut index = 1;
    let mut next = chars.first().copied();
    let mut bricks = Vec::new();
    let count = repeats(&chars, &mut index);
    gen_brick(&brick::first_bricks(next), extra, count, &mut bricks)?;
    let mut sub_cycle = false;
    while index < chars.len() {
        let top = next;
        next = chars.get(index).copied();
        index += 1;
        if next == Some('<') {
            sub_cycle = true;
            next = chars.get(index).copied();
            index += 1;
        }
        if next == Some('>') {
            sub_cycle = false;
            next = chars.get(index).copied();
            index += 1;
        }
        // A wave ending in `<` or `>` has nothing left to draw.
        let (Some(top), Some(current)) = (top, next) else {
            break;
        };
        let count = repeats(&chars, &mut index);
        let texts = brick::transition_bricks(top, current);
        if sub_cycle {
            gen_brick(&texts, 0.0, count - period, &mut bricks)?;
        } else {
            gen_brick(&texts, extra, count, &mut bricks)?;
        }
    }
    let hidden = loops(phase).min(bricks.len());
    let unseen: Vec<String> = bricks.drain(..hidden).collect();
    let hidden = hidden_markers(&unseen, &bricks);
    Ok((bricks, hidden))
}

/// Data markers hidden by the phase; a run cut by the phase edge is still
/// labelled once, on the visible side.
fn hidden_markers(unseen: &[String], visible: &[String]) -> usize {
    if unseen.is_empty() {
        return 0;
    }
    let mut count = data_markers(unseen).len();
    let last_is_data = unseen.last().is_some_and(|brick| brick.starts_with("vvv-"));
    let first_is_data = visible
        .first()
        .is_some_and(|brick| brick.starts_with("vvv-"));
    if last_is_data && first_is_data {
        count = count.saturating_sub(1);
    }
    count
}

#[cfg(test)]
mod tests;
