//! The numbers the Renumber Pads tool gives (mockup row 220): a start label
//! and step for click-to-renumber, and the order and labels of a
//! re-enumerated set of pads. Pure: positions in, numbers out. The grid
//! order is the pattern sweep (`GridSweep`) and BGA row letters are
//! `bga_row_letter`, the two a pattern's own numbering uses.

use signex_sketch::array::{GridSweep, bga_row_letter};

/// Pads whose centres differ by less than this share a row or a column (mm).
const SAME_LINE_MM: f64 = 0.02;

/// A start such as `5` or `A1`: the row letters, then the number.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StartLabel {
    pub letters: String,
    pub number: i64,
}

/// Read `A1`, `AB12` or `5`; `None` for anything else.
pub fn parse_start(text: &str) -> Option<StartLabel> {
    let text = text.trim();
    let split = text
        .find(|c: char| !c.is_ascii_alphabetic())
        .unwrap_or(text.len());
    let (letters, digits) = text.split_at(split);
    if digits.is_empty() || !digits.chars().all(|c| c.is_ascii_digit()) {
        return None;
    }
    Some(StartLabel {
        letters: letters.to_ascii_uppercase(),
        number: digits.parse().ok()?,
    })
}

/// The `k`-th label of a click run: prefix, row letters, `start + k * step`, suffix.
pub fn label_at(start: &StartLabel, step: i64, k: usize, prefix: &str, suffix: &str) -> String {
    let n = start
        .number
        .saturating_add(step.saturating_mul(i64::try_from(k).unwrap_or(i64::MAX)));
    format!("{prefix}{}{n}{suffix}", start.letters)
}

/// How a re-enumeration walks the pads.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum EnumerateOrder {
    #[default]
    RowByRow,
    ColumnByColumn,
    /// Around the outline, counter-clockwise from the start corner (QFP, QFN).
    CounterClockwise,
    /// Down the first column, up the next (DIP).
    DownThenUp,
}

impl EnumerateOrder {
    pub const ALL: [Self; 4] = [
        Self::RowByRow,
        Self::ColumnByColumn,
        Self::CounterClockwise,
        Self::DownThenUp,
    ];
}

/// The corner of the pads' bounding box the count starts from.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum StartCorner {
    #[default]
    TopLeft,
    TopRight,
    BottomLeft,
    BottomRight,
}

impl StartCorner {
    pub const ALL: [Self; 4] = [
        Self::TopLeft,
        Self::TopRight,
        Self::BottomLeft,
        Self::BottomRight,
    ];

    fn is_right(self) -> bool {
        matches!(self, Self::TopRight | Self::BottomRight)
    }

    fn is_bottom(self) -> bool {
        matches!(self, Self::BottomLeft | Self::BottomRight)
    }
}

/// Row letters for a BGA: `skip_letters` leaves out I, O, Q, S, X and Z.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BgaRows {
    pub skip_letters: bool,
}

#[derive(Clone, Debug)]
pub struct EnumerateSettings {
    pub order: EnumerateOrder,
    pub corner: StartCorner,
    pub start: StartLabel,
    pub step: i64,
    pub bga: Option<BgaRows>,
}

/// The new number of each pad (`None`: the pad is not in the order and
/// keeps its number). `points` are the pad centres in mm, y down.
pub fn enumerate(points: &[(f64, f64)], settings: &EnumerateSettings) -> Vec<Option<String>> {
    let left_out = if settings.order == EnumerateOrder::CounterClockwise {
        exposed_pad(points)
    } else {
        None
    };
    let kept: Vec<usize> = (0..points.len()).filter(|i| Some(*i) != left_out).collect();
    let pts: Vec<(f64, f64)> = kept.iter().map(|&i| points[i]).collect();
    let mut out = vec![None; points.len()];
    if pts.is_empty() {
        return out;
    }
    let (cols, rows) = (ranks(&pts, |p| p.0), ranks(&pts, |p| p.1));
    let (nx, ny) = (max_rank(&cols), max_rank(&rows));
    let cell = |n: usize| {
        let i = if settings.corner.is_right() {
            nx - 1 - cols[n]
        } else {
            cols[n]
        };
        let j = if settings.corner.is_bottom() {
            ny - 1 - rows[n]
        } else {
            rows[n]
        };
        (i, j)
    };
    if let Some(bga) = settings.bga {
        let letter = settings.start.letters.chars().next().unwrap_or('A');
        for (n, &pad) in kept.iter().enumerate() {
            let (i, j) = cell(n);
            let row = bga_row_letter(j as u32, bga.skip_letters, letter);
            let col = settings
                .start
                .number
                .saturating_add(settings.step.saturating_mul(i as i64));
            out[pad] = Some(format!("{row}{col}"));
        }
        return out;
    }
    let order = match settings.order {
        EnumerateOrder::CounterClockwise => counter_clockwise(&pts, settings.corner),
        other => {
            let sweep = match other {
                EnumerateOrder::ColumnByColumn => GridSweep::ColumnByColumn,
                EnumerateOrder::DownThenUp => GridSweep::DownThenUp,
                _ => GridSweep::RowByRow,
            };
            let mut order: Vec<usize> = (0..pts.len()).collect();
            order.sort_by_key(|&n| {
                let (i, j) = cell(n);
                sweep.sequence(i, j, nx, ny)
            });
            order
        }
    };
    for (k, &n) in order.iter().enumerate() {
        out[kept[n]] = Some(label_at(&settings.start, settings.step, k, "", ""));
    }
    out
}

