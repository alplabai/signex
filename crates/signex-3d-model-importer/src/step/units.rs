//! The length unit of each face: a face is in the unit of the geometric
//! representation context of the shape representation that holds it. Faces
//! no representation reaches, and files without units, are in mm.

use std::collections::btree_map::Entry;
use std::collections::{BTreeMap, HashMap, HashSet};

use super::p21::{Entity, ParseError, parse_refs};

/// How deep a conversion based unit may refer to further units.
const MAX_UNIT_DEPTH: usize = 4;

/// A length unit: its name and mm per unit, `None` when it cannot be read.
#[derive(Clone, Debug)]
struct LengthUnit {
    name: String,
    mm: Option<f64>,
}

/// mm per unit for each face a shape representation reaches, by face id.
/// An error when one face is reached in two units, or in a unit that
/// cannot be read.
pub(super) fn face_length_factors(
    entities: &BTreeMap<u32, Entity>,
) -> Result<HashMap<u32, f64>, ParseError> {
    let contexts = context_units(entities);
    let mut found: BTreeMap<u32, (f64, String)> = BTreeMap::new();
    if contexts.is_empty() {
        return Ok(HashMap::new());
    }
    for entity in entities.values() {
        let kind = entity.kind.as_str();
        if !kind.ends_with("SHAPE_REPRESENTATION")
            || kind == "CONTEXT_DEPENDENT_SHAPE_REPRESENTATION"
        {
            continue;
        }
        let refs = parse_refs(&entity.params);
        let Some((context, items)) = refs.split_last() else {
            continue;
        };
        let Some(unit) = contexts.get(context) else {
            continue;
        };
        let faces = faces_under(entities, items);
        if faces.is_empty() {
            continue;
        }
        let Some(mm) = unit.mm else {
            return Err(ParseError::UnknownLengthUnit {
                line: entity.line,
                name: unit.name.clone(),
            });
        };
        for (face, line) in faces {
            match found.entry(face) {
                Entry::Vacant(slot) => {
                    slot.insert((mm, unit.name.clone()));
                }
                Entry::Occupied(slot) => {
                    let (first_mm, first) = slot.get();
                    if !same_factor(*first_mm, mm) {
                        return Err(ParseError::LengthUnitsDisagree {
                            line,
                            first: first.clone(),
                            second: unit.name.clone(),
                        });
                    }
                }
            }
        }
    }
    Ok(found.into_iter().map(|(face, (mm, _))| (face, mm)).collect())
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
    (a - b).abs() <= 1e-9 * a.abs().max(b.abs())
}

/// The length unit of every context that assigns one, by context id.
fn context_units(entities: &BTreeMap<u32, Entity>) -> HashMap<u32, LengthUnit> {
    let mut out = HashMap::new();
    for (&id, entity) in entities {
        if !entity.kind.is_empty() {
            continue;
        }
        let parts = complex_parts(&entity.params);
        let Some(assigned) = part(&parts, "GLOBAL_UNIT_ASSIGNED_CONTEXT") else {
            continue;
        };
        let length = parse_refs(assigned)
            .into_iter()
            .find(|r| is_length_unit(entities, *r));
        if let Some(length) = length {
            out.insert(id, length_unit(entities, length, 0));
        }
    }
    out
}

fn is_length_unit(entities: &BTreeMap<u32, Entity>, id: u32) -> bool {
    entities
        .get(&id)
        .filter(|e| e.kind.is_empty())
        .is_some_and(|e| part(&complex_parts(&e.params), "LENGTH_UNIT").is_some())
}

