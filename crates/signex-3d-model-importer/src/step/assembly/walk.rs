//! The walk down the assemblies from the groups nothing places.

use std::collections::{BTreeMap, BTreeSet};

use super::reader::Edge;
use super::{MAX_ASSEMBLY_DEPTH, MAX_PART_COPIES, MAX_WALK_STEPS, Placed};
use crate::step::transform::Transform;

#[derive(Default)]
pub(super) struct Walk {
    /// Each placed group's copies, in walk order.
    pub(super) placed: BTreeMap<u32, Vec<Placed>>,
    copies: usize,
    steps: usize,
    /// (line, part) of each placement that closes a cycle.
    pub(super) cycles: BTreeSet<(usize, u32)>,
    /// The first part the depth limit kept out.
    pub(super) too_deep: Option<u32>,
    /// The copy limit stopped the walk.
    pub(super) too_many: bool,
    /// The step limit stopped the walk.
    pub(super) too_long: bool,
}

impl Walk {
    /// Walks from every group in `roots`.
    pub(super) fn from_roots(edges: &[Edge], roots: impl IntoIterator<Item = u32>) -> Walk {
        let mut children: BTreeMap<u32, Vec<usize>> = BTreeMap::new();
        for (i, edge) in edges.iter().enumerate() {
            children.entry(edge.parent).or_default().push(i);
        }
        let mut walk = Walk::default();
        let as_filed = Placed {
            transform: Transform::IDENTITY,
            line: 0,
        };
        for root in roots {
            walk.visit(edges, &children, root, as_filed, &mut vec![root]);
        }
        walk
    }

    /// Whether a limit left placements unfollowed: a part no walk reached
    /// may then sit below them, so it is left out, not drawn where its
    /// file puts it.
    pub(super) fn limited(&self) -> bool {
        self.cut_short() || self.too_deep.is_some()
    }

    fn cut_short(&self) -> bool {
        self.too_many || self.too_long
    }

    fn visit(
        &mut self,
        edges: &[Edge],
        children: &BTreeMap<u32, Vec<usize>>,
        group: u32,
        copy: Placed,
        path: &mut Vec<u32>,
    ) {
        if self.copies == MAX_PART_COPIES {
            self.too_many = true;
            return;
        }
        self.copies += 1;
        self.placed.entry(group).or_default().push(copy);
        for &i in children.get(&group).into_iter().flatten() {
            // Every placement looked at costs a step, followed or not.
            self.steps += 1;
            if self.steps > MAX_WALK_STEPS {
                self.too_long = true;
                return;
            }
            let edge = &edges[i];
            if path.contains(&edge.child) {
                self.cycles.insert((edge.line, edge.child));
                continue;
            }
            if path.len() > MAX_ASSEMBLY_DEPTH {
                self.too_deep.get_or_insert(edge.child);
                continue;
            }
            path.push(edge.child);
            let inner = Placed {
                transform: copy.transform.then_inner(&edge.transform),
                line: edge.line,
            };
            self.visit(edges, children, edge.child, inner, path);
            path.pop();
            if self.cut_short() {
                return;
            }
        }
    }
}
