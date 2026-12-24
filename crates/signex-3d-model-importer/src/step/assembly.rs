//! Where a STEP assembly puts each face. A part's representation is placed
//! in its assembly's by a `REPRESENTATION_RELATIONSHIP_WITH_TRANSFORMATION`
//! (simple or complex) or a `MAPPED_ITEM`; nested assemblies compose. See
//! docs/RENDERING_RULES.md, "STEP assemblies".

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use super::p21::{Entity, parse_refs};
use super::transform::{Transform, from_onto, placement};
use super::units::{
    faces_under, part, plain_representation_refs, records, representation_factors,
    representation_refs, split_args,
};

/// Deepest nesting of assemblies followed.
pub(super) const MAX_ASSEMBLY_DEPTH: usize = 32;
/// Most placed copies of representations in one file.
pub(super) const MAX_PART_COPIES: usize = 10_000;
/// Most triangles a file with an assembly may draw, copies included.
pub(super) const MAX_ASSEMBLY_TRIANGLES: usize = 2_000_000;
/// Most entities the walk from the parts down to their faces may visit.
pub(super) const MAX_ASSEMBLY_VISITS: usize = 20_000_000;
/// Most assembly warnings listed one by one.
const MAX_WARNINGS: usize = 16;

/// The placements of a file with an assembly.
pub(super) struct Assembly {
    /// The groups each face is under, in group order.
    groups_of_face: HashMap<u32, Vec<u32>>,
    /// Each placed group's transforms into the model, in walk order.
    placed: BTreeMap<u32, Vec<Transform>>,
    /// Groups a limit kept from being placed.
    left_out: BTreeSet<u32>,
    /// Groups no relationship ties to another: they hold no assembly.
    free: BTreeSet<u32>,
    warnings: Vec<String>,
}

impl Assembly {
    /// Where `face` is drawn: once per placement of an assembly group it is
    /// under, else where its file puts it; none when a limit left its part
    /// out. A free group holding a placed part's faces (a property shape,
    /// say) adds no copy.
    pub(super) fn transforms_of(&self, face: u32) -> Vec<Transform> {
        let Some(groups) = self.groups_of_face.get(&face) else {
            return vec![Transform::IDENTITY];
        };
        let mut out: Vec<Transform> = Vec::new();
        let mut seen = HashSet::new();
        let in_assembly = groups.iter().filter(|g| !self.free.contains(g));
        for t in in_assembly.filter_map(|g| self.placed.get(g)).flatten() {
            if seen.insert(t.bits()) {
                out.push(*t);
            }
        }
        if out.is_empty() && !groups.iter().any(|g| self.left_out.contains(g)) {
            out.push(Transform::IDENTITY);
        }
        out
    }

    /// One line per problem, for the import report.
    pub(super) fn into_warnings(self) -> Vec<String> {
        self.warnings
    }
}

/// A child group placed in a parent group by `transform` (child to parent).
struct Edge {
    parent: u32,
    child: u32,
    transform: Transform,
    line: usize,
}

/// A representation relationship: its two representations and, when it
/// has a transformation, the operator's ref (`None`: not written).
struct Relationship {
    rep_1: u32,
    rep_2: u32,
    transformation: Option<Option<u32>>,
}

/// The file's representations and how they are tied together.
struct Reader<'a> {
    entities: &'a BTreeMap<u32, Entity>,
    /// Items of every shape or plain representation.
    items: BTreeMap<u32, Vec<u32>>,
    /// The group of each representation, named by its smallest member.
    group: BTreeMap<u32, u32>,
    factors: BTreeMap<u32, Option<f64>>,
    /// Shape representations of each product definition.
    product_reps: HashMap<u32, Vec<u32>>,
    names: HashMap<u32, String>,
    edges: Vec<Edge>,
    /// Groups some placement was meant to place.
    meant: BTreeSet<u32>,
    warnings: Vec<String>,
    dropped_warnings: usize,
}

/// The placements of `entities`, `None` when the file has no assembly.
pub(super) fn read(entities: &BTreeMap<u32, Entity>) -> Option<Assembly> {
    let mut reader = Reader::new(entities);
    reader.read_edges();
    if reader.edges.is_empty() && reader.warnings.is_empty() {
        return None;
    }
    Some(reader.place())
}

