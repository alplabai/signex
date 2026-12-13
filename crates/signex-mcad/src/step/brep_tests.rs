use super::*;
use crate::alloc_count::allocations;
use crate::board_body;

/// #3769 gerber-3d-mcad-13: tracing a face's loops reads each edge's
/// samples in place. A copy of them per walk is two allocations per edge
/// use; what `loops` adds beyond the kernel's topology reads stays below.
#[test]
fn tracing_a_loop_copies_no_edge_samples() {
    let outline = [[0.0, 0.0], [40.0, 0.0], [40.0, 20.0], [0.0, 20.0]];
    let solid = board_body(&outline, &[], 1.6).expect("board body");
    let kernel = new_kernel();
    let edges = sample_edges(&kernel, &solid.brep).expect("edge samples");
    let mut data = Data::default();
    let writer = SolidWriter {
        data: &mut data,
        solid: &solid,
        edges,
        vertex_refs: HashMap::new(),
        edge_refs: HashMap::new(),
    };
    let brep = &solid.brep;
    let (mut topology, mut traced, mut uses) = (0, 0, 0);
    for &f in brep.face_list() {
        let before = allocations();
        for edgeuses in face_loops(brep, f).expect("face loops") {
            for eu in edgeuses {
                let _edge = edgeuse_edge(brep, eu).expect("edge of a use");
                let _backward = runs_backward(brep, eu).expect("direction of a use");
                uses += 1;
            }
        }
        topology += allocations() - before;
        let before = allocations();
        let loops = writer.loops(f).expect("loops close");
        traced += allocations() - before;
        assert!(!loops.is_empty());
    }
    assert!(uses > 0);
    let own = traced.saturating_sub(topology);
    assert!(
        own < 2 * uses,
        "{own} allocations to trace {uses} edge uses"
    );
}

/// The ring walks a reversed edge from its end, as the copy did.
#[test]
fn a_reversed_edge_is_traced_from_its_end() {
    let outline = [[0.0, 0.0], [40.0, 0.0], [40.0, 20.0], [0.0, 20.0]];
    let solid = board_body(&outline, &[], 1.6).expect("board body");
    let kernel = new_kernel();
    let edges = sample_edges(&kernel, &solid.brep).expect("edge samples");
    let mut data = Data::default();
    let writer = SolidWriter {
        data: &mut data,
        solid: &solid,
        edges,
        vertex_refs: HashMap::new(),
        edge_refs: HashMap::new(),
    };
    for &f in solid.brep.face_list() {
        for face_loop in writer.loops(f).expect("loops close") {
            let mut expected = Vec::new();
            for &(e, forward) in &face_loop.uses {
                let mut points = writer.edges[&e].points.clone();
                if !forward {
                    points.reverse();
                }
                expected.extend_from_slice(&points[..points.len() - 1]);
            }
            assert_eq!(face_loop.ring, expected);
        }
    }
}
