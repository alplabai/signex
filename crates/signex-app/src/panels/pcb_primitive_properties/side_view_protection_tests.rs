//! #3618: the side view draws a via's protection per face, as the Via
//! panel's cross-section did (mockup row 96): the solder mask over each
//! face it reaches, closed over a tented face and opened round the ring (or
//! the hole's edge) by the expansion over an open one; the fill or the plug
//! from its side; a copper cap over each face of a filled, capped via. The
//! drawing is read back from the kit's primitives.

use iced::Rectangle;
use pcb_geom::ItemRef;
use signex_types::pcb::MaskExpansion;
use signex_types::pcb_layer::{CopperLayer, InnerCopper};
use signex_types::pcb_via_protection::{Ipc4761, PlugSide, ViaFill, ViaProtection};
use signex_widgets::property_illustration::{Ink, Paint, Part, Primitive};
use uuid::Uuid;

use super::{SideSizes, spec};
use crate::app::Signex;
use crate::kit::route_drawing::{SectionGeometry, via_section_illustration};
use crate::kit::section_geometry;
use crate::panels::PanelContext;
use crate::panels::pcb_primitive_properties::drawing::fixture;
use crate::panels::pcb_primitive_properties::rows::Look;
use crate::panels::pcb_primitive_properties::{MaskSideFacts, SideViewFacts, ViaFacts};

/// Slack for comparing drawn coordinates.
const EPS: f32 = 0.05;

fn context() -> PanelContext {
    let (app, _boot) = Signex::new();
    app.document_view.panel_ctx.clone()
}

fn inner(n: u8) -> CopperLayer {
    CopperLayer::Inner(InnerCopper::new(n).expect("an inner layer"))
}

/// One placed via, 0.6 / 0.3, drilled over `span` of four rows, with
/// `protection` (`None`: the selection's vias differ).
fn via(span: (usize, usize), protection: Option<ViaProtection>) -> ViaFacts {
    let layers = [CopperLayer::Top, inner(1), inner(2), CopperLayer::Bottom];
    let side = SideViewFacts {
        copper: layers.into_iter().zip([0.079, 1.4, 0.079, 0.0]).collect(),
        span,
        bare_rows: Vec::new(),
        depth_mm: 1.6,
        is_micro: false,
    };
    ViaFacts {
        common: fixture::common(vec![ItemRef::Via(Uuid::from_u128(1))]),
        x: None,
        y: None,
        diameter: Some(0.6),
        hole: Some(0.3),
        span: None,
        span_ends: (None, None),
        layers: Vec::new(),
        locked: Some(false),
        mode: None,
        layer_sizes: Vec::new(),
        top: MaskSideFacts::default(),
        bottom: MaskSideFacts::default(),
        from_hole_edge: Some(false),
        types: Vec::new(),
        via_type: None,
        type_size: None,
        overridden: Some(false),
        overridden_sizes: None,
        protection,
        drill_pair: None,
        finished_hole: None,
        min_drill: None,
        reaches: (span.0 == 0, span.1 == 3),
        view_layer: None,
        side: Some(side),
    }
}

/// The side view the Via panel draws for `f`, read back.
struct Drawn {
    g: SectionGeometry,
    parts: Vec<Part>,
}

impl Drawn {
    fn of(f: &ViaFacts) -> Self {
        let ctx = context();
        let side = f.side.clone().expect("the via has a side view");
        let sizes = SideSizes::of_via(f).expect("shared sizes");
        let s = spec(Look::of(&ctx), &side, &sizes);
        Self {
            g: section_geometry(&s),
            parts: via_section_illustration(&s)
                .visible_parts()
                .cloned()
                .collect(),
        }
    }

    fn vx(&self) -> f32 {
        self.g.via_x[0]
    }

    fn rects(&self) -> Vec<(Rectangle, &Part)> {
        self.parts
            .iter()
            .filter_map(|p| match &p.primitive {
                Primitive::Rect { rect } => Some((*rect, p)),
                _ => None,
            })
            .collect()
    }

