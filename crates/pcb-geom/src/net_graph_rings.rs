//! Whether a via's or pad's ring is used, layer by layer (#3499): the
//! copper of its net that meets the ring there. Read on a graph built with
//! every ring ([`super::net_graph_all_rings`]), so a track that touched
//! only a removed ring still counts.

use crate::area_touch::shape_meets_area;

use super::{NetGraph, NetNode};

impl NetGraph {
    /// The [`crate::layer_bit`] mask of the layers on which node `index`
    /// meets other copper of its net: an item it touches, on the layers both
    /// are on, or the copper a zone of its net's outline holds on that
    /// zone's layers (#4266), filled or not. A pass-by that does not touch
    /// the node is no contact.
    pub fn contact_layers(&self, index: usize) -> u32 {
        let node = &self.nodes[index];
        let mut mask = 0;
        for &other in &self.neighbours[index] {
            mask |= shared_layers(node, &self.nodes[other]);
        }
        for zone in self.zones.iter().filter(|z| z.net == node.net) {
            for piece in &zone.copper {
                let near = piece.bounds().is_some_and(|b| b.intersects(&node.bounds));
                if near {
                    mask |= piece_contact(node, zone.layers, piece);
                }
            }
        }
        mask
    }
}

/// The layers of `zone_layers` on which a piece of `node` meets `piece`, one
/// piece of a zone's copper.
fn piece_contact(node: &NetNode, zone_layers: u32, piece: &crate::region::Polygon) -> u32 {
    let mut mask = 0;
    for (layers, shape) in &node.pieces {
        let on = layers & zone_layers;
        if on != 0 && shape_meets_area(shape, piece) {
            mask |= on;
        }
    }
    mask
}

/// The layers on which pieces of `a` and `b` overlap.
fn shared_layers(a: &NetNode, b: &NetNode) -> u32 {
    let mut mask = 0;
    for (la, sa) in &a.pieces {
        for (lb, sb) in &b.pieces {
            if la & lb != 0 && sa.overlaps(sb) {
                mask |= la & lb;
            }
        }
    }
    mask
}
