//! The length unit of each face: a face is in the unit of the geometric
//! representation context of the shape (or plain) representation that holds
//! it. A face no representation reaches takes the one unit of the contexts
//! that hold faces, or, when none does, the file's unit; it is refused when
//! a shape representation in another unit holds no face. A face only under
//! representations whose context is missing, `$` or has no length unit takes
//! the file's unit. The file's unit is the one factor of the contexts' units
//! and every length unit written in the file, listed or not (a conversion's
//! base left out); when they differ the file is refused. A file whose
//! contexts declare none is in mm when every length unit in it is mm, and
//! refused otherwise.

use std::collections::{BTreeMap, HashMap, HashSet};

use super::p21::{Entity, ParseError, parse_refs};

/// How deep a conversion based unit may refer to further units.
const MAX_UNIT_DEPTH: usize = 4;

/// Two factors closer than this, relative to the larger, are one unit.
const SAME_FACTOR: f64 = 1e-5;

/// Most different length units a file's contexts may declare.
const MAX_LENGTH_UNITS: usize = 64;

/// mm per metre with each SI prefix (`$` is none).
const SI_PREFIXES: [(&str, f64); 17] = [
    ("$", 1e3),
    (".EXA.", 1e21),
    (".PETA.", 1e18),
    (".TERA.", 1e15),
    (".GIGA.", 1e12),
    (".MEGA.", 1e9),
    (".KILO.", 1e6),
    (".HECTO.", 1e5),
    (".DECA.", 1e4),
    (".DECI.", 1e2),
    (".CENTI.", 1e1),
    (".MILLI.", 1.0),
    (".MICRO.", 1e-3),
    (".NANO.", 1e-6),
    (".PICO.", 1e-9),
    (".FEMTO.", 1e-12),
    (".ATTO.", 1e-15),
];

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

/// A length unit: its name and mm per unit, `None` when it cannot be read.
#[derive(Clone, Debug)]
struct LengthUnit {
    name: String,
    mm: Option<f64>,
}

/// The items of every representation over a context in one unit, walked
/// together; `line` is the first such representation's. `shape` when one
/// is a shape representation, not only a plain `REPRESENTATION`.
struct Group {
    unit: LengthUnit,
    line: usize,
    items: Vec<u32>,
    shape: bool,
}

/// mm per unit of each face in `faces`. An error when one face is reached
/// in two units or in one that cannot be read, or when a face no
/// representation reaches has no single unit to take.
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
    // The groups that hold faces, all readable and each a different factor.
    let mut holding: Vec<&Group> = Vec::new();
    // The groups under which no face was found.
    let mut faceless: Vec<&Group> = Vec::new();
    for group in &groups {
        let reached = faces_under(entities, &group.items, &mut visits);
        if reached.is_empty() {
            // A plain REPRESENTATION alone also holds property values.
            if group.shape {
                faceless.push(group);
            }
            continue;
        }
        let Some(mm) = group.unit.mm else {
            return Err(ParseError::UnknownLengthUnit {
                line: group.line,
                name: group.unit.name.clone(),
            });
        };
        holding.push(group);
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
    let mut stray_mm = None;
    for face in faces {
        if out.contains_key(&face) {
            continue;
        }
        let mm = match stray_mm {
            Some(mm) => mm,
            None => {
                let line = line_of(entities, face);
                refuse_stray_beside_faceless_unit(&holding, &faceless, line)?;
                *stray_mm.insert(unreached_factor(entities, &holding, &contexts, line)?)
            }
        };
        out.insert(face, mm);
    }
    Ok((out, visits))
}

/// Refuses a face no representation reaches when one unit holds faces and
/// a representation in another unit holds none: the face may be that
/// representation's, under a record the walk does not follow.
fn refuse_stray_beside_faceless_unit(
    holding: &[&Group],
    faceless: &[&Group],
    line: usize,
) -> Result<(), ParseError> {
    let ([only], Some(other)) = (holding, faceless.first()) else {
        return Ok(());
    };
    // Groups differ in unit, so `other` is not `only`'s unit.
    Err(ParseError::StrayFaceBesideFacelessUnit {
        line,
        held: only.unit.name.clone(),
        faceless: other.unit.name.clone(),
    })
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

fn same_factor(a: f64, b: f64) -> bool {
    (a - b).abs() <= SAME_FACTOR * a.abs().max(b.abs())
}

fn line_of(entities: &BTreeMap<u32, Entity>, id: u32) -> usize {
    entities.get(&id).map_or(1, |e| e.line)
}

/// The factor of a face no representation reaches: that of the contexts
/// that hold faces when they agree, else, when none does, the file's.
fn unreached_factor(
    entities: &BTreeMap<u32, Entity>,
    holding: &[&Group],
    contexts: &BTreeMap<u32, LengthUnit>,
    line: usize,
) -> Result<f64, ParseError> {
    match holding {
        [] => file_factor(entities, contexts, line),
        [only] => Ok(only.unit.mm.unwrap_or(1.0)),
        [first, second, ..] => Err(ParseError::UnreachedFaceUnitsDiffer {
            line,
            first: first.unit.name.clone(),
            second: second.unit.name.clone(),
        }),
    }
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

/// The file's factor, for a face no representation reaches in a file where
/// no context holds a face, or one only under representations of unknown
/// unit: the first context's length unit's, when it and every length unit
/// written in the file (listed by a context or not) are readable and the
/// same.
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
        let (refs, shape) = match representation_refs(entity) {
            Some(refs) => (refs, true),
            None => match plain_representation_refs(entity) {
                Some(refs) => (refs, false),
                None => continue,
            },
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
                    shape: false,
                });
                groups.len() - 1
            })
        });
        groups[index].items.extend_from_slice(items);
        groups[index].shape |= shape;
    }
    (groups, unknown_unit_items)
}

