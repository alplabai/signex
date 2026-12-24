//! Reads the placements of a file: one edge per placement a relationship
//! with transformation or a mapped item makes, between groups of
//! representations that share a frame.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use super::Warnings;
use super::order::assembly_first;
use super::structure::{
    assembly_directions, is_mapped_item, mapped_item_refs, product_shapes, relationship,
    same_frame_groups,
};
use crate::step::p21::{Entity, parse_refs};
use crate::step::transform::{Transform, from_onto, placement};
use crate::step::units::{plain_representation_refs, representation_factors, representation_refs};

/// A child group placed in a parent group by `transform` (child to parent).
pub(super) struct Edge {
    pub(super) parent: u32,
    pub(super) child: u32,
    pub(super) transform: Transform,
    pub(super) line: usize,
}

/// The representations of a file and the placements between them.
pub(super) struct Graph {
    /// The group of every representation.
    pub(super) group: BTreeMap<u32, u32>,
    /// Every item of each group's representations.
    pub(super) members: BTreeMap<u32, BTreeSet<u32>>,
    /// Each group's part name, by its product.
    pub(super) names: BTreeMap<u32, String>,
    pub(super) edges: Vec<Edge>,
    /// Groups some placement was meant to place.
    pub(super) meant: BTreeSet<u32>,
    /// (group, line) of each placement of a group inside itself.
    pub(super) self_placed: Vec<(u32, usize)>,
}

impl Graph {
    pub(super) fn name(&self, group: u32) -> String {
        match self.names.get(&group) {
            Some(name) => format!("part '{name}'"),
            None => format!("part #{group}"),
        }
    }
}

struct Reader<'a> {
    entities: &'a BTreeMap<u32, Entity>,
    items: BTreeMap<u32, Vec<u32>>,
    graph: Graph,
    /// The first representation of each group listing each item, by
    /// (group, item).
    holders: HashMap<(u32, u32), u32>,
    factors: BTreeMap<u32, Option<f64>>,
    /// The groups of each product definition's shape representations.
    pd_groups: HashMap<u32, BTreeSet<u32>>,
}

/// The placements of `entities`; problems go to `warnings`.
pub(super) fn read_graph(entities: &BTreeMap<u32, Entity>, warnings: &mut Warnings) -> Graph {
    let items: BTreeMap<u32, Vec<u32>> = entities
        .iter()
        .filter_map(|(&id, e)| {
            representation_refs(e)
                .or_else(|| plain_representation_refs(e))
                .map(|refs| (id, refs))
        })
        .collect();
    let group = same_frame_groups(entities, &items);
    let mut members: BTreeMap<u32, BTreeSet<u32>> = BTreeMap::new();
    let mut holders: HashMap<(u32, u32), u32> = HashMap::new();
    for (&rep, list) in &items {
        let g = group[&rep];
        members.entry(g).or_default().extend(list.iter().copied());
        for &item in list {
            holders.entry((g, item)).or_insert(rep);
        }
    }
    let (product_reps, rep_names) = product_shapes(entities);
    let mut names = BTreeMap::new();
    for (rep, name) in rep_names {
        if let Some(&g) = group.get(&rep) {
            names.entry(g).or_insert(name);
        }
    }
    let pd_groups = product_reps
        .into_iter()
        .map(|(pd, reps)| {
            let groups = reps.iter().filter_map(|r| group.get(r).copied()).collect();
            (pd, groups)
        })
        .collect();
    let factors = representation_factors(entities, items.keys().copied());
    let mut reader = Reader {
        entities,
        items,
        graph: Graph {
            group,
            members,
            names,
            edges: Vec::new(),
            meant: BTreeSet::new(),
            self_placed: Vec::new(),
        },
        holders,
        factors,
        pd_groups,
    };
    reader.read_relationships(warnings);
    reader.read_mapped_items(warnings);
    let mut graph = reader.graph;
    graph.edges.sort_by_key(|e| (e.parent, e.line, e.child));
    graph
}

