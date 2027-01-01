//! The optional board-row columns that ride the foreign-column path: a cell
//! is written only for a value that differs from the default, so a board
//! that sets none has no such header and re-saves byte-identical, and an
//! older build keeps the cells it cannot read.
//!
//! The mask settings of tracks and vias (#2378): `mask_from_hole_edge` is
//! `true` or empty; a mask column is empty for the rule or an integer
//! expansion in nm for a manual one. A track's `end_cap` (#2575) is
//! `square` or `flat`, absent for Round. A track's `tented_top` /
//! `tented_bottom` (#2581, `snxpcb/1.17`) are `true` or empty, empty open.
//! A via's are the other way round (#4469): a via is covered unless a side
//! is marked open, so `false` opens that side and an empty cell covers it.
//! A `true` cell (what files before #4469 wrote) covers it too and is kept
//! as a foreign cell, so the file re-saves byte for byte. A build before
//! #4469 keeps a `false` cell as a foreign one and reads that side open, as
//! it should.
//! The pad cells and the track and via `locked` cell (#2407) are in
//! `pcb_cells`.
//!
//! A via's hole protection (IPC-4761, #2576; `snxpcb/1.15`): `via_fill` is
//! `plugged`, `resin` or `conductive`, `plug_from` is `bottom` or `both`,
//! `capped` is `true`; each is empty or absent for the default (no fill,
//! from the top, no cap). A word this build does not know stays a foreign
//! cell, like a flag's.

use super::FormatError;
use super::UnknownColumns;
use super::units::{NonFiniteField, mm_to_nm, nm_to_mm};
use crate::pcb::{PcbBoard, Via};
use crate::pcb_end_cap::EndCap;
use crate::pcb_route_attrs::{MaskExpansion, TrackAttributes, ViaAttributes, ViaMaskSide};
use crate::pcb_via_protection::{PlugSide, ViaFill};

const PASTE_MASK_COLUMN: &str = "paste_mask";
const SOLDER_MASK_COLUMN: &str = "solder_mask";
const SOLDER_MASK_TOP_COLUMN: &str = "solder_mask_top";
const SOLDER_MASK_BOTTOM_COLUMN: &str = "solder_mask_bottom";
const TENTED_TOP_COLUMN: &str = "tented_top";
const TENTED_BOTTOM_COLUMN: &str = "tented_bottom";
const FROM_HOLE_EDGE_COLUMN: &str = "mask_from_hole_edge";
const VIA_FILL_COLUMN: &str = "via_fill";
const PLUG_FROM_COLUMN: &str = "plug_from";
const CAPPED_COLUMN: &str = "capped";
/// A track's end cap (#2575), written only when not Round.
const END_CAP_COLUMN: &str = "end_cap";

const TRUE_CELL: &str = "true";
/// A via side marked open in its tenting column (#4469).
const OPEN_VIA_CELL: &str = "false";

/// `columns` with the cells of a track's non-default settings.
pub(in crate::format) fn with_track_cells(
    mut columns: UnknownColumns,
    attributes: &TrackAttributes,
) -> Result<UnknownColumns, NonFiniteField> {
    set_mask(&mut columns, PASTE_MASK_COLUMN, attributes.paste_mask)?;
    set_mask(&mut columns, SOLDER_MASK_COLUMN, attributes.solder_mask)?;
    if !attributes.end_cap.is_round() {
        columns.set(END_CAP_COLUMN, attributes.end_cap.token().to_string());
    }
    set_flag(&mut columns, TENTED_TOP_COLUMN, attributes.tented_top);
    set_flag(&mut columns, TENTED_BOTTOM_COLUMN, attributes.tented_bottom);
    Ok(columns)
}

/// A track's settings, read out of (and removed from) its row's cells.
pub(in crate::format) fn take_track_cells(
    columns: &mut UnknownColumns,
    block: &str,
    row: usize,
) -> Result<TrackAttributes, FormatError> {
    Ok(TrackAttributes {
        paste_mask: take_mask(columns, PASTE_MASK_COLUMN, block, row),
        solder_mask: take_mask(columns, SOLDER_MASK_COLUMN, block, row),
        end_cap: take_end_cap(columns),
        tented_top: take_flag(columns, TENTED_TOP_COLUMN),
        tented_bottom: take_flag(columns, TENTED_BOTTOM_COLUMN),
    })
}