/// The unit `id`: an SI metre with a prefix, or a conversion based unit
/// over a length measure in another unit.
fn length_unit(entities: &BTreeMap<u32, Entity>, id: u32, depth: usize) -> LengthUnit {
    let unknown = |name: String| LengthUnit { name, mm: None };
    let Some(entity) = entities.get(&id).filter(|e| e.kind.is_empty()) else {
        return unknown(format!("#{id}"));
    };
    let parts = complex_parts(&entity.params);
    if let Some(si) = part(&parts, "SI_UNIT") {
        return si_length_unit(si);
    }
    let Some(conversion) = part(&parts, "CONVERSION_BASED_UNIT") else {
        return unknown(format!("#{id}"));
    };
    let args = split_args(conversion);
    let name = args
        .first()
        .map(|n| n.trim().trim_matches('\'').to_owned())
        .unwrap_or_else(|| format!("#{id}"));
    if depth >= MAX_UNIT_DEPTH {
        return unknown(name);
    }
    let Some(measure) = args
        .get(1)
        .and_then(|m| parse_refs(m).first().copied())
        .and_then(|m| entities.get(&m))
    else {
        return unknown(name);
    };
    // `LENGTH_MEASURE_WITH_UNIT(v,#u)`, or the complex form
    // `( LENGTH_MEASURE_WITH_UNIT() MEASURE_WITH_UNIT(v,#u) )`.
    let complex = complex_parts(&measure.params);
    let measure_params = match measure.kind.as_str() {
        "LENGTH_MEASURE_WITH_UNIT" => measure.params.as_str(),
        "" if part(&complex, "LENGTH_MEASURE_WITH_UNIT").is_some() => {
            match part(&complex, "MEASURE_WITH_UNIT") {
                Some(params) => params,
                None => return unknown(name),
            }
        }
        _ => return unknown(name),
    };
    let measure_args = split_args(measure_params);
    let value = measure_args.first().and_then(|v| measure_value(v));
    let base = measure_args
        .get(1)
        .and_then(|u| parse_refs(u).first().copied())
        .and_then(|u| length_unit(entities, u, depth + 1).mm);
    let mm = value.zip(base).map(|(v, b)| v * b).filter(|f| f.is_finite() && *f > 0.0);
    LengthUnit { name, mm }
}

/// `SI_UNIT(prefix, .METRE.)`.
fn si_length_unit(args: &str) -> LengthUnit {
    let args = split_args(args);
    let prefix = args.first().map_or("$", |p| p.trim());
    let unit = args.get(1).map_or("", |u| u.trim());
    if !unit.eq_ignore_ascii_case(".METRE.") {
        return LengthUnit {
            name: format!("SI_UNIT({prefix},{unit})"),
            mm: None,
        };
    }
    let word = prefix.trim_matches('.').to_ascii_lowercase();
    let mm = match prefix.to_ascii_uppercase().as_str() {
        "$" => Some(1000.0),
        ".KILO." => Some(1e6),
        ".DECI." => Some(100.0),
        ".CENTI." => Some(10.0),
        ".MILLI." => Some(1.0),
        ".MICRO." => Some(1e-3),
        ".NANO." => Some(1e-6),
        _ => None,
    };
    let name = if prefix == "$" {
        "metre".to_owned()
    } else {
        format!("{word}metre")
    };
    LengthUnit { name, mm }
}

/// The number of `LENGTH_MEASURE(v)` or `POSITIVE_LENGTH_MEASURE(v)`.
fn measure_value(typed: &str) -> Option<f64> {
    let parts = complex_parts(typed);
    let value = part(&parts, "LENGTH_MEASURE").or_else(|| part(&parts, "POSITIVE_LENGTH_MEASURE"))?;
    value
        .trim()
        .replace(['D', 'd'], "E")
        .parse::<f64>()
        .ok()
        .filter(|v| v.is_finite() && *v > 0.0)
}

/// Every ADVANCED_FACE under `items`, through solids and shells, with its
/// line.
fn faces_under(entities: &BTreeMap<u32, Entity>, items: &[u32]) -> Vec<(u32, usize)> {
    let mut visited = HashSet::new();
    let mut stack = items.to_vec();
    let mut faces = Vec::new();
    while let Some(id) = stack.pop() {
        if !visited.insert(id) {
            continue;
        }
        let Some(entity) = entities.get(&id) else {
            continue;
        };
        match entity.kind.as_str() {
            "ADVANCED_FACE" => faces.push((id, entity.line)),
            "MANIFOLD_SOLID_BREP"
            | "BREP_WITH_VOIDS"
            | "FACETED_BREP"
            | "CLOSED_SHELL"
            | "OPEN_SHELL"
            | "ORIENTED_CLOSED_SHELL"
            | "ORIENTED_OPEN_SHELL"
            | "SHELL_BASED_SURFACE_MODEL" => stack.extend(parse_refs(&entity.params)),
            _ => {}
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