impl<'a> Reader<'a> {
    fn new(entities: &'a BTreeMap<u32, Entity>) -> Self {
        let items: BTreeMap<u32, Vec<u32>> = entities
            .iter()
            .filter_map(|(&id, e)| {
                representation_refs(e)
                    .or_else(|| plain_representation_refs(e))
                    .map(|refs| (id, refs))
            })
            .collect();
        let group = same_frame_groups(entities, &items);
        let factors = representation_factors(entities, items.keys().copied());
        let (product_reps, names) = product_shapes(entities);
        Reader {
            entities,
            items,
            group,
            factors,
            product_reps,
            names,
            edges: Vec::new(),
            meant: BTreeSet::new(),
            warnings: Vec::new(),
            dropped_warnings: 0,
        }
    }

    fn root(&self, rep: u32) -> u32 {
        self.group.get(&rep).copied().unwrap_or(rep)
    }

    fn warn(&mut self, text: String) {
        if self.warnings.contains(&text) {
            return;
        }
        if self.warnings.len() < MAX_WARNINGS {
            self.warnings.push(text);
        } else {
            self.dropped_warnings += 1;
        }
    }

    /// The part `rep` belongs to, by its product's name when it has one.
    fn name(&self, rep: u32) -> String {
        let root = self.root(rep);
        let named = self
            .names
            .iter()
            .filter(|(r, _)| self.root(**r) == root)
            .min_by_key(|(r, _)| **r)
            .map(|(_, name)| name);
        match named {
            Some(name) => format!("part '{name}'"),
            None => format!("part #{rep}"),
        }
    }

    fn line(&self, id: u32) -> usize {
        self.entities.get(&id).map_or(1, |e| e.line)
    }

    fn read_edges(&mut self) {
        let directions = assembly_directions(self.entities);
        for (&id, entity) in self.entities {
            let Some(relation) = relationship(entity) else {
                continue;
            };
            let Some(operator) = relation.transformation else {
                continue;
            };
            let reversed = self.reversed(directions.get(&id), relation.rep_1, relation.rep_2);
            let (child, parent) = if reversed {
                (relation.rep_2, relation.rep_1)
            } else {
                (relation.rep_1, relation.rep_2)
            };
            if let Err(why) = self.add_relationship(id, child, parent, operator, reversed) {
                self.warn_unread(child, id, &why);
            }
        }
        let mapped: Vec<(u32, u32)> = self
            .items
            .iter()
            .flat_map(|(&rep, items)| items.iter().map(move |&item| (rep, item)))
            .filter(|(_, item)| self.entities.get(item).is_some_and(is_mapped_item))
            .collect();
        for (parent, item) in mapped {
            if let Err(why) = self.add_mapped_item(parent, item) {
                let part = self.mapped_rep(item).unwrap_or(parent);
                self.warn_unread(part, item, &why);
            }
        }
        self.edges.sort_by_key(|e| (e.parent, e.line, e.child));
    }

    fn warn_unread(&mut self, part: u32, at: u32, why: &str) {
        let text = format!(
            "ASSEMBLY (a placement of {} at line {} not read: {why})",
            self.name(part),
            self.line(at)
        );
        self.warn(text);
    }

    /// Whether `rep_1` is the assembly's, by the product structure the
    /// relationship stands for; the standard order (`rep_1` the part's)
    /// without one.
    fn reversed(&self, direction: Option<&(u32, u32)>, rep_1: u32, rep_2: u32) -> bool {
        let Some(&(assembly_pd, part_pd)) = direction else {
            return false;
        };
        let groups_of = |pd: u32| -> BTreeSet<u32> {
            self.product_reps
                .get(&pd)
                .into_iter()
                .flatten()
                .filter(|r| self.items.contains_key(r))
                .map(|&r| self.root(r))
                .collect()
        };
        let (g1, g2) = (self.root(rep_1), self.root(rep_2));
        let assembly = groups_of(assembly_pd);
        if assembly.contains(&g1) != assembly.contains(&g2) {
            return assembly.contains(&g1);
        }
        let part = groups_of(part_pd);
        part.contains(&g2) && !part.contains(&g1)
    }

