//! The next placed pad's defaults, the Align operations and the pad-to-sketch
//! relink. The pad data types live in the UI-free `crate::app::footprint_pad`
//! (#3314) and are re-exported here at their old paths.

use signex_sketch::attr::{ElectricalType, PadFeature, TestpointFlags};

pub(super) use crate::app::footprint_pad::NEW_PAD_SIZE_MM;
pub use crate::app::footprint_pad::{
    CourtyardRect, DEFAULT_THROUGH_HOLE_DRILL_MM, EditorPad, PadPassthrough, PadSide, PadStackUi,
    ShapeParamMap,
};

/// v0.16.3 — author-controlled defaults for the next placed pad.
#[derive(Debug, Clone, PartialEq)]
pub struct NextPadDefaults {
    pub designator_override: Option<String>,
    pub size_x_mm: f64,
    pub size_y_mm: f64,
    pub side: PadSide,
    pub rotation_deg: f64,
    pub stack: PadStackUi,
    pub feature_top: PadFeature,
    pub feature_bottom: PadFeature,
    pub testpoint: TestpointFlags,
    pub template: String,
    pub template_library: String,
    pub drill_diameter_mm: Option<f64>,
    pub drill_slot_length_mm: Option<f64>,
    pub shape: signex_library::PadShape,
    pub kind: signex_library::PadKind,
    pub electrical_type: ElectricalType,
    pub net: String,
    pub locked: bool,
    pub hole_tolerance_plus_mm: Option<f64>,
    pub hole_tolerance_minus_mm: Option<f64>,
    pub hole_rotation_deg: Option<f64>,
    pub copper_offset_x_mm: Option<f64>,
    pub copper_offset_y_mm: Option<f64>,
}

impl Default for NextPadDefaults {
    fn default() -> Self {
        Self {
            designator_override: None,
            size_x_mm: NEW_PAD_SIZE_MM,
            size_y_mm: NEW_PAD_SIZE_MM,
            side: PadSide::Top,
            rotation_deg: 0.0,
            stack: PadStackUi::default(),
            feature_top: PadFeature::None,
            feature_bottom: PadFeature::None,
            testpoint: TestpointFlags::default(),
            template: String::new(),
            template_library: String::new(),
            drill_diameter_mm: None,
            drill_slot_length_mm: None,
            shape: signex_library::PadShape::Rect,
            kind: signex_library::PadKind::Smd,
            electrical_type: ElectricalType::Load,
            net: String::new(),
            locked: false,
            hole_tolerance_plus_mm: None,
            hole_tolerance_minus_mm: None,
            hole_rotation_deg: None,
            copper_offset_x_mm: None,
            copper_offset_y_mm: None,
        }
    }
}

/// v0.14 — active-bar Align / Distribute / Spacing operations. Carried
/// by [`crate::library::messages::FootprintEditorMsg::AlignPads`].
/// Pure data — the geometry lives in the dispatcher's `align_pads`
/// helper. Align variants act on ≥2 selected pads; the two Distribute
/// variants need ≥3.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AlignOp {
    /// Move every selected pad so its centre sits at the minimum X
    /// (leftmost centre) among the selection.
    Left,
    /// Centres → maximum X (rightmost centre).
    Right,
    /// Centres → minimum Y (topmost centre, screen-down +Y).
    Top,
    /// Centres → maximum Y (bottommost centre).
    Bottom,
    /// Centres → mean X of the selection (horizontal centring).
    CenterH,
    /// Centres → mean Y of the selection (vertical centring).
    CenterV,
    /// Keep the extreme-X pads fixed; space the in-between pads at
    /// equal centre-to-centre gaps (Altium "Distribute Horizontally").
    DistributeH,
    /// Keep the extreme-Y pads fixed; equalise vertical gaps.
    DistributeV,
    /// Expand horizontal centre-to-centre gaps by one grid step,
    /// pivoting about the selection's mean X.
    IncreaseHSpacing,
    /// Contract horizontal gaps by one grid step (never past overlap).
    DecreaseHSpacing,
    /// Expand vertical gaps by one grid step about the mean Y.
    IncreaseVSpacing,
    /// Contract vertical gaps by one grid step.
    DecreaseVSpacing,
}

/// Carry the three session-volatile link fields from the pre-refresh
/// pad list onto the freshly-rebuilt one, matching by pad number.
///
/// Only where the number identifies exactly ONE pad on each side.
/// Numbers are not unique in signex, and a last-wins number map hands
/// several pads the same `sketch_entity_id` — after which a Pads-mode
/// delete of one pad runs the delete mirror over another's geometry
/// and that pad's copper silently disappears from the bake. An
/// ambiguous number is left unlinked here and picked up by
/// [`relink_pads_to_sketch`], which disambiguates by exact position
/// and refuses if even that ties.
pub(super) fn carry_links_by_unique_number(old: &[EditorPad], new_pads: &mut [EditorPad]) {
    use std::collections::HashMap;
    type Link<'a> = (
        Option<signex_sketch::id::SketchEntityId>,
        Option<[signex_sketch::id::SketchEntityId; 4]>,
        &'a ShapeParamMap,
    );

    // `None` = the number is claimed by more than one old pad.
    let mut old_links: HashMap<&str, Option<Link<'_>>> = HashMap::new();
    for p in old {
        old_links
            .entry(p.number.as_str())
            .and_modify(|slot| *slot = None)
            .or_insert(Some((
                p.sketch_entity_id,
                p.corner_entity_ids,
                &p.shape_params,
            )));
    }
    let mut new_counts: HashMap<&str, usize> = HashMap::new();
    for p in new_pads.iter() {
        *new_counts.entry(p.number.as_str()).or_default() += 1;
    }
    // Resolved up front: `new_counts` borrows `new_pads` immutably.
    let resolved: Vec<Option<Link<'_>>> = new_pads
        .iter()
        .map(|p| match new_counts.get(p.number.as_str()) {
            Some(1) => old_links.get(p.number.as_str()).copied().flatten(),
            _ => None,
        })
        .collect();
    for (p, link) in new_pads.iter_mut().zip(resolved) {
        if let Some((sid, cids, params)) = link {
            p.sketch_entity_id = sid;
            p.corner_entity_ids = cids;
            p.shape_params = params.clone();
        }
    }
}

pub(super) use crate::app::footprint_pad::relink_pads_to_sketch;
