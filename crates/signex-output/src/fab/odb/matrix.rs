//! The ODB++ matrix: the job's layers in physical order top to bottom
//! (top components, legend, paste, mask, the copper and dielectric rows of
//! the stack, the bottom's in reverse), then the drill layers, a rout layer
//! per side with pockets, the V-score layer, then the outline's rout layer
//! and the drawing layers. Each board layer's type
//! comes from `fab::roles`.

use signex_types::format::pcb_layer_token;
use signex_types::pcb::PcbBoard;
use signex_types::pcb_layer::{CopperLayer, PcbLayer, TechnicalLayer};
use signex_types::pcb_stack::LayerStack;

use super::text::entity_name;
use crate::fab::drill::DrillFile;
use crate::fab::layers::{CopperStack, Face};
use crate::fab::roles::{LayerRole, StackRow, layer_label, plane_layers, stack_rows};

/// What a matrix layer holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Source {
    Board(PcbLayer),
    Dielectric,
    Components(Face),
    /// The pockets cut from one side (#2595).
    DepthRout(Face),
    VScore,
    Drill(DrillFile),
}

/// One matrix row.
#[derive(Debug, Clone)]
pub(crate) struct MatrixLayer {
    pub name: String,
    pub source: Source,
    context: &'static str,
    kind: &'static str,
    /// The copper layer names a drill layer runs between.
    span: Option<(String, String)>,
}

/// Which layers the job holds, given what carries marks.
pub(crate) struct MatrixPlan<'a> {
    pub board: &'a PcbBoard,
    pub copper: &'a CopperStack,
    pub stack: &'a LayerStack,
    /// Board layers that carry marks or are in the layer table.
    pub used: Vec<PcbLayer>,
    /// Whether parts sit on the top, and on the bottom.
    pub parts_on: [bool; 2],
    /// The sides that have pockets, top first.
    pub depth_rout: Vec<Face>,
    pub v_score: bool,
    pub drills: &'a [DrillFile],
}

impl MatrixPlan<'_> {
    pub(crate) fn declare(&self) -> Vec<MatrixLayer> {
        use TechnicalLayer as T;
        let mut out: Vec<MatrixLayer> = Vec::new();
        if self.parts_on[0] {
            push_components(&mut out, Face::Top);
        }
        for layer in [T::SilkscreenTop, T::PasteTop, T::SolderMaskTop] {
            self.add_if_used(&mut out, PcbLayer::Technical(layer));
        }
        let mut dielectrics = 0;
        for row in self.middle() {
            match row {
                StackRow::Layer(layer) => self.add(&mut out, layer),
                StackRow::Dielectric => {
                    dielectrics += 1;
                    let name = unique(&out, format!("dielectric{dielectrics}"), None);
                    out.push(MatrixLayer {
                        name,
                        source: Source::Dielectric,
                        context: "BOARD",
                        kind: "DIELECTRIC",
                        span: None,
                    });
                }
            }
        }
        for layer in [T::SolderMaskBottom, T::PasteBottom, T::SilkscreenBottom] {
            self.add_if_used(&mut out, PcbLayer::Technical(layer));
        }
        if self.parts_on[1] {
            push_components(&mut out, Face::Bottom);
        }
        self.add_drills(&mut out);
        self.add_depth_routs(&mut out);
        if self.v_score {
            let name = unique(&out, "vscore".into(), Some("v_score".into()));
            out.push(MatrixLayer {
                name,
                source: Source::VScore,
                context: "MISC",
                kind: "DOCUMENT",
                span: None,
            });
        }
        for layer in PcbLayer::all() {
            self.add_if_used(&mut out, layer);
        }
        out
    }

    /// The copper and dielectric rows top to bottom: the stack's, with
    /// any copper layer it does not list put in copper order.
    fn middle(&self) -> Vec<StackRow> {
        let mut rows: Vec<StackRow> = stack_rows(self.stack)
            .into_iter()
            .map(|(row, _)| row)
            .filter(|row| match row {
                StackRow::Layer(layer) => layer.is_copper(),
                StackRow::Dielectric => true,
            })
            .collect();
        let copper_of = |row: &StackRow| match row {
            StackRow::Layer(PcbLayer::Copper(c)) => Some(*c),
            _ => None,
        };
        for copper in self.copper.layers() {
            if rows.iter().any(|r| copper_of(r) == Some(*copper)) {
                continue;
            }
            let below = rows
                .iter()
                .position(|r| copper_of(r).is_some_and(|c: CopperLayer| c > *copper))
                .unwrap_or(rows.len());
            rows.insert(below, StackRow::Layer(PcbLayer::Copper(*copper)));
        }
        rows
    }

    fn add_if_used(&self, out: &mut Vec<MatrixLayer>, layer: PcbLayer) {
        if self.used.contains(&layer) {
            self.add(out, layer);
        }
    }

    /// A board layer, once. The outline's rout layer runs through the
    /// whole board, top copper to bottom.
    fn add(&self, out: &mut Vec<MatrixLayer>, layer: PcbLayer) {
        if out.iter().any(|l| l.source == Source::Board(layer)) {
            return;
        }
        let plane = layer
            .copper()
            .is_some_and(|c| plane_layers(self.stack).contains(&c));
        let role = LayerRole::of(layer, plane);
        let context = match role {
            LayerRole::Signal
            | LayerRole::Plane
            | LayerRole::Legend
            | LayerRole::SolderMask
            | LayerRole::SolderPaste
            | LayerRole::BoardOutline => "BOARD",
            _ => "MISC",
        };
        let span = if role == LayerRole::BoardOutline {
            let bottom = self.copper.count();
            Some((self.copper_name(out, 1), self.copper_name(out, bottom)))
        } else {
            None
        };
        let name = unique(
            out,
            entity_name(&layer_label(self.board, self.copper, layer)),
            Some(entity_name(&pcb_layer_token(layer))),
        );
        out.push(MatrixLayer {
            name,
            source: Source::Board(layer),
            context,
            kind: role.odb_matrix_type(),
            span,
        });
    }

    /// The matrix name of the `n`-th copper layer from the top (from 1).
    fn copper_name(&self, out: &[MatrixLayer], n: usize) -> String {
        let copper = self.copper.layers()[n - 1];
        let layer = PcbLayer::Copper(copper);
        out.iter()
            .find(|l| l.source == Source::Board(layer))
            .map(|l| l.name.clone())
            .unwrap_or_else(|| entity_name(&self.copper.name(copper)))
    }

    /// One drill layer per drilled span, running between its copper.
    fn add_drills(&self, out: &mut Vec<MatrixLayer>) {
        let count = self.copper.count();
        for file in self.drills {
            let span = (
                self.copper_name(out, file.span.from),
                self.copper_name(out, file.span.to),
            );
            let wanted = format!("drill_{}", file.suffix(count).replace('-', "_"));
            out.push(MatrixLayer {
                name: unique(out, wanted, None),
                source: Source::Drill(*file),
                context: "BOARD",
                kind: LayerRole::Drill.odb_matrix_type(),
                span: Some(span),
            });
        }
    }
}

