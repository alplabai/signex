//! The board body: the outline extruded to the board thickness, less its
//! holes and cut-outs.
//!
//! Round holes clear of everything else are drilled in the extruded
//! profile (`drilled`, #2498); the rest are cut one by one with a
//! boolean. If the kernel cannot build the drilled profile, every hole is
//! cut one by one instead.

mod drilled;
mod profile;

use solidcore::boolean::api_brep::boolean_difference;
use solidcore::curve::curve::Curve;
use solidcore::primitive::api_curves::create_line_segment;
use solidcore::primitive::api_primitives::create_cylinder;
use solidcore::sweep::api_brep::create_linear_sweep;
use solidcore::topology::Brep;
use solidcore::{Kernel, Point3, Vec3};

use crate::error::{McadError, contained, kernel_call};
use crate::naming::{FaceName, NameTable};
use crate::solid::Solid;
use crate::topology::{complete_trim_curves, face_vertex_points};
use crate::watch::{BuildStage, BuildWatch, Unwatched, checkpoint};
use drilled::{Round, RoundIndex};
use profile::{SAME_POINT_MM, profile_ring, same_xy};

/// A hole in the board, in the outline's frame (mm).
#[derive(Debug, Clone, PartialEq)]
pub enum Hole {
    /// A round drilled hole.
    Round { center: [f64; 2], diameter: f64 },
    /// A cut-out bounded by a closed polygon.
    Polygon(Vec<[f64; 2]>),
    /// A pocket (#2595): a polygon cut `depth` mm into the board from its
    /// top face, or from its bottom face when `from_bottom`. The depth is
    /// finite and strictly between zero and the board's thickness, so the
    /// cut leaves a floor and the board stays one solid.
    Pocket {
        outline: Vec<[f64; 2]>,
        depth: f64,
        from_bottom: bool,
    },
}

/// The kernel every operation of this crate starts from: default tolerances
/// with the opt-in fix for overlapping cylindrical cuts, so a hole that
/// overlaps another hole cuts instead of failing.
pub(crate) fn new_kernel() -> Kernel {
    let mut kernel = Kernel::default();
    kernel.fixes.cone_parallel_line_midpoint = true;
    kernel.fixes.cone_parallel_line_domains = true;
    kernel
}

/// Builds the board body: `outline` (a closed polygon, mm, the closing point
/// may be repeated or left out) extruded from z = 0 to `thickness_mm`, with
/// every hole cut through and every pocket cut to its depth.
///
/// Faces are named [`FaceName::Top`], [`FaceName::Bottom`],
/// [`FaceName::OutlineSide`] per outline segment, and
/// [`FaceName::HoleWall`] / [`FaceName::CutoutWall`] per hole; a pocket's
/// walls are [`FaceName::CutoutWall`] and its floor
/// [`FaceName::PocketFloor`].
///
/// # Errors
///
/// [`McadError::InvalidInput`] for a thickness that is not finite and
/// positive, an outline, cut-out or pocket with fewer than three distinct
/// points, no area or a non-finite coordinate, a hole diameter that is not
/// finite and positive, or a pocket depth that is not finite and strictly
/// between zero and the thickness; [`McadError::Kernel`] /
/// [`McadError::KernelPanicked`] when the kernel fails.
pub fn board_body(
    outline: &[[f64; 2]],
    holes: &[Hole],
    thickness_mm: f64,
) -> Result<Solid, McadError> {
    board_body_watched(outline, holes, thickness_mm, &mut Unwatched)
}

/// [`board_body`], telling `watch` how many of the holes are done
/// ([`BuildStage::Body`]) and stopping when it asks to.
///
/// # Errors
///
/// Those of [`board_body`]; [`McadError::Cancelled`] when `watch` asks to
/// stop.
pub fn board_body_watched(
    outline: &[[f64; 2]],
    holes: &[Hole],
    thickness_mm: f64,
    watch: &mut dyn BuildWatch,
) -> Result<Solid, McadError> {
    contained(OP, || build(outline, holes, thickness_mm, watch))
}

const OP: &str = "board body";

fn build(
    outline: &[[f64; 2]],
    holes: &[Hole],
    thickness: f64,
    watch: &mut dyn BuildWatch,
) -> Result<Solid, McadError> {
    if !thickness.is_finite() || thickness <= 0.0 {
        return Err(McadError::invalid(
            OP,
            "thickness must be finite and positive",
        ));
    }
    let ring = profile_ring(OP, outline)?;
    let round_holes = round_hole_list(holes)?;
    let rounds: Vec<Round> = round_holes
        .iter()
        .enumerate()
        .filter_map(|(index, round)| {
            round.map(|(center, radius)| Round {
                index,
                center,
                radius,
            })
        })
        .collect();
    let drilled = drilled::profile_holes(&ring, holes, &rounds);
    let shape = Shape {
        ring: &ring,
        holes,
        thickness,
        round_holes: &round_holes,
    };
    if !drilled.is_empty() {
        match shape.cut(&drilled, watch) {
            // The drilled profile failed in the kernel: cut every hole.
            Err(error) if error.is_kernel_failure() => {}
            done => return done,
        }
    }
    shape.cut(&[], watch)
}

