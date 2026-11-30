//! A pattern's Numbering Mask (mockup row 126, #3280): the text that lists
//! the instances the pattern suppresses. A bare number is the number the pad
//! is drawn with: its per-instance number override if it has one, else the
//! scheme's number, under Close up the closed-up one. A suppressed
//! instance has no drawn number under Close up, so the mask writes it by its
//! place: `c8` on a line or a ring (the 1-based instance along it), `r2c3` on
//! a grid or a pattern of a pattern (1-based row and column). See
//! docs/FOOTPRINT_SKETCH.md, "Suppressed pads in a pattern's numbering".

use signex_sketch::array::{GridSweep, SuppressedPads};

use super::preview::{ArrayPreview, InstancePreview};
use super::suppressed_pads::numbered_by;

/// Why a pattern's Numbering Mask text is not taken (mockup row 126).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NumberMaskRefusal {
    /// The pattern's instances are not known: a count, spacing or mask does
    /// not evaluate, or there are more than the preview walks.
    Unresolved,
    /// No instance of the pattern is drawn with this number.
    NotInPattern(String),
    /// The number is the source pad's own. The source is not skipped here,
    /// as the canvas slot rings do not offer it.
    IsSource(String),
    /// No instance of the pattern sits at this place (`c8`, `r2c3`).
    PlaceNotInPattern(String),
    /// The place is the source pad's own.
    PlaceIsSource(String),
    /// A column alone (`c8`) on a grid or a pattern of a pattern, whose
    /// places are written with their row (`r2c3`).
    PlaceNeedsRow(String),
}

/// How the mask writes the place of an instance.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MaskPlaces {
    /// `c8`: a line or a ring, one row of instances.
    Column,
    /// `r2c3`: a grid or a pattern of a pattern.
    RowColumn,
}

impl MaskPlaces {
    /// The places of a grid (`is_grid`) or of a pattern that repeats another
    /// pattern are rows and columns; a line's or a ring's are columns.
    pub fn of(is_grid: bool, is_pattern_of_pattern: bool) -> Self {
        if is_grid || is_pattern_of_pattern {
            Self::RowColumn
        } else {
            Self::Column
        }
    }
}

/// The source pad's own instance: a Grid's cell (0, 0), a Polar's
/// instance 0.
const SOURCE_INSTANCE: (u32, u32) = (0, 0);

/// The entries a Numbering Mask lists, split at commas and spaces.
pub fn number_mask_entries(text: &str) -> Vec<&str> {
    text.split(|c: char| c == ',' || c.is_whitespace())
        .filter(|entry| !entry.is_empty())
        .collect()
}

/// What a pattern's Numbering Mask reads and writes against.
#[derive(Debug, Clone, Copy)]
pub struct NumberMask<'a> {
    /// The pattern's instances from [`super::preview_array`]: the scheme's
    /// number of every slot, suppressed and masked ones flagged (a masked
    /// one by `is_masked` even when the list holds it too).
    pub preview: &'a ArrayPreview,
    /// The instances on the pattern's suppressed list, `(i, j)`.
    pub suppressed: &'a [(u32, u32)],
    /// What the numbering does with suppressed instances.
    pub mode: SuppressedPads,
    /// The order Close up deals the numbers in ([`numbered_by`]).
    pub sweep: GridSweep,
    pub places: MaskPlaces,
}

