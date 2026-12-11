//! The canvas's connection routes (#3181), worked out once per state of the
//! diagram instead of on every frame and every hit test: a detour search
//! grows with the number of blocks, and a pan or a zoom redraws without
//! changing the diagram.

use std::cell::RefCell;
use std::rc::Rc;

use iced::Point;
use signex_types::block_diagram::{BlockDiagram, DiagramRoutes, LabelSide};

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
/// diagram the Model owns, and worked out again once it differs.
#[derive(Debug, Default)]
pub(super) struct RouteMemo(RefCell<Option<(BlockDiagram, Rc<DiagramRoutes>)>>);

impl RouteMemo {
    /// The routes of `diagram`: the kept ones while it is the diagram they
    /// were worked out for.
    pub(super) fn of(&self, diagram: &BlockDiagram) -> Rc<DiagramRoutes> {
        let mut kept = self.0.borrow_mut();
        if let Some((routed, routes)) = kept.as_ref()
            && routed == diagram
        {
            return Rc::clone(routes);
        }
        let routes = Rc::new(diagram.routes());
        *kept = Some((diagram.clone(), Rc::clone(&routes)));
        routes
    }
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

    #[test]
    fn the_routes_are_kept_until_the_diagram_changes() {
        let memo = RouteMemo::default();
        let mut d = two_blocks();
        let first = memo.of(&d);
        assert!(Rc::ptr_eq(&first, &memo.of(&d)), "a redraw routes nothing");
        let link = d.connections[0].id;
        assert_eq!(
            first.get(link).map(|r| r.label),
            d.label_point(&d.connections[0])
        );
        d.blocks[1].position.y += 30.0;
        let moved = memo.of(&d);
        assert!(
            !Rc::ptr_eq(&first, &moved),
            "a changed diagram routes again"
        );
        assert_eq!(
            moved.get(link).map(|r| r.points.clone()),
            d.route(&d.connections[0])
        );
    }
}
