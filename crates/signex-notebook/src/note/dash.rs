//! A dashed stroke cut into its dashes (#3522, Q-S7): the lowering turns
//! `stroke-dasharray` into one short open polyline per dash, so the canvas,
//! the SVG and the PDF export draw a dash as any other stroke and none of
//! them needs a dash of its own.

/// More dashes than this in one polyline draw it solid: a pattern far finer
/// than the line is a mistake, not a look.
const MAX_DASHES: usize = 20_000;

/// The dashes of `points` under `pattern` (on, off, on, off … lengths, the
/// list doubled when it has an odd count, as SVG does), starting `offset`
/// into the pattern. A pattern that is empty, all zero or has a negative or
/// non-finite length draws the polyline solid.
pub(crate) fn dash_polyline(
    points: &[[f64; 2]],
    pattern: &[f64],
    offset: f64,
) -> Vec<Vec<[f64; 2]>> {
    let pattern = even_pattern(pattern);
    let total: f64 = pattern.iter().sum();
    let usable = !pattern.is_empty()
        && pattern.iter().all(|d| d.is_finite() && *d >= 0.0)
        && total.is_finite()
        && total > 0.0;
    if points.len() < 2 || !usable {
        return vec![points.to_vec()];
    }
    let (mut index, mut left) = start_of(&pattern, offset.rem_euclid(total));
    let mut dashes: Vec<Vec<[f64; 2]>> = Vec::new();
    let mut current: Vec<[f64; 2]> = if is_on(index) {
        vec![points[0]]
    } else {
        Vec::new()
    };
    for pair in points.windows(2) {
        let (a, b) = (pair[0], pair[1]);
        let length = (b[0] - a[0]).hypot(b[1] - a[1]);
        let mut done = 0.0;
        // Every pattern entry that ends inside this segment.
        while length - done > left {
            done += left;
            let at = lerp(a, b, done / length);
            if is_on(index) {
                current.push(at);
                push_dash(&mut dashes, std::mem::take(&mut current));
                if dashes.len() > MAX_DASHES {
                    return vec![points.to_vec()];
                }
            } else {
                current = vec![at];
            }
            index = (index + 1) % pattern.len();
            left = pattern[index];
        }
        left -= length - done;
        if is_on(index) {
            current.push(b);
        }
    }
    push_dash(&mut dashes, current);
    dashes
}

/// Even entries are dashes, odd ones gaps.
fn is_on(index: usize) -> bool {
    index.is_multiple_of(2)
}

/// The pattern with an even number of entries.
fn even_pattern(pattern: &[f64]) -> Vec<f64> {
    if pattern.len().is_multiple_of(2) {
        pattern.to_vec()
    } else {
        pattern.iter().chain(pattern).copied().collect()
    }
}

/// The pattern entry `phase` falls in, and how much of it is left.
fn start_of(pattern: &[f64], mut phase: f64) -> (usize, f64) {
    let mut index = 0;
    let mut left = pattern[0];
    while phase > 0.0 {
        if phase >= left {
            phase -= left;
            index = (index + 1) % pattern.len();
            left = pattern[index];
        } else {
            left -= phase;
            phase = 0.0;
        }
    }
    (index, left)
}

fn lerp(a: [f64; 2], b: [f64; 2], t: f64) -> [f64; 2] {
    [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t]
}

/// Keep `dash` when it has a length: a zero-length dash draws nothing with
/// the butt caps every drawer uses.
fn push_dash(dashes: &mut Vec<Vec<[f64; 2]>>, dash: Vec<[f64; 2]>) {
    let length: f64 = dash
        .windows(2)
        .map(|p| (p[1][0] - p[0][0]).hypot(p[1][1] - p[0][1]))
        .sum();
    if dash.len() >= 2 && length > 0.0 {
        dashes.push(dash);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn spans(dashes: &[Vec<[f64; 2]>]) -> Vec<(f64, f64)> {
        dashes
            .iter()
            .map(|d| (d[0][0], d[d.len() - 1][0]))
            .collect()
    }

    #[test]
    fn a_line_is_cut_on_the_pattern() {
        let dashes = dash_polyline(&[[0.0, 0.0], [10.0, 0.0]], &[2.0, 1.0], 0.0);
        assert_eq!(
            spans(&dashes),
            [(0.0, 2.0), (3.0, 5.0), (6.0, 8.0), (9.0, 10.0)]
        );
    }

    #[test]
    fn a_dash_turns_a_corner_as_one_polyline() {
        let dashes = dash_polyline(&[[0.0, 0.0], [1.0, 0.0], [1.0, 3.0]], &[2.0, 10.0], 0.0);
        assert_eq!(dashes, vec![vec![[0.0, 0.0], [1.0, 0.0], [1.0, 1.0]]]);
    }

    #[test]
    fn an_odd_pattern_repeats_and_the_offset_shifts_it() {
        let odd = dash_polyline(&[[0.0, 0.0], [6.0, 0.0]], &[1.0], 0.0);
        assert_eq!(spans(&odd), [(0.0, 1.0), (2.0, 3.0), (4.0, 5.0)]);
        let shifted = dash_polyline(&[[0.0, 0.0], [6.0, 0.0]], &[2.0, 2.0], 1.0);
        assert_eq!(spans(&shifted), [(0.0, 1.0), (3.0, 5.0)]);
    }

    #[test]
    fn an_unusable_pattern_draws_solid() {
        let line = [[0.0, 0.0], [4.0, 0.0]];
        let patterns: [&[f64]; 4] = [&[], &[0.0, 0.0], &[1.0, -1.0], &[f64::NAN, 1.0]];
        for pattern in patterns {
            assert_eq!(dash_polyline(&line, pattern, 0.0), vec![line.to_vec()]);
        }
        let fine = dash_polyline(&[[0.0, 0.0], [1e6, 0.0]], &[1e-3, 1e-3], 0.0);
        assert_eq!(fine.len(), 1, "too many dashes: solid");
    }
}