impl MatrixPlan<'_> {
    /// One rout layer per side with pockets (#2595), on that side's outer
    /// copper: the cut starts there and stops at the pocket's depth.
    fn add_depth_routs(&self, out: &mut Vec<MatrixLayer>) {
        for face in &self.depth_rout {
            let (wanted, n) = match face {
                Face::Top => ("depth_rout_top", 1),
                Face::Bottom => ("depth_rout_bot", self.copper.count()),
            };
            let copper = self.copper_name(out, n);
            out.push(MatrixLayer {
                name: unique(out, wanted.into(), None),
                source: Source::DepthRout(*face),
                context: "BOARD",
                kind: "ROUT",
                span: Some((copper.clone(), copper)),
            });
        }
    }
}

fn push_components(out: &mut Vec<MatrixLayer>, face: Face) {
    let wanted = match face {
        Face::Top => "comp_+_top",
        Face::Bottom => "comp_+_bot",
    };
    out.push(MatrixLayer {
        name: unique(out, wanted.into(), None),
        source: Source::Components(face),
        context: "BOARD",
        kind: "COMPONENT",
        span: None,
    });
}

/// `name`, or `fallback` when another layer already has `name` (a
/// mechanical layer named like another layer), or the first of them with
/// `_2`, `_3`, ... that no layer has: two rows never share a name.
fn unique(out: &[MatrixLayer], name: String, fallback: Option<String>) -> String {
    let free = |candidate: &str| !out.iter().any(|l| l.name == candidate);
    if free(&name) {
        return name;
    }
    let base = match fallback {
        Some(fallback) if free(&fallback) => return fallback,
        Some(fallback) => fallback,
        None => name,
    };
    let mut n = 2;
    loop {
        let candidate = format!("{base}_{n}");
        if free(&candidate) {
            return candidate;
        }
        n += 1;
    }
}

/// The `matrix/matrix` file of step `step`.
pub(crate) fn write_matrix(layers: &[MatrixLayer], step: &str) -> String {
    let mut out = format!("UNITS=MM\nSTEP {{\n   COL=1\n   NAME={step}\n}}\n");
    for (i, layer) in layers.iter().enumerate() {
        let (start, end) = layer.span.clone().unwrap_or_default();
        out.push_str(&format!(
            "LAYER {{\n   ROW={}\n   CONTEXT={}\n   TYPE={}\n   NAME={}\n   \
             POLARITY=POSITIVE\n   START_NAME={start}\n   END_NAME={end}\n   OLD_NAME=\n}}\n",
            i + 1,
            layer.context,
            layer.kind,
            layer.name,
        ));
    }
    out
}