/// The refs of a simple plain `REPRESENTATION`, its context last.
fn plain_representation_refs(entity: &Entity) -> Option<Vec<u32>> {
    if !entity.kind.eq_ignore_ascii_case("REPRESENTATION") {
        return None;
    }
    Some(parse_refs(&entity.params))
}

/// The refs of `entity` when it is a shape representation, its context
/// last. A complex instance is one when a record is; its items and context
/// are that record's, or its `REPRESENTATION` record's when it has none.
fn representation_refs(entity: &Entity) -> Option<Vec<u32>> {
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

/// The length unit among a context's `units`: one with a `LENGTH_UNIT`
/// record (read or not), else one that resolves to a metre, else a ref to
/// nothing (unreadable: it may be the length unit).
fn context_length_unit(entities: &BTreeMap<u32, Entity>, units: &[u32]) -> Option<LengthUnit> {
    if let Some(&id) = units.iter().find(|&&r| {
        entities
            .get(&r)
            .is_some_and(|e| part(&records(e), "LENGTH_UNIT").is_some())
    }) {
        return Some(length_unit(entities, id, 0));
    }
    let metre = units
        .iter()
        .map(|&id| length_unit(entities, id, 0))
        .find(|unit| unit.mm.is_some());
    if metre.is_some() {
        return metre;
    }
    let missing = units.iter().find(|&&r| !entities.contains_key(&r))?;
    Some(LengthUnit {
        name: format!("#{missing} (not in the file)"),
        mm: None,
    })
}

/// The records of `entity`: a complex instance's, or its own kind and
/// params.
fn records(entity: &Entity) -> Vec<(&str, &str)> {
    if entity.kind.is_empty() {
        complex_parts(&entity.params)
    } else {
        vec![(entity.kind.as_str(), entity.params.as_str())]
    }
}

/// The unit `id`: an SI metre with a prefix, or a conversion based unit
/// over a length measure in another unit.
fn length_unit(entities: &BTreeMap<u32, Entity>, id: u32, depth: usize) -> LengthUnit {
    let unknown = |name: String| LengthUnit { name, mm: None };
    let Some(entity) = entities.get(&id) else {
        return unknown(format!("#{id}"));
    };
    let records = records(entity);
    if let Some(si) = part(&records, "SI_UNIT") {
        return si_length_unit(si);
    }
    let Some(conversion) = part(&records, "CONVERSION_BASED_UNIT") else {
        return unknown(unit_kind(&records).unwrap_or_else(|| format!("#{id}")));
    };
    // Simple `(#dims,'NAME',#m)` or complex `('NAME',#m)`.
    let [name, _] = last_two(conversion);
    let name = name
        .map(|n| n.trim_matches('\'').to_owned())
        .unwrap_or_else(|| format!("#{id}"));
    if depth >= MAX_UNIT_DEPTH {
        return unknown(name);
    }
    let Some((value, base)) = conversion_measure(entities, conversion) else {
        return unknown(name);
    };
    let mm = length_unit(entities, base, depth + 1)
        .mm
        .map(|b| value * b)
        .filter(|f| f.is_finite() && *f > 0.0);
    LengthUnit { name, mm }
}

/// The value and base unit of the measure of a conversion based unit whose
/// arguments are `conversion`.
fn conversion_measure(entities: &BTreeMap<u32, Entity>, conversion: &str) -> Option<(f64, u32)> {
    let [_, measure] = last_two(conversion);
    let id = parse_refs(measure?).first().copied()?;
    measure_parts(entities.get(&id)?)
}

/// Every length unit written in the file, by id in id order: one with a
/// `LENGTH_UNIT` record (read or not) or one that resolves to a metre. A
/// unit only used as the base of a conversion is left out, unless a
/// context lists it: an inch brings its mm or metre base along.
fn written_length_units(entities: &BTreeMap<u32, Entity>) -> Vec<(u32, LengthUnit)> {
    let mut listed: HashSet<u32> = HashSet::new();
    let mut bases: HashSet<u32> = HashSet::new();
    let mut units = Vec::new();
    for (&id, entity) in entities {
        let records = records(entity);
        if let Some(assigned) = part(&records, "GLOBAL_UNIT_ASSIGNED_CONTEXT") {
            listed.extend(parse_refs(assigned));
        }
        let is_length = part(&records, "LENGTH_UNIT").is_some();
        let conversion = part(&records, "CONVERSION_BASED_UNIT");
        if !is_length && conversion.is_none() && part(&records, "SI_UNIT").is_none() {
            continue;
        }
        if let Some((_, base)) = conversion.and_then(|c| conversion_measure(entities, c)) {
            bases.insert(base);
        }
        let unit = length_unit(entities, id, 0);
        if is_length || unit.mm.is_some() {
            units.push((id, unit));
        }
    }
    units.retain(|(id, _)| !bases.contains(id) || listed.contains(id));
    units
}

/// The kind of a unit this reader does not read, such as
/// `CONTEXT_DEPENDENT_UNIT('BOLT')`.
fn unit_kind(records: &[(&str, &str)]) -> Option<String> {
    let (kind, args) = records.iter().find(|(name, _)| {
        !name.eq_ignore_ascii_case("LENGTH_UNIT") && !name.eq_ignore_ascii_case("NAMED_UNIT")
    })?;
    let first = split_args(args).first().map_or("", |a| a.trim());
    Some(if first.starts_with('\'') {
        format!("{kind}({first})")
    } else {
        (*kind).to_owned()
    })
}

/// The value and unit of a length measure with unit:
/// `LENGTH_MEASURE_WITH_UNIT(v,#u)`, `MEASURE_WITH_UNIT(v,#u)`, or the
/// complex `( LENGTH_MEASURE_WITH_UNIT() MEASURE_WITH_UNIT(v,#u) )`.
fn measure_parts(measure: &Entity) -> Option<(f64, u32)> {
    let records = records(measure);
    let args = part(&records, "MEASURE_WITH_UNIT")
        .or_else(|| part(&records, "LENGTH_MEASURE_WITH_UNIT"))?;
    let args = split_args(args);
    let value = measure_value(args.first()?)?;
    let unit = parse_refs(args.get(1)?).first().copied()?;
    Some((value, unit))
}

/// The last two top-level arguments of `args`. A simple instance lists the
/// inherited ones first (`SI_UNIT(*,prefix,name)`), a complex record not.
fn last_two(args: &str) -> [Option<&str>; 2] {
    let args = split_args(args);
    let n = args.len();
    [n.checked_sub(2), n.checked_sub(1)].map(|i| i.map(|i| args[i].trim()))
}

/// `SI_UNIT(prefix, .METRE.)`, simple or complex.
fn si_length_unit(args: &str) -> LengthUnit {
    let [prefix, unit] = last_two(args);
    let prefix = prefix.unwrap_or("$");
    let unit = unit.unwrap_or("");
    let written = format!("SI_UNIT({prefix},{unit})");
    if !unit.eq_ignore_ascii_case(".METRE.") {
        return LengthUnit {
            name: written,
            mm: None,
        };
    }
    let mm = SI_PREFIXES
        .iter()
        .find(|(p, _)| p.eq_ignore_ascii_case(prefix))
        .map(|(_, mm)| *mm);
    let name = match mm {
        None => written,
        Some(_) if prefix == "$" => "metre".to_owned(),
        Some(_) => format!("{}metre", prefix.trim_matches('.').to_ascii_lowercase()),
    };
    LengthUnit { name, mm }
}

/// The number of `LENGTH_MEASURE(v)`, `POSITIVE_LENGTH_MEASURE(v)` or a
/// bare `v`.
fn measure_value(written: &str) -> Option<f64> {
    let records = complex_parts(written);
    let number = if records.is_empty() {
        written
    } else {
        part(&records, "LENGTH_MEASURE").or_else(|| part(&records, "POSITIVE_LENGTH_MEASURE"))?
    };
    number
        .trim()
        .replace(['D', 'd'], "E")
        .parse::<f64>()
        .ok()
        .filter(|v| v.is_finite() && *v > 0.0)
}

/// Every ADVANCED_FACE under `items`, through solids, shells, face sets and
/// oriented faces (simple or complex), with its line. Each entity is
/// visited once; `visits` counts them.
fn faces_under(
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
fn part<'a>(parts: &[(&str, &'a str)], name: &str) -> Option<&'a str> {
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
fn split_args(args: &str) -> Vec<&str> {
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
