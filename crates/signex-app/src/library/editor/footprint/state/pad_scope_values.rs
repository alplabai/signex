//! The two value columns of the attribute scope table (Caner 2026-11-28,
//! #3244, mockup row 192 item D1): "Pad N", what the baked pad holds, and
//! "Sketch", the pattern source's attribute with this instance's override
//! applied. A footprint bakes on every solve, so the two agree after a bake
//! and differ while one is owed. See docs/FOOTPRINT_SKETCH.md, "Per-pad
//! overrides".

use crate::library::editor::footprint::state::FootprintContent;
use signex_sketch::SketchData;
use signex_sketch::attr::PadAttr;

use super::{EditorPad, FootprintEditorState, PadAttribute};
use crate::library::editor::footprint::pad_to_sketch::literal_mm;

/// A number of a pad attribute.
#[derive(Debug, Clone, PartialEq)]
pub enum ScopeNumber {
    /// Not set.
    Unset,
    /// Millimetres.
    Mm(f64),
    /// An expression that reads a parameter, as typed.
    Expr(String),
}

/// One copper side's paste or solder mask.
#[derive(Debug, Clone, PartialEq)]
pub enum ScopeMargin {
    /// No paste, or the mask tented.
    Off,
    /// The opening follows the rule.
    Rule,
    /// A margin of its own.
    Set(ScopeNumber),
}

/// What one side of the table shows for one attribute.
#[derive(Debug, Clone, PartialEq)]
pub enum ScopeValue {
    Text(String),
    Flag(bool),
    /// Top, then bottom.
    Margins([ScopeMargin; 2]),
    Numbers(Vec<ScopeNumber>),
    /// Geometry the sketch draws (shape, rotation): read-only here.
    FromSketch,
}

/// One row: the attribute, then the pad's and the sketch's value.
#[derive(Debug, Clone, PartialEq)]
pub struct ScopeValues {
    pub attribute: PadAttribute,
    pub pad: ScopeValue,
    pub sketch: ScopeValue,
}

impl ScopeValues {
    /// Whether the baked pad and the sketch disagree: a bake is owed.
    pub fn differs(&self) -> bool {
        self.pad != self.sketch
    }
}

impl FootprintEditorState {
    /// Each attribute of pad `pad_idx` on both sides, in the table's order;
    /// empty unless a pattern places the pad.
    pub fn pad_scope_values(
        &self,
        content: &FootprintContent,
        sketch: Option<&SketchData>,
        pad_idx: usize,
    ) -> Vec<ScopeValues> {
        let Some((pad, attr)) =
            sketch.and_then(|sketch| self.instance_attr(content, sketch, pad_idx))
        else {
            return Vec::new();
        };
        PadAttribute::ALL
            .into_iter()
            .map(|attribute| ScopeValues {
                attribute,
                pad: pad_value(attribute, pad),
                sketch: sketch_value(attribute, &attr),
            })
            .collect()
    }

    /// Pad `pad_idx` and the attribute its pattern gives it: the source's,
    /// with the instance's override applied. The designator is the
    /// pattern's numbering unless the override holds one; the sketch keeps
    /// no number for an instance, so the pad's stands for it.
    fn instance_attr<'a>(
        &self,
        content: &'a FootprintContent,
        sketch: &SketchData,
        pad_idx: usize,
    ) -> Option<(&'a EditorPad, PadAttr)> {
        let pad = content.pads.get(pad_idx)?;
        let (pattern, i, j) = self.pattern_key_at(content, sketch, pad.position_mm)?;
        let source = sketch.innermost_source(pattern)?;
        let mut attr = sketch
            .entities
            .iter()
            .find(|e| e.id == source)?
            .pad
            .clone()?;
        attr.number = pad.number.clone();
        if let Some(held) = sketch.override_for(pattern, i, j) {
            held.apply_to(&mut attr);
        }
        Some((pad, attr))
    }
}

fn mm(value: Option<f64>) -> ScopeNumber {
    value.map_or(ScopeNumber::Unset, ScopeNumber::Mm)
}

fn expr(value: Option<&str>) -> ScopeNumber {
    match value {
        None => ScopeNumber::Unset,
        Some(e) => literal_mm(e).map_or_else(|| ScopeNumber::Expr(e.to_owned()), ScopeNumber::Mm),
    }
}

fn margin(is_open: bool, value: ScopeNumber) -> ScopeMargin {
    match (is_open, value) {
        (false, _) => ScopeMargin::Off,
        (true, ScopeNumber::Unset) => ScopeMargin::Rule,
        (true, value) => ScopeMargin::Set(value),
    }
}