/// The checked input of one body.
struct Shape<'a> {
    ring: &'a [[f64; 2]],
    holes: &'a [Hole],
    thickness: f64,
    /// Per hole, the centre and radius of a round one.
    round_holes: &'a [Option<([f64; 2], f64)>],
}

impl Shape<'_> {
    /// The body with `drilled` drilled in the profile and every other hole
    /// cut one by one, on a kernel of its own.
    fn cut(&self, drilled: &[Round], watch: &mut dyn BuildWatch) -> Result<Solid, McadError> {
        let (ring, thickness) = (self.ring, self.thickness);
        let total = self.holes.len() + 1;
        checkpoint(watch, OP, BuildStage::Body, 0, total)?;
        let mut kernel = new_kernel();
        let mut names = NameTable::default();
        let mut curves = profile_lines(ring, 0.0)?;
        curves.extend(drilled::hole_profiles(&kernel, drilled)?);
        let mut body = extrude(&mut kernel, &curves, thickness)?;
        let walls = RoundIndex::walls(drilled);
        let walled = name_board_faces(&mut body, &mut names, ring, thickness, &walls)?;
        drilled::check_walls(drilled, &walled)?;
        let mut done = drilled.len();
        checkpoint(watch, OP, BuildStage::Body, done, total)?;

        // Tools reach past both faces so no sliver of a face survives the cut.
        let margin = thickness.max(1.0);
        let mut drilled_at = drilled.iter().map(|round| round.index).peekable();
        for (index, hole) in self.holes.iter().enumerate() {
            if drilled_at.next_if_eq(&index).is_some() {
                continue;
            }
            let tool = self.tool(&mut kernel, &mut names, index, hole, margin)?;
            let blank = body;
            body = kernel_call("cut hole", || boolean_difference(&mut kernel, blank, tool))?;
            done += 1;
            checkpoint(watch, OP, BuildStage::Body, done, total)?;
        }
        complete_trim_curves(&kernel, &mut body)?;
        checkpoint(watch, OP, BuildStage::Body, total, total)?;
        Ok(Solid {
            brep: body,
            names,
            round_holes: self.round_holes.to_vec(),
        })
    }

    /// The tool that cuts hole `index`, its faces named.
    fn tool(
        &self,
        kernel: &mut Kernel,
        names: &mut NameTable,
        index: usize,
        hole: &Hole,
        margin: f64,
    ) -> Result<Brep, McadError> {
        let thickness = self.thickness;
        let index = u32::try_from(index).map_err(|_| McadError::invalid(OP, "too many holes"))?;
        // The pocket's floor height, whose face is named apart.
        let mut floor = None;
        let (mut tool, name) = match hole {
            Hole::Round { center, diameter } => {
                let radius = round_hole_radius(*center, *diameter)?;
                let origin = Point3::new(center[0], center[1], -margin);
                let tool = kernel_call("hole tool", || {
                    create_cylinder(kernel, origin, radius, thickness + 2.0 * margin)
                })?;
                (tool, FaceName::HoleWall(index))
            }
            Hole::Polygon(points) => {
                let ring = profile_ring("cut-out", points)?;
                let tool = prism(kernel, &ring, -margin, thickness + 2.0 * margin)?;
                (tool, FaceName::CutoutWall(index))
            }
            Hole::Pocket {
                outline,
                depth,
                from_bottom,
            } => {
                let ring = profile_ring("pocket", outline)?;
                let z = pocket_floor(*depth, *from_bottom, thickness)?;
                // From the floor out past the face it is cut from.
                let z0 = if *from_bottom { -margin } else { z };
                let tool = prism(kernel, &ring, z0, depth + margin)?;
                floor = Some(z);
                (tool, FaceName::CutoutWall(index))
            }
        };
        for f in tool.face_list().to_vec() {
            let at_floor = match floor {
                Some(z) => face_vertex_points(&tool, f)?
                    .iter()
                    .all(|p| (p[2] - z).abs() <= SAME_POINT_MM),
                None => false,
            };
            let face = if at_floor {
                FaceName::PocketFloor(index)
            } else {
                name
            };
            names.tag(&mut tool, f, face)?;
        }
        Ok(tool)
    }
}