    /// Rects as wide as the hole, on the barrel's centre line.
    fn in_hole(&self) -> Vec<(Rectangle, &Part)> {
        let (vx, hh) = (self.vx(), self.g.hole_half);
        self.rects()
            .into_iter()
            .filter(|(r, _)| {
                (r.width - 2.0 * hh).abs() < EPS && (r.x + r.width / 2.0 - vx).abs() < EPS
            })
            .collect()
    }

    /// The fill: the hole's whole depth.
    fn fill(&self) -> Option<&Part> {
        let (top, bottom) = self.g.barrel;
        self.in_hole()
            .into_iter()
            .find(|(r, _)| (r.y - top).abs() < EPS && (r.y + r.height - bottom).abs() < EPS)
            .map(|(_, p)| p)
    }

    /// The plug from the top face (`true`) or the bottom: part of the
    /// depth, from that face in.
    fn plug(&self, from_top: bool) -> Option<f32> {
        let (top, bottom) = self.g.barrel;
        let depth = bottom - top;
        self.in_hole()
            .into_iter()
            .find(|(r, _)| {
                let partial = r.height < depth - 1.0;
                let at = if from_top {
                    (r.y - top).abs() < EPS
                } else {
                    (r.y + r.height - bottom).abs() < EPS
                };
                partial && at
            })
            .map(|(r, _)| r.height)
    }

    /// A cap: a ring-wide rect outside the outer pad of that face.
    fn cap(&self, on_top: bool) -> bool {
        let (vx, ph) = (self.vx(), self.g.pad_half);
        let first = self.g.rows_y[0];
        let last = *self.g.rows_y.last().expect("rows");
        self.rects().into_iter().any(|(r, _)| {
            let ring_wide = (r.width - 2.0 * ph).abs() < EPS && (r.x - (vx - ph)).abs() < EPS;
            let outside = if on_top {
                r.y + r.height <= first - 2.0 + EPS
            } else {
                r.y >= last + 2.0 - EPS
            };
            ring_wide && outside
        })
    }

    /// The horizontal lines beyond the outer copper of a face: its mask.
    fn mask(&self, on_top: bool) -> Vec<(f32, f32, Paint)> {
        let first = self.g.rows_y[0];
        let last = *self.g.rows_y.last().expect("rows");
        self.parts
            .iter()
            .filter_map(|p| match &p.primitive {
                Primitive::Line { from, to } if (from.y - to.y).abs() < EPS => {
                    let beyond = if on_top {
                        from.y < first - 0.5
                    } else {
                        from.y > last + 0.5
                    };
                    let paint = p.style.stroke.map(|s| s.paint)?;
                    beyond.then_some((from.x.min(to.x), from.x.max(to.x), paint))
                }
                _ => None,
            })
            .collect()
    }

    /// The face's mask is one line across the via: closed, a tent.
    fn tented(&self, on_top: bool) -> bool {
        let (vx, ph) = (self.vx(), self.g.pad_half);
        self.mask(on_top)
            .iter()
            .any(|&(a, b, _)| a < vx - ph && b > vx + ph)
    }

    /// The gap the face's mask leaves round the via; `None` when there is
    /// no mask or it is closed.
    fn opening(&self, on_top: bool) -> Option<f32> {
        let vx = self.vx();
        let lines = self.mask(on_top);
        let left = lines
            .iter()
            .filter(|l| l.1 <= vx)
            .map(|l| l.1)
            .fold(None, |m: Option<f32>, x| Some(m.map_or(x, |m| m.max(x))))?;
        let right = lines
            .iter()
            .filter(|l| l.0 >= vx)
            .map(|l| l.0)
            .fold(None, |m: Option<f32>, x| Some(m.map_or(x, |m| m.min(x))))?;
        Some(right - left)
    }
}

