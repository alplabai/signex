//! Which faces a length unit reaches, the unit of a face none reaches, and
//! the statement forms real files write units in.

use super::p21::{StepMeshResult, parse_entities, parse_to_meshes, unreached_face_count};
use super::units::factors_and_visits;
use super::units_tests::{
    BOX, BOX_FACES, BREP, CM, Conversion, INCH, METRE, MM, Unit, assert_box_reads, box_file,
    context, context_written, corners, extents, faces, points, rectangle_part, refs, refusal,
};

/// An inch defined as 0.0254 m.
const INCH_OVER_METRE: Unit = Unit::Converted(Conversion {
    name: "INCH",
    measure: Some("LENGTH_MEASURE_WITH_UNIT(LENGTH_MEASURE(0.0254),#B)"),
    base: Some("( LENGTH_UNIT() NAMED_UNIT(*) SI_UNIT($,.METRE.) )"),
    mm: 25.4,
});

/// Box bodies: `{shell}` stands for the face refs; `#41` is the item.
pub(super) const SOLID: &str =
    "#40 = CLOSED_SHELL('',({shell}));\n#41 = MANIFOLD_SOLID_BREP('',#40);\n";
const FACE_SET: &str =
    "#40 = CONNECTED_FACE_SET('',({shell}));\n#41 = FACE_BASED_SURFACE_MODEL('',(#40));\n";
const FACE_SUB_SET: &str = "#39 = CONNECTED_FACE_SET('',());\n\
    #40 = CONNECTED_FACE_SUB_SET('',({shell}),#39);\n#41 = FACE_BASED_SURFACE_MODEL('',(#40));\n";
const COMPLEX_SOLID: &str = "#40 = CLOSED_SHELL('',({shell}));\n#44 = CLOSED_SHELL('',());\n\
    #45 = ORIENTED_CLOSED_SHELL('',*,#44,.F.);\n\
    #41 = ( BREP_WITH_VOIDS((#45)) GEOMETRIC_REPRESENTATION_ITEM() MANIFOLD_SOLID_BREP(#40) \
    REPRESENTATION_ITEM('') SOLID_MODEL() );\n";

/// The 1 x 2 x 3 mm box written in a unit of `mm` mm, its faces under
/// `body`, reached by `#50` over `#1000`; `rest` holds the contexts.
pub(super) fn box_parts(mm: f64, body: &str, rest: &str) -> String {
    let (src, ids) = faces(0, &corners([0.0; 3], BOX), &BOX_FACES, Unit::Si("", mm));
    let body = body.replace("{shell}", &refs(&ids));
    format!("DATA;\n{src}{body}#50 = {BREP};\n{rest}ENDSEC;\n")
}

/// The box in inches under `body`, alone and beside an mm context no face
/// could fall back to.
fn assert_inch_box_reads(body: &str) {
    let inch = context(1000, INCH);
    assert_box_reads(&box_parts(25.4, body, &inch), body);
    let mm = context(2000, MM);
    assert_box_reads(&box_parts(25.4, body, &format!("{inch}{mm}")), body);
}

#[test]
fn a_face_based_surface_model_takes_its_context_unit() {
    assert_inch_box_reads(FACE_SET);
    assert_inch_box_reads(FACE_SUB_SET);
}

#[test]
fn a_complex_solid_takes_its_context_unit() {
    assert_inch_box_reads(COMPLEX_SOLID);
}

/// The metre box with its length unit `#1001` written as `written`.
fn metre_box_with_unit(written: &str) -> String {
    let unit = "#1001 = ( LENGTH_UNIT() NAMED_UNIT(*) SI_UNIT($,.METRE.) );\n";
    let file = box_file(METRE);
    assert!(file.contains(unit), "{file}");
    file.replace(unit, written)
}

/// A ref to nothing, and a length unit whose factor cannot be resolved.
#[test]
fn a_length_unit_that_is_there_but_cannot_be_read_is_refused() {
    for (written, name) in [
        ("", "#1001 (not in the file)"),
        (
            "#1001 = ( CONVERSION_BASED_UNIT('YARD',#1066) LENGTH_UNIT() NAMED_UNIT(*) );\n",
            "YARD",
        ),
    ] {
        let text = refusal(&metre_box_with_unit(written));
        assert!(
            text.contains(&format!("unknown length unit {name}")),
            "{text}"
        );
    }
}

