//! The file's unit, which a face of unknown unit takes: every length unit
//! written in the file, listed by a context or not, and the plain
//! `REPRESENTATION` record.

use super::units_reach_tests::{INCH_1001, SOLID, box_parts, max_along, replaced};
use super::units_tests::{
    BOX_FACES, BREP, CM, INCH, MM, box_file, context, corners, faces, rectangle_part, refusal,
};

/// What every length unit refusal ends with.
pub(super) const EXPORT_AGAIN: &str = "export the model again with one length unit";

/// The centimetre as the box files write it at `#1001`.
const CM_1001: &str = "#1001 = ( LENGTH_UNIT() NAMED_UNIT(*) SI_UNIT(.CENTI.,.METRE.) );\n";

/// `file` with its context `#1000` listing no length unit, beside an mm
/// part: the box's faces have no known unit.
fn beside_an_mm_part_without_a_context_unit(file: &str) -> String {
    let file = replaced(
        file,
        "GLOBAL_UNIT_ASSIGNED_CONTEXT((#1001,#1002,#1003))",
        "GLOBAL_UNIT_ASSIGNED_CONTEXT((#1002,#1003))",
    );
    let mm_part = rectangle_part(10_000, 10.0, MM);
    file.replace("ENDSEC;", &format!("{mm_part}ENDSEC;"))
}

/// A 1 x 2 mm inch face at x = 10 mm that no representation reaches.
fn stray_inch_face() -> String {
    let (stray, _) = faces(
        500,
        &corners([10.0, 0.0, 0.0], [1.0, 2.0, 0.0]),
        &BOX_FACES[..1],
        INCH,
    );
    stray
}

/// The inch no context lists still counts: the box is not read as mm.
#[test]
fn a_length_unit_no_context_lists_refuses_a_face_of_unknown_unit_when_it_differs() {
    let text = refusal(&beside_an_mm_part_without_a_context_unit(&box_file(INCH)));
    assert!(text.contains("(millimetre and INCH)"), "{text}");
    assert!(text.contains(EXPORT_AGAIN), "{text}");
}

/// A simple conversion based unit and a simple SI unit, neither with a
/// `LENGTH_UNIT` record, count as length units too.
#[test]
fn a_length_unit_without_a_length_unit_record_counts_for_a_face_of_unknown_unit() {
    let inch = replaced(
        &box_file(INCH),
        INCH_1001,
        "#1001 = CONVERSION_BASED_UNIT(#1007,'INCH',#1006);\n",
    );
    let cm = replaced(
        &box_file(CM),
        CM_1001,
        "#1001 = SI_UNIT(*,.CENTI.,.METRE.);\n",
    );
    for (file, name) in [(inch, "INCH"), (cm, "centimetre")] {
        let text = refusal(&beside_an_mm_part_without_a_context_unit(&file));
        assert!(text.contains(&format!("(millimetre and {name})")), "{text}");
    }
}

/// The inch box under a plain `REPRESENTATION`, beside an mm part.
#[test]
fn a_plain_representation_gives_its_faces_its_context_unit() {
    let inch_box = replaced(
        &box_file(INCH),
        &format!("#50 = {BREP};\n"),
        "#50 = REPRESENTATION('',(#41),#1000);\n",
    );
    let mm_part = rectangle_part(10_000, 10.0, MM);
    let src = inch_box.replace("ENDSEC;", &format!("{mm_part}ENDSEC;"));
    assert!((max_along(&src, 2) - 3.0).abs() < 1e-4, "inch box top");
    assert!((max_along(&src, 0) - 11.0).abs() < 1e-3, "mm part edge");
}

/// A plain `REPRESENTATION` over a context that holds no face (as a
/// property value does), beside a stray inch face: that context's unit
/// counts, so the face reads in inches when it is the inch and is refused
/// when it is mm.
#[test]
fn a_plain_representation_without_faces_counts_its_unit_for_a_stray_face() {
    let beside = |unit| {
        let rest = format!(
            "{}{}{}#51 = REPRESENTATION('',(#42),#2000);\n",
            stray_inch_face(),
            context(1000, INCH),
            context(2000, unit)
        );
        box_parts(25.4, SOLID, &rest)
    };
    let src = beside(INCH);
    assert!((max_along(&src, 0) - 11.0).abs() < 1e-3, "stray face edge");
    assert!((max_along(&src, 2) - 3.0).abs() < 1e-4, "box top");
    let text = refusal(&beside(MM));
    assert!(text.contains("(INCH and millimetre)"), "{text}");
    assert!(text.contains(EXPORT_AGAIN), "{text}");
}

/// An mm part beside an inch part whose representation is gone or is a
/// record the walk does not follow: the inch face, which no representation
/// reaches, is refused, not read as mm.
#[test]
fn a_stray_face_beside_a_part_in_another_unit_is_refused() {
    let inch_part = rectangle_part(10_000, 10.0, INCH);
    let rep = "#10050 = MANIFOLD_SURFACE_SHAPE_REPRESENTATION('',(#10041,#10042),#11000);\n";
    for unread in [
        "",
        "#10050 = ( REPRESENTATION('',(#10041),#11000) );\n",
        "#10050 = CONSTRUCTIVE_GEOMETRY_REPRESENTATION('',(#10041),#11000);\n",
    ] {
        let part = replaced(&inch_part, rep, unread);
        let src = format!("DATA;\n{}{part}ENDSEC;\n", rectangle_part(0, 0.0, MM));
        let text = refusal(&src);
        assert!(text.contains("(millimetre and INCH)"), "{unread}: {text}");
        assert!(text.contains(EXPORT_AGAIN), "{unread}: {text}");
    }
}

/// An ordinary inch file, its inch over an mm base: a stray face reads in
/// inches, held by the box's context or, with the box cut from it, by the
/// file's unit, where the base does not count.
#[test]
fn an_inch_file_with_an_mm_base_reads_a_stray_face_in_inches() {
    let rest = format!("{}{}", stray_inch_face(), context(1000, INCH));
    let held = box_parts(25.4, SOLID, &rest);
    let cut = replaced(&held, ",#1000);", ",#999999);");
    for src in [held, cut] {
        assert!((max_along(&src, 0) - 11.0).abs() < 1e-3, "stray face edge");
        assert!((max_along(&src, 2) - 3.0).abs() < 1e-4, "box top");
    }
}