    fn add_relationship(
        &mut self,
        id: u32,
        child: u32,
        parent: u32,
        operator: Option<u32>,
        reversed: bool,
    ) -> Result<(), String> {
        for rep in [child, parent] {
            if !self.items.contains_key(&rep) {
                return Err(format!("#{rep} is not a shape representation in the file"));
            }
        }
        self.meant.insert(self.root(child));
        let operator = operator.ok_or_else(|| "it names no transformation".to_owned())?;
        let op = self
            .entities
            .get(&operator)
            .ok_or_else(|| format!("transformation #{operator} is not in the file"))?;
        if op.kind != "ITEM_DEFINED_TRANSFORMATION" {
            return Err(format!("transformation #{operator} is not item defined"));
        }
        let (item_1, item_2) = match parse_refs(&op.params)[..] {
            [a, b, ..] => (a, b),
            _ => return Err(format!("transformation #{operator} lacks an item")),
        };
        // Each item sits in the representation at its own position, so a
        // reversed relationship reverses them too; when the items say
        // otherwise, the items are followed.
        let (mut of_child, mut of_parent) = if reversed {
            (item_2, item_1)
        } else {
            (item_1, item_2)
        };
        let (child_items, parent_items) = (self.group_items(child), self.group_items(parent));
        let fits = |c: u32, p: u32| child_items.contains(&c) && parent_items.contains(&p);
        if !fits(of_child, of_parent) && fits(of_parent, of_child) {
            std::mem::swap(&mut of_child, &mut of_parent);
        }
        let from = placement(self.entities, of_child, self.factor(child)?)?;
        let onto = placement(self.entities, of_parent, self.factor(parent)?)?;
        self.push_edge(parent, child, from_onto(&from, &onto), id);
        Ok(())
    }

    fn mapped_rep(&self, item: u32) -> Option<u32> {
        let (source, _) = mapped_item_refs(self.entities.get(&item)?)?;
        parse_refs(&self.entities.get(&source)?.params)
            .get(1)
            .copied()
    }

    fn add_mapped_item(&mut self, parent: u32, item: u32) -> Result<(), String> {
        let (source, target) = self
            .entities
            .get(&item)
            .and_then(mapped_item_refs)
            .ok_or_else(|| "it lacks a source or target".to_owned())?;
        let map = self
            .entities
            .get(&source)
            .filter(|e| e.kind == "REPRESENTATION_MAP")
            .ok_or_else(|| format!("#{source} is not a REPRESENTATION_MAP"))?;
        let (origin, child) = match parse_refs(&map.params)[..] {
            [origin, child, ..] => (origin, child),
            _ => return Err(format!("map #{source} lacks its origin or representation")),
        };
        if !self.items.contains_key(&child) {
            return Err(format!(
                "#{child} is not a shape representation in the file"
            ));
        }
        self.meant.insert(self.root(child));
        let from = placement(self.entities, origin, self.factor(child)?)?;
        let onto = placement(self.entities, target, self.factor(parent)?)?;
        self.push_edge(parent, child, from_onto(&from, &onto), item);
        Ok(())
    }

    fn push_edge(&mut self, parent: u32, child: u32, transform: Transform, at: u32) {
        let line = self.line(at);
        let (parent, child) = (self.root(parent), self.root(child));
        if parent == child {
            let text = format!(
                "ASSEMBLY ({} at line {line} is placed inside itself; that placement is left out)",
                self.name(child)
            );
            self.warn(text);
            return;
        }
        self.edges.push(Edge {
            parent,
            child,
            transform,
            line,
        });
    }

    fn factor(&self, rep: u32) -> Result<f64, String> {
        self.factors
            .get(&rep)
            .copied()
            .flatten()
            .ok_or_else(|| format!("the length unit of #{rep} cannot be known"))
    }

    /// Every item of the representations of `rep`'s group.
    fn group_items(&self, rep: u32) -> BTreeSet<u32> {
        let root = self.root(rep);
        self.items
            .iter()
            .filter(|(r, _)| self.root(**r) == root)
            .flat_map(|(_, items)| items.iter().copied())
            .collect()
    }

