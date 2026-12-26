//! The records an assembly is written in: representation relationships,
//! mapped items, assembly usages and the products' shape definitions.

use std::collections::{BTreeMap, HashMap};

use crate::step::p21::{Entity, parse_refs};
use crate::step::units::{part, records, split_args};

/// A representation relationship: its two representations and, when it
/// has a transformation, the operator's ref (`None`: not written).
pub(super) struct Relationship {
    pub(super) rep_1: u32,
    pub(super) rep_2: u32,
    pub(super) transformation: Option<Option<u32>>,
}

/// The relationship `entity` is, simple or complex.
pub(super) fn relationship(entity: &Entity) -> Option<Relationship> {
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

pub(super) fn is_mapped_item(entity: &Entity) -> bool {
    part(&records(entity), "MAPPED_ITEM").is_some()
}

/// `(mapping source, mapping target)` of a `MAPPED_ITEM`, simple or complex.
pub(super) fn mapped_item_refs(entity: &Entity) -> Option<(u32, u32)> {
    let records = records(entity);
    let args = part(&records, "MAPPED_ITEM")?;
    match parse_refs(args)[..] {
        [.., source, target] => Some((source, target)),
        _ => None,
    }
}

/// The group of each representation: representations tied by a
/// relationship without a transformation share one frame, and the group is
/// named by its smallest member. Union-find with path halving and union by
/// size: near-linear in the relationships, whatever order they come in.
pub(super) fn same_frame_groups(
    entities: &BTreeMap<u32, Entity>,
    items: &BTreeMap<u32, Vec<u32>>,
) -> BTreeMap<u32, u32> {
    let index: HashMap<u32, usize> = items.keys().enumerate().map(|(i, &r)| (r, i)).collect();
    let mut up: Vec<usize> = (0..index.len()).collect();
    let mut size = vec![1usize; index.len()];
    fn find(up: &mut [usize], mut i: usize) -> usize {
        while up[i] != i {
            up[i] = up[up[i]];
            i = up[i];
        }
        i
    }
    for entity in entities.values() {
        let Some(relation) = relationship(entity) else {
            continue;
        };
        if relation.transformation.is_some() {
            continue;
        }
        let (Some(&a), Some(&b)) = (index.get(&relation.rep_1), index.get(&relation.rep_2)) else {
            continue;
        };
        let (a, b) = (find(&mut up, a), find(&mut up, b));
        if a == b {
            continue;
        }
        let (big, small) = if size[a] >= size[b] { (a, b) } else { (b, a) };
        up[small] = big;
        size[big] += size[small];
    }
    // `items` is in id order, so the first member met is the smallest.
    let reps: Vec<u32> = items.keys().copied().collect();
    let mut smallest: HashMap<usize, u32> = HashMap::new();
    let mut out = BTreeMap::new();
    for (i, &rep) in reps.iter().enumerate() {
        let root = find(&mut up, i);
        let name = *smallest.entry(root).or_insert(rep);
        out.insert(rep, name);
    }
    out
}

/// The product definitions `(assembly, part)` of each relationship a
/// `CONTEXT_DEPENDENT_SHAPE_REPRESENTATION` ties to an assembly usage.
pub(super) fn assembly_directions(entities: &BTreeMap<u32, Entity>) -> HashMap<u32, (u32, u32)> {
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
pub(super) fn product_shapes(
    entities: &BTreeMap<u32, Entity>,
) -> (HashMap<u32, Vec<u32>>, BTreeMap<u32, String>) {
    let mut reps: HashMap<u32, Vec<u32>> = HashMap::new();
    let mut names = BTreeMap::new();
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
