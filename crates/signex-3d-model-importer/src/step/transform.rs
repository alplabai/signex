//! Rigid placements of STEP assemblies: an `AXIS2_PLACEMENT_3D` read as a
//! frame in mm, and the transform that maps one frame onto another.

use std::collections::BTreeMap;

use super::p21::{Entity, parse_refs};
use super::units::split_args;

/// A rotation `r` (rows) and a translation `t` in mm: `p -> r p + t`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Transform {
    r: [[f64; 3]; 3],
    t: [f64; 3],
}

impl Transform {
    pub(super) const IDENTITY: Transform = Transform {
        r: [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]],
        t: [0.0; 3],
    };

    /// The exact bits of every number, to tell equal transforms apart
    /// from near ones.
    pub(super) fn bits(&self) -> [u64; 12] {
        let mut out = [0; 12];
        let numbers = self.r.iter().flatten().chain(&self.t);
        for (slot, v) in out.iter_mut().zip(numbers) {
            *slot = v.to_bits();
        }
        out
    }

    /// `self` after `inner`: `p -> self(inner(p))`.
    pub(super) fn then_inner(&self, inner: &Transform) -> Transform {
        let mut r = [[0.0; 3]; 3];
        let mut t = self.t;
        for (i, row) in r.iter_mut().enumerate() {
            for (j, cell) in row.iter_mut().enumerate() {
                *cell = (0..3).map(|k| self.r[i][k] * inner.r[k][j]).sum();
            }
            t[i] += (0..3).map(|k| self.r[i][k] * inner.t[k]).sum::<f64>();
        }
        Transform { r, t }
    }

    /// The inverse of a rigid transform.
    pub(super) fn inverse(&self) -> Transform {
        let mut r = [[0.0; 3]; 3];
        let mut t = [0.0; 3];
        for (i, row) in r.iter_mut().enumerate() {
            for (j, cell) in row.iter_mut().enumerate() {
                *cell = self.r[j][i];
            }
            t[i] = -(0..3).map(|k| self.r[k][i] * self.t[k]).sum::<f64>();
        }
        Transform { r, t }
    }

    /// `p` moved; `None` when it leaves the f32 range.
    pub(super) fn apply(&self, p: [f32; 3]) -> Option<[f32; 3]> {
        let p = p.map(f64::from);
        let out: [f32; 3] = std::array::from_fn(|i| {
            ((0..3).map(|k| self.r[i][k] * p[k]).sum::<f64>() + self.t[i]) as f32
        });
        out.iter().all(|v| v.is_finite()).then_some(out)
    }
}

/// Why a placement could not be read.
pub(super) type PlacementError = String;

/// The frame of the `AXIS2_PLACEMENT_3D` `id` as the transform from its
/// local axes to its representation's, its location scaled by `mm`.
pub(super) fn placement(
    entities: &BTreeMap<u32, Entity>,
    id: u32,
    mm: f64,
) -> Result<Transform, PlacementError> {
    let entity = entities
        .get(&id)
        .ok_or_else(|| format!("placement #{id} is not in the file"))?;
    if entity.kind != "AXIS2_PLACEMENT_3D" {
        return Err(format!(
            "#{id} at line {} is {}, not an AXIS2_PLACEMENT_3D",
            entity.line,
            kind_name(entity)
        ));
    }
    let args = split_args(&entity.params);
    let arg_ref = |i: usize| args.get(i).and_then(|a| parse_refs(a).first().copied());
    let location = arg_ref(1).ok_or_else(|| format!("placement #{id} has no location"))?;
    let origin = triple(entities, location, "CARTESIAN_POINT")
        .ok_or_else(|| format!("location #{location} of placement #{id} cannot be read"))?;
    let axis = match arg_ref(2) {
        None => [0.0, 0.0, 1.0],
        Some(d) => triple(entities, d, "DIRECTION")
            .ok_or_else(|| format!("axis #{d} of placement #{id} cannot be read"))?,
    };
    let reference = match arg_ref(3) {
        None => None,
        Some(d) => Some(
            triple(entities, d, "DIRECTION")
                .ok_or_else(|| format!("direction #{d} of placement #{id} cannot be read"))?,
        ),
    };
    let z = unit(axis).ok_or_else(|| format!("placement #{id} has a zero axis"))?;
    // ISO 10303-42 `first_proj_axis`: x defaults to (1,0,0), or (0,1,0)
    // when the axis lies along x (either way).
    let reference = reference.unwrap_or(if z[0].abs() > 1.0 - 1e-9 {
        [0.0, 1.0, 0.0]
    } else {
        [1.0, 0.0, 0.0]
    });
    let along = dot(reference, z);
    let x = unit([0, 1, 2].map(|i| reference[i] - along * z[i]))
        .ok_or_else(|| format!("placement #{id} has its direction along its axis"))?;
    let y = cross(z, x);
    let t = origin.map(|v| v * mm);
    if !t.iter().all(|v| v.is_finite()) {
        return Err(format!("placement #{id} leaves the number range in mm"));
    }
    // Columns are the local axes in the representation's frame.
    let r = [0, 1, 2].map(|i| [x[i], y[i], z[i]]);
    Ok(Transform { r, t })
}

