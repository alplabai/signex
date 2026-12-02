//! The layer order a pick follows (#2722): each item's place as the view
//! draws it, the active (or highlighted) layer over the rest and the other
//! copper dimmed under it. Built with the selection index, which a view
//! change rebuilds.

use pcb_geom::{ItemRef, LayerOrder, LayerPlace};
use signex_renderer::pcb::{Emphasis, PcbLayerView, pad_layer_names};
use signex_types::pcb::PcbBoard;

fn place(emphasis: Emphasis) -> LayerPlace {
    match emphasis {
        Emphasis::Active => LayerPlace::OnTop,
        Emphasis::Normal => LayerPlace::Level,
        Emphasis::Dimmed => LayerPlace::Under,
    }
}

/// Where each item of `board` is drawn under `view`. A footprint body
/// follows the side it is on, a pad its copper, a via its span.
pub(super) fn layer_order(board: &PcbBoard, view: &PcbLayerView) -> LayerOrder {
    let mut order = LayerOrder::default();
    let on = |name: &String| place(view.emphasis(std::slice::from_ref(name)));
    for footprint in &board.footprints {
        order.set(ItemRef::Footprint(footprint.uuid), on(&footprint.layer));
        for pad in &footprint.pads {
            let item = ItemRef::Pad {
                footprint: footprint.uuid,
                pad: pad.uuid,
            };
            order.set(item, place(view.emphasis(pad_layer_names(footprint, pad))));
        }
    }
    for segment in &board.segments {
        order.set(ItemRef::Track(segment.uuid), on(&segment.layer));
    }
    for via in &board.vias {
        order.set(ItemRef::Via(via.uuid), place(view.emphasis(&via.layers)));
    }
    for zone in &board.zones {
        if let Some(kind) = pcb_geom::PickKind::of_zone(zone) {
            let item = ItemRef::Zone {
                zone: zone.uuid,
                kind,
            };
            order.set(item, on(&zone.layer));
        }
    }
    for arc in &board.free.arcs {
        order.set(ItemRef::Arc(arc.uuid), on(&arc.layer));
    }
    let frame = signex_types::pcb_free::free_pad_frame();
    for pad in &board.free.pads {
        let names = pad_layer_names(&frame, pad);
        order.set(ItemRef::FreePad(pad.uuid), place(view.emphasis(names)));
    }
    for text in &board.texts {
        order.set(ItemRef::Text(text.uuid), on(&text.layer));
    }
    for dimension in &board.free.dimensions {
        order.set(ItemRef::Dimension(dimension.uuid), on(&dimension.layer));
    }
    for graphic in &board.graphics {
        if let Some(kind) = graphic.kind() {
            let item = ItemRef::Graphic {
                graphic: graphic.uuid,
                kind: pcb_geom::PickKind::of_graphic(kind),
            };
            order.set(item, on(&graphic.layer));
        }
    }
    order
}