/// A track's end cap (#2575): `square` or `flat`, an empty cell Round. Any
/// other value is not ours to read: it stays a foreign cell that
/// round-trips untouched, and the track reads as Round.
fn take_end_cap(columns: &mut UnknownColumns) -> EndCap {
    let read = match columns.get(END_CAP_COLUMN) {
        None => return EndCap::Round,
        Some(cell) if cell.trim().is_empty() => Some(EndCap::Round),
        Some(cell) => EndCap::from_token(cell),
    };
    match read {
        Some(cap) => {
            columns.take(END_CAP_COLUMN);
            cap
        }
        None => EndCap::Round,
    }
}

/// `columns` with the cells of a via's non-default settings.
pub(in crate::format) fn with_via_cells(
    mut columns: UnknownColumns,
    attributes: &ViaAttributes,
) -> Result<UnknownColumns, NonFiniteField> {
    set_mask(
        &mut columns,
        SOLDER_MASK_TOP_COLUMN,
        attributes.top.expansion,
    )?;
    set_mask(
        &mut columns,
        SOLDER_MASK_BOTTOM_COLUMN,
        attributes.bottom.expansion,
    )?;
    set_via_open(&mut columns, TENTED_TOP_COLUMN, attributes.top);
    set_via_open(&mut columns, TENTED_BOTTOM_COLUMN, attributes.bottom);
    set_flag(
        &mut columns,
        FROM_HOLE_EDGE_COLUMN,
        attributes.from_hole_edge,
    );
    if let Some(word) = attributes.fill.token() {
        columns.set(VIA_FILL_COLUMN, word.to_string());
    }
    if let Some(word) = attributes.plug_from.token() {
        columns.set(PLUG_FROM_COLUMN, word.to_string());
    }
    set_flag(&mut columns, CAPPED_COLUMN, attributes.capped);
    Ok(columns)
}

/// A word cell read by `parse`: an empty cell is the default; a word
/// `parse` does not know stays a foreign cell and reads as the default.
fn take_word<T: Default>(
    columns: &mut UnknownColumns,
    column: &str,
    parse: impl Fn(&str) -> Option<T>,
) -> T {
    let read = match columns.get(column) {
        None => return T::default(),
        Some(cell) if cell.trim().is_empty() => Some(T::default()),
        Some(cell) => parse(cell.trim()),
    };
    match read {
        Some(value) => {
            columns.take(column);
            value
        }
        None => T::default(),
    }
}

/// A via's settings, read out of (and removed from) its row's cells.
pub(in crate::format) fn take_via_cells(
    columns: &mut UnknownColumns,
    block: &str,
    row: usize,
) -> Result<ViaAttributes, FormatError> {
    Ok(ViaAttributes {
        top: ViaMaskSide {
            expansion: take_mask(columns, SOLDER_MASK_TOP_COLUMN, block, row),
            tented: !take_via_open(columns, TENTED_TOP_COLUMN),
        },
        bottom: ViaMaskSide {
            expansion: take_mask(columns, SOLDER_MASK_BOTTOM_COLUMN, block, row),
            tented: !take_via_open(columns, TENTED_BOTTOM_COLUMN),
        },
        from_hole_edge: take_flag(columns, FROM_HOLE_EDGE_COLUMN),
        fill: take_word(columns, VIA_FILL_COLUMN, ViaFill::from_token),
        plug_from: take_word(columns, PLUG_FROM_COLUMN, PlugSide::from_token),
        capped: take_flag(columns, CAPPED_COLUMN),
    })
}

/// How many vias of `board` have a side with its own mask expansion and no
/// tenting cell (#4486). Such a side was open before #4469 and reads as
/// covered since; nobody sets an expansion on a side meant to be covered,
/// so it was most likely left open on purpose. A side marked open, or one
/// whose row kept a tenting cell (an old `true`, a foreign word), is not
/// counted, nor a side the via does not reach: `reaches` gives whether it
/// reaches the top and the bottom copper, as a blind or buried via does
/// not, and such a side had no opening before either.
pub fn vias_covered_without_tenting_cell(
    board: &PcbBoard,
    reaches: impl Fn(&Via) -> (bool, bool),
) -> usize {
    let side_counts = |via: &Via, side: ViaMaskSide, column: &str| {
        side.tented
            && side.expansion.manual_mm().is_some()
            && via.unknown_columns.get(column).is_none()
    };
    (board.vias.iter())
        .filter(|via| {
            let (top, bottom) = reaches(via);
            (top && side_counts(via, via.attributes.top, TENTED_TOP_COLUMN))
                || (bottom && side_counts(via, via.attributes.bottom, TENTED_BOTTOM_COLUMN))
        })
        .count()
}

