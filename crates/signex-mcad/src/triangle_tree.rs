//! A tree of boxes over a triangle list, so a ray is tested against the
//! triangles whose boxes it passes through instead of all of them (#2498).
//! Turning a dense board's faces outward cast one ray per face against
//! every triangle, which grew with the square of the hole count.

/// Triangles per leaf.
const LEAF_SIZE: usize = 8;

/// Boxes are grown by this much (mm) before a ray is tested against them,
/// so rounding never drops a triangle the ray grazes.
const PAD_MM: f64 = 1e-9;

pub(crate) struct TriangleTree<'a> {
    triangles: &'a [[[f64; 3]; 3]],
    /// Triangle indices, grouped so each leaf owns a run of them.
    order: Vec<usize>,
    nodes: Vec<Node>,
}

struct Node {
    lo: [f64; 3],
    hi: [f64; 3],
    kind: NodeKind,
}

enum NodeKind {
    /// `order[start..end]`.
    Leaf {
        start: usize,
        end: usize,
    },
    Split {
        left: usize,
        right: usize,
    },
}

impl<'a> TriangleTree<'a> {
    pub(crate) fn new(triangles: &'a [[[f64; 3]; 3]]) -> Self {
        let mut tree = Self {
            triangles,
            order: (0..triangles.len()).collect(),
            nodes: Vec::new(),
        };
        if !triangles.is_empty() {
            let centroids: Vec<[f64; 3]> = triangles
                .iter()
                .map(|[a, b, c]| [0, 1, 2].map(|k| (a[k] + b[k] + c[k]) / 3.0))
                .collect();
            tree.build(&centroids, 0, triangles.len());
        }
        tree
    }

    /// Adds the node over `order[start..end]` and its children; returns its
    /// index.
    fn build(&mut self, centroids: &[[f64; 3]], start: usize, end: usize) -> usize {
        let (lo, hi) = bounds(
            self.order[start..end]
                .iter()
                .flat_map(|&t| self.triangles[t].iter().copied()),
        );
        let id = self.nodes.len();
        self.nodes.push(Node {
            lo,
            hi,
            kind: NodeKind::Leaf { start, end },
        });
        if end - start <= LEAF_SIZE {
            return id;
        }
        let (clo, chi) = bounds(self.order[start..end].iter().map(|&t| centroids[t]));
        let axis = (0..3)
            .max_by(|&a, &b| (chi[a] - clo[a]).total_cmp(&(chi[b] - clo[b])))
            .unwrap_or(0);
        let mid = start + (end - start) / 2;
        self.order[start..end].select_nth_unstable_by(mid - start, |&a, &b| {
            centroids[a][axis].total_cmp(&centroids[b][axis])
        });
        let left = self.build(centroids, start, mid);
        let right = self.build(centroids, mid, end);
        self.nodes[id].kind = NodeKind::Split { left, right };
        id
    }

    /// Calls `visit` with every triangle whose box the ray from `start`
    /// along `direction` passes through ahead of its start (and maybe a few
    /// more); never misses one the ray crosses.
    pub(crate) fn along_ray(
        &self,
        start: [f64; 3],
        direction: [f64; 3],
        mut visit: impl FnMut(&[[f64; 3]; 3]),
    ) {
        if self.nodes.is_empty() {
            return;
        }
        let mut stack = vec![0usize];
        while let Some(id) = stack.pop() {
            let node = &self.nodes[id];
            if !ray_meets_box(start, direction, node.lo, node.hi) {
                continue;
            }
            match node.kind {
                NodeKind::Leaf { start: first, end } => {
                    for &t in &self.order[first..end] {
                        visit(&self.triangles[t]);
                    }
                }
                NodeKind::Split { left, right } => {
                    stack.push(left);
                    stack.push(right);
                }
            }
        }
    }
}

/// The corners of the box round `points`.
fn bounds(points: impl Iterator<Item = [f64; 3]>) -> ([f64; 3], [f64; 3]) {
    let mut lo = [f64::INFINITY; 3];
    let mut hi = [f64::NEG_INFINITY; 3];
    for p in points {
        lo = [0, 1, 2].map(|k| lo[k].min(p[k]));
        hi = [0, 1, 2].map(|k| hi[k].max(p[k]));
    }
    (lo, hi)
}

/// Whether the ray from `start` along `direction` passes through the box
/// `lo`..`hi`, grown by [`PAD_MM`], at or ahead of its start.
fn ray_meets_box(start: [f64; 3], direction: [f64; 3], lo: [f64; 3], hi: [f64; 3]) -> bool {
    let (mut near, mut far) = (0.0_f64, f64::INFINITY);
    for (((&s, &d), &l), &h) in start.iter().zip(&direction).zip(&lo).zip(&hi) {
        let (low, high) = (l - PAD_MM, h + PAD_MM);
        if d == 0.0 {
            if s < low || s > high {
                return false;
            }
            continue;
        }
        let t1 = (low - s) / d;
        let t2 = (high - s) / d;
        near = near.max(t1.min(t2));
        far = far.min(t1.max(t2));
        if near > far {
            return false;
        }
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A row of unit triangles in the plane z = `z`, one per x step.
    fn row(count: usize, z: f64) -> Vec<[[f64; 3]; 3]> {
        (0..count)
            .map(|i| {
                let x = i as f64 * 2.0;
                [[x, 0.0, z], [x + 1.0, 0.0, z], [x, 1.0, z]]
            })
            .collect()
    }

    #[test]
    fn a_ray_visits_the_triangles_it_crosses_and_skips_far_ones() {
        let mut triangles = row(100, 1.0);
        triangles.extend(row(100, 2.0));
        let tree = TriangleTree::new(&triangles);
        let mut seen = Vec::new();
        tree.along_ray([40.2, 0.2, 0.0], [0.0, 0.0, 1.0], |t| seen.push(*t));
        assert!(seen.contains(&triangles[20]) && seen.contains(&triangles[120]));
        assert!(seen.len() < 40, "{} visited", seen.len());

        let mut behind = 0;
        tree.along_ray([40.2, 0.2, 3.0], [0.0, 0.0, 1.0], |_| behind += 1);
        assert_eq!(behind, 0, "nothing ahead of the start");
    }

    #[test]
    fn an_empty_tree_visits_nothing() {
        let tree = TriangleTree::new(&[]);
        let mut seen = 0;
        tree.along_ray([0.0; 3], [1.0, 0.0, 0.0], |_| seen += 1);
        assert_eq!(seen, 0);
    }
}
