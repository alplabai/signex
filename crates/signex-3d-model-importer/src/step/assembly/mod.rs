//! Where a STEP assembly puts each face. A part's representation is placed
//! in its assembly's by a `REPRESENTATION_RELATIONSHIP_WITH_TRANSFORMATION`
//! (simple or complex) or a `MAPPED_ITEM`; nested assemblies compose. See
//! docs/RENDERING_RULES.md, "STEP assemblies".

mod order;
mod reader;
mod structure;
mod walk;

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use super::p21::Entity;
use super::transform::Transform;
use super::units::faces_under;
use reader::{Graph, read_graph};
use walk::Walk;

/// Deepest nesting of assemblies followed.
pub(super) const MAX_ASSEMBLY_DEPTH: usize = 32;
/// Most placed copies of representations in one file.
pub(super) const MAX_PART_COPIES: usize = 10_000;
/// Most placements the walk looks at, followed or not.
pub(super) const MAX_WALK_STEPS: usize = 1_000_000;
/// Most triangles a file that places parts may draw, copies included.
pub(super) const MAX_ASSEMBLY_TRIANGLES: usize = 2_000_000;
/// Most entities the walk from the parts down to their faces may visit.
pub(super) const MAX_ASSEMBLY_VISITS: usize = 20_000_000;
/// Most assembly warnings listed one by one.
const MAX_WARNINGS: usize = 16;

/// One copy of a face: its transform into the model and the line of the
/// relationship that placed it last (0: where the file puts it).
#[derive(Clone, Copy, Debug)]
pub(super) struct Placed {
    pub(super) transform: Transform,
    pub(super) line: usize,
}

const AS_FILED: [Placed; 1] = [Placed {
    transform: Transform::IDENTITY,
    line: 0,
}];

/// The placements of a file with assembly records.
pub(super) struct Assembly {
    /// The distinct copy lists, shared by faces under the same groups.
    copy_sets: Vec<Vec<Placed>>,
    /// Index into `copy_sets` of each face under a placed or placing group.
    set_of_face: HashMap<u32, usize>,
    places_any: bool,
    warnings: Vec<String>,
}

impl Assembly {
    /// Whether any placement was read; without one the file is drawn as if
    /// it had no assembly.
    pub(super) fn places_any(&self) -> bool {
        self.places_any
    }

    /// The copies `face` is drawn as: one per placement of an assembly
    /// group it is under, else one where its file puts it; none when a
    /// limit left its part out.
    pub(super) fn copies_of(&self, face: u32) -> &[Placed] {
        match self.set_of_face.get(&face) {
            Some(&i) => &self.copy_sets[i],
            None => &AS_FILED,
        }
    }

    /// One line per problem, for the import report.
    pub(super) fn into_warnings(self) -> Vec<String> {
        self.warnings
    }
}

/// Warnings, the first [`MAX_WARNINGS`] by text, the rest counted.
#[derive(Default)]
pub(super) struct Warnings {
    lines: Vec<String>,
    dropped: usize,
}

impl Warnings {
    /// Adds the warning `text` builds, built only while there is room.
    pub(super) fn push_with(&mut self, text: impl FnOnce() -> String) {
        if self.lines.len() >= MAX_WARNINGS {
            self.dropped += 1;
            return;
        }
        let text = text();
        if !self.lines.contains(&text) {
            self.lines.push(text);
        }
    }

    pub(super) fn is_empty(&self) -> bool {
        self.lines.is_empty() && self.dropped == 0
    }

    fn finish(mut self) -> Vec<String> {
        if self.dropped > 0 {
            let more = self.dropped;
            self.lines
                .push(format!("ASSEMBLY ({more} more assembly problems)"));
        }
        self.lines
    }
}

/// One line per placement whose copies left the f32 range and were
/// dropped, `out_of_range` counting the faces per placing line; at most
/// [`MAX_WARNINGS`] named.
pub(super) fn range_warnings(out_of_range: &BTreeMap<usize, usize>) -> Vec<String> {
    let mut warnings = Warnings::default();
    for (&line, &faces) in out_of_range {
        warnings.push_with(|| {
            format!(
                "ASSEMBLY (the copy placed at line {line} leaves the number range in mm; \
                 {faces} faces left out)"
            )
        });
    }
    warnings.finish()
}

/// The placements of `entities`, `None` when the file has no placement and
/// no assembly problem.
pub(super) fn read(entities: &BTreeMap<u32, Entity>) -> Option<Assembly> {
    let mut warnings = Warnings::default();
    let graph = read_graph(entities, &mut warnings);
    if graph.edges.is_empty() && graph.self_placed.is_empty() && warnings.is_empty() {
        return None;
    }
    for &(group, line) in &graph.self_placed {
        warnings.push_with(|| {
            format!(
                "ASSEMBLY ({} at line {line} is placed inside itself; that placement is left out)",
                graph.name(group)
            )
        });
    }
    if graph.edges.is_empty() {
        for &group in &graph.meant {
            warnings
                .push_with(|| unplaced(graph.name(group), "none of its placements could be read"));
        }
        return Some(Assembly {
            copy_sets: Vec::new(),
            set_of_face: HashMap::new(),
            places_any: false,
            warnings: warnings.finish(),
        });
    }
    Some(place(entities, &graph, warnings))
}