/// A via side's tenting cell (#4469): `false` for an open side, written over
/// any cell the row kept; none for a covered one, the default, which leaves
/// a kept `true` cell as it was read.
fn set_via_open(columns: &mut UnknownColumns, column: &str, side: ViaMaskSide) {
    if side.is_open() {
        columns.set(column, OPEN_VIA_CELL.to_string());
    }
}

/// Whether a via side's tenting cell marks it open (#4469): `false` does;
/// an empty cell covers it, as does an absent one. Any other value, `true`
/// among them, stays a foreign cell and the side reads as covered: a file
/// from before #4469 keeps its `true` cell, so it re-saves byte for byte
/// and a build before #4469 still reads that side covered.
fn take_via_open(columns: &mut UnknownColumns, column: &str) -> bool {
    match columns.get(column) {
        Some(OPEN_VIA_CELL) => {
            columns.take(column);
            true
        }
        Some("") => {
            columns.take(column);
            false
        }
        _ => false,
    }
}

fn set_flag(columns: &mut UnknownColumns, column: &str, on: bool) {
    if on {
        columns.set(column, TRUE_CELL.to_string());
    }
}

/// `true` sets the flag and an empty cell clears it; any other value is not
/// ours to read, so it stays a foreign cell and round-trips untouched.
fn take_flag(columns: &mut UnknownColumns, column: &str) -> bool {
    match columns.get(column) {
        Some(TRUE_CELL) => {
            columns.take(column);
            true
        }
        Some("") => {
            columns.take(column);
            false
        }
        _ => false,
    }
}

fn set_mask(
    columns: &mut UnknownColumns,
    column: &'static str,
    mask: MaskExpansion,
) -> Result<(), NonFiniteField> {
    if let Some(mm) = mask.manual_mm() {
        columns.set(column, mm_to_nm(mm, column)?.to_string());
    }
    Ok(())
}

