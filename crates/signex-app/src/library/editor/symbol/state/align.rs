//! Align and Distribute for the symbol editor (#3482): the schematic
//! editor's rows (`app/actions.rs`, `align_selected`) on a symbol's pins and
//! graphics. Each item is one anchor point (a pin's connection point, a
//! graphic's geometry centre); Align moves every anchor onto the extreme or
//! the middle of them, Distribute spreads them evenly between the two
//! outermost. A symbol's y axis points up, so Top is the largest y.

use super::rotation::graphic_geometry_center;
use super::*;

/// One Align or Distribute row.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SymbolAlign {
    Left,
    Right,
    Top,
    Bottom,
    HorizontalCenters,
    VerticalCenters,
    DistributeHorizontally,
    DistributeVertically,
}

impl SymbolAlign {
    /// Items the row needs: two to line up, three to spread (two have
    /// nothing between them).
    pub fn min_items(self) -> usize {
        match self {
            Self::DistributeHorizontally | Self::DistributeVertically => 3,
            _ => 2,
        }
    }
}

/// How many pins and graphics `sel` names (`All` counts what `view` shows);
/// none for no selection and for a field.
pub fn selected_len(sym: &Symbol, sel: &Option<SymbolSelection>, view: PartView) -> usize {
    selected_items(sym, sel, view).map_or(0, |(pins, graphics)| pins.len() + graphics.len())
}

#[derive(Clone, Copy)]
enum Item {
    Pin(usize),
    Graphic(usize),
}

/// Move the selection as `op` says. `true` when something moved; a selection
/// too small for `op` and one already in place move nothing.
pub fn align_selected(
    sym: &mut Symbol,
    sel: &Option<SymbolSelection>,
    view: PartView,
    op: SymbolAlign,
) -> bool {
    let Some((pins, graphics)) = selected_items(sym, sel, view) else {
        return false;
    };
    let mut anchors: Vec<(Item, [f64; 2])> = Vec::new();
    for i in pins {
        if let Some(pin) = sym.pins.get(i) {
            anchors.push((Item::Pin(i), pin.position));
        }
    }
    for i in graphics {
        if let Some(g) = sym.graphics.get(i) {
            anchors.push((Item::Graphic(i), graphic_geometry_center(&g.kind)));
        }
    }
    if anchors.len() < op.min_items() {
        return false;
    }
    let mut moved = false;
    for (item, (dx, dy)) in offsets(&anchors, op) {
        if dx.abs() <= MOVED_MM && dy.abs() <= MOVED_MM {
            continue;
        }
        moved = true;
        match item {
            Item::Pin(i) => {
                sym.pins[i].position[0] += dx;
                sym.pins[i].position[1] += dy;
            }
            Item::Graphic(i) => translate_graphic_by(&mut sym.graphics[i].kind, dx, dy),
        }
    }
    moved
}

/// A shift smaller than this is no move (the schematic's threshold).
const MOVED_MM: f64 = 0.001;

/// The shift of each anchor that `op` asks for.
fn offsets(anchors: &[(Item, [f64; 2])], op: SymbolAlign) -> Vec<(Item, (f64, f64))> {
    let axis = |k: usize| {
        let lo = anchors.iter().map(|a| a.1[k]).fold(f64::INFINITY, f64::min);
        let hi = anchors
            .iter()
            .map(|a| a.1[k])
            .fold(f64::NEG_INFINITY, f64::max);
        (lo, hi)
    };
    let (x_lo, x_hi) = axis(0);
    let (y_lo, y_hi) = axis(1);
    match op {
        SymbolAlign::Left => shifts(anchors, |p| (x_lo - p[0], 0.0)),
        SymbolAlign::Right => shifts(anchors, |p| (x_hi - p[0], 0.0)),
        SymbolAlign::Top => shifts(anchors, |p| (0.0, y_hi - p[1])),
        SymbolAlign::Bottom => shifts(anchors, |p| (0.0, y_lo - p[1])),
        SymbolAlign::HorizontalCenters => shifts(anchors, |p| ((x_lo + x_hi) / 2.0 - p[0], 0.0)),
        SymbolAlign::VerticalCenters => shifts(anchors, |p| (0.0, (y_lo + y_hi) / 2.0 - p[1])),
        SymbolAlign::DistributeHorizontally => spread(anchors, 0, x_lo, x_hi),
        SymbolAlign::DistributeVertically => spread(anchors, 1, y_lo, y_hi),
    }
}

