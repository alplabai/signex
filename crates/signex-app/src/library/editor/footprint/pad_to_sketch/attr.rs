//! Pure mappers between the editor's `EditorPad` and sketch attribute
//! types, plus the small string / plane helpers shared by the mint
//! and solve modules.

use signex_library::primitive::footprint::{Footprint, PadKind as LibPadKind};
use signex_sketch::attr::{
    DrillSpec, PadAttr, PadKind as SkPadKind, PadSide, PasteAperturePattern,
};
use signex_sketch::id::SketchEntityId;
use signex_sketch::plane::{Plane, PlaneId, PlaneKind};
use signex_sketch::sketch::SketchData;

use super::super::state::EditorPad;
// The pad↔sketch attribute mirror and its helpers live in the UI-free
// `crate::app::footprint_draft` (#3314), re-exported here at their old paths.
use crate::app::footprint_draft::mm_expr;
pub(super) use crate::app::footprint_draft::{format_f64, map_shape};
#[cfg(test)]
use crate::app::footprint_draft::{is_numeric_literal, seed_margin};
pub use crate::app::footprint_draft::{
    literal_mm, mirror_pad_attrs_into_sketch, mirror_rotation_expr, seed_pads_from_sketch_attrs,
};

/// v0.24 Track A — UUID slug for parameter-name namespacing. Strips
/// dashes so the resulting parameter name is a valid identifier in
/// the expression language.
pub(super) fn id_slug(id: SketchEntityId) -> String {
    id.0.simple().to_string()
}

/// Look up (or create) the footprint's `BoardTop` plane and return
/// its ID. The pad-mirror code assumes every minted entity lives on
/// this single plane.
pub(super) fn ensure_board_top_plane(footprint: &mut Footprint) -> PlaneId {
    let sketch = footprint.sketch.get_or_insert_with(SketchData::default);
    if let Some(p) = sketch
        .planes
        .iter()
        .find(|p| matches!(p.kind, PlaneKind::BoardTop))
    {
        return p.id;
    }
    let p = Plane {
        id: PlaneId::new(),
        kind: PlaneKind::BoardTop,
    };
    let id = p.id;
    sketch.planes.push(p);
    id
}

/// Build a sketch-side `PadAttr` from an `EditorPad`. Carries number /
/// kind / side / shape + size expressions + drill spec. Other PadAttr
/// fields default; the v0.22 mirror path overwrites them.
pub(super) fn pad_attr_from_editor_pad(pad: &EditorPad) -> PadAttr {
    // v0.18.12.1 — carry `drill_diameter_mm` into the sketch PadAttr.
    // Without this, NPT-hole pads lose their drill on the first
    // sketch round-trip. Plated/NPT semantics follow the pad kind.
    let drill = pad.drill_diameter_mm.map(|d| DrillSpec {
        diameter_expr: format!("{}mm", format_f64(d)),
        slot_length_expr: pad.passthrough.drill_slot_length_mm.map(mm_expr),
        plated: !matches!(pad.kind, LibPadKind::NptHole),
    });
    PadAttr {
        number: pad.number.clone(),
        kind: map_kind(pad.kind),
        side: map_side(pad),
        shape: map_shape(&pad.shape),
        size_x_expr: format!("{}mm", format_f64(pad.size_mm.0)),
        size_y_expr: format!("{}mm", format_f64(pad.size_mm.1)),
        // Hardcoding `None` here baked every sketch-mirrored pad at 0°
        // while `EditorPad::to_pad` wrote the true angle to the literal
        // `Pad` — two persistence paths, two answers for one pad.
        rotation_expr: Some(super::rotation_expr(pad.rotation_deg)),
        offset_x_expr: None,
        offset_y_expr: None,
        drill,
        // `signex_bake::pad` reads exactly these once the sketch owns
        // the pads, so a `None` here erased the legacy margins on save.
        mask_margin_expr: pad.passthrough.solder_mask_margin_mm.map(mm_expr),
        paste_margin_expr: pad.passthrough.paste_margin_mm.map(mm_expr),
        paste_apertures: PasteAperturePattern::Single,
        ..PadAttr::default()
    }
}

pub(super) fn map_kind(k: LibPadKind) -> SkPadKind {
    match k {
        LibPadKind::Smd => SkPadKind::Smd,
        LibPadKind::Tht => SkPadKind::Tht,
        LibPadKind::NptHole => SkPadKind::NptHole,
        LibPadKind::ConnectorPad => SkPadKind::ConnectorPad,
        LibPadKind::Castellated => SkPadKind::Castellated,
        LibPadKind::Fiducial => SkPadKind::Fiducial,
        // Future-proof the non_exhaustive lib enum.
        _ => SkPadKind::Smd,
    }
}

pub(super) fn map_side(pad: &EditorPad) -> PadSide {
    use crate::library::editor::footprint::layers::FpLayer;
    let primary = pad.primary_layer();
    match primary {
        FpLayer::FCu | FpLayer::FFab | FpLayer::FSilks => PadSide::Top,
        FpLayer::BCu | FpLayer::BFab | FpLayer::BSilks => PadSide::Bottom,
        _ => PadSide::All,
    }
}

#[cfg(test)]
mod seed_margin_tests {
    use super::*;

    #[test]
    fn seeding_accepts_what_the_mirror_accepts() {
        for (expr, mm) in [
            ("0.1mm", 0.1),
            ("=0.1mm", 0.1),
            ("0.1", 0.1),
            ("-0.04", -0.04),
            ("4mil", 0.1016),
            ("2um", 0.002),
            ("0.01in", 0.254),
        ] {
            assert!(is_numeric_literal(expr), "{expr:?} is a literal");
            let mut slot = Some(9.0);
            seed_margin(&mut slot, &Some(expr.into()));
            let got = slot.unwrap_or_else(|| panic!("{expr:?} not seeded"));
            assert!((got - mm).abs() < 1e-9, "{expr:?} -> {got}, want {mm}");
        }
        let mut slot = Some(9.0);
        seed_margin(&mut slot, &Some("pad_margin * 2".into()));
        assert_eq!(slot, Some(9.0), "parametric expr keeps the editor value");
        seed_margin(&mut slot, &None);
        assert_eq!(slot, None);
    }
}