impl NumberMask<'_> {
    /// The instances `(i, j)` the text `mask` suppresses, in its order. A
    /// place names its instance. A bare number names each instance drawn
    /// with it, letters matched in either case, in the numbering the text's
    /// own places give: under Close up the kept instances are numbered with
    /// exactly the instances the text writes by place suppressed, so the
    /// text means the same before and after it is applied. An entry that is
    /// a number of the pattern is read as one before it is read as a place.
    /// A blank mask suppresses none; the source pad is refused.
    pub fn instances(&self, mask: &str) -> Result<Vec<(u32, u32)>, NumberMaskRefusal> {
        let entries = number_mask_entries(mask);
        if entries.is_empty() {
            return Ok(Vec::new());
        }
        let ArrayPreview::Instances(all) = self.preview else {
            return Err(NumberMaskRefusal::Unresolved);
        };
        let is_number = |entry: &str| {
            all.iter()
                .any(|c| c.drawn_number().eq_ignore_ascii_case(entry))
        };
        let mut placed = Vec::new();
        for &entry in &entries {
            if is_number(entry) {
                continue;
            }
            if self.places == MaskPlaces::RowColumn && is_column_place(entry) {
                return Err(NumberMaskRefusal::PlaceNeedsRow(entry.to_owned()));
            }
            let Some(at) = parse_place(entry, self.places) else {
                continue;
            };
            let cell = cell_at(all, at)
                .ok_or_else(|| NumberMaskRefusal::PlaceNotInPattern(entry.to_owned()))?;
            if cell == SOURCE_INSTANCE {
                return Err(NumberMaskRefusal::PlaceIsSource(entry.to_owned()));
            }
            placed.push(cell);
        }
        let drawn = self.drawn_with(all, &placed);
        let mut cells = Vec::new();
        for entry in entries {
            let found: Vec<(u32, u32)> = if is_number(entry) {
                drawn
                    .iter()
                    .filter(|c| c.drawn_number().eq_ignore_ascii_case(entry))
                    .filter(|c| self.mode == SuppressedPads::Skip || !c.is_skipped)
                    .map(cell_of)
                    .collect()
            } else {
                parse_place(entry, self.places)
                    .and_then(|at| cell_at(all, at))
                    .into_iter()
                    .collect()
            };
            if found.is_empty() {
                return Err(NumberMaskRefusal::NotInPattern(entry.to_owned()));
            }
            for cell in found {
                if cell == SOURCE_INSTANCE {
                    return Err(NumberMaskRefusal::IsSource(entry.to_owned()));
                }
                if !cells.contains(&cell) {
                    cells.push(cell);
                }
            }
        }
        Ok(cells)
    }

    /// What the mask shows for the suppressed list, in the pattern's order:
    /// under Skip each instance's number (the gap), under Close up its place,
    /// as it has no drawn number there. Under Close up a listed instance the
    /// preview does not hold (the count was lowered, or there are more than
    /// it walks) follows, by place, as its chip names it ([`Self::written`]).
    pub fn shown(&self) -> Vec<String> {
        let all = self.instances_known();
        let mut shown: Vec<String> = all
            .iter()
            .filter(|c| self.suppressed.contains(&cell_of(c)))
            .map(|c| self.written_of(all, c))
            .collect();
        if self.mode == SuppressedPads::CloseUp {
            let mut outside: Vec<(u32, u32)> = self
                .suppressed
                .iter()
                .copied()
                .filter(|&cell| !all.iter().any(|c| cell_of(c) == cell))
                .collect();
            outside.sort_unstable_by_key(|&(i, j)| (j, i));
            shown.extend(outside.into_iter().map(|cell| self.place_text(all, cell)));
        }
        shown
    }

    /// What the mask writes for instance `cell`, as [`Self::shown`] does:
    /// its number under Skip, its place under Close up (also for an instance
    /// the preview does not hold, so a chip and the field agree). `None`
    /// under Skip when the preview does not hold `cell`.
    pub fn written(&self, cell: (u32, u32)) -> Option<String> {
        let all = self.instances_known();
        match all.iter().find(|c| cell_of(c) == cell) {
            Some(c) => Some(self.written_of(all, c)),
            None => (self.mode == SuppressedPads::CloseUp).then(|| self.place_text(all, cell)),
        }
    }

    /// The instances the preview holds; none when it is not resolved.
    fn instances_known(&self) -> &[InstancePreview] {
        match self.preview {
            ArrayPreview::Instances(all) => all,
            ArrayPreview::Unresolved | ArrayPreview::TooMany(_) => &[],
        }
    }

    fn written_of(&self, all: &[InstancePreview], c: &InstancePreview) -> String {
        match self.mode {
            SuppressedPads::Skip => c.drawn_number().to_owned(),
            SuppressedPads::CloseUp => self.place_text(all, cell_of(c)),
        }
    }

    /// Instance `(i, j)` written by its place. A `c8` that is also a pad
    /// number of the pattern would read back as that number, so it is
    /// written `r1c8`.
    fn place_text(&self, all: &[InstancePreview], (i, j): (u32, u32)) -> String {
        let column = format!("c{}", u64::from(i) + 1);
        let is_number = all
            .iter()
            .any(|x| x.drawn_number().eq_ignore_ascii_case(&column));
        if self.places == MaskPlaces::Column && !is_number {
            return column;
        }
        format!("r{}c{}", u64::from(j) + 1, u64::from(i) + 1)
    }

    /// The instances numbered as they are drawn when exactly `placed` are
    /// suppressed. Every instance the depopulation mask drops stays dropped,
    /// a listed one too: the text leaving out its place does not bring it
    /// back.
    fn drawn_with(&self, all: &[InstancePreview], placed: &[(u32, u32)]) -> Vec<InstancePreview> {
        if self.mode == SuppressedPads::Skip {
            return all.to_vec();
        }
        let dropped = all
            .iter()
            .map(|c| InstancePreview {
                is_skipped: c.is_masked || placed.contains(&cell_of(c)),
                ..c.clone()
            })
            .collect();
        match numbered_by(self.mode, &ArrayPreview::Instances(dropped), self.sweep) {
            ArrayPreview::Instances(drawn) => drawn,
            ArrayPreview::Unresolved | ArrayPreview::TooMany(_) => Vec::new(),
        }
    }
}

fn cell_of(c: &InstancePreview) -> (u32, u32) {
    (c.i as u32, c.j as u32)
}

/// The instance at the 1-based `(row, column)`, as `(i, j)`.
fn cell_at(all: &[InstancePreview], (row, column): (u64, u64)) -> Option<(u32, u32)> {
    let i = usize::try_from(column.checked_sub(1)?).ok()?;
    let j = usize::try_from(row.checked_sub(1)?).ok()?;
    all.iter().find(|c| (c.i, c.j) == (i, j)).map(cell_of)
}

/// The 1-based `(row, column)` an entry writes: `r2c3`, or on a line or a
/// ring also `c8` (row 1), in either case. `None` when it is not a place.
fn parse_place(entry: &str, places: MaskPlaces) -> Option<(u64, u64)> {
    let entry = entry.to_ascii_lowercase();
    if let Some(rest) = entry.strip_prefix('r') {
        let (row, column) = rest.split_once('c')?;
        return Some((digits(row)?, digits(column)?));
    }
    let column = entry.strip_prefix('c')?;
    if places != MaskPlaces::Column {
        return None;
    }
    Some((1, digits(column)?))
}

/// Whether `entry` is a column alone, `c8` in either case.
fn is_column_place(entry: &str) -> bool {
    entry
        .strip_prefix(['c', 'C'])
        .and_then(digits)
        .is_some()
}

fn digits(text: &str) -> Option<u64> {
    if text.is_empty() || !text.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    text.parse().ok()
}

#[cfg(test)]
#[path = "number_mask_tests.rs"]
mod tests;