/// Walks every assembly from the groups nothing places and gives each face
/// its copies.
fn place(entities: &BTreeMap<u32, Entity>, graph: &Graph, mut warnings: Warnings) -> Assembly {
    let parents: BTreeSet<u32> = graph.edges.iter().map(|e| e.parent).collect();
    let children: BTreeSet<u32> = graph.edges.iter().map(|e| e.child).collect();
    let roots: Vec<u32> = parents
        .iter()
        .copied()
        .filter(|g| !children.contains(g))
        .collect();
    let walk = Walk::from_roots(&graph.edges, roots.iter().copied());
    warn_walk(graph, &walk, &mut warnings);
    let cut = cut_off(graph, &walk, &roots);
    // A group no relationship ties to another holds no assembly: its faces
    // are drawn where the file puts them, as a face under no group is, and
    // add no copy of a placed part's faces (a property shape, say).
    let tied = |g: &u32| parents.contains(g) || children.contains(g);
    let walked = graph
        .members
        .iter()
        .filter(|(g, _)| tied(g) || graph.meant.contains(*g));
    let mut groups_of_face: HashMap<u32, Vec<u32>> = HashMap::new();
    let mut visits = 0;
    for (&group, items) in walked {
        let items: Vec<u32> = items.iter().copied().collect();
        let faces = faces_under(entities, &items, &mut visits);
        if visits > MAX_ASSEMBLY_VISITS {
            groups_of_face.clear();
            warnings.push_with(|| {
                format!(
                    "ASSEMBLY (more than {MAX_ASSEMBLY_VISITS} entities under its parts; every \
                     part is drawn where its own file puts it)"
                )
            });
            break;
        }
        if faces.is_empty() {
            continue;
        }
        if tied(&group) {
            for (face, _) in faces {
                groups_of_face.entry(face).or_default().push(group);
            }
        }
        if !cut.contains(&group) {
            warn_unplaced(graph, &walk, group, &children, &mut warnings);
        }
    }
    let (copy_sets, set_of_face) = copy_sets(&walk, &cut, groups_of_face);
    Assembly {
        copy_sets,
        set_of_face,
        places_any: true,
        warnings: warnings.finish(),
    }
}

/// Reports a part meant to be placed that is drawn where its file puts it.
fn warn_unplaced(
    graph: &Graph,
    walk: &Walk,
    group: u32,
    children: &BTreeSet<u32>,
    warnings: &mut Warnings,
) {
    let placed_as_part = walk.placed.contains_key(&group) && children.contains(&group);
    if !graph.meant.contains(&group) || placed_as_part {
        return;
    }
    let why = if children.contains(&group) {
        "no assembly reaches it"
    } else {
        "none of its placements could be read"
    };
    warnings.push_with(|| unplaced(graph.name(group), why));
}

fn unplaced(name: String, why: &str) -> String {
    format!("ASSEMBLY ({name} is drawn where its own file puts it: {why})")
}

fn warn_walk(graph: &Graph, walk: &Walk, warnings: &mut Warnings) {
    for &(line, part) in &walk.cycles {
        warnings.push_with(|| {
            format!(
                "ASSEMBLY ({} at line {line} is placed inside itself; that placement is left out)",
                graph.name(part)
            )
        });
    }
    if let Some(at) = walk.too_deep {
        warnings.push_with(|| {
            format!(
                "ASSEMBLY (assemblies nested deeper than {MAX_ASSEMBLY_DEPTH} levels at {}; \
                 the deeper parts are left out)",
                graph.name(at)
            )
        });
    }
    if walk.too_many {
        warnings.push_with(|| {
            format!("ASSEMBLY (more than {MAX_PART_COPIES} part copies; the rest are left out)")
        });
    }
    if walk.too_long {
        warnings.push_with(|| {
            format!(
                "ASSEMBLY (more than {MAX_WALK_STEPS} placements to follow; the rest are left out)"
            )
        });
    }
}

/// The groups a root reaches that the walk did not place: a limit cut them
/// off, so they are left out rather than drawn where their file puts them.
fn cut_off(graph: &Graph, walk: &Walk, roots: &[u32]) -> BTreeSet<u32> {
    let mut children: HashMap<u32, Vec<u32>> = HashMap::new();
    for edge in &graph.edges {
        children.entry(edge.parent).or_default().push(edge.child);
    }
    let mut reached: BTreeSet<u32> = roots.iter().copied().collect();
    let mut stack = roots.to_vec();
    while let Some(group) = stack.pop() {
        for &child in children.get(&group).into_iter().flatten() {
            if reached.insert(child) {
                stack.push(child);
            }
        }
    }
    reached.retain(|g| !walk.placed.contains_key(g));
    reached
}

/// The distinct copy list of each set of groups faces are under, and the
/// list of each face. A face under groups no walk placed is drawn where its
/// file puts it, unless a limit cut one of them off (then it is left out).
fn copy_sets(
    walk: &Walk,
    cut: &BTreeSet<u32>,
    groups_of_face: HashMap<u32, Vec<u32>>,
) -> (Vec<Vec<Placed>>, HashMap<u32, usize>) {
    let mut sets: Vec<Vec<Placed>> = Vec::new();
    let mut index: HashMap<Vec<u32>, usize> = HashMap::new();
    let mut set_of_face = HashMap::new();
    for (face, groups) in groups_of_face {
        let i = *index.entry(groups).or_insert_with_key(|groups| {
            let mut seen = HashSet::new();
            let mut copies: Vec<Placed> = groups
                .iter()
                .filter_map(|g| walk.placed.get(g))
                .flatten()
                .filter(|c| seen.insert(c.transform.bits()))
                .copied()
                .collect();
            if copies.is_empty() && !groups.iter().any(|g| cut.contains(g)) {
                copies.push(AS_FILED[0]);
            }
            sets.push(copies);
            sets.len() - 1
        });
        set_of_face.insert(face, i);
    }
    (sets, set_of_face)
}
