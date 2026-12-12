//! The canvas's connection routes (#3181), worked out once per state of the
//! diagram instead of on every frame and every hit test: a detour search
//! grows with the number of blocks, and a pan or a zoom redraws without
//! changing the diagram.

use std::cell::RefCell;
use std::rc::Rc;

use iced::Point;
use signex_types::block_diagram::{BlockDiagram, DiagramRoutes, LabelSide};

use super::canvas::CanvasLook;

/// Where a connection's label text is centred, px: `off` px from its label
/// point `at`, on the side its route gives it (#3466).
pub(super) fn label_anchor(at: Point, side: LabelSide, off: f32) -> Point {
    match side {
        LabelSide::Above => Point::new(at.x, at.y - off),
        LabelSide::Below => Point::new(at.x, at.y + off),
    }
}

/// The routes of the last diagram the canvas drew, kept in the canvas's
/// widget state as a `canvas::Cache` keeps geometry: derived from the
/// diagram the Model owns and Show GND, and worked out again once either
/// differs.
#[derive(Debug, Default)]
pub(super) struct RouteMemo(RefCell<Option<(BlockDiagram, bool, Rc<DiagramRoutes>)>>);

impl RouteMemo {
    /// The routes of `diagram` as `look` draws it, a label's side counting
    /// only the lanes `look` shows: the kept ones while the diagram and
    /// Show GND are the ones they were worked out for.
    pub(super) fn of(&self, diagram: &BlockDiagram, look: CanvasLook) -> Rc<DiagramRoutes> {
        let mut kept = self.0.borrow_mut();
        if let Some((routed, ground, routes)) = kept.as_ref()
            && routed == diagram
            && *ground == look.show_ground
        {
            return Rc::clone(routes);
        }
        let routes = Rc::new(drawn_routes(diagram, look));
        *kept = Some((diagram.clone(), look.show_ground, Rc::clone(&routes)));
        routes
    }
}

/// The routes of `diagram` with label sides from the lanes `look` shows.
pub(super) fn drawn_routes(diagram: &BlockDiagram, look: CanvasLook) -> DiagramRoutes {
    diagram.routes_drawn(&|link| look.shows(link))
}

#[cfg(test)]
mod tests {
    use signex_types::block_diagram::{BlockFields, Endpoint, Interface};
    use signex_types::object_id::SequentialIds;
    use signex_types::schematic::Point;

    use super::*;

    fn two_blocks() -> BlockDiagram {
        let mut ids = SequentialIds::default();
        let mut d = BlockDiagram::new();
        let a = d.add_block(&mut ids, BlockFields::named("A", Point::new(0.0, 0.0)));
        let b = d.add_block(&mut ids, BlockFields::named("B", Point::new(60.0, 0.0)));
        let (a, b) = (a.expect("A"), b.expect("B"));
        let edge = |block| Endpoint { block, port: None };
        let link = d.connect(&mut ids, edge(a), edge(b), Interface::Signal, "EN");
        link.expect("connects");
        d
    }

    fn look(show_ground: bool) -> CanvasLook {
        let ink = iced::Color::BLACK;
        CanvasLook {
            background: iced::Color::WHITE,
            block_fill: iced::Color::WHITE,
            edge: ink,
            text: ink,
            text_secondary: ink,
            accent: ink,
            power: ink,
            unlinked: ink,
            added: ink,
            moved: ink,
            pending: ink,
            text_size: 12.0,
            slop: 4.0,
            show_ground,
        }
    }

    #[test]
    fn the_routes_are_kept_until_the_diagram_changes() {
        let memo = RouteMemo::default();
        let mut d = two_blocks();
        let first = memo.of(&d, look(false));
        assert!(
            Rc::ptr_eq(&first, &memo.of(&d, look(false))),
            "a redraw routes nothing"
        );
        let link = d.connections[0].id;
        assert_eq!(
            first.get(link).map(|r| r.label),
            d.label_point(&d.connections[0])
        );
        d.blocks[1].position.y += 30.0;
        let moved = memo.of(&d, look(false));
        assert!(
            !Rc::ptr_eq(&first, &moved),
            "a changed diagram routes again"
        );
        assert_eq!(
            moved.get(link).map(|r| r.points.clone()),
            d.route(&d.connections[0])
        );
    }

    /// #3466 (Caner, 2026-12-12): with Show GND off the hidden ground lane
    /// does not count, so "+5V" beside it keeps its label above; ticking
    /// Show GND routes again and the lower lane takes its label below.
    #[test]
    fn a_lane_beside_a_hidden_ground_keeps_its_label_above() {
        let mut ids = SequentialIds::default();
        let mut d = BlockDiagram::new();
        let a = d.add_block(&mut ids, BlockFields::named("A", Point::new(0.0, 0.0)));
        let b = d.add_block(&mut ids, BlockFields::named("B", Point::new(60.0, 0.0)));
        let (a, b) = (a.expect("A"), b.expect("B"));
        let edge = |block| Endpoint { block, port: None };
        let mut connect = |label| {
            d.connect(&mut ids, edge(a), edge(b), Interface::Power, label)
                .expect("connects")
        };
        let (five, gnd) = (connect("+5V"), connect("GND"));
        let memo = RouteMemo::default();
        let hidden = memo.of(&d, look(false));
        assert_eq!(hidden.get(five).unwrap().label_side, LabelSide::Above);
        let shown = memo.of(&d, look(true));
        assert!(!Rc::ptr_eq(&hidden, &shown), "Show GND routes again");
        let sides = [five, gnd].map(|id| shown.get(id).unwrap().label_side);
        assert!(sides.contains(&LabelSide::Below), "{sides:?}");
    }
}
