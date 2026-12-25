//! The length unit of each face: a face is in the unit of the geometric
//! representation context of the shape (or plain) representation that holds
//! it. A face no representation reaches, and one only under representations
//! whose context is missing, `$` or has no length unit, takes the file's
//! unit: the one factor of the contexts' units and every length unit written
//! in the file, listed or not (a conversion's base left out); when they
//! differ the file is refused. A file whose contexts declare none is in mm
//! when every length unit in it is mm, and refused otherwise.

mod length;

use std::collections::{BTreeMap, HashMap, HashSet};

use super::p21::{Entity, ParseError, parse_refs};
use length::{LengthUnit, context_length_unit, same_factor, written_length_units};

/// Most different length units a file's contexts may declare.
const MAX_LENGTH_UNITS: usize = 64;

/// Records the face walk follows down to ADVANCED_FACEs.
const FACE_CONTAINERS: [&str; 12] = [
    "MANIFOLD_SOLID_BREP",
    "BREP_WITH_VOIDS",
    "FACETED_BREP",
    "CLOSED_SHELL",
    "OPEN_SHELL",
    "ORIENTED_CLOSED_SHELL",
    "ORIENTED_OPEN_SHELL",
    "ORIENTED_FACE",
    "SHELL_BASED_SURFACE_MODEL",
    "FACE_BASED_SURFACE_MODEL",
    "CONNECTED_FACE_SET",
    "CONNECTED_FACE_SUB_SET",
];

/// The items of every representation over a context in one unit, walked
/// together; `line` is the first such representation's.
struct Group {
    unit: LengthUnit,
    line: usize,
    items: Vec<u32>,
}

/// mm per unit of each face in `faces`. An error when one face is reached
/// in two units or in one that cannot be read, or when a face no
/// representation reaches has no single file unit to take.
pub(super) fn face_length_factors(
    entities: &BTreeMap<u32, Entity>,
    faces: impl IntoIterator<Item = u32>,
) -> Result<HashMap<u32, f64>, ParseError> {
    factors_and_visits(entities, faces).map(|(factors, _)| factors)
}

/// [`face_length_factors`], and how many entities the face walk visited.
pub(super) fn factors_and_visits(
    entities: &BTreeMap<u32, Entity>,
    faces: impl IntoIterator<Item = u32>,
) -> Result<(HashMap<u32, f64>, usize), ParseError> {
    let contexts = context_units(entities);
    if contexts.is_empty() {
        if faces.into_iter().next().is_some() {
            refuse_undeclared_length_units(entities)?;
        }
        return Ok((HashMap::new(), 0));
    }
    refuse_too_many_units(entities, &contexts)?;
    let (groups, unknown_unit_items) = groups(entities, &contexts);
    let mut visits = 0;
    let mut found: HashMap<u32, (f64, &str)> = HashMap::new();
    for group in &groups {
        let reached = faces_under(entities, &group.items, &mut visits);
        if reached.is_empty() {
            continue;
        }
        let Some(mm) = group.unit.mm else {
            return Err(ParseError::UnknownLengthUnit {
                line: group.line,
                name: group.unit.name.clone(),
            });
        };
        for (face, line) in reached {
            // Groups differ in factor, so a face in two of them is refused.
            if let Some((_, first)) = found.insert(face, (mm, group.unit.name.as_str())) {
                return Err(ParseError::LengthUnitsDisagree {
                    line,
                    first: first.to_owned(),
                    second: group.unit.name.clone(),
                });
            }
        }
    }
    let mut out: HashMap<u32, f64> = found.into_iter().map(|(f, (mm, _))| (f, mm)).collect();
    add_file_unit_faces(
        entities,
        &contexts,
        &unknown_unit_items,
        &mut out,
        &mut visits,
    )?;
    // A face no representation reaches may be under a record the walk does
    // not follow, in any unit of the file: it takes the file's unit.
    let mut stray_mm = None;
    for face in faces {
        if out.contains_key(&face) {
            continue;
        }
        let mm = match stray_mm {
            Some(mm) => mm,
            None => {
                let line = line_of(entities, face);
                *stray_mm.insert(file_factor(entities, &contexts, line)?)
            }
        };
        out.insert(face, mm);
    }
    Ok((out, visits))
}