/// An empty cell is the rule; a number is a manual expansion in nm. Any
/// other value is not ours to read: like a flag's, it stays a foreign cell
/// that round-trips untouched, and the mask reads as the rule.
fn take_mask(columns: &mut UnknownColumns, column: &str, block: &str, row: usize) -> MaskExpansion {
    let read = match columns.get(column) {
        None => return MaskExpansion::Rule,
        Some(cell) if cell.trim().is_empty() => Some(MaskExpansion::Rule),
        Some(cell) => super::tsv::parse_nm(cell.trim(), block, row, column)
            .ok()
            .map(|nm| MaskExpansion::Manual { mm: nm_to_mm(nm) }),
    };
    match read {
        Some(mask) => {
            columns.take(column);
            mask
        }
        None => MaskExpansion::Rule,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_settings_write_no_cell() {
        let track = with_track_cells(UnknownColumns::default(), &TrackAttributes::default());
        assert!(track.expect("finite").is_empty());
        let via = with_via_cells(UnknownColumns::default(), &ViaAttributes::default());
        assert!(via.expect("finite").is_empty());
    }

    #[test]
    fn track_settings_round_trip_through_their_cells() {
        let attributes = TrackAttributes {
            paste_mask: MaskExpansion::Manual { mm: -0.025 },
            solder_mask: MaskExpansion::Rule,
            end_cap: EndCap::Round,
            tented_top: false,
            tented_bottom: false,
        };
        let mut cells = with_track_cells(UnknownColumns::default(), &attributes).unwrap();
        assert_eq!(cells.get(PASTE_MASK_COLUMN), Some("-25000"));
        assert_eq!(cells.get(SOLDER_MASK_COLUMN), None);
        assert_eq!(cells.get(END_CAP_COLUMN), None, "Round writes no cell");
        assert_eq!(cells.get(TENTED_TOP_COLUMN), None, "open writes no cell");
        let back = take_track_cells(&mut cells, "tracks", 0).unwrap();
        assert_eq!(back, attributes);
        assert!(cells.is_empty(), "every cell read was taken");
    }

    #[test]
    fn a_track_tenting_round_trips_per_side_and_an_unknown_cell_stays_foreign() {
        let attributes = TrackAttributes {
            tented_bottom: true,
            ..TrackAttributes::default()
        };
        let mut cells = with_track_cells(UnknownColumns::default(), &attributes).unwrap();
        assert_eq!(cells.get(TENTED_TOP_COLUMN), None);
        assert_eq!(cells.get(TENTED_BOTTOM_COLUMN), Some(TRUE_CELL));
        assert_eq!(
            take_track_cells(&mut cells, "tracks", 0).unwrap(),
            attributes
        );
        assert!(cells.is_empty());
        let mut cells = UnknownColumns::default();
        cells.set(TENTED_TOP_COLUMN, "maybe".to_string());
        let read = take_track_cells(&mut cells, "tracks", 0).expect("the row still loads");
        assert!(!read.tented_top);
        let written = with_track_cells(cells, &read).expect("finite");
        assert_eq!(written.get(TENTED_TOP_COLUMN), Some("maybe"));
    }

    #[test]
    fn a_track_end_cap_round_trips_and_an_unknown_one_stays_foreign() {
        for cap in [EndCap::Square, EndCap::Flat] {
            let attributes = TrackAttributes {
                end_cap: cap,
                ..TrackAttributes::default()
            };
            let mut cells = with_track_cells(UnknownColumns::default(), &attributes).unwrap();
            assert_eq!(cells.get(END_CAP_COLUMN), Some(cap.token()));
            let back = take_track_cells(&mut cells, "tracks", 0).unwrap();
            assert_eq!(back.end_cap, cap);
            assert!(cells.is_empty());
        }
        let mut cells = UnknownColumns::default();
        cells.set(END_CAP_COLUMN, "chamfer".to_string());
        let read = take_track_cells(&mut cells, "tracks", 0).expect("the row still loads");
        assert_eq!(read.end_cap, EndCap::Round);
        let written = with_track_cells(cells, &read).expect("finite");
        assert_eq!(written.get(END_CAP_COLUMN), Some("chamfer"));
    }

    #[test]
    fn via_settings_round_trip_through_their_cells() {
        let attributes = ViaAttributes {
            top: ViaMaskSide {
                expansion: MaskExpansion::Manual { mm: 0.1 },
                tented: false,
            },
            bottom: ViaMaskSide {
                expansion: MaskExpansion::Rule,
                tented: true,
            },
            from_hole_edge: true,
            ..ViaAttributes::default()
        };
        let mut cells = with_via_cells(UnknownColumns::default(), &attributes).unwrap();
        assert_eq!(cells.get(TENTED_TOP_COLUMN), Some(OPEN_VIA_CELL));
        assert_eq!(
            cells.get(TENTED_BOTTOM_COLUMN),
            None,
            "covered writes no cell"
        );
        let back = take_via_cells(&mut cells, "vias", 0).unwrap();
        assert_eq!(back, attributes);
        assert!(cells.is_empty());
    }

    /// #4469: a via side is covered unless marked open. An old file's empty
    /// cell and its `true` both read as covered; `false` reads as open.
    #[test]
    fn a_via_side_reads_covered_unless_its_cell_marks_it_open() {
        for (cell, open) in [("", false), (OPEN_VIA_CELL, true)] {
            let mut cells = UnknownColumns::default();
            cells.set(TENTED_TOP_COLUMN, cell.to_string());
            let read = take_via_cells(&mut cells, "vias", 0).unwrap();
            assert_eq!(read.top.is_open(), open, "cell {cell:?}");
            assert!(read.bottom.tented, "no cell covers the bottom");
            assert!(cells.is_empty(), "cell {cell:?} was taken");
        }
    }

    /// #4469: an old file's `true` cell reads as covered and stays a
    /// foreign cell, written back as read while the side stays covered;
    /// opening the side writes `false` over it.
    #[test]
    fn an_old_true_via_cell_is_kept_until_the_side_is_opened() {
        let mut cells = UnknownColumns::default();
        cells.set(TENTED_TOP_COLUMN, TRUE_CELL.to_string());
        let mut read = take_via_cells(&mut cells, "vias", 0).unwrap();
        assert!(read.top.tented, "true covers the side");
        assert_eq!(cells.get(TENTED_TOP_COLUMN), Some(TRUE_CELL), "kept");
        let written = with_via_cells(cells.clone(), &read).expect("finite");
        assert_eq!(written.get(TENTED_TOP_COLUMN), Some(TRUE_CELL));
        read.top.tented = false;
        let written = with_via_cells(cells, &read).expect("finite");
        assert_eq!(written.get(TENTED_TOP_COLUMN), Some(OPEN_VIA_CELL));
    }

    /// The track cells keep their own meaning (#2581): `false` is not a
    /// track word, so it stays foreign and the track side reads open.
    #[test]
    fn a_track_side_is_open_unless_tented() {
        let mut cells = UnknownColumns::default();
        cells.set(TENTED_TOP_COLUMN, OPEN_VIA_CELL.to_string());
        cells.set(TENTED_BOTTOM_COLUMN, String::new());
        let read = take_track_cells(&mut cells, "tracks", 0).unwrap();
        assert!(!read.tented_top && !read.tented_bottom);
        assert_eq!(cells.get(TENTED_TOP_COLUMN), Some(OPEN_VIA_CELL));
    }

    #[test]
    fn via_hole_protection_round_trips_through_its_cells() {
        for fill in ViaFill::ALL {
            for plug_from in PlugSide::ALL {
                for capped in [false, true] {
                    let attributes = ViaAttributes {
                        fill,
                        plug_from,
                        capped,
                        ..ViaAttributes::default()
                    };
                    let mut cells = with_via_cells(UnknownColumns::default(), &attributes).unwrap();
                    assert_eq!(cells.get(VIA_FILL_COLUMN), fill.token());
                    assert_eq!(cells.get(PLUG_FROM_COLUMN), plug_from.token());
                    assert_eq!(cells.get(CAPPED_COLUMN).is_some(), capped);
                    let back = take_via_cells(&mut cells, "vias", 0).unwrap();
                    assert_eq!(back, attributes);
                    assert!(cells.is_empty(), "every cell read was taken");
                }
            }
        }
    }

    #[test]
    fn an_unknown_fill_word_stays_foreign_and_reads_as_none() {
        let mut cells = UnknownColumns::default();
        cells.set(VIA_FILL_COLUMN, "epoxy".to_string());
        cells.set(PLUG_FROM_COLUMN, "side".to_string());
        let read = take_via_cells(&mut cells, "vias", 0).expect("the row still loads");
        assert_eq!(read.fill, ViaFill::None);
        assert_eq!(read.plug_from, PlugSide::Top);
        assert_eq!(cells.get(VIA_FILL_COLUMN), Some("epoxy"));
        assert_eq!(cells.get(PLUG_FROM_COLUMN), Some("side"));
    }

    #[test]
    fn a_cell_that_is_not_a_flag_or_a_mask_stays_foreign() {
        let mut cells = UnknownColumns::default();
        cells.set(TENTED_TOP_COLUMN, "maybe".to_string());
        let read = take_via_cells(&mut cells, "vias", 3).unwrap();
        assert!(read.top.tented, "a via side reads as covered (#4469)");
        assert_eq!(cells.get(TENTED_TOP_COLUMN), Some("maybe"));
        let written = with_via_cells(cells, &read).expect("finite");
        assert_eq!(written.get(TENTED_TOP_COLUMN), Some("maybe"));
        let mut cells = UnknownColumns::default();
        cells.set(SOLDER_MASK_COLUMN, "wide".to_string());
        let read = take_track_cells(&mut cells, "tracks", 3).expect("the row still loads");
        assert_eq!(read.solder_mask, MaskExpansion::Rule);
        assert_eq!(cells.get(SOLDER_MASK_COLUMN), Some("wide"));
        let written = with_track_cells(cells, &read).expect("finite");
        assert_eq!(written.get(SOLDER_MASK_COLUMN), Some("wide"));

        let mut cells = UnknownColumns::default();
        cells.set(SOLDER_MASK_TOP_COLUMN, "open".to_string());
        let read = take_via_cells(&mut cells, "vias", 0).expect("the row still loads");
        assert_eq!(read.top.expansion, MaskExpansion::Rule);
        assert_eq!(cells.get(SOLDER_MASK_TOP_COLUMN), Some("open"));
    }

    #[test]
    fn a_non_finite_manual_mask_is_not_written() {
        let attributes = TrackAttributes {
            solder_mask: MaskExpansion::Manual { mm: f64::NAN },
            ..TrackAttributes::default()
        };
        assert!(with_track_cells(UnknownColumns::default(), &attributes).is_err());
    }
}