#[test]
fn a_context_dependent_unit_is_refused_by_its_kind() {
    let written = "#1001 = ( CONTEXT_DEPENDENT_UNIT('BOLT') LENGTH_UNIT() NAMED_UNIT(#1009) );\n";
    let text = refusal(&metre_box_with_unit(written));
    assert!(text.contains("CONTEXT_DEPENDENT_UNIT('BOLT')"), "{text}");
}

#[test]
fn an_unreached_face_takes_the_one_length_unit_of_the_file() {
    let cut = box_file(INCH).replace(",#1000);", ",#999999);");
    assert_box_reads(&cut, "inch, cut from its context");
    // A second context that agrees: an inch over the metre.
    let other = context(2000, INCH_OVER_METRE);
    assert_box_reads(
        &cut.replace("ENDSEC;", &format!("{other}ENDSEC;")),
        "two inches",
    );
}

#[test]
fn an_unreached_face_in_a_file_whose_units_differ_is_refused() {
    let mm_part = rectangle_part(0, 0.0, MM);
    // The inch part's representation names a context that is not there.
    let inch_part = rectangle_part(10_000, 10.0, INCH).replace(",#11000);", ",#99999);");
    assert!(inch_part.contains(",#99999);"), "{inch_part}");
    let text = refusal(&format!("DATA;\n{mm_part}{inch_part}ENDSEC;\n"));
    assert!(text.contains("no shape representation reaches"), "{text}");
    assert!(text.contains("(millimetre and INCH)"), "{text}");
}

/// The inch rectangle part at x = 10 mm, its context `#11000` declaring no
/// length unit.
fn inch_part_without_length_unit() -> String {
    replaced(
        &rectangle_part(10_000, 10.0, INCH),
        "GLOBAL_UNIT_ASSIGNED_CONTEXT((#11001,#11002,#11003))",
        "GLOBAL_UNIT_ASSIGNED_CONTEXT((#11002,#11003))",
    )
}

/// The largest coordinate along `d` of what `src` reads as, mm.
pub(super) fn max_along(src: &str, d: usize) -> f64 {
    let pts = points(&parse_to_meshes(src).expect("read"));
    pts.iter().map(|p| p[d]).fold(f64::MIN, f64::max)
}

#[test]
fn a_face_under_a_context_without_a_length_unit_takes_the_file_unit_only_when_units_agree() {
    // An inch declared beside an mm part: the units differ.
    let mm_part = rectangle_part(0, 0.0, MM);
    let inch = context(20_000, INCH);
    let src = format!(
        "DATA;\n{mm_part}{}{inch}ENDSEC;\n",
        inch_part_without_length_unit()
    );
    let text = refusal(&src);
    assert!(text.contains("no shape representation reaches"), "{text}");
    assert!(text.contains("(millimetre and INCH)"), "{text}");
    // Beside the inch box, every declared unit is the inch.
    let part = inch_part_without_length_unit();
    let box_src = box_parts(25.4, SOLID, &context(1000, INCH));
    let src = box_src.replace("ENDSEC;", &format!("{part}ENDSEC;"));
    let max_x = max_along(&src, 0);
    assert!((max_x - 11.0).abs() < 1e-3, "inch part right edge {max_x}");
    let max_z = max_along(&src, 2);
    assert!((max_z - 3.0).abs() < 1e-4, "box top {max_z}");
}

/// Reached over `#1000` in inches and over the missing `#99999`, beside an
/// unused mm context.
#[test]
fn a_face_reached_in_a_known_unit_and_over_a_missing_context_takes_the_known_unit() {
    let rest = format!(
        "{}{}#51 = ADVANCED_BREP_SHAPE_REPRESENTATION('',(#41),#99999);\n",
        context(1000, INCH),
        context(2000, MM)
    );
    let src = box_parts(25.4, SOLID, &rest);
    assert_box_reads(&src, "inch and a missing context");
}

