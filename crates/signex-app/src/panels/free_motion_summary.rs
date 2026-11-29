//! One free motion of a sketch solve, as the Properties DOF card lists it
//! (mockup row 179): what moves, how, and Show's target (#3242).

use signex_sketch::id::SketchEntityId;

/// One free motion of the solve.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FreeMotionSummary {
    /// The entity Show selects: the first the motion moves.
    pub focus_entity_id: SketchEntityId,
    /// What moves.
    pub object: MotionObject,
    pub kind: signex_sketch::solver::free_motion::MotionKind,
    /// The point a turn is about; `None` for any other motion.
    pub pivot: Option<MotionObject>,
}

/// What a free motion line names (Caner 2026-11-28): the closed shape the
/// motion moves, named by its role or as the Roles rows name it, else one
/// sketch entity by its kind and place in creation order.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum MotionObject {
    /// The closed profile whose seed is `seed`; `entity` names it when the
    /// panel lists no such profile.
    Profile {
        seed: SketchEntityId,
        entity: EntityOrdinal,
    },
    Entity(EntityOrdinal),
}

/// A sketch entity as "Line 3": its kind and its place, from one, among the
/// sketch's entities of that kind in creation order.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EntityOrdinal {
    pub kind: EntityNameKind,
    pub ordinal: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EntityNameKind {
    Point,
    Line,
    Arc,
    Circle,
}