impl Reader<'_> {
    fn root(&self, rep: u32) -> u32 {
        self.graph.group.get(&rep).copied().unwrap_or(rep)
    }

    fn line(&self, id: u32) -> usize {
        self.entities.get(&id).map_or(1, |e| e.line)
    }

    fn warn_unread(&self, warnings: &mut Warnings, part: u32, at: u32, why: &str) {
        let line = self.line(at);
        warnings.push_with(|| {
            format!(
                "ASSEMBLY (a placement of {} at line {line} not read: {why})",
                self.graph.name(self.root(part))
            )
        });
    }

    fn read_relationships(&mut self, warnings: &mut Warnings) {
        let directions = assembly_directions(self.entities);
        let relations: Vec<(u32, u32, u32, Option<u32>)> = self
            .entities
            .iter()
            .filter_map(|(&id, e)| relationship(e).map(|r| (id, r)))
            .filter_map(|(id, r)| r.transformation.map(|op| (id, r.rep_1, r.rep_2, op)))
            .collect();
        let pairs: Vec<(u32, u32, Option<bool>)> = relations
            .iter()
            .map(|&(id, rep_1, rep_2, _)| {
                let (g1, g2) = (self.root(rep_1), self.root(rep_2));
                let by_product = directions.get(&id).and_then(|&(assembly_pd, part_pd)| {
                    self.by_product(assembly_pd, part_pd, g1, g2)
                });
                (g1, g2, by_product)
            })
            .collect();
        let orders = assembly_first(&pairs);
        for ((id, rep_1, rep_2, operator), order) in relations.into_iter().zip(orders) {
            let reversed = order == Some(true);
            let (child, parent) = if reversed {
                (rep_2, rep_1)
            } else {
                (rep_1, rep_2)
            };
            let (decided, rel) = (order.is_some(), (id, operator));
            if let Err((why, part)) = self.add_relationship(rel, child, parent, reversed, decided) {
                self.warn_unread(warnings, part, id, &why);
            }
        }
    }

    /// Whether the product structure lists the assembly's group `g1` first:
    /// the assembly's representation is the one its product definition has.
    /// `None` when neither product definition tells the two apart.
    fn by_product(&self, assembly_pd: u32, part_pd: u32, g1: u32, g2: u32) -> Option<bool> {
        let none = BTreeSet::new();
        let assembly = self.pd_groups.get(&assembly_pd).unwrap_or(&none);
        if assembly.contains(&g1) != assembly.contains(&g2) {
            return Some(assembly.contains(&g1));
        }
        let part = self.pd_groups.get(&part_pd).unwrap_or(&none);
        if part.contains(&g1) != part.contains(&g2) {
            return Some(part.contains(&g2));
        }
        None
    }

    /// Adds the edge of the relationship `(id, operator)`; on failure, why
    /// and the part it was meant to place.
    fn add_relationship(
        &mut self,
        (id, operator): (u32, Option<u32>),
        mut child: u32,
        mut parent: u32,
        reversed: bool,
        decided: bool,
    ) -> Result<(), (String, u32)> {
        for rep in [child, parent] {
            if !self.items.contains_key(&rep) {
                let why = format!("#{rep} is not a shape representation in the file");
                return Err((why, child));
            }
        }
        let (item_1, item_2) = match self.items_of(operator) {
            Ok(items) => items,
            Err(why) => {
                self.graph.meant.insert(self.root(child));
                return Err((why, child));
            }
        };
        // Each item sits in the representation at its own position, so a
        // reversed relationship reverses them too. When the items say
        // otherwise they are followed: in a relationship whose order no
        // usage decided, the part is the side of the first item.
        let (mut of_child, mut of_parent) = if reversed {
            (item_2, item_1)
        } else {
            (item_1, item_2)
        };
        let fits =
            |c: u32, p: u32, child: u32, parent: u32| self.holds(child, c) && self.holds(parent, p);
        if !fits(of_child, of_parent, child, parent) && fits(of_parent, of_child, child, parent) {
            if decided {
                std::mem::swap(&mut of_child, &mut of_parent);
            } else {
                std::mem::swap(&mut child, &mut parent);
            }
        }
        self.graph.meant.insert(self.root(child));
        self.place_edge(id, (child, of_child), (parent, of_parent))
            .map_err(|why| (why, child))
    }

    /// The two items of the transformation `operator`.
    fn items_of(&self, operator: Option<u32>) -> Result<(u32, u32), String> {
        let operator = operator.ok_or_else(|| "it names no transformation".to_owned())?;
        let op = self
            .entities
            .get(&operator)
            .ok_or_else(|| format!("transformation #{operator} is not in the file"))?;
        if op.kind != "ITEM_DEFINED_TRANSFORMATION" {
            return Err(format!("transformation #{operator} is not item defined"));
        }
        match parse_refs(&op.params)[..] {
            [a, b, ..] => Ok((a, b)),
            _ => Err(format!("transformation #{operator} lacks an item")),
        }
    }

    /// Adds the edge placing `child` (its item `of_child`) at `of_parent`
    /// of `parent`, for the relationship `id`.
    fn place_edge(
        &mut self,
        id: u32,
        (child, of_child): (u32, u32),
        (parent, of_parent): (u32, u32),
    ) -> Result<(), String> {
        let from_mm = self.factor(self.holder(child, of_child))?;
        let onto_mm = self.factor(self.holder(parent, of_parent))?;
        let from = placement(self.entities, of_child, from_mm)?;
        let onto = placement(self.entities, of_parent, onto_mm)?;
        self.push_edge(parent, child, from_onto(&from, &onto), id);
        Ok(())
    }

    /// Whether `item` is an item of `rep`'s group.
    fn holds(&self, rep: u32, item: u32) -> bool {
        self.graph
            .members
            .get(&self.root(rep))
            .is_some_and(|items| items.contains(&item))
    }

    /// The representation of `rep`'s group that lists `item`, else `rep`:
    /// its length unit is the item's.
    fn holder(&self, rep: u32, item: u32) -> u32 {
        self.holders
            .get(&(self.root(rep), item))
            .copied()
            .unwrap_or(rep)
    }

    fn read_mapped_items(&mut self, warnings: &mut Warnings) {
        let mapped: Vec<(u32, u32)> = self
            .items
            .iter()
            .flat_map(|(&rep, items)| items.iter().map(move |&item| (rep, item)))
            .filter(|&(_, item)| self.entities.get(&item).is_some_and(is_mapped_item))
            .collect();
        for (parent, item) in mapped {
            if let Err(why) = self.add_mapped_item(parent, item) {
                let part = self.mapped_rep(item).unwrap_or(parent);
                self.warn_unread(warnings, part, item, &why);
            }
        }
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
        self.graph.meant.insert(self.root(child));
        let from = placement(self.entities, origin, self.factor(child)?)?;
        let onto = placement(self.entities, target, self.factor(parent)?)?;
        self.push_edge(parent, child, from_onto(&from, &onto), item);
        Ok(())
    }

    fn push_edge(&mut self, parent: u32, child: u32, transform: Transform, at: u32) {
        let line = self.line(at);
        let (parent, child) = (self.root(parent), self.root(child));
        if parent == child {
            // Left out; reported with the cycles the walk finds.
            self.graph.self_placed.push((child, line));
            return;
        }
        self.graph.edges.push(Edge {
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
}