/// The visiting order as indices into `points`, for the dashed path the
/// canvas draws (pads left out do not appear).
pub fn visiting_order(points: &[(f64, f64)], settings: &EnumerateSettings) -> Vec<usize> {
    order_indices(points, settings)
}

fn order_indices(points: &[(f64, f64)], settings: &EnumerateSettings) -> Vec<usize> {
    // The k-th label is `start + k * step`, so the position of each pad in the
    // order is recovered by enumerating with a unit start and step.
    let unit = EnumerateSettings {
        start: StartLabel {
            letters: String::new(),
            number: 0,
        },
        step: 1,
        bga: None,
        ..settings.clone()
    };
    let mut ranked: Vec<(i64, usize)> = enumerate(points, &unit)
        .iter()
        .enumerate()
        .filter_map(|(i, l)| Some((l.as_ref()?.parse().ok()?, i)))
        .collect();
    ranked.sort_unstable();
    ranked.into_iter().map(|(_, i)| i).collect()
}

/// The exposed pad of a QFN: a pad at the middle of five or more, left out
/// of the counter-clockwise order.
pub fn exposed_pad(points: &[(f64, f64)]) -> Option<usize> {
    if points.len() < 5 {
        return None;
    }
    let (min_x, max_x) = extent(points, |p| p.0);
    let (min_y, max_y) = extent(points, |p| p.1);
    let (cx, cy) = ((min_x + max_x) / 2.0, (min_y + max_y) / 2.0);
    let reach = ((max_x - min_x).min(max_y - min_y)) / 2.0;
    if reach <= 0.0 {
        return None;
    }
    points
        .iter()
        .enumerate()
        .map(|(i, p)| (i, ((p.0 - cx).powi(2) + (p.1 - cy).powi(2)).sqrt()))
        .filter(|(_, d)| *d < reach * 0.1)
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(i, _)| i)
}

/// The numbers that appear more than once in `numbers`, sorted.
pub fn duplicate_numbers<'a>(numbers: impl IntoIterator<Item = &'a str>) -> Vec<String> {
    let mut seen = std::collections::BTreeMap::<&str, usize>::new();
    for n in numbers {
        *seen.entry(n).or_default() += 1;
    }
    let mut dups: Vec<String> = seen
        .into_iter()
        .filter(|(n, c)| *c > 1 && !n.is_empty())
        .map(|(n, _)| n.to_string())
        .collect();
    dups.sort_by(|a, b| match (a.parse::<i64>(), b.parse::<i64>()) {
        (Ok(x), Ok(y)) => x.cmp(&y),
        _ => a.cmp(b),
    });
    dups
}

fn extent(points: &[(f64, f64)], axis: impl Fn(&(f64, f64)) -> f64) -> (f64, f64) {
    points
        .iter()
        .map(axis)
        .fold((f64::MAX, f64::MIN), |(lo, hi), v| (lo.min(v), hi.max(v)))
}

/// The row or column rank (0-based, ascending) of each point along `axis`.
fn ranks(points: &[(f64, f64)], axis: impl Fn(&(f64, f64)) -> f64) -> Vec<usize> {
    let mut values: Vec<f64> = points.iter().map(&axis).collect();
    values.sort_by(f64::total_cmp);
    let mut lines: Vec<f64> = Vec::new();
    for v in values {
        if lines.last().is_none_or(|last| v - last > SAME_LINE_MM) {
            lines.push(v);
        }
    }
    points
        .iter()
        .map(|p| {
            let v = axis(p);
            lines
                .iter()
                .rposition(|line| *line <= v + SAME_LINE_MM)
                .unwrap_or(0)
        })
        .collect()
}

fn max_rank(ranks: &[usize]) -> usize {
    ranks.iter().max().map_or(0, |m| m + 1)
}

/// Counter-clockwise (as drawn, y down) from the pad met first leaving `corner`.
fn counter_clockwise(points: &[(f64, f64)], corner: StartCorner) -> Vec<usize> {
    let (min_x, max_x) = extent(points, |p| p.0);
    let (min_y, max_y) = extent(points, |p| p.1);
    let (cx, cy) = ((min_x + max_x) / 2.0, (min_y + max_y) / 2.0);
    let corner_x = if corner.is_right() { max_x } else { min_x };
    let corner_y = if corner.is_bottom() { max_y } else { min_y };
    let angle = |x: f64, y: f64| (-(y - cy)).atan2(x - cx);
    let from = angle(corner_x, corner_y);
    let turn = |p: &(f64, f64)| {
        let t = (angle(p.0, p.1) - from).rem_euclid(std::f64::consts::TAU);
        if t > std::f64::consts::TAU - 1e-9 {
            0.0
        } else {
            t
        }
    };
    let mut order: Vec<usize> = (0..points.len()).collect();
    order.sort_by(|&a, &b| turn(&points[a]).total_cmp(&turn(&points[b])));
    order
}

#[cfg(test)]
mod tests;