/// A round hole's centre and radius, in mm.
type RoundHole = ([f64; 2], f64);

/// Per entry of `holes`, the centre and radius of a round hole (`None`
/// for a cut-out or pocket), each round hole checked.
fn round_hole_list(holes: &[Hole]) -> Result<Vec<Option<RoundHole>>, McadError> {
    holes
        .iter()
        .map(|hole| match hole {
            Hole::Round { center, diameter } => {
                Ok(Some((*center, round_hole_radius(*center, *diameter)?)))
            }
            Hole::Polygon(_) | Hole::Pocket { .. } => Ok(None),
        })
        .collect()
}

/// The height of a pocket's floor: `depth` in from the bottom face
/// (`from_bottom`) or from the top face of a board `thickness` thick.
fn pocket_floor(depth: f64, from_bottom: bool, thickness: f64) -> Result<f64, McadError> {
    if !depth.is_finite() || depth <= 0.0 || depth >= thickness {
        return Err(McadError::invalid(
            "pocket",
            "depth must be finite, above zero and less than the board thickness",
        ));
    }
    Ok(if from_bottom {
        depth
    } else {
        thickness - depth
    })
}

fn round_hole_radius(center: [f64; 2], diameter: f64) -> Result<f64, McadError> {
    if !center.iter().all(|c| c.is_finite()) {
        return Err(McadError::invalid("hole", "centre must be finite"));
    }
    if !diameter.is_finite() || diameter <= 0.0 {
        return Err(McadError::invalid(
            "hole",
            "diameter must be finite and positive",
        ));
    }
    Ok(diameter / 2.0)
}

/// The ring's sides as line segments at height `z0`.
fn profile_lines(ring: &[[f64; 2]], z0: f64) -> Result<Vec<Curve>, McadError> {
    ring.iter()
        .zip(ring.iter().cycle().skip(1))
        .map(|(a, b)| {
            let start = Point3::new(a[0], a[1], z0);
            let end = Point3::new(b[0], b[1], z0);
            kernel_call("profile segment", || {
                create_line_segment(start, end).map(Curve::from)
            })
        })
        .collect()
}

/// The planar profile `curves` extruded by `height` along +z, capped.
fn extrude(kernel: &mut Kernel, curves: &[Curve], height: f64) -> Result<Brep, McadError> {
    let profile: Vec<Option<&Curve>> = curves.iter().map(Some).collect();
    kernel_call("extrude profile", || {
        create_linear_sweep(kernel, &profile, Vec3::new(0.0, 0.0, 1.0), height, true)
    })
}

/// The ring at height `z0` extruded by `height` along +z, capped.
fn prism(kernel: &mut Kernel, ring: &[[f64; 2]], z0: f64, height: f64) -> Result<Brep, McadError> {
    let curves = profile_lines(ring, z0)?;
    extrude(kernel, &curves, height)
}

/// Names the faces of the freshly extruded board from where they lie: the
/// cap at z = 0, the cap at the thickness, per side the outline segment
/// whose two end points it holds, and the wall of a drilled hole by the
/// circle its corners lie on. Returns the holes whose walls were named.
fn name_board_faces(
    body: &mut Brep,
    names: &mut NameTable,
    ring: &[[f64; 2]],
    thickness: f64,
    walls: &RoundIndex,
) -> Result<Vec<usize>, McadError> {
    let mut walled = Vec::new();
    for f in body.face_list().to_vec() {
        let corners = face_vertex_points(body, f)?;
        let at = |z: f64| corners.iter().all(|p| (p[2] - z).abs() <= SAME_POINT_MM);
        let name = if at(0.0) {
            Some(FaceName::Bottom)
        } else if at(thickness) {
            Some(FaceName::Top)
        } else if let Some(side) = side_segment(ring, &corners) {
            Some(FaceName::OutlineSide(side))
        } else if let Some(hole) = walls.wall_of(&corners) {
            walled.push(hole);
            let hole = u32::try_from(hole).map_err(|_| McadError::invalid(OP, "too many holes"))?;
            Some(FaceName::HoleWall(hole))
        } else {
            None
        };
        if let Some(name) = name {
            names.tag(body, f, name)?;
        }
    }
    Ok(walled)
}

fn side_segment(ring: &[[f64; 2]], corners: &[[f64; 3]]) -> Option<u32> {
    let holds = |p: [f64; 2]| corners.iter().any(|c| same_xy([c[0], c[1]], p));
    ring.iter()
        .zip(ring.iter().cycle().skip(1))
        .position(|(&a, &b)| holds(a) && holds(b))
        .and_then(|index| u32::try_from(index).ok())
}