fn features(
    top: signex_sketch::attr::PadFeature,
    bottom: signex_sketch::attr::PadFeature,
) -> String {
    if top == bottom {
        return top.label().to_owned();
    }
    format!("{} / {}", top.label(), bottom.label())
}

fn testpoint(flags: signex_sketch::attr::TestpointFlags) -> bool {
    flags.top_assembly || flags.top_fab || flags.bottom_assembly || flags.bottom_fab
}

/// What the baked pad holds.
fn pad_value(attribute: PadAttribute, pad: &EditorPad) -> ScopeValue {
    let s = &pad.stack;
    match attribute {
        PadAttribute::Designator => ScopeValue::Text(pad.number.clone()),
        PadAttribute::Paste => ScopeValue::Margins([
            margin(s.paste_enabled_top, mm(s.paste_margin_top)),
            margin(s.paste_enabled_bottom, mm(s.paste_margin_bottom)),
        ]),
        PadAttribute::Locked => ScopeValue::Flag(pad.locked),
        PadAttribute::ElectricalType => ScopeValue::Text(pad.electrical_type.label().to_owned()),
        PadAttribute::Template => ScopeValue::Text(pad.template.clone()),
        PadAttribute::Features => ScopeValue::Text(features(pad.feature_top, pad.feature_bottom)),
        PadAttribute::Testpoint => ScopeValue::Flag(testpoint(pad.testpoint)),
        PadAttribute::SolderMask => ScopeValue::Margins([
            margin(!s.mask_tented_top, mm(s.mask_margin_top)),
            margin(!s.mask_tented_bottom, mm(s.mask_margin_bottom)),
        ]),
        PadAttribute::Shape | PadAttribute::Rotation => ScopeValue::FromSketch,
        PadAttribute::Hole => ScopeValue::Numbers(vec![
            mm(pad.drill_diameter_mm),
            mm(pad.hole_tolerance_plus_mm),
            mm(pad.hole_tolerance_minus_mm),
        ]),
        PadAttribute::CopperOffset => {
            ScopeValue::Numbers(vec![mm(pad.copper_offset_x_mm), mm(pad.copper_offset_y_mm)])
        }
        PadAttribute::ThermalRelief => ScopeValue::Flag(s.thermal_relief),
    }
}

/// What the sketch gives the instance.
fn sketch_value(attribute: PadAttribute, attr: &PadAttr) -> ScopeValue {
    let s = &attr.stack;
    match attribute {
        PadAttribute::Designator => ScopeValue::Text(attr.number.clone()),
        PadAttribute::Paste => ScopeValue::Margins([
            margin(s.paste_top_enabled, expr(s.paste_top_expr.as_deref())),
            margin(s.paste_bottom_enabled, expr(s.paste_bottom_expr.as_deref())),
        ]),
        PadAttribute::Locked => ScopeValue::Flag(attr.locked),
        PadAttribute::ElectricalType => ScopeValue::Text(attr.electrical_type.label().to_owned()),
        PadAttribute::Template => ScopeValue::Text(attr.template.clone()),
        PadAttribute::Features => ScopeValue::Text(features(attr.feature_top, attr.feature_bottom)),
        PadAttribute::Testpoint => ScopeValue::Flag(testpoint(attr.testpoint)),
        PadAttribute::SolderMask => ScopeValue::Margins([
            margin(!s.mask_top_tented, expr(s.mask_top_expr.as_deref())),
            margin(!s.mask_bottom_tented, expr(s.mask_bottom_expr.as_deref())),
        ]),
        PadAttribute::Shape | PadAttribute::Rotation => ScopeValue::FromSketch,
        PadAttribute::Hole => ScopeValue::Numbers(vec![
            expr(attr.drill.as_ref().map(|d| d.diameter_expr.as_str())),
            mm(attr.hole_tolerance_plus_mm),
            mm(attr.hole_tolerance_minus_mm),
        ]),
        PadAttribute::CopperOffset => ScopeValue::Numbers(vec![
            mm(attr.copper_offset_x_mm),
            mm(attr.copper_offset_y_mm),
        ]),
        PadAttribute::ThermalRelief => ScopeValue::Flag(s.thermal_relief),
    }
}

#[cfg(test)]
mod tests {
    use signex_library::Footprint;
    use signex_sketch::array::{Array, ArrayId, ArrayKind, NumberingScheme};
    use signex_sketch::attr::{ElectricalType, PadAttr, PadKind, PadShape, PadSide};
    use signex_sketch::entity::{Entity, EntityKind};
    use signex_sketch::id::SketchEntityId;
    use signex_sketch::plane::{Plane, PlaneId, PlaneKind};