    /// Walks every assembly from its roots and collects the placements.
    fn place(mut self) -> Assembly {
        let groups: BTreeSet<u32> = self.group.values().copied().collect();
        let mut children: BTreeMap<u32, Vec<usize>> = BTreeMap::new();
        for (i, edge) in self.edges.iter().enumerate() {
            children.entry(edge.parent).or_default().push(i);
        }
        let placed_as_child: BTreeSet<u32> = self.edges.iter().map(|e| e.child).collect();
        let mut walk = Walk::default();
        for &group in groups.iter().filter(|g| !placed_as_child.contains(g)) {
            walk.visit(
                &self.edges,
                &children,
                group,
                Transform::IDENTITY,
                &mut vec![group],
            );
        }
        self.warn_walk(&walk);
        let mut members: BTreeMap<u32, Vec<u32>> = BTreeMap::new();
        for (rep, items) in &self.items {
            members
                .entry(self.root(*rep))
                .or_default()
                .extend(items.iter().copied());
        }
        let free: BTreeSet<u32> = groups
            .into_iter()
            .filter(|g| !children.contains_key(g) && !placed_as_child.contains(g))
            .collect();
        // A free group's faces are drawn where the file puts them, as a face
        // under no group is, so only the others are walked.
        let meant = std::mem::take(&mut self.meant);
        let walked = members
            .iter()
            .filter(|(g, _)| !free.contains(g) || meant.contains(g));
        let mut groups_of_face: HashMap<u32, Vec<u32>> = HashMap::new();
        let mut visits = 0;
        for (&group, items) in walked {
            let faces = faces_under(self.entities, items, &mut visits);
            if visits > MAX_ASSEMBLY_VISITS {
                groups_of_face.clear();
                self.warn(format!(
                    "ASSEMBLY (more than {MAX_ASSEMBLY_VISITS} entities under its parts; every \
                     part is drawn where its own file puts it)"
                ));
                break;
            }
            if faces.is_empty() {
                continue;
            }
            for (face, _) in faces {
                groups_of_face.entry(face).or_default().push(group);
            }
            let unplaced = !walk.placed.contains_key(&group) && !walk.left_out.contains(&group);
            if meant.contains(&group) && (unplaced || !placed_as_child.contains(&group)) {
                let why = if unplaced {
                    "no assembly reaches it"
                } else {
                    "none of its placements could be read"
                };
                let text = format!(
                    "ASSEMBLY ({} is drawn where its own file puts it: {why})",
                    self.name(group)
                );
                self.warn(text);
            }
        }
        if self.dropped_warnings > 0 {
            let more = self.dropped_warnings;
            self.warnings
                .push(format!("ASSEMBLY ({more} more assembly problems)"));
        }
        let left_out = walk
            .left_out
            .iter()
            .filter(|g| !walk.placed.contains_key(g))
            .copied()
            .collect();
        Assembly {
            groups_of_face,
            placed: walk.placed,
            left_out,
            free,
            warnings: self.warnings,
        }
    }

    fn warn_walk(&mut self, walk: &Walk) {
        for &(part, line) in &walk.cycles {
            let text = format!(
                "ASSEMBLY ({} at line {line} is placed inside itself; that placement is left out)",
                self.name(part)
            );
            self.warn(text);
        }
        if let Some(at) = walk.too_deep {
            let text = format!(
                "ASSEMBLY (assemblies nested deeper than {MAX_ASSEMBLY_DEPTH} levels at {}; \
                 the deeper parts are left out)",
                self.name(at)
            );
            self.warn(text);
        }
        if walk.too_many {
            self.warn(format!(
                "ASSEMBLY (more than {MAX_PART_COPIES} part copies; the rest are left out)"
            ));
        }
    }
}

/// The walk down the assemblies from their roots.
#[derive(Default)]
struct Walk {
    placed: BTreeMap<u32, Vec<Transform>>,
    copies: usize,
    left_out: BTreeSet<u32>,
    /// (part, line) of each placement that closes a cycle.
    cycles: Vec<(u32, usize)>,
    too_deep: Option<u32>,
    too_many: bool,
}

impl Walk {
    fn visit(
        &mut self,
        edges: &[Edge],
        children: &BTreeMap<u32, Vec<usize>>,
        group: u32,
        world: Transform,
        path: &mut Vec<u32>,
    ) {
        if self.copies == MAX_PART_COPIES {
            self.too_many = true;
            self.left_out.insert(group);
            return;
        }
        self.copies += 1;
        self.placed.entry(group).or_default().push(world);
        for edge in children
            .get(&group)
            .into_iter()
            .flatten()
            .map(|&i| &edges[i])
        {
            if path.contains(&edge.child) {
                let cycle = (edge.child, edge.line);
                if !self.cycles.contains(&cycle) {
                    self.cycles.push(cycle);
                }
                continue;
            }
            if path.len() > MAX_ASSEMBLY_DEPTH {
                self.too_deep.get_or_insert(edge.child);
                self.left_out.insert(edge.child);
                continue;
            }
            path.push(edge.child);
            let inner = world.then_inner(&edge.transform);
            self.visit(edges, children, edge.child, inner, path);
            path.pop();
        }
    }
}

/// The group of each representation: representations tied by a
/// relationship without a transformation share one frame, and the group is
/// named by its smallest member.
fn same_frame_groups(
    entities: &BTreeMap<u32, Entity>,
    items: &BTreeMap<u32, Vec<u32>>,
) -> BTreeMap<u32, u32> {
    let mut up: BTreeMap<u32, u32> = items.keys().map(|&id| (id, id)).collect();
    let find = |up: &BTreeMap<u32, u32>, mut rep: u32| {
        while let Some(&next) = up.get(&rep).filter(|&&next| next != rep) {
            rep = next;
        }
        rep
    };
    for entity in entities.values() {
        let Some(relation) = relationship(entity) else {
            continue;
        };
        let (a, b) = (relation.rep_1, relation.rep_2);
        if relation.transformation.is_some() || !items.contains_key(&a) || !items.contains_key(&b) {
            continue;
        }
        let (a, b) = (find(&up, a), find(&up, b));
        up.insert(a.max(b), a.min(b));
    }
    up.keys().map(|&rep| (rep, find(&up, rep))).collect()
}