/// Every IPC-4761 type the Protection dropdown sets draws its parts on each
/// face: a tent closes the mask, an open face has an opening, the fill fills
/// the hole, a plug sits on its side, a cap covers each face.
#[test]
fn every_protection_type_draws_its_parts_per_face() {
    for class in Ipc4761::ALL {
        let Some(p) = class.preset() else { continue };
        let d = Drawn::of(&via((0, 3), Some(p)));
        let plugged = p.fill == ViaFill::Plugged;
        assert_eq!(d.fill().is_some(), p.fill.is_filled(), "{class:?} fill");
        assert_eq!(
            d.plug(true).is_some(),
            plugged && p.plug_from != PlugSide::Bottom,
            "{class:?} top plug"
        );
        assert_eq!(
            d.plug(false).is_some(),
            plugged && p.plug_from != PlugSide::Top,
            "{class:?} bottom plug"
        );
        let capped = p.capped && p.fill.is_filled();
        assert_eq!(d.cap(true), capped, "{class:?} top cap");
        assert_eq!(d.cap(false), capped, "{class:?} bottom cap");
        assert_eq!(d.tented(true), p.tented_top, "{class:?} top tent");
        assert_eq!(d.tented(false), p.tented_bottom, "{class:?} bottom tent");
        assert_eq!(
            d.opening(true).is_some(),
            !p.tented_top,
            "{class:?} top opening"
        );
        assert_eq!(
            d.opening(false).is_some(),
            !p.tented_bottom,
            "{class:?} bottom opening"
        );
    }
}

/// A via tented on top only: the top mask is closed over it, the bottom one
/// opens round the ring, and both are drawn in the mask colour.
#[test]
fn a_tented_face_closes_its_mask_and_the_other_opens() {
    let p = ViaProtection {
        tented_top: true,
        ..ViaProtection::default()
    };
    let d = Drawn::of(&via((0, 3), Some(p)));
    assert!(d.tented(true));
    assert!(!d.tented(false));
    let gap = d.opening(false).expect("the bottom opens");
    assert!(gap > 2.0 * d.g.pad_half, "{gap} round the ring");
    for (_, _, paint) in d.mask(true).into_iter().chain(d.mask(false)) {
        assert_ne!(paint, Paint::Ink(Ink::Faint), "a reached face is mask");
    }
}

/// A plug sits on its side; plugged from both sides, each plug is shorter
/// than a one-sided one, and the hole is not filled through.
#[test]
fn a_plug_sits_on_its_side() {
    let plugged = |plug_from| {
        Drawn::of(&via(
            (0, 3),
            Some(ViaProtection {
                fill: ViaFill::Plugged,
                plug_from,
                ..ViaProtection::default()
            }),
        ))
    };
    let top = plugged(PlugSide::Top);
    let one = top.plug(true).expect("plugged from the top");
    assert!(top.plug(false).is_none() && top.fill().is_none());
    let bottom = plugged(PlugSide::Bottom);
    assert!(bottom.plug(false).is_some() && bottom.plug(true).is_none());
    let both = plugged(PlugSide::Both);
    let (a, b) = (
        both.plug(true).expect("top"),
        both.plug(false).expect("bottom"),
    );
    assert!(a < one && b < one, "{a} {b} {one}");
}

/// A filled, capped via fills the hole and caps both faces; a conductive
/// fill reads as copper, a resin fill as the plain fill ink.
#[test]
fn a_filled_capped_via_fills_the_hole_and_caps_each_face() {
    let filled = |fill| {
        Drawn::of(&via(
            (0, 3),
            Some(ViaProtection {
                fill,
                capped: true,
                ..ViaProtection::default()
            }),
        ))
    };
    let fill_paint = |d: &Drawn| {
        d.fill()
            .and_then(|p| p.style.fill)
            .map(|f| f.paint)
            .expect("a filled hole")
    };
    let resin = filled(ViaFill::Resin);
    assert!(resin.cap(true) && resin.cap(false));
    assert_eq!(fill_paint(&resin), Paint::Ink(Ink::Tertiary));
    let conductive = filled(ViaFill::Conductive);
    assert!(matches!(fill_paint(&conductive), Paint::Document(_)));
    let plugged = filled(ViaFill::Plugged);
    assert!(
        !plugged.cap(true) && !plugged.cap(false),
        "a plug takes no cap"
    );
}