#[test]
fn a_stray_face_beside_a_representation_of_unknown_unit_takes_the_file_unit() {
    let (stray, _) = faces(
        500,
        &corners([20.0, 0.0, 0.0], [1.0, 2.0, 0.0]),
        &BOX_FACES[..1],
        INCH,
    );
    // Every unit the inch: the box, a part over a missing context, the stray.
    let lost = replaced(
        &rectangle_part(10_000, 10.0, INCH),
        ",#11000);",
        ",#99999);",
    );
    let rest = format!("{stray}{lost}{}", context(1000, INCH));
    let src = box_parts(25.4, SOLID, &rest);
    let pts = points(&parse_to_meshes(&src).expect("read"));
    assert!(pts.iter().any(|p| (p[0] - 11.0).abs() < 1e-3), "{pts:?}");
    assert!((max_along(&src, 0) - 21.0).abs() < 1e-3, "stray face edge");
    assert!((max_along(&src, 2) - 3.0).abs() < 1e-4, "box top");
    // The box also reached over `#99999`, beside an unused context: the
    // stray face reads in inches when that context is in inches too, and
    // is refused when it is in mm.
    let beside = |unused| {
        let rest = format!(
            "{stray}{}{}#51 = ADVANCED_BREP_SHAPE_REPRESENTATION('',(#41),#99999);\n",
            context(1000, INCH),
            context(2000, unused)
        );
        box_parts(25.4, SOLID, &rest)
    };
    let src = beside(INCH);
    assert!((max_along(&src, 0) - 21.0).abs() < 1e-3, "stray face edge");
    assert!((max_along(&src, 2) - 3.0).abs() < 1e-4, "box top");
    let text = refusal(&beside(MM));
    assert!(text.contains("(INCH and millimetre)"), "{text}");
}

/// `src` without the statement that starts with `start`.
fn without_statement(src: &str, start: &str) -> String {
    let at = src.find(start).expect("the statement");
    let end = at + src[at..].find(";\n").expect("its end") + 2;
    format!("{}{}", &src[..at], &src[end..])
}

/// The inch box without its context, and with a context of angle units
/// only: no context declares a length unit, and the inch is not mm.
#[test]
fn a_length_unit_no_context_declares_is_refused_unless_it_is_mm() {
    let no_context = without_statement(&box_file(INCH), "#1000 = (");
    let angles_only = replaced(
        &box_file(INCH),
        "GLOBAL_UNIT_ASSIGNED_CONTEXT((#1001,#1002,#1003))",
        "GLOBAL_UNIT_ASSIGNED_CONTEXT((#1002,#1003))",
    );
    for src in [no_context, angles_only] {
        let text = refusal(&src);
        assert!(
            text.contains("length unit INCH that no context declares"),
            "{text}"
        );
    }
}

#[test]
fn an_mm_file_without_a_context_is_read() {
    let src = without_statement(&box_file(MM), "#1000 = (");
    assert_box_reads(&src, "mm without a context");
}

/// The inch box whose representation has `$` for its context and the
/// solid last, beside an mm part: the solid is an item of unknown unit.
#[test]
fn a_representation_with_no_context_keeps_its_last_item() {
    let rep = "#50 = ADVANCED_BREP_SHAPE_REPRESENTATION('',(#42,#41),$);\n";
    let inch_box = replaced(
        &box_parts(25.4, SOLID, &context(2000, INCH)),
        &format!("#50 = {BREP};\n"),
        rep,
    );
    assert_box_reads(&inch_box, "inch box with $ for its context");
    let mm_part = rectangle_part(10_000, 10.0, MM);
    let src = inch_box.replace("ENDSEC;", &format!("{mm_part}ENDSEC;"));
    let text = refusal(&src);
    assert!(text.contains("no shape representation reaches"), "{text}");
    assert!(text.contains("(INCH and millimetre)"), "{text}");
}

/// An inch part under a record the walk does not follow, beside an mm
/// part: its face reaches no representation, and the inch one holds none.
#[test]
fn a_stray_face_beside_a_representation_without_faces_in_another_unit_is_refused() {
    let hidden = replaced(
        &rectangle_part(10_000, 10.0, INCH),
        "SHELL_BASED_SURFACE_MODEL",
        "SOLID_REPLICA",
    );
    let src = format!("DATA;\n{}{hidden}ENDSEC;\n", rectangle_part(0, 0.0, MM));
    let text = refusal(&src);
    assert!(text.contains("(millimetre and INCH)"), "{text}");
}

