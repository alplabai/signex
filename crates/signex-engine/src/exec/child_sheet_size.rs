//! `Command::ResizeChildSheet` (#2418): a sheet symbol's width and height,
//! as the Properties Size row or the `set_sheet_symbol_size` command sets it;
//! and `Command::SetChildSheetBounds` (#4142): its top-left corner too, as
//! its left and top resize grips set it.
//!
//! A resize keeps the top-left corner. Entries on the right edge travel with
//! it, and entries on the bottom edge travel with the bottom; an entry never
//! slides along its edge (`ChildSheet::with_size`, shared with the canvas
//! grips). New bounds that move the corner move the entries of each moved
//! edge with it and leave the others in place (`ChildSheet::with_bounds`).
//! Either is refused, with nothing changed, when an edge falls under
//! [`MIN_CHILD_SHEET_EDGE_MM`], when an entry would end up past an end of
//! its edge, or when an entry that moves is connected or would land on a
//! connection (its wire would be left behind).

use signex_net::{SheetPinContacts, pt_key};
use signex_types::schematic::{ChildSheet, Point};

use crate::*;

/// Two coordinates count as one when they fall in the same 1 µm bucket.
fn same(a: f64, b: f64) -> bool {
    pt_key(&Point::new(a, 0.0)).0 == pt_key(&Point::new(b, 0.0)).0
}

/// `v` lies past `end` (greater and not the same).
fn beyond(v: f64, end: f64) -> bool {
    v > end && !same(v, end)
}

/// `child` with its top-left corner at `position` and `size`, its entries
/// moved as [`ChildSheet::with_bounds`] moves them, or the refusal.
/// `contacts` are what an entry on the sheet connects to.
pub(crate) fn reshaped_child_sheet(
    child: &ChildSheet,
    position: Point,
    size: (f64, f64),
    contacts: &SheetPinContacts,
) -> Result<ChildSheet, EngineError> {
    let (width, height) = size;
    let edge_ok = |e: f64| e.is_finite() && e >= MIN_CHILD_SHEET_EDGE_MM;
    if !edge_ok(width) || !edge_ok(height) {
        return Err(EngineError::InvalidChildSheetSize {
            width,
            height,
            min_mm: MIN_CHILD_SHEET_EDGE_MM,
        });
    }
    checked_entries(child, child.with_bounds(position, size), contacts)
}

/// `resized`, made from `child`, unless an entry is left past an end of
/// its edge (the near end only checked when that edge moved) or an entry
/// that moves is connected or lands on a connection.
fn checked_entries(
    child: &ChildSheet,
    resized: ChildSheet,
    contacts: &SheetPinContacts,
) -> Result<ChildSheet, EngineError> {
    let (x0, y0) = (child.position.x, child.position.y);
    let right = x0 + child.size.0;
    let (new_left, new_top) = (resized.position.x, resized.position.y);
    let (new_right, new_bottom) = (new_left + resized.size.0, new_top + resized.size.1);
    let (left_moved, top_moved) = (!same(x0, new_left), !same(y0, new_top));
    let mut off_border = Vec::new();
    let mut connected = Vec::new();
    for (before, pin) in child.pins.iter().zip(&resized.pins) {
        let old = before.position;
        let on_vertical_edge = same(old.x, x0) || same(old.x, right);
        let (at, near, far, near_moved) = if on_vertical_edge {
            (pin.position.y, new_top, new_bottom, top_moved)
        } else {
            (pin.position.x, new_left, new_right, left_moved)
        };
        let past_end = beyond(at, far) || (near_moved && beyond(near, at));
        if past_end {
            off_border.push(pin.name.clone());
            continue;
        }
        let moved = !same(old.x, pin.position.x) || !same(old.y, pin.position.y);
        if moved
            && (contacts.joins_pin_at(old.x, old.y)
                || contacts.hits(pin.position.x, pin.position.y))
        {
            connected.push(pin.name.clone());
        }
    }
    let sheet = child.name.clone();
    if !off_border.is_empty() {
        return Err(EngineError::ChildSheetEntriesOffBorder {
            sheet,
            entries: off_border,
        });
    }
    if !connected.is_empty() {
        return Err(EngineError::ChildSheetEntriesConnected {
            sheet,
            entries: connected,
        });
    }
    Ok(resized)
}

