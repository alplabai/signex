//! Reading one length unit: an SI metre with a prefix, or a conversion
//! based unit over a length measure, and which units of a context or of
//! the file are length units at all.

use std::collections::{BTreeMap, HashSet};

use super::{complex_parts, part, records, split_args};
use crate::step::p21::{Entity, parse_refs};

/// How deep a conversion based unit may refer to further units.
const MAX_UNIT_DEPTH: usize = 4;

/// Two factors closer than this, relative to the larger, are one unit.
const SAME_FACTOR: f64 = 1e-5;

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

/// A length unit: its name and mm per unit, `None` when it cannot be read.
#[derive(Clone, Debug)]
pub(super) struct LengthUnit {
    pub(super) name: String,
    pub(super) mm: Option<f64>,
}

pub(super) fn same_factor(a: f64, b: f64) -> bool {
    (a - b).abs() <= SAME_FACTOR * a.abs().max(b.abs())
}

/// The length unit among a context's `units`. Every length unit listed
/// counts ([`as_length_unit`]): one that cannot be read, or two whose
/// factors differ, make the context's unit unreadable. With none listed, a
/// ref to nothing is unreadable (it may be the length unit).
pub(super) fn context_length_unit(
    entities: &BTreeMap<u32, Entity>,
    units: &[u32],
) -> Option<LengthUnit> {
    let mut first: Option<(LengthUnit, f64)> = None;
    for unit in units.iter().filter_map(|&id| as_length_unit(entities, id)) {
        let Some(mm) = unit.mm else {
            return Some(unit);
        };
        if let Some((f, f_mm)) = &first {
            if !same_factor(*f_mm, mm) {
                return Some(LengthUnit {
                    name: format!("{} and {} in one context", f.name, unit.name),
                    mm: None,
                });
            }
        } else {
            first = Some((unit, mm));
        }
    }
    if let Some((unit, _)) = first {
        return Some(unit);
    }
    let missing = units.iter().find(|&&r| !entities.contains_key(&r))?;
    Some(LengthUnit {
        name: format!("#{missing} (not in the file)"),
        mm: None,
    })
}

/// The unit `id` when it is a length unit, read or not: one with a
/// `LENGTH_UNIT` record, one that resolves to a metre, an SI unit naming
/// `.METRE.`, or a conversion its dimensions or measure call a length.
fn as_length_unit(entities: &BTreeMap<u32, Entity>, id: u32) -> Option<LengthUnit> {
    let records = records(entities.get(&id)?);
    let unit = length_unit(entities, id, 0);
    let is_length = part(&records, "LENGTH_UNIT").is_some()
        || unit.mm.is_some()
        || names_metre(&records)
        || part(&records, "CONVERSION_BASED_UNIT")
            .is_some_and(|c| is_length_conversion(entities, &records, c));
    is_length.then_some(unit)
}

/// Whether `records` hold an `SI_UNIT` whose unit is `.METRE.`.
fn names_metre(records: &[(&str, &str)]) -> bool {
    part(records, "SI_UNIT")
        .and_then(|args| split_args(args).last().copied())
        .is_some_and(|unit| unit.trim().eq_ignore_ascii_case(".METRE."))
}

/// Whether a conversion based unit, read or not, is a length by its
/// dimensions, its measure's type or its measure's unit. An angle (a
/// degree) is none of these.
fn is_length_conversion(
    entities: &BTreeMap<u32, Entity>,
    records: &[(&str, &str)],
    conversion: &str,
) -> bool {
    // Complex `NAMED_UNIT(#dims)`, or simple `(#dims,'NAME',#m)`.
    let args = split_args(conversion);
    let dims = part(records, "NAMED_UNIT").or((args.len() == 3).then_some(args[0]));
    let entity = |written: Option<&str>| {
        let id = parse_refs(written?).first().copied()?;
        entities.get(&id)
    };
    if entity(dims).is_some_and(is_length_dimensions) {
        return true;
    }
    let [_, measure] = last_two(conversion);
    entity(measure).is_some_and(|m| is_length_measure(entities, m))
}

/// Whether `entity` is `DIMENSIONAL_EXPONENTS(1,0,0,0,0,0,0)`.
fn is_length_dimensions(entity: &Entity) -> bool {
    let Some(args) = part(&records(entity), "DIMENSIONAL_EXPONENTS") else {
        return false;
    };
    let exponents: Vec<Option<f64>> = split_args(args)
        .iter()
        .map(|a| a.trim().parse::<f64>().ok())
        .collect();
    let length = [1.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0].map(Some);
    exponents == length
}

/// Whether a measure with unit is a length: a `LENGTH_MEASURE_WITH_UNIT`
/// record, a typed length value, or a unit that is a length.
fn is_length_measure(entities: &BTreeMap<u32, Entity>, measure: &Entity) -> bool {
    let measure_records = records(measure);
    if part(&measure_records, "LENGTH_MEASURE_WITH_UNIT").is_some() {
        return true;
    }
    let Some(args) = part(&measure_records, "MEASURE_WITH_UNIT") else {
        return false;
    };
    let args = split_args(args);
    let typed = complex_parts(args[0]);
    if part(&typed, "LENGTH_MEASURE").is_some() || part(&typed, "POSITIVE_LENGTH_MEASURE").is_some()
    {
        return true;
    }
    let base = args.get(1).and_then(|a| parse_refs(a).first().copied());
    base.and_then(|b| entities.get(&b)).is_some_and(|b| {
        let records = records(b);
        part(&records, "LENGTH_UNIT").is_some() || names_metre(&records)
    })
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

/// Every length unit written in the file ([`as_length_unit`]), by id in id
/// order. A unit only used as the base of a conversion is left out, unless
/// a context lists it: an inch brings its mm or metre base along.
pub(super) fn written_length_units(entities: &BTreeMap<u32, Entity>) -> Vec<(u32, LengthUnit)> {
    let mut listed: HashSet<u32> = HashSet::new();
    let mut bases: HashSet<u32> = HashSet::new();
    let mut units = Vec::new();
    for (&id, entity) in entities {
        let records = records(entity);
        if let Some(assigned) = part(&records, "GLOBAL_UNIT_ASSIGNED_CONTEXT") {
            listed.extend(parse_refs(assigned));
        }
        let conversion = part(&records, "CONVERSION_BASED_UNIT");
        let may_be_unit = part(&records, "LENGTH_UNIT").is_some()
            || conversion.is_some()
            || part(&records, "SI_UNIT").is_some();
        if !may_be_unit {
            continue;
        }
        if let Some((_, base)) = conversion.and_then(|c| conversion_measure(entities, c)) {
            bases.insert(base);
        }
        if let Some(unit) = as_length_unit(entities, id) {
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

/// `SI_UNIT(prefix, .METRE.)`, simple or complex. Without its prefix
/// argument it cannot be read.
fn si_length_unit(args: &str) -> LengthUnit {
    let [Some(prefix), Some(unit)] = last_two(args) else {
        return LengthUnit {
            name: format!("SI_UNIT({})", args.trim()),
            mm: None,
        };
    };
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