#[test]
fn a_representation_without_faces_in_another_unit_is_harmless_without_a_stray_face() {
    let rest = format!(
        "{}{}#51 = SHAPE_REPRESENTATION('',(#42),#2000);\n",
        context(1000, INCH),
        context(2000, MM)
    );
    let src = box_parts(25.4, SOLID, &rest);
    assert_box_reads(&src, "an mm representation of a placement only");
}

/// Representations over a missing context add one walk of the same
/// entities: the solid, its shell and each face twice in all.
#[test]
fn faces_under_representations_of_unknown_unit_are_walked_once() {
    const N: u32 = 200;
    let face_ids: Vec<u32> = (1..=N).collect();
    let mut data = String::new();
    for id in &face_ids {
        data += &format!("#{id} = ADVANCED_FACE('',(),#999,.T.);\n");
    }
    data += &format!(
        "#1000 = CLOSED_SHELL('',({}));\n#1001 = MANIFOLD_SOLID_BREP('',#1000);\n",
        refs(&face_ids)
    );
    for k in 0..N {
        let (known, unknown) = (2000 + k, 3000 + k);
        data += &format!(
            "#{known} = ADVANCED_BREP_SHAPE_REPRESENTATION('',(#1001),#5000);\n\
             #{unknown} = ADVANCED_BREP_SHAPE_REPRESENTATION('',(#1001),#99999);\n"
        );
    }
    data += &context(5000, INCH);
    let entities = parse_entities(&data).expect("parse");
    let (factors, visits) = factors_and_visits(&entities, face_ids.iter().copied()).expect("read");
    assert_eq!(factors.len(), N as usize);
    assert!(factors.values().all(|mm| (mm - 25.4).abs() < 1e-9));
    assert_eq!(visits, 2 * (N as usize + 2));
}

#[test]
fn a_comment_inside_si_unit_is_read() {
    let file = box_file(CM);
    let commented = file.replace(
        "SI_UNIT(.CENTI.,.METRE.)",
        "SI_UNIT(/* prefix */ .CENTI.,/* name */ .METRE.)",
    );
    assert_ne!(file, commented);
    assert_box_reads(&commented, "comments in SI_UNIT");
}

#[test]
fn a_comment_before_a_context_does_not_hide_its_unit() {
    let file = box_file(INCH);
    let commented = file.replace("#1000 = ( GEOMETRIC", "#1000 = /* context */ ( GEOMETRIC");
    assert_ne!(file, commented);
    assert_box_reads(&commented, "comment before the context");
}

#[test]
fn a_comment_sign_inside_a_string_is_kept() {
    let odd = Unit::Converted(Conversion {
        name: "IN /* CH */ X",
        measure: None,
        base: None,
        mm: 25.4,
    });
    let text = refusal(&box_file(odd));
    assert!(text.contains("IN /* CH */ X"), "{text}");
    // A representation named `/*`: the rest of its statement still counts.
    let contexts = format!("{}{}", context(1000, INCH), context(2000, MM));
    let named = box_parts(25.4, SOLID, &contexts).replace(
        "#50 = ADVANCED_BREP_SHAPE_REPRESENTATION(''",
        "#50 = ADVANCED_BREP_SHAPE_REPRESENTATION('/*'",
    );
    assert!(named.contains("('/*'"), "{named}");
    assert_box_reads(&named, "a representation named /*");
}

/// An EDGE_LOOP `#base+40` of LINE edges through `corners` (mm, z = 0),
/// written in a unit of `mm` mm.
fn edge_loop(base: u32, corners: &[[f64; 2]], mm: f64) -> String {
    let n = corners.len() as u32;
    let mut src = String::new();
    for (k, [x, y]) in corners.iter().enumerate() {
        let (k, x, y) = (k as u32, x / mm, y / mm);
        src += &format!("#{} = CARTESIAN_POINT('',({x:?},{y:?},0.));\n", base + k);
        src += &format!("#{} = VERTEX_POINT('',#{});\n", base + 10 + k, base + k);
    }
    src += &format!("#{} = LINE('',#{base},#{base});\n", base + 9);
    let mut edges = Vec::new();
    for k in 0..n {
        let (a, b, edge) = (base + 10 + k, base + 10 + (k + 1) % n, base + 20 + k);
        src += &format!("#{edge} = EDGE_CURVE('',#{a},#{b},#{},.T.);\n", base + 9);
        src += &format!("#{} = ORIENTED_EDGE('',*,*,#{edge},.T.);\n", base + 30 + k);
        edges.push(base + 30 + k);
    }
    src += &format!("#{} = EDGE_LOOP('',({}));\n", base + 40, refs(&edges));
    src
}