impl Engine {
    pub(crate) fn exec_resize_child_sheet(
        &mut self,
        before: SchematicSheet,
        cmd: Command,
    ) -> Result<CommandResult, EngineError> {
        let (sheet_id, position, size) = match cmd {
            Command::ResizeChildSheet { sheet_id, size } => (sheet_id, None, size),
            Command::SetChildSheetBounds {
                sheet_id,
                position,
                size,
            } => (sheet_id, Some(position), size),
            other => return Err(EngineError::UnsupportedCommand(other.kind())),
        };
        if let Some(p) = position.filter(|p| !p.x.is_finite() || !p.y.is_finite()) {
            return Err(EngineError::InvalidChildSheetPosition { x: p.x, y: p.y });
        }
        let Some(index) = (self.document.child_sheets.iter()).position(|cs| cs.uuid == sheet_id)
        else {
            return Ok(CommandResult::unchanged());
        };
        let child = &self.document.child_sheets[index];
        let position = position.unwrap_or(child.position);
        let kept = same(child.position.x, position.x) && same(child.position.y, position.y);
        if kept && same(child.size.0, size.0) && same(child.size.1, size.1) {
            return Ok(CommandResult::unchanged());
        }
        let contacts = SheetPinContacts::of_sheet(&self.document);
        let resized = reshaped_child_sheet(child, position, size, &contacts)?;
        self.document.child_sheets[index] = resized;
        let patch_pair = PatchPair {
            semantic: SemanticPatch::SelectionMoved,
            document: DocumentPatch::CHILD_SHEETS,
        };
        self.record_history(before, patch_pair);
        Ok(CommandResult::changed(patch_pair))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use signex_types::schematic::{FillType, SheetPin, Wire};

    fn pin(name: &str, x: f64, y: f64) -> SheetPin {
        SheetPin {
            uuid: uuid::Uuid::now_v7(),
            name: name.into(),
            direction: "input".into(),
            position: Point::new(x, y),
            rotation: 0.0,
            auto_generated: false,
            user_moved: false,
            font: Default::default(),
        }
    }

    /// A 20 x 20 symbol at (10, 10): `IN` on the left, `OUT` on the right,
    /// `B` on the bottom.
    fn child() -> ChildSheet {
        ChildSheet {
            uuid: uuid::Uuid::now_v7(),
            name: "Power".into(),
            filename: "power.snxsch".into(),
            position: Point::new(10.0, 10.0),
            size: (20.0, 20.0),
            stroke_width: 0.15,
            fill: FillType::None,
            stroke_color: None,
            fill_color: None,
            fields_autoplaced: false,
            pins: vec![
                pin("IN", 10.0, 15.0),
                pin("OUT", 30.0, 15.0),
                pin("B", 20.0, 30.0),
            ],
            instances: Vec::new(),
            library_sheet: None,
            name_font: Default::default(),
            filename_font: Default::default(),
        }
    }

    fn engine_with(child: ChildSheet, wires: Vec<Wire>) -> Engine {
        Engine::new(SchematicSheet {
            child_sheets: vec![child],
            wires,
            ..Default::default()
        })
        .expect("engine")
    }

    #[test]
    fn the_right_and_bottom_entries_follow_their_edges_in_one_undo_step() {
        let sheet = child();
        let id = sheet.uuid;
        let mut engine = engine_with(sheet, Vec::new());
        engine
            .execute(Command::ResizeChildSheet {
                sheet_id: id,
                size: (30.0, 25.0),
            })
            .expect("resized");
        let resized = &engine.document().child_sheets[0];
        assert_eq!(resized.size, (30.0, 25.0));
        assert_eq!(resized.position, Point::new(10.0, 10.0), "top-left stays");
        let at = |name: &str| {
            resized
                .pins
                .iter()
                .find(|p| p.name == name)
                .map(|p| p.position)
        };
        assert_eq!(at("IN"), Some(Point::new(10.0, 15.0)));
        assert_eq!(at("OUT"), Some(Point::new(40.0, 15.0)));
        assert_eq!(at("B"), Some(Point::new(20.0, 35.0)));
        engine.undo().expect("undo");
        assert_eq!(engine.document().child_sheets[0].size, (20.0, 20.0));
    }

    #[test]
    fn a_size_under_the_minimum_or_an_entry_past_its_edge_is_refused() {
        let sheet = child();
        let id = sheet.uuid;
        let mut engine = engine_with(sheet.clone(), Vec::new());
        for size in [(1.0, 20.0), (f64::NAN, 20.0), (20.0, f64::INFINITY)] {
            let refused = engine.execute(Command::ResizeChildSheet { sheet_id: id, size });
            assert!(
                matches!(refused, Err(EngineError::InvalidChildSheetSize { .. })),
                "{size:?}"
            );
        }
        // An 8 mm wide symbol ends at x = 18, so B (bottom, x = 20) falls off.
        let refused = engine.execute(Command::ResizeChildSheet {
            sheet_id: id,
            size: (8.0, 20.0),
        });
        assert!(
            matches!(refused, Err(EngineError::ChildSheetEntriesOffBorder { ref entries, .. }) if entries == &["B".to_string()]),
            "{refused:?}"
        );
        assert_eq!(engine.document().child_sheets[0], sheet, "nothing moved");
    }

    #[test]
    fn a_connected_entry_that_would_move_refuses_the_resize() {
        let sheet = child();
        let id = sheet.uuid;
        let wire = Wire {
            color: None,
            uuid: uuid::Uuid::now_v7(),
            start: Point::new(30.0, 15.0),
            end: Point::new(40.0, 15.0),
            stroke_width: 0.0,
            unknown_columns: Default::default(),
            locked: false,
        };
        let mut engine = engine_with(sheet.clone(), vec![wire]);
        let refused = engine.execute(Command::ResizeChildSheet {
            sheet_id: id,
            size: (25.0, 20.0),
        });
        assert!(
            matches!(refused, Err(EngineError::ChildSheetEntriesConnected { ref entries, .. }) if entries == &["OUT".to_string()]),
            "{refused:?}"
        );
        assert_eq!(engine.document().child_sheets[0], sheet);
        // Only the height changes: OUT stays, the wire keeps its entry.
        engine
            .execute(Command::ResizeChildSheet {
                sheet_id: id,
                size: (20.0, 25.0),
            })
            .expect("only the bottom entry moves");
    }

    #[test]
    fn new_bounds_move_the_moved_edges_entries_alone_in_one_undo_step() {
        let sheet = child();
        let id = sheet.uuid;
        let mut engine = engine_with(sheet.clone(), Vec::new());
        engine
            .execute(Command::SetChildSheetBounds {
                sheet_id: id,
                position: Point::new(5.0, 10.0),
                size: (25.0, 20.0),
            })
            .expect("moved the left edge");
        let moved = &engine.document().child_sheets[0];
        assert_eq!(moved.position, Point::new(5.0, 10.0));
        assert_eq!(moved.size, (25.0, 20.0));
        let at = |name: &str| {
            moved
                .pins
                .iter()
                .find(|p| p.name == name)
                .map(|p| p.position)
        };
        assert_eq!(at("IN"), Some(Point::new(5.0, 15.0)), "left follows");
        assert_eq!(at("OUT"), Some(Point::new(30.0, 15.0)), "right stays");
        assert_eq!(at("B"), Some(Point::new(20.0, 30.0)), "bottom stays");
        engine.undo().expect("undo");
        assert_eq!(engine.document().child_sheets[0], sheet, "undo restores");
    }

    #[test]
    fn a_moved_edge_that_passes_an_entry_is_refused() {
        let sheet = child();
        let id = sheet.uuid;
        let mut engine = engine_with(sheet.clone(), Vec::new());
        // The left edge at x = 22 passes B (bottom, x = 20).
        let refused = engine.execute(Command::SetChildSheetBounds {
            sheet_id: id,
            position: Point::new(22.0, 10.0),
            size: (8.0, 20.0),
        });
        assert!(
            matches!(refused, Err(EngineError::ChildSheetEntriesOffBorder { ref entries, .. }) if entries == &["B".to_string()]),
            "{refused:?}"
        );
        let refused = engine.execute(Command::SetChildSheetBounds {
            sheet_id: id,
            position: Point::new(f64::NAN, 10.0),
            size: (20.0, 20.0),
        });
        assert!(
            matches!(refused, Err(EngineError::InvalidChildSheetPosition { .. })),
            "{refused:?}"
        );
        assert_eq!(engine.document().child_sheets[0], sheet, "nothing moved");
    }
}