/// Refuses a file whose contexts declare no length unit when a length unit
/// written in it is not the millimetre: its faces' size is unknown.
fn refuse_undeclared_length_units(entities: &BTreeMap<u32, Entity>) -> Result<(), ParseError> {
    for (id, unit) in written_length_units(entities) {
        let line = line_of(entities, id);
        match unit.mm {
            Some(mm) if same_factor(mm, 1.0) => {}
            Some(_) => {
                return Err(ParseError::UndeclaredLengthUnit {
                    line,
                    name: unit.name,
                });
            }
            None => {
                return Err(ParseError::UnknownLengthUnit {
                    line,
                    name: unit.name,
                });
            }
        }
    }
    Ok(())
}

/// Gives each face under `items` (of representations of unknown unit) that
/// has no unit yet the file's unit; a face with a known unit keeps it.
fn add_file_unit_faces(
    entities: &BTreeMap<u32, Entity>,
    contexts: &BTreeMap<u32, LengthUnit>,
    items: &[u32],
    out: &mut HashMap<u32, f64>,
    visits: &mut usize,
) -> Result<(), ParseError> {
    let mut file_mm = None;
    for (face, line) in faces_under(entities, items, visits) {
        if out.contains_key(&face) {
            continue;
        }
        let mm = match file_mm {
            Some(mm) => mm,
            None => *file_mm.insert(file_factor(entities, contexts, line)?),
        };
        out.insert(face, mm);
    }
    Ok(())
}

/// How many ADVANCED_FACEs no representation over a context with a length
/// unit reaches.
pub(super) fn unreached_face_count(entities: &BTreeMap<u32, Entity>) -> usize {
    let contexts = context_units(entities);
    let items: Vec<u32> = groups(entities, &contexts)
        .0
        .into_iter()
        .flat_map(|g| g.items)
        .collect();
    let reached: HashSet<u32> = faces_under(entities, &items, &mut 0)
        .into_iter()
        .map(|(face, _)| face)
        .collect();
    entities
        .iter()
        .filter(|(id, e)| e.kind == "ADVANCED_FACE" && !reached.contains(*id))
        .count()
}

/// mm per unit of each representation in `reps`, as its faces take it: its
/// context's length unit, else the file's unit (1 when no context declares
/// one). `None` when that cannot be known.
pub(super) fn representation_factors(
    entities: &BTreeMap<u32, Entity>,
    reps: impl IntoIterator<Item = u32>,
) -> BTreeMap<u32, Option<f64>> {
    let contexts = context_units(entities);
    let mut file_mm: Option<Option<f64>> = None;
    let mut out = BTreeMap::new();
    for rep in reps {
        let context = entities
            .get(&rep)
            .and_then(|e| representation_refs(e).or_else(|| plain_representation_refs(e)))
            .and_then(|refs| refs.last().copied());
        let mm = match context.and_then(|c| contexts.get(&c)) {
            Some(unit) => unit.mm,
            None if contexts.is_empty() => Some(1.0),
            None => *file_mm.get_or_insert_with(|| {
                file_factor(entities, &contexts, line_of(entities, rep)).ok()
            }),
        };
        out.insert(rep, mm);
    }
    out
}

/// `points` (in a unit of `mm` mm) in mm; `None` when one leaves the f32
/// range.
pub(super) fn points_in_mm(points: Vec<[f32; 3]>, mm: f64) -> Option<Vec<[f32; 3]>> {
    if mm == 1.0 {
        return Some(points);
    }
    points
        .into_iter()
        .map(|p| {
            let scaled = p.map(|v| (f64::from(v) * mm) as f32);
            scaled.iter().all(|v| v.is_finite()).then_some(scaled)
        })
        .collect()
}

fn line_of(entities: &BTreeMap<u32, Entity>, id: u32) -> usize {
    entities.get(&id).map_or(1, |e| e.line)
}

/// Refuses a file whose contexts declare more than [`MAX_LENGTH_UNITS`]
/// different length units.
fn refuse_too_many_units(
    entities: &BTreeMap<u32, Entity>,
    contexts: &BTreeMap<u32, LengthUnit>,
) -> Result<(), ParseError> {
    let mut distinct: Vec<&LengthUnit> = Vec::new();
    for (&id, unit) in contexts {
        if distinct.iter().any(|d| same_unit(d, unit)) {
            continue;
        }
        if distinct.len() == MAX_LENGTH_UNITS {
            return Err(ParseError::MalformedEntity {
                line: line_of(entities, id),
                reason: format!(
                    "more than {MAX_LENGTH_UNITS} different length units; not read; export the \
                     model again with one length unit"
                ),
            });
        }
        distinct.push(unit);
    }
    Ok(())
}

/// One unit: the same factor, or unreadable under the same name.
fn same_unit(a: &LengthUnit, b: &LengthUnit) -> bool {
    match (a.mm, b.mm) {
        (Some(x), Some(y)) => same_factor(x, y),
        (None, None) => a.name == b.name,
        _ => false,
    }
}