/// A 4 x 4 mm square face of EDGE_LOOPs, with a 1 x 1 mm hole when `hole`,
/// written in `unit` and reached over the context `#1000`.
fn edge_face(unit: Unit, hole: bool) -> String {
    let mut src = String::from("DATA;\n");
    src += &edge_loop(100, &[[0., 0.], [4., 0.], [4., 4.], [0., 4.]], unit.mm());
    src += "#300 = FACE_OUTER_BOUND('',#140,.T.);\n";
    let mut bounds = "#300".to_owned();
    if hole {
        src += &edge_loop(200, &[[1., 1.], [2., 1.], [2., 2.], [1., 2.]], unit.mm());
        src += "#301 = FACE_BOUND('',#240,.T.);\n";
        bounds += ",#301";
    }
    src += &format!(
        "#310 = ADVANCED_FACE('',({bounds}),#999,.T.);\n#320 = OPEN_SHELL('',(#310));\n\
         #321 = SHELL_BASED_SURFACE_MODEL('',(#320));\n\
         #330 = MANIFOLD_SURFACE_SHAPE_REPRESENTATION('',(#321),#1000);\n{}ENDSEC;\n",
        context(1000, unit)
    );
    src
}

/// The area of every triangle, mm².
fn area(result: &StepMeshResult) -> f64 {
    let mut total = 0.0;
    for m in &result.meshes {
        let p = |i: u32| {
            let i = i as usize * 3;
            [0, 1, 2].map(|d| f64::from(m.positions[i + d]))
        };
        for t in m.indices.chunks(3) {
            let (a, b, c) = (p(t[0]), p(t[1]), p(t[2]));
            let (u, v) = (
                [0, 1, 2].map(|d| b[d] - a[d]),
                [0, 1, 2].map(|d| c[d] - a[d]),
            );
            let n = [
                u[1] * v[2] - u[2] * v[1],
                u[2] * v[0] - u[0] * v[2],
                u[0] * v[1] - u[1] * v[0],
            ];
            total += (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt() / 2.0;
        }
    }
    total
}

#[test]
fn an_edge_loop_face_takes_its_context_unit() {
    let result = parse_to_meshes(&edge_face(INCH, false)).expect("read");
    let [x, y, _] = extents(&result);
    assert!(
        (x - 4.0).abs() < 1e-4 && (y - 4.0).abs() < 1e-4,
        "{x} x {y}"
    );
    assert!((area(&result) - 16.0).abs() < 1e-3, "{}", area(&result));
}

#[test]
fn an_edge_loop_face_with_a_hole_takes_its_context_unit() {
    let result = parse_to_meshes(&edge_face(INCH, true)).expect("read");
    let [x, y, _] = extents(&result);
    assert!(
        (x - 4.0).abs() < 1e-4 && (y - 4.0).abs() < 1e-4,
        "{x} x {y}"
    );
    assert!((area(&result) - 15.0).abs() < 1e-3, "{}", area(&result));
}

#[test]
fn an_inch_defined_over_the_metre_is_read() {
    assert_box_reads(&box_file(INCH_OVER_METRE), "inch over the metre");
}

#[test]
fn a_foot_defined_over_the_inch_is_read() {
    let foot = "#1001 = ( CONVERSION_BASED_UNIT('FOOT',#3001) LENGTH_UNIT() NAMED_UNIT(*) );\n\
        #3001 = LENGTH_MEASURE_WITH_UNIT(LENGTH_MEASURE(12.),#3002);\n\
        #3002 = ( CONVERSION_BASED_UNIT('INCH',#3003) LENGTH_UNIT() NAMED_UNIT(*) );\n\
        #3003 = LENGTH_MEASURE_WITH_UNIT(LENGTH_MEASURE(25.4),#3004);\n\
        #3004 = ( LENGTH_UNIT() NAMED_UNIT(*) SI_UNIT(.MILLI.,.METRE.) );\n";
    let src = box_parts(304.8, SOLID, &context_written(1000, foot));
    assert_box_reads(&src, "foot over inch");
}

/// The first representation's factor is taken, when two agree within the
/// tolerance: an inch of 25.4 mm and one of 0.0833333 foot.
#[test]
fn an_inch_written_over_a_rounded_foot_is_the_same_inch() {
    let rounded = "#2001 = ( CONVERSION_BASED_UNIT('INCH',#3001) LENGTH_UNIT() NAMED_UNIT(*) );\n\
        #3001 = LENGTH_MEASURE_WITH_UNIT(LENGTH_MEASURE(0.0833333),#3002);\n\
        #3002 = ( CONVERSION_BASED_UNIT('FOOT',#3003) LENGTH_UNIT() NAMED_UNIT(*) );\n\
        #3003 = LENGTH_MEASURE_WITH_UNIT(LENGTH_MEASURE(304.8),#3004);\n\
        #3004 = ( LENGTH_UNIT() NAMED_UNIT(*) SI_UNIT(.MILLI.,.METRE.) );\n";
    let second = "#51 = ADVANCED_BREP_SHAPE_REPRESENTATION('',(#41,#42),#2000);\n";
    let rest = format!(
        "{}{}{second}",
        context(1000, INCH),
        context_written(2000, rounded)
    );
    let got = parse_to_meshes(&box_parts(25.4, SOLID, &rest)).expect("read");
    let want = parse_to_meshes(&box_file(INCH)).expect("read");
    assert_eq!(points(&got), points(&want));
}

/// `n` conversion units as the length unit `#1001`, each 2 of the next,
/// the last over SI millimetres.
fn chain(n: u32) -> String {
    let mut src = String::new();
    for k in 0..n {
        let id = if k == 0 { 1001 } else { 3000 + 2 * k };
        let next = if k + 1 == n { 3999 } else { 3000 + 2 * (k + 1) };
        let m = 3001 + 2 * k;
        src += &format!(
            "#{id} = ( CONVERSION_BASED_UNIT('U{k}',#{m}) LENGTH_UNIT() NAMED_UNIT(*) );\n\
             #{m} = LENGTH_MEASURE_WITH_UNIT(LENGTH_MEASURE(2.),#{next});\n"
        );
    }
    src + "#3999 = ( LENGTH_UNIT() NAMED_UNIT(*) SI_UNIT(.MILLI.,.METRE.) );\n"
}

#[test]
fn a_unit_chain_deeper_than_the_limit_is_refused() {
    let four = box_parts(16.0, SOLID, &context_written(1000, &chain(4)));
    assert_box_reads(&four, "four conversions");
    let five = box_parts(32.0, SOLID, &context_written(1000, &chain(5)));
    let text = refusal(&five);
    assert!(text.contains("unknown length unit U0"), "{text}");
}

/// A whole file in lower case: an inch part as a complex solid beside an
/// mm part, so a face the walk misses cannot fall back to one unit.
#[test]
fn a_file_in_lower_case_is_read() {
    let inch_box = box_parts(25.4, COMPLEX_SOLID, &context(1000, INCH));
    let mm_part = rectangle_part(10_000, 10.0, MM);
    let src = inch_box
        .replace("ENDSEC;\n", &format!("{mm_part}ENDSEC;\n"))
        .to_lowercase();
    let pts = points(&parse_to_meshes(&src).expect("read"));
    let max = |d: usize| pts.iter().map(|p| p[d]).fold(f64::MIN, f64::max);
    assert!(
        (max(0) - 11.0).abs() < 1e-3,
        "mm part right edge {}",
        max(0)
    );
    assert!((max(2) - 3.0).abs() < 1e-4, "inch box top {}", max(2));
    assert!(pts.iter().any(|p| (p[0] - 1.0).abs() < 1e-4), "{pts:?}");
}

/// Many representations over one shell are walked once per factor, not
/// once each: the visits stay at one per entity.
#[test]
fn faces_shared_by_many_representations_are_walked_once_per_unit() {
    const N: u32 = 200;
    let face_ids: Vec<u32> = (1..=N).collect();
    let mut data = String::new();
    for id in &face_ids {
        data += &format!("#{id} = ADVANCED_FACE('',(),#999,.T.);\n");
    }
    data += &format!(
        "#1000 = CLOSED_SHELL('',({}));\n#1001 = MANIFOLD_SOLID_BREP('',#1000);\n",
        refs(&face_ids)
    );
    // Half over an inch on SI mm, half over an inch on the metre.
    for k in 0..N {
        let ctx = if k % 2 == 0 { 5000 } else { 6000 };
        data += &format!(
            "#{} = ADVANCED_BREP_SHAPE_REPRESENTATION('',(#1001),#{ctx});\n",
            2000 + k
        );
    }
    data += &context(5000, INCH);
    data += &context(6000, INCH_OVER_METRE);
    let entities = parse_entities(&data).expect("parse");
    let (factors, visits) = factors_and_visits(&entities, face_ids.iter().copied()).expect("read");
    assert_eq!(factors.len(), N as usize);
    assert!(factors.values().all(|mm| (mm - 25.4).abs() < 1e-9));
    // The solid, its shell and each face once; per representation it was
    // N times that.
    assert_eq!(visits, N as usize + 2);
}

#[test]
fn faces_no_representation_reaches_are_counted() {
    let file = box_file(INCH);
    assert_eq!(unreached_face_count(&file).expect("parse"), 0);
    let cut = file.replace(",#1000);", ",#999999);");
    assert_eq!(unreached_face_count(&cut).expect("parse"), 6);
    let face_set = box_parts(25.4, FACE_SET, &context(1000, INCH));
    assert_eq!(unreached_face_count(&face_set).expect("parse"), 0);
}

/// `src` with `old` replaced by `new`, which must change it.
pub(super) fn replaced(src: &str, old: &str, new: &str) -> String {
    assert!(src.contains(old), "{old} not in {src}");
    src.replace(old, new)
}

/// The inch on SI mm, as the box files write it at `#1001`.
pub(super) const INCH_1001: &str =
    "#1001 = ( CONVERSION_BASED_UNIT('INCH',#1006) LENGTH_UNIT() NAMED_UNIT(#1007) );\n";

#[test]
fn an_inch_without_a_length_unit_record_is_read() {
    let src = replaced(
        &box_file(INCH),
        INCH_1001,
        "#1001 = ( CONVERSION_BASED_UNIT('INCH',#1006) NAMED_UNIT(#1007) );\n",
    );
    assert_box_reads(&src, "inch without LENGTH_UNIT");
}

#[test]
fn a_simple_si_unit_with_its_dimensions_first_is_read() {
    let metre = "#1001 = ( LENGTH_UNIT() NAMED_UNIT(*) SI_UNIT($,.METRE.) );\n";
    let src = replaced(&box_file(METRE), metre, "#1001 = SI_UNIT(*,$,.METRE.);\n");
    assert_box_reads(&src, "SI_UNIT(*,$,.METRE.)");
    let cm = "#1001 = ( LENGTH_UNIT() NAMED_UNIT(*) SI_UNIT(.CENTI.,.METRE.) );\n";
    let src = replaced(&box_file(CM), cm, "#1001 = SI_UNIT(*,.CENTI.,.METRE.);\n");
    assert_box_reads(&src, "SI_UNIT(*,.CENTI.,.METRE.)");
}

#[test]
fn a_simple_conversion_based_unit_is_read() {
    let src = replaced(
        &box_file(INCH),
        INCH_1001,
        "#1001 = CONVERSION_BASED_UNIT(#1007,'INCH',#1006);\n",
    );
    assert_box_reads(&src, "simple CONVERSION_BASED_UNIT");
}

#[test]
fn a_simple_unit_assigned_context_is_read() {
    let file = box_file(INCH);
    let start = file.find("#1000 = (").expect("the context");
    let end = start + file[start..].find(";\n").expect("its end") + 2;
    let simple = "#1000 = GLOBAL_UNIT_ASSIGNED_CONTEXT('','',(#1001,#1002,#1003));\n";
    let src = format!("{}{simple}{}", &file[..start], &file[end..]);
    assert_box_reads(&src, "simple GLOBAL_UNIT_ASSIGNED_CONTEXT");
}

/// A metre without a LENGTH_UNIT record is a length unit, read by its
/// prefix; it was refused before.
#[test]
fn a_metre_without_a_length_unit_record_is_read() {
    let metre = "#1001 = ( LENGTH_UNIT() NAMED_UNIT(*) SI_UNIT($,.METRE.) );\n";
    let src = replaced(
        &box_file(METRE),
        metre,
        "#1001 = ( NAMED_UNIT(*) SI_UNIT($,.METRE.) );\n",
    );
    assert_box_reads(&src, "metre without LENGTH_UNIT");
    let mm = "#1001 = ( LENGTH_UNIT() NAMED_UNIT(*) SI_UNIT(.MILLI.,.METRE.) );\n";
    let src = replaced(
        &box_file(MM),
        mm,
        "#1001 = ( NAMED_UNIT(*) SI_UNIT(.MILLI.,.METRE.) );\n",
    );
    assert_box_reads(&src, "millimetre without LENGTH_UNIT");
}

/// A foot whose measure is not in the file.
const UNREADABLE: Unit = Unit::Converted(Conversion {
    name: "FOOT",
    measure: None,
    base: None,
    mm: 304.8,
});

#[test]
fn an_unused_unreadable_context_does_not_refuse_a_file_whose_faces_are_all_reached() {
    let rest = format!("{}{}", context(1000, INCH), context(2000, UNREADABLE));
    assert_box_reads(&box_parts(25.4, SOLID, &rest), "unused FOOT context");
}

/// The inch box, one stray 1 x 2 mm inch face at x = 10 mm that no
/// representation reaches, and an unused context in `unused`: the face is
/// read in inches when that context is in inches too, and refused when it
/// is in mm or its unit cannot be read.
#[test]
fn a_stray_face_takes_the_file_unit_only_when_every_length_unit_agrees() {
    let (stray, _) = faces(
        500,
        &corners([10.0, 0.0, 0.0], [1.0, 2.0, 0.0]),
        &BOX_FACES[..1],
        INCH,
    );
    let beside = |unused| {
        let rest = format!("{stray}{}{}", context(1000, INCH), context(2000, unused));
        box_parts(25.4, SOLID, &rest)
    };
    let src = beside(INCH);
    assert!((max_along(&src, 0) - 11.0).abs() < 1e-3, "stray face edge");
    assert!((max_along(&src, 2) - 3.0).abs() < 1e-4, "box top");
    let text = refusal(&beside(MM));
    assert!(text.contains("(INCH and millimetre)"), "{text}");
    let text = refusal(&beside(UNREADABLE));
    assert!(text.contains("unknown length unit FOOT"), "{text}");
}

/// The mm box over `#1000`, beside `n` contexts whose units are 1 to `n` mm.
fn box_beside_units(n: u32) -> String {
    let mut rest = context(1000, MM);
    rest += "#9999 = ( LENGTH_UNIT() NAMED_UNIT(*) SI_UNIT(.MILLI.,.METRE.) );\n";
    for k in 0..n {
        let ctx = 10_000 + 10 * k;
        let (len, measure, v) = (ctx + 1, ctx + 5, f64::from(k + 1));
        let length = format!(
            "#{len} = ( CONVERSION_BASED_UNIT('U{k}',#{measure}) LENGTH_UNIT() NAMED_UNIT(*) );\n\
             #{measure} = LENGTH_MEASURE_WITH_UNIT(LENGTH_MEASURE({v:?}),#9999);\n"
        );
        rest += &context_written(ctx, &length);
    }
    box_parts(1.0, SOLID, &rest)
}

#[test]
fn more_than_64_length_units_are_refused() {
    // mm and U0 are one unit: 64 in all.
    assert_box_reads(&box_beside_units(64), "64 units");
    let text = refusal(&box_beside_units(65));
    assert!(
        text.contains("more than 64 different length units"),
        "{text}"
    );
}