/// A blind via (L1–L2) reaches the top face only: its bottom mask is drawn
/// faint and closed, as no via opens it, and only the top face is capped.
#[test]
fn a_blind_via_masks_and_caps_only_the_face_it_reaches() {
    let p = ViaProtection {
        fill: ViaFill::Resin,
        capped: true,
        ..ViaProtection::default()
    };
    let d = Drawn::of(&via((0, 1), Some(p)));
    assert!(d.cap(true) && !d.cap(false));
    assert!(d.opening(true).is_some());
    let bottom = d.mask(false);
    assert!(!bottom.is_empty(), "the bottom mask is drawn");
    assert!(bottom.iter().all(|l| l.2 == Paint::Ink(Ink::Faint)));
    assert!(d.opening(false).is_none(), "nothing opens the bottom mask");
}

/// The opening is the ring plus the expansion; a larger manual expansion
/// opens wider, and measured from the hole's edge it starts at the hole.
#[test]
fn the_mask_opening_follows_the_expansion_and_the_hole_edge() {
    let open = Some(ViaProtection::default());
    let ring = Drawn::of(&via((0, 3), open)).opening(true).expect("open");
    let mut wide = via((0, 3), open);
    wide.top = MaskSideFacts {
        expansion: Some(MaskExpansion::Manual { mm: 0.2 }),
        tented: Some(false),
    };
    let wider = Drawn::of(&wide).opening(true).expect("open");
    assert!(wider > ring + 1.0, "{wider} {ring}");
    let mut edge = via((0, 3), open);
    edge.from_hole_edge = Some(true);
    let d = Drawn::of(&edge);
    let from_hole = d.opening(true).expect("open");
    assert!(from_hole < ring, "{from_hole} {ring}");
    assert!(from_hole > 2.0 * d.g.hole_half, "{from_hole}");
}

/// #3635: each face's mask is drawn in its own layer's colour: the top in
/// Solder Mask Top's, the bottom in Solder Mask Bottom's.
#[test]
fn each_face_is_masked_in_its_own_layers_colour() {
    use crate::pcb_canvas::layer_style::layer_colour;
    use signex_types::pcb_layer::{PcbLayer, TechnicalLayer};
    let ctx = context();
    let colour = |t| Paint::Document(layer_colour(PcbLayer::Technical(t), &ctx.tokens));
    let (top, bottom) = (
        colour(TechnicalLayer::SolderMaskTop),
        colour(TechnicalLayer::SolderMaskBottom),
    );
    assert_ne!(top, bottom, "the theme tells the faces apart");
    let d = Drawn::of(&via((0, 3), Some(ViaProtection::default())));
    let paints = |on_top: bool| -> Vec<Paint> { d.mask(on_top).iter().map(|l| l.2).collect() };
    let (on_top, on_bottom) = (paints(true), paints(false));
    assert!(!on_top.is_empty() && !on_bottom.is_empty());
    assert!(on_top.iter().all(|p| *p == top), "{on_top:?}");
    assert!(on_bottom.iter().all(|p| *p == bottom), "{on_bottom:?}");
}

/// An open via (no tent, fill, plug or cap) draws none of them, only the
/// mask opened on both faces.
#[test]
fn an_open_via_draws_no_protection() {
    let d = Drawn::of(&via((0, 3), Some(ViaProtection::default())));
    assert!(d.fill().is_none());
    assert!(d.plug(true).is_none() && d.plug(false).is_none());
    assert!(!d.cap(true) && !d.cap(false));
    assert!(!d.tented(true) && !d.tented(false));
    assert!(d.opening(true).is_some() && d.opening(false).is_some());
}