/// The file's factor, for a face no representation reaches or one only
/// under representations of unknown unit: the first context's length
/// unit's, when it and every length unit written in the file (listed by a
/// context or not) are readable and the same.
fn file_factor(
    entities: &BTreeMap<u32, Entity>,
    contexts: &BTreeMap<u32, LengthUnit>,
    line: usize,
) -> Result<f64, ParseError> {
    let written = written_length_units(entities);
    let written_units = written.iter().map(|(_, unit)| unit);
    let units = contexts.values().chain(written_units);
    let mut first: Option<(&LengthUnit, f64)> = None;
    for unit in units {
        let Some(mm) = unit.mm else {
            return Err(ParseError::UnknownLengthUnit {
                line,
                name: unit.name.clone(),
            });
        };
        match first {
            None => first = Some((unit, mm)),
            Some((f, f_mm)) if !same_factor(f_mm, mm) => {
                return Err(ParseError::UnreachedFaceUnitsDiffer {
                    line,
                    first: f.name.clone(),
                    second: unit.name.clone(),
                });
            }
            Some(_) => {}
        }
    }
    Ok(first.map_or(1.0, |(_, mm)| mm))
}

/// The items of every shape or plain representation over a context with a
/// length unit, one group per distinct factor (an unreadable unit per
/// name), in the order of their first representation; and the items of
/// every one whose context is missing, `$` or has no length unit.
fn groups(
    entities: &BTreeMap<u32, Entity>,
    contexts: &BTreeMap<u32, LengthUnit>,
) -> (Vec<Group>, Vec<u32>) {
    let mut groups: Vec<Group> = Vec::new();
    let mut unknown_unit_items: Vec<u32> = Vec::new();
    let mut of_context: HashMap<u32, usize> = HashMap::new();
    for entity in entities.values() {
        let Some(refs) = representation_refs(entity).or_else(|| plain_representation_refs(entity))
        else {
            continue;
        };
        let Some((context, items)) = refs.split_last() else {
            continue;
        };
        let Some(unit) = contexts.get(context) else {
            unknown_unit_items.extend_from_slice(items);
            // With `$` as the context, the last ref is an item.
            if entities.get(context).is_some_and(|e| !is_context(e)) {
                unknown_unit_items.push(*context);
            }
            continue;
        };
        let index = *of_context.entry(*context).or_insert_with(|| {
            let same = groups.iter().position(|g| same_unit(&g.unit, unit));
            same.unwrap_or_else(|| {
                groups.push(Group {
                    unit: unit.clone(),
                    line: entity.line,
                    items: Vec::new(),
                });
                groups.len() - 1
            })
        });
        groups[index].items.extend_from_slice(items);
    }
    (groups, unknown_unit_items)
}

/// The refs of a simple plain `REPRESENTATION`, its context last.
pub(super) fn plain_representation_refs(entity: &Entity) -> Option<Vec<u32>> {
    if !entity.kind.eq_ignore_ascii_case("REPRESENTATION") {
        return None;
    }
    Some(parse_refs(&entity.params))
}

/// The refs of `entity` when it is a shape representation, its context
/// last. A complex instance is one when a record is; its items and context
/// are that record's, or its `REPRESENTATION` record's when it has none.
pub(super) fn representation_refs(entity: &Entity) -> Option<Vec<u32>> {
    if is_shape_representation(&entity.kind) {
        return Some(parse_refs(&entity.params));
    }
    if !entity.kind.is_empty() {
        return None;
    }
    let records = complex_parts(&entity.params);
    let (_, args) = records
        .iter()
        .find(|(name, _)| is_shape_representation(name))?;
    let refs = parse_refs(args);
    if !refs.is_empty() {
        return Some(refs);
    }
    part(&records, "REPRESENTATION").map(parse_refs)
}

/// Whether `entity` is a representation context, simple or complex.
fn is_context(entity: &Entity) -> bool {
    const SUFFIX: &str = "REPRESENTATION_CONTEXT";
    records(entity).iter().any(|(name, _)| {
        name.len() >= SUFFIX.len()
            && name
                .get(name.len() - SUFFIX.len()..)
                .is_some_and(|end| end.eq_ignore_ascii_case(SUFFIX))
    })
}

fn is_shape_representation(kind: &str) -> bool {
    const SUFFIX: &str = "SHAPE_REPRESENTATION";
    let Some(end) = kind
        .len()
        .checked_sub(SUFFIX.len())
        .and_then(|i| kind.get(i..))
    else {
        return false;
    };
    end.eq_ignore_ascii_case(SUFFIX)
        && !kind.eq_ignore_ascii_case("CONTEXT_DEPENDENT_SHAPE_REPRESENTATION")
}

