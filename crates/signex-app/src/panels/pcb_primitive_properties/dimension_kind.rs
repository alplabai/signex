//! The kind rows of the Dimension panel (#2906): the read-only Type, a
//! leader's Note and a datum's Axis. The Note commits on Enter as a
//! string's Text does; an Axis pick is one undo step.

use signex_i18n::{MessageId, ids};
use signex_types::pcb_dimension_kind::DimensionKind;
use signex_types::pcb_dimension_value::DatumAxis;

use super::drawing::dimension as dd;
use super::linked::{Segment, linked_row, read_only, segments};
use super::rows::{Look, Section, field};
use super::{DimensionFacts, PcbPrimitiveMsg, PrimitiveField as F};

/// The catalog name of `kind`.
pub(super) fn kind_name(kind: DimensionKind) -> MessageId {
    match kind {
        DimensionKind::Aligned => ids::PCB_PRIM_DIM_TYPE_ALIGNED,
        DimensionKind::Horizontal => ids::PCB_PRIM_DIM_TYPE_HORIZONTAL,
        DimensionKind::Vertical => ids::PCB_PRIM_DIM_TYPE_VERTICAL,
        DimensionKind::Radial => ids::PCB_PRIM_DIM_TYPE_RADIAL,
        DimensionKind::Diameter => ids::PCB_PRIM_DIM_TYPE_DIAMETER,
        DimensionKind::Angular => ids::PCB_PRIM_DIM_TYPE_ANGULAR,
        DimensionKind::Baseline => ids::PCB_PRIM_DIM_TYPE_BASELINE,
        DimensionKind::Datum => ids::PCB_PRIM_DIM_TYPE_DATUM,
        DimensionKind::Leader => ids::PCB_PRIM_DIM_TYPE_LEADER,
        DimensionKind::CenterMark => ids::PCB_PRIM_DIM_TYPE_CENTER_MARK,
    }
}

/// The Type row, Mixed for kinds that differ: a dimension keeps the kind
/// it was placed with.
pub(super) fn push_type_row<'a>(s: &mut Section<'a>, look: Look<'a>, f: &'a DimensionFacts) {
    let name = f.kind.map_or(ids::PCB_PRIM_MIXED, kind_name);
    s.push(
        &f.common,
        ids::PCB_PRIM_DIM_TYPE,
        linked_row(
            look,
            &f.common,
            dd::VALUE,
            ids::PCB_PRIM_DIM_TYPE,
            read_only(look, look.t(name)),
        ),
    );
}

/// A placed leader's Note and a placed datum's Axis; nothing for the
/// other kinds or kinds that differ.
pub(super) fn push_kind_rows<'a>(s: &mut Section<'a>, look: Look<'a>, f: &'a DimensionFacts) {
    let common = &f.common;
    match f.kind {
        Some(DimensionKind::Leader) => {
            let note = field(common, F::Text, f.note.clone(), None, look);
            s.push(
                common,
                ids::PCB_PRIM_DIM_NOTE,
                linked_row(look, common, dd::VALUE, ids::PCB_PRIM_DIM_NOTE, note),
            );
        }
        Some(DimensionKind::Datum) => {
            let cells = [
                (DatumAxis::X, ids::PCB_PRIM_X),
                (DatumAxis::Y, ids::PCB_PRIM_Y),
            ]
            .into_iter()
            .map(|(axis, label)| Segment {
                label: look.t(label),
                is_on: f.axis == Some(axis),
                msg: common
                    .is_editable()
                    .then(|| PcbPrimitiveMsg::DatumAxisPicked {
                        target: common.target.clone(),
                        axis,
                    }),
            })
            .collect();
            s.push(
                common,
                ids::PCB_PRIM_DIM_AXIS,
                linked_row(
                    look,
                    common,
                    dd::VALUE,
                    ids::PCB_PRIM_DIM_AXIS,
                    segments(cells),
                ),
            );
        }
        _ => {}
    }
}