/// The relationship `entity` is, simple or complex.
fn relationship(entity: &Entity) -> Option<Relationship> {
    let records = records(entity);
    let with = part(&records, "REPRESENTATION_RELATIONSHIP_WITH_TRANSFORMATION");
    let (reps, transformation) = if entity.kind.is_empty() {
        let reps = part(&records, "REPRESENTATION_RELATIONSHIP")?;
        (reps, with.map(|w| parse_refs(w).first().copied()))
    } else if entity
        .kind
        .ends_with("REPRESENTATION_RELATIONSHIP_WITH_TRANSFORMATION")
    {
        // Simple: (name, description, rep_1, rep_2, operator).
        let args = split_args(&entity.params);
        let operator = args.get(4).and_then(|a| parse_refs(a).first().copied());
        (entity.params.as_str(), Some(operator))
    } else if entity.kind.ends_with("REPRESENTATION_RELATIONSHIP") {
        (entity.params.as_str(), None)
    } else {
        return None;
    };
    match parse_refs(reps)[..] {
        [rep_1, rep_2, ..] => Some(Relationship {
            rep_1,
            rep_2,
            transformation,
        }),
        _ => None,
    }
}

fn is_mapped_item(entity: &Entity) -> bool {
    part(&records(entity), "MAPPED_ITEM").is_some()
}

/// `(mapping source, mapping target)` of a `MAPPED_ITEM`, simple or complex.
fn mapped_item_refs(entity: &Entity) -> Option<(u32, u32)> {
    let records = records(entity);
    let args = part(&records, "MAPPED_ITEM")?;
    match parse_refs(args)[..] {
        [.., source, target] => Some((source, target)),
        _ => None,
    }
}

/// The product definitions `(assembly, part)` of each relationship a
/// `CONTEXT_DEPENDENT_SHAPE_REPRESENTATION` ties to an assembly usage.
fn assembly_directions(entities: &BTreeMap<u32, Entity>) -> HashMap<u32, (u32, u32)> {
    let mut out = HashMap::new();
    for entity in entities.values() {
        if entity.kind != "CONTEXT_DEPENDENT_SHAPE_REPRESENTATION" {
            continue;
        }
        let (relation, shape) = match parse_refs(&entity.params)[..] {
            [relation, shape, ..] => (relation, shape),
            _ => continue,
        };
        let usage = entities
            .get(&shape)
            .and_then(|pds| parse_refs(&pds.params).last().copied())
            .and_then(|u| entities.get(&u))
            .map(|u| parse_refs(&u.params));
        if let Some([assembly, part, ..]) = usage.as_deref() {
            out.insert(relation, (*assembly, *part));
        }
    }
    out
}

/// The shape representations of each product definition, and the product
/// name of each representation, from the shape definition representations.
fn product_shapes(
    entities: &BTreeMap<u32, Entity>,
) -> (HashMap<u32, Vec<u32>>, HashMap<u32, String>) {
    let mut reps: HashMap<u32, Vec<u32>> = HashMap::new();
    let mut names = HashMap::new();
    let first_ref = |id: u32, last: bool| {
        let refs = parse_refs(&entities.get(&id)?.params);
        if last { refs.last() } else { refs.first() }.copied()
    };
    for entity in entities.values() {
        if entity.kind != "SHAPE_DEFINITION_REPRESENTATION" {
            continue;
        }
        let (shape, rep) = match parse_refs(&entity.params)[..] {
            [shape, rep, ..] => (shape, rep),
            _ => continue,
        };
        let Some(pd) = first_ref(shape, true) else {
            continue;
        };
        reps.entry(pd).or_default().push(rep);
        let product = first_ref(pd, false)
            .and_then(|formation| first_ref(formation, false))
            .and_then(|p| entities.get(&p))
            .filter(|p| p.kind == "PRODUCT");
        if let Some(name) = product.and_then(product_name) {
            names.entry(rep).or_insert(name);
        }
    }
    (reps, names)
}

/// A product's name, else its id.
fn product_name(product: &Entity) -> Option<String> {
    let args = split_args(&product.params);
    [1, 0]
        .iter()
        .filter_map(|&i| args.get(i))
        .map(|a| a.trim().trim_matches('\''))
        .find(|a| !a.is_empty() && *a != "$")
        .map(str::to_owned)
}