fn shifts(
    anchors: &[(Item, [f64; 2])],
    shift: impl Fn([f64; 2]) -> (f64, f64),
) -> Vec<(Item, (f64, f64))> {
    anchors.iter().map(|&(item, p)| (item, shift(p))).collect()
}

/// Spread the anchors evenly along axis `k` between `lo` and `hi`, in the
/// order they already have along it.
fn spread(anchors: &[(Item, [f64; 2])], k: usize, lo: f64, hi: f64) -> Vec<(Item, (f64, f64))> {
    let mut order: Vec<usize> = (0..anchors.len()).collect();
    order.sort_by(|&a, &b| anchors[a].1[k].total_cmp(&anchors[b].1[k]));
    let step = (hi - lo) / (anchors.len() - 1) as f64;
    order
        .into_iter()
        .enumerate()
        .map(|(rank, i)| {
            let shift = lo + step * rank as f64 - anchors[i].1[k];
            let by = if k == 0 { (shift, 0.0) } else { (0.0, shift) };
            (anchors[i].0, by)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn symbol_with_pins(at: &[[f64; 2]]) -> Symbol {
        let mut sym = Symbol::empty("T");
        for p in at {
            let idx = add_pin(&mut sym, p[0], p[1], PartView::normal(1));
            sym.pins[idx].position = *p;
        }
        sym
    }

    fn positions(sym: &Symbol) -> Vec<[f64; 2]> {
        sym.pins.iter().map(|p| p.position).collect()
    }

    #[test]
    fn left_and_right_line_the_anchors_up_on_the_extreme() {
        let mut sym = symbol_with_pins(&[[1.0, 0.0], [4.0, 2.0], [7.0, 5.0]]);
        let sel = Some(SymbolSelection::All);
        let view = PartView::normal(1);
        assert!(align_selected(&mut sym, &sel, view, SymbolAlign::Left));
        assert_eq!(positions(&sym), [[1.0, 0.0], [1.0, 2.0], [1.0, 5.0]]);
        // Anchors already on the extreme move nothing.
        assert!(!align_selected(&mut sym, &sel, view, SymbolAlign::Left));
        assert!(!align_selected(&mut sym, &sel, view, SymbolAlign::Right));
        // One anchor off the line: Right moves the others onto the largest x.
        sym.pins[1].position = [3.0, 2.0];
        assert!(align_selected(&mut sym, &sel, view, SymbolAlign::Right));
        assert_eq!(positions(&sym), [[3.0, 0.0], [3.0, 2.0], [3.0, 5.0]]);
    }

    #[test]
    fn top_is_the_largest_y_and_bottom_the_smallest() {
        let mut sym = symbol_with_pins(&[[0.0, 1.0], [2.0, 4.0]]);
        let sel = Some(SymbolSelection::All);
        let view = PartView::normal(1);
        assert!(align_selected(&mut sym, &sel, view, SymbolAlign::Top));
        assert_eq!(positions(&sym), [[0.0, 4.0], [2.0, 4.0]]);
        let mut sym = symbol_with_pins(&[[0.0, 1.0], [2.0, 4.0]]);
        assert!(align_selected(&mut sym, &sel, view, SymbolAlign::Bottom));
        assert_eq!(positions(&sym), [[0.0, 1.0], [2.0, 1.0]]);
    }

    #[test]
    fn centres_go_to_the_middle_of_the_extremes() {
        let mut sym = symbol_with_pins(&[[0.0, 0.0], [2.0, 6.0], [10.0, 2.0]]);
        let sel = Some(SymbolSelection::All);
        let view = PartView::normal(1);
        assert!(align_selected(
            &mut sym,
            &sel,
            view,
            SymbolAlign::HorizontalCenters
        ));
        assert_eq!(positions(&sym), [[5.0, 0.0], [5.0, 6.0], [5.0, 2.0]]);
        assert!(align_selected(
            &mut sym,
            &sel,
            view,
            SymbolAlign::VerticalCenters
        ));
        assert_eq!(positions(&sym), [[5.0, 3.0], [5.0, 3.0], [5.0, 3.0]]);
    }

    #[test]
    fn distribute_spreads_evenly_in_the_existing_order() {
        let mut sym = symbol_with_pins(&[[0.0, 0.0], [9.0, 0.0], [2.0, 0.0], [6.0, 0.0]]);
        let sel = Some(SymbolSelection::All);
        assert!(align_selected(
            &mut sym,
            &sel,
            PartView::normal(1),
            SymbolAlign::DistributeHorizontally
        ));
        assert_eq!(
            positions(&sym),
            [[0.0, 0.0], [9.0, 0.0], [3.0, 0.0], [6.0, 0.0]]
        );
    }

    #[test]
    fn a_selection_too_small_for_the_row_moves_nothing() {
        let mut sym = symbol_with_pins(&[[0.0, 0.0], [5.0, 5.0]]);
        let before = positions(&sym);
        let view = PartView::normal(1);
        assert!(!align_selected(
            &mut sym,
            &Some(SymbolSelection::Pin(0)),
            view,
            SymbolAlign::Left
        ));
        assert!(!align_selected(
            &mut sym,
            &Some(SymbolSelection::All),
            view,
            SymbolAlign::DistributeVertically
        ));
        assert_eq!(positions(&sym), before);
    }

    #[test]
    fn anchors_already_in_place_report_no_move() {
        let mut sym = symbol_with_pins(&[[1.0, 0.0], [1.0, 3.0]]);
        assert!(!align_selected(
            &mut sym,
            &Some(SymbolSelection::All),
            PartView::normal(1),
            SymbolAlign::Left
        ));
    }

    /// A graphic's anchor is its geometry centre, not a corner: a rectangle
    /// from (4, 2) to (8, 6) lines up on a pin by its centre (6, 4).
    #[test]
    fn a_graphic_lines_up_by_its_geometry_centre() {
        use signex_library::{SymbolGraphic, SymbolGraphicKind};
        let with_rect = || {
            let mut sym = symbol_with_pins(&[[0.0, 0.0]]);
            sym.graphics.push(SymbolGraphic {
                body_style: 1,
                kind: SymbolGraphicKind::Rectangle {
                    from: [4.0, 2.0],
                    to: [8.0, 6.0],
                },
                stroke_width: 0.15,
                fill: None,
                part_number: 0,
                unfilled: true,
            });
            sym
        };
        let rect = |sym: &Symbol| match &sym.graphics[0].kind {
            SymbolGraphicKind::Rectangle { from, to } => (*from, *to),
            other => panic!("not a rectangle: {other:?}"),
        };
        let sel = Some(SymbolSelection::Multiple {
            pin_indices: vec![0],
            graphic_indices: vec![0],
        });
        let view = PartView::normal(1);

        let mut sym = with_rect();
        assert!(align_selected(&mut sym, &sel, view, SymbolAlign::Left));
        assert_eq!(rect(&sym), ([-2.0, 2.0], [2.0, 6.0]), "centre onto x = 0");
        assert_eq!(positions(&sym), [[0.0, 0.0]]);

        let mut sym = with_rect();
        assert!(align_selected(&mut sym, &sel, view, SymbolAlign::Top));
        assert_eq!(positions(&sym), [[0.0, 4.0]], "the pin onto the centre's y");
        assert_eq!(rect(&sym), ([4.0, 2.0], [8.0, 6.0]));
    }
}