/// The length unit of every context that declares one, by context id.
fn context_units(entities: &BTreeMap<u32, Entity>) -> BTreeMap<u32, LengthUnit> {
    let mut out = BTreeMap::new();
    for (&id, entity) in entities {
        if !entity.kind.is_empty() && entity.kind != "GLOBAL_UNIT_ASSIGNED_CONTEXT" {
            continue;
        }
        let records = records(entity);
        let Some(assigned) = part(&records, "GLOBAL_UNIT_ASSIGNED_CONTEXT") else {
            continue;
        };
        if let Some(unit) = context_length_unit(entities, &parse_refs(assigned)) {
            out.insert(id, unit);
        }
    }
    out
}

/// The records of `entity`: a complex instance's, or its own kind and
/// params.
pub(super) fn records(entity: &Entity) -> Vec<(&str, &str)> {
    if entity.kind.is_empty() {
        complex_parts(&entity.params)
    } else {
        vec![(entity.kind.as_str(), entity.params.as_str())]
    }
}

/// Every ADVANCED_FACE under `items`, through solids, shells, face sets and
/// oriented faces (simple or complex), with its line. Each entity is
/// visited once; `visits` counts them.
pub(super) fn faces_under(
    entities: &BTreeMap<u32, Entity>,
    items: &[u32],
    visits: &mut usize,
) -> Vec<(u32, usize)> {
    let mut visited = HashSet::new();
    let mut stack = items.to_vec();
    let mut faces = Vec::new();
    while let Some(id) = stack.pop() {
        if !visited.insert(id) {
            continue;
        }
        *visits += 1;
        let Some(entity) = entities.get(&id) else {
            continue;
        };
        if entity.kind == "ADVANCED_FACE" {
            faces.push((id, entity.line));
        } else if records(entity)
            .iter()
            .any(|(name, _)| FACE_CONTAINERS.iter().any(|c| c.eq_ignore_ascii_case(name)))
        {
            stack.extend(parse_refs(&entity.params));
        }
    }
    faces
}

/// The arguments of the record named `name` among `parts`.
pub(super) fn part<'a>(parts: &[(&str, &'a str)], name: &str) -> Option<&'a str> {
    parts
        .iter()
        .find(|(n, _)| n.eq_ignore_ascii_case(name))
        .map(|(_, args)| *args)
}

/// The records of a complex instance's parameters, `A(..) B(..)`, as
/// `(name, arguments)`. Also reads one typed value, `LENGTH_MEASURE(25.4)`.
fn complex_parts(params: &str) -> Vec<(&str, &str)> {
    let bytes = params.as_bytes();
    let mut parts = Vec::new();
    let mut i = 0;
    while i < bytes.len() {
        if !(bytes[i].is_ascii_alphabetic() || bytes[i] == b'_') {
            i += 1;
            continue;
        }
        let start = i;
        while i < bytes.len() && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'_') {
            i += 1;
        }
        let name = &params[start..i];
        while i < bytes.len() && bytes[i].is_ascii_whitespace() {
            i += 1;
        }
        if bytes.get(i) != Some(&b'(') {
            continue;
        }
        let Some(close) = closing_paren(bytes, i) else {
            break;
        };
        parts.push((name, &params[i + 1..close]));
        i = close + 1;
    }
    parts
}

/// The index of the `)` closing the `(` at `open`, outside string literals.
fn closing_paren(bytes: &[u8], open: usize) -> Option<usize> {
    let mut depth = 0usize;
    let mut in_quote = false;
    for (i, &b) in bytes.iter().enumerate().skip(open) {
        match b {
            b'\'' => in_quote = !in_quote,
            b'(' if !in_quote => depth += 1,
            b')' if !in_quote => {
                depth -= 1;
                if depth == 0 {
                    return Some(i);
                }
            }
            _ => {}
        }
    }
    None
}

/// `args` split at its top-level commas.
pub(super) fn split_args(args: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let mut depth = 0usize;
    let mut in_quote = false;
    let mut start = 0;
    for (i, b) in args.bytes().enumerate() {
        match b {
            b'\'' => in_quote = !in_quote,
            b'(' if !in_quote => depth += 1,
            b')' if !in_quote => depth = depth.saturating_sub(1),
            b',' if !in_quote && depth == 0 => {
                out.push(&args[start..i]);
                start = i + 1;
            }
            _ => {}
        }
    }
    out.push(&args[start..]);
    out
}