/// The transform that maps the frame `from` onto the frame `onto`: a point
/// given in the representation of `from` lands in that of `onto`.
pub(super) fn from_onto(from: &Transform, onto: &Transform) -> Transform {
    onto.then_inner(&from.inverse())
}

fn kind_name(entity: &Entity) -> &str {
    if entity.kind.is_empty() {
        "a complex entity"
    } else {
        &entity.kind
    }
}

/// The three numbers of the `kind` entity `id` (`CARTESIAN_POINT` or
/// `DIRECTION`), after its name.
fn triple(entities: &BTreeMap<u32, Entity>, id: u32, kind: &str) -> Option<[f64; 3]> {
    let entity = entities.get(&id).filter(|e| e.kind == kind)?;
    let list = split_args(&entity.params).get(1)?.trim();
    let nums: Vec<f64> = list
        .strip_prefix('(')?
        .strip_suffix(')')?
        .split(',')
        .map(|n| n.trim().replace(['D', 'd'], "E").parse::<f64>())
        .collect::<Result<_, _>>()
        .ok()?;
    match nums[..] {
        [a, b, c] if [a, b, c].iter().all(|v| v.is_finite()) => Some([a, b, c]),
        _ => None,
    }
}

fn dot(a: [f64; 3], b: [f64; 3]) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn cross(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

fn unit(v: [f64; 3]) -> Option<[f64; 3]> {
    let len = dot(v, v).sqrt();
    (len.is_finite() && len > 1e-12).then(|| v.map(|c| c / len))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::step::p21::parse_entities;

    /// Where the local point (1, 2, 3) lands in the placement written with
    /// `axis` and `reference` (`$` or a direction).
    fn lands(axis: &str, reference: &str) -> [f32; 3] {
        let data = format!(
            "#1 = AXIS2_PLACEMENT_3D('',#2,{axis},{reference});\n\
             #2 = CARTESIAN_POINT('',(0.,0.,0.));\n\
             #3 = DIRECTION('',(1.,0.,0.));\n#4 = DIRECTION('',(-1.,0.,0.));\n\
             #5 = DIRECTION('',(0.,0.,1.));\n#6 = DIRECTION('',(0.,1.,0.));\n"
        );
        let entities = parse_entities(&data).expect("parse");
        let frame = placement(&entities, 1, 1.0).expect("placement");
        frame.apply([1.0, 2.0, 3.0]).expect("finite")
    }

    #[track_caller]
    fn assert_near(got: [f32; 3], want: [f32; 3]) {
        for (g, w) in got.iter().zip(want) {
            assert!((g - w).abs() < 1e-6, "{got:?}, want {want:?}");
        }
    }

    /// ISO 10303-42 `first_proj_axis`: without a reference direction, x is
    /// (1,0,0), or (0,1,0) when the axis lies along x.
    #[test]
    fn a_missing_reference_direction_follows_first_proj_axis() {
        // Axis +x: x = (0,1,0), y = z cross x = (0,0,1).
        assert_near(lands("#3", "$"), [3.0, 1.0, 2.0]);
        // Axis -x: x = (0,1,0), y = (0,0,-1).
        assert_near(lands("#4", "$"), [-3.0, 1.0, -2.0]);
        // Axis +z: the identity frame.
        assert_near(lands("#5", "$"), [1.0, 2.0, 3.0]);
    }

    /// A missing axis is +z.
    #[test]
    fn a_missing_axis_is_z() {
        assert_near(lands("$", "$"), [1.0, 2.0, 3.0]);
        // x = (0,1,0), y = z cross x = (-1,0,0).
        assert_near(lands("$", "#6"), [-2.0, 1.0, 3.0]);
    }
}