    use super::*;
    use crate::library::editor::footprint::sketch_dispatch::solve_and_bake;

    /// A pad point at (1, 0), repeated three times 2 mm apart, solved and
    /// baked; with the index of the third instance's pad, at (5, 0).
    fn baked() -> (
        FootprintEditorState,
        FootprintContent,
        Footprint,
        SketchEntityId,
        usize,
    ) {
        let plane = PlaneId::new();
        let mut sketch = SketchData::default();
        sketch.planes.push(Plane {
            id: plane,
            kind: PlaneKind::BoardTop,
        });
        let source = SketchEntityId::new();
        let mut point = Entity::new(source, plane, EntityKind::Point { x: 1.0, y: 0.0 });
        point.pad = Some(PadAttr {
            number: "1".into(),
            kind: PadKind::Smd,
            side: PadSide::Top,
            shape: PadShape::Rect,
            size_x_expr: "0.5mm".into(),
            size_y_expr: "0.5mm".into(),
            ..PadAttr::default()
        });
        sketch.entities.push(point);
        sketch.arrays.push(Array {
            id: ArrayId::new(),
            kind: ArrayKind::Linear {
                source,
                count_expr: "3".into(),
                dx_expr: "2mm".into(),
                dy_expr: "0mm".into(),
                depopulation: None,
            },
            numbering: NumberingScheme::default(),
            suppressed_pads: Default::default(),
        });
        let mut fp = Footprint::empty("t");
        fp.sketch = Some(sketch);
        let mut state = FootprintEditorState::empty();
        let mut content = FootprintContent::empty();
        solve_and_bake(&mut state, &mut content, &mut fp).expect("the fixture bakes");
        state.refresh_pads_from_primitive(&mut content, &fp);
        let idx = content
            .pads
            .iter()
            .position(|p| (p.position_mm.0 - 5.0).abs() < 1e-6 && p.position_mm.1.abs() < 1e-6)
            .expect("the third instance is baked");
        (state, content, fp, source, idx)
    }

    fn row(values: &[ScopeValues], attribute: PadAttribute) -> &ScopeValues {
        values
            .iter()
            .find(|v| v.attribute == attribute)
            .unwrap_or_else(|| panic!("no {attribute:?} row in {values:?}"))
    }

    /// Caner 2026-11-28, #3244: after a bake the baked pad and the sketch
    /// agree on every attribute.
    #[test]
    fn the_pad_and_the_sketch_agree_after_a_bake() {
        let (state, content, fp, _, idx) = baked();
        let values = state.pad_scope_values(&content, fp.sketch.as_ref(), idx);
        assert_eq!(values.len(), PadAttribute::ALL.len());
        for value in &values {
            assert!(!value.differs(), "{value:?}");
        }
    }

    /// While a bake is owed (the source changed, no solve has landed),
    /// the changed attributes differ and the rest still agree.
    #[test]
    fn the_pad_and_the_sketch_differ_while_a_bake_is_owed() {
        let (state, content, mut fp, source, idx) = baked();
        let sketch = fp.sketch.as_mut().expect("a sketch");
        let attr = sketch
            .entities
            .iter_mut()
            .find(|e| e.id == source)
            .and_then(|e| e.pad.as_mut())
            .expect("the source pad");
        attr.locked = true;
        attr.electrical_type = ElectricalType::Source;

        let values = state.pad_scope_values(&content, fp.sketch.as_ref(), idx);
        let locked = row(&values, PadAttribute::Locked);
        assert_eq!(
            (&locked.pad, &locked.sketch),
            (&ScopeValue::Flag(false), &ScopeValue::Flag(true))
        );
        assert!(row(&values, PadAttribute::ElectricalType).differs());
        let differing: Vec<PadAttribute> = values
            .iter()
            .filter(|v| v.differs())
            .map(|v| v.attribute)
            .collect();
        assert_eq!(
            differing,
            [PadAttribute::Locked, PadAttribute::ElectricalType]
        );
    }

    /// A pad no pattern places has no rows.
    #[test]
    fn a_pad_no_pattern_places_has_no_rows() {
        let (state, mut content, fp, _, idx) = baked();
        content.pads[idx].position_mm = (40.0, 40.0);
        assert!(
            state
                .pad_scope_values(&content, fp.sketch.as_ref(), idx)
                .is_empty()
        );
    }
}
