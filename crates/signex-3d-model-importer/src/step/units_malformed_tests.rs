//! Malformed length units a file does not clearly give (#4273): each is
//! refused as an unknown length unit, never read as some factor or as mm.

use super::p21::parse_to_meshes;
use super::units_file_tests::EXPORT_AGAIN;
use super::units_reach_tests::{INCH_1001, replaced};
use super::units_tests::{INCH, METRE, MM, assert_box_reads, box_file};

/// The inch's measure and its SI mm base, as the box files write them.
const MEASURE_1006: &str = "#1006 = LENGTH_MEASURE_WITH_UNIT(LENGTH_MEASURE(25.4),#1005);\n";
const BASE_1005: &str = "#1005 = ( LENGTH_UNIT() NAMED_UNIT(*) SI_UNIT(.MILLI.,.METRE.) );\n";

/// The inch without a `LENGTH_UNIT` record, simple and complex.
const SIMPLE_INCH: &str = "#1001 = CONVERSION_BASED_UNIT(#1007,'INCH',#1006);\n";
const COMPLEX_INCH: &str = "#1001 = ( CONVERSION_BASED_UNIT('INCH',#1006) NAMED_UNIT(#1007) );\n";

/// The length unit lines of the mm and metre box files.
const MM_1001: &str = "#1001 = ( LENGTH_UNIT() NAMED_UNIT(*) SI_UNIT(.MILLI.,.METRE.) );\n";
const METRE_1001: &str = "#1001 = ( LENGTH_UNIT() NAMED_UNIT(*) SI_UNIT($,.METRE.) );\n";

/// The units the box files' context lists.
const LISTED: &str = "GLOBAL_UNIT_ASSIGNED_CONTEXT((#1001,#1002,#1003))";

/// The box files' plane angle unit.
const RADIAN_1002: &str = "#1002 = ( NAMED_UNIT(*) PLANE_ANGLE_UNIT() SI_UNIT($,.RADIAN.) );\n";

const LENGTH_DIMENSIONS: &str = "DIMENSIONAL_EXPONENTS(1.,0.,0.,0.,0.,0.,0.)";

/// The inch box with its inch written without a `LENGTH_UNIT` record,
/// simple and complex, and `old` replaced by `new` in each.
fn inches_without_record(old: &str, new: &str) -> [String; 2] {
    [SIMPLE_INCH, COMPLEX_INCH].map(|inch| {
        let file = replaced(&box_file(INCH), INCH_1001, inch);
        replaced(&file, old, new)
    })
}

/// `file` with `entities` added to its data section.
fn with_entities(file: &str, entities: &str) -> String {
    replaced(file, "ENDSEC;", &format!("{entities}ENDSEC;"))
}

/// `src` is refused as the unknown length unit `name`, with the advice.
fn assert_unknown_unit(src: &str, name: &str, what: &str) {
    let text = match parse_to_meshes(src) {
        Ok(_) => panic!("{what}: read, not refused"),
        Err(e) => e.to_string(),
    };
    assert!(
        text.contains(&format!("unknown length unit {name}")),
        "{what}: {text}"
    );
    assert!(text.contains(EXPORT_AGAIN), "{what}: {text}");
}

/// S1: the inch's measure is not in the file. It counted as no unit and the
/// box read as mm, 25.4 times too small.
#[test]
fn a_conversion_whose_measure_is_missing_is_refused() {
    for src in inches_without_record(MEASURE_1006, "") {
        assert_unknown_unit(&src, "INCH", "measure missing");
    }
}

/// S1: the measure is there but its base unit is missing or not a metre
/// this reader knows.
#[test]
fn a_conversion_whose_base_unit_cannot_be_read_is_refused() {
    let wibble = "#1005 = ( LENGTH_UNIT() NAMED_UNIT(*) SI_UNIT(.WIBBLE.,.METRE.) );\n";
    for base in ["", wibble] {
        for src in inches_without_record(BASE_1005, base) {
            assert_unknown_unit(&src, "INCH", base);
        }
    }
}

/// S1: the measure is there but its value is not a positive number.
#[test]
fn a_conversion_whose_value_cannot_be_read_is_refused() {
    for value in [
        "LENGTH_MEASURE(0.)",
        "LENGTH_MEASURE(-25.4)",
        "LENGTH_MEASURE($)",
    ] {
        let measure = format!("#1006 = LENGTH_MEASURE_WITH_UNIT({value},#1005);\n");
        for src in inches_without_record(MEASURE_1006, &measure) {
            assert_unknown_unit(&src, "INCH", value);
        }
    }
}

/// S1: a conversion whose only length sign is its measure (`NAMED_UNIT(*)`
/// gives no dimensions, there is no `LENGTH_UNIT` record) and whose base
/// unit is missing.
#[test]
fn a_conversion_known_as_a_length_by_its_measure_alone_is_refused() {
    let inch = "#1001 = ( CONVERSION_BASED_UNIT('INCH',#1006) NAMED_UNIT(*) );\n";
    let typed = "#1006 = MEASURE_WITH_UNIT(LENGTH_MEASURE(25.4),#1005);\n";
    for measure in [MEASURE_1006, typed] {
        let file = replaced(&box_file(INCH), INCH_1001, inch);
        let file = replaced(&file, BASE_1005, "");
        let src = replaced(&file, MEASURE_1006, measure);
        assert_unknown_unit(&src, "INCH", measure);
    }
}

/// S1: a conversion whose only length sign is its measure's unit: no
/// dimensions, no `LENGTH_UNIT` record, an untyped `MEASURE_WITH_UNIT`
/// value, and a base that is a length (a `LENGTH_UNIT` record, or a named
/// metre) but cannot be read.
#[test]
fn a_conversion_known_as_a_length_by_its_measure_unit_alone_is_refused() {
    let inch = "#1001 = ( CONVERSION_BASED_UNIT('INCH',#1006) NAMED_UNIT(*) );\n";
    let untyped = "#1006 = MEASURE_WITH_UNIT(25.4,#1005);\n";
    for base in [
        "#1005 = ( CONTEXT_DEPENDENT_UNIT('BOLT') LENGTH_UNIT() NAMED_UNIT(*) );\n",
        "#1005 = SI_UNIT(*,.WIBBLE.,.METRE.);\n",
    ] {
        let file = replaced(&box_file(INCH), INCH_1001, inch);
        let file = replaced(&file, MEASURE_1006, untyped);
        let src = replaced(&file, BASE_1005, base);
        assert_unknown_unit(&src, "INCH", base);
    }
}

/// A plane angle conversion (a degree) beside the length unit is not a
/// length unit, whether its measure is there or not.
#[test]
fn a_degree_conversion_is_not_refused() {
    let rest = "#1081 = DIMENSIONAL_EXPONENTS(0.,0.,0.,0.,0.,0.,0.);\n\
                #1082 = ( NAMED_UNIT(*) PLANE_ANGLE_UNIT() SI_UNIT($,.RADIAN.) );\n";
    let measure =
        "#1080 = PLANE_ANGLE_MEASURE_WITH_UNIT(PLANE_ANGLE_MEASURE(0.0174532925199433),#1082);\n";
    let complex = "#1002 = ( CONVERSION_BASED_UNIT('DEGREE',#1080) NAMED_UNIT(#1081) \
                   PLANE_ANGLE_UNIT() );\n";
    let simple = "#1002 = CONVERSION_BASED_UNIT(#1081,'DEGREE',#1080);\n";
    for degree in [complex, simple] {
        for with_measure in [measure, ""] {
            let file = replaced(&box_file(INCH), RADIAN_1002, degree);
            let src = with_entities(&file, &format!("{rest}{with_measure}"));
            assert_box_reads(&src, &format!("{degree}{with_measure}"));
        }
    }
}

/// An inch `#1100` over the box files' mm unit `#1001`.
const INCH_1100: &str = "#1100 = ( CONVERSION_BASED_UNIT('INCH',#1101) LENGTH_UNIT() \
                         NAMED_UNIT(#1102) );\n\
                         #1101 = LENGTH_MEASURE_WITH_UNIT(LENGTH_MEASURE(25.4),#1001);\n\
                         #1102 = DIMENSIONAL_EXPONENTS(1.,0.,0.,0.,0.,0.,0.);\n";

/// The mm box whose context lists `listed` and holds `entities` too.
fn mm_box_listing(listed: &str, entities: &str) -> String {
    let file = replaced(&box_file(MM), LISTED, listed);
    with_entities(&file, entities)
}

/// S2: one context lists the millimetre and the inch. The first was taken
/// and the other ignored, in either order.
#[test]
fn a_context_listing_two_length_units_is_refused() {
    // Just outside the factor tolerance: 1.0001 mm is not the millimetre.
    let outside = "#1100 = ( CONVERSION_BASED_UNIT('MILLIMETRE',#1101) LENGTH_UNIT() \
                   NAMED_UNIT(#1102) );\n\
                   #1101 = LENGTH_MEASURE_WITH_UNIT(LENGTH_MEASURE(1.0001),#1001);\n\
                   #1102 = DIMENSIONAL_EXPONENTS(1.,0.,0.,0.,0.,0.,0.);\n";
    for (listed, units, names) in [
        (
            "GLOBAL_UNIT_ASSIGNED_CONTEXT((#1001,#1100,#1002,#1003))",
            INCH_1100,
            "millimetre and INCH",
        ),
        (
            "GLOBAL_UNIT_ASSIGNED_CONTEXT((#1100,#1001,#1002,#1003))",
            INCH_1100,
            "INCH and millimetre",
        ),
        (
            "GLOBAL_UNIT_ASSIGNED_CONTEXT((#1001,#1100,#1002,#1003))",
            outside,
            "millimetre and MILLIMETRE",
        ),
    ] {
        assert_unknown_unit(&mm_box_listing(listed, units), names, names);
    }
}

/// Two length units of one context within the factor tolerance are one.
#[test]
fn a_context_listing_two_near_equal_length_units_is_read() {
    let near = "#1100 = ( CONVERSION_BASED_UNIT('MILLIMETRE',#1101) LENGTH_UNIT() \
                NAMED_UNIT(#1102) );\n\
                #1101 = LENGTH_MEASURE_WITH_UNIT(LENGTH_MEASURE(1.000001),#1001);\n\
                #1102 = DIMENSIONAL_EXPONENTS(1.,0.,0.,0.,0.,0.,0.);\n";
    let listed = "GLOBAL_UNIT_ASSIGNED_CONTEXT((#1001,#1100,#1002,#1003))";
    assert_box_reads(&mm_box_listing(listed, near), "near-equal units");
}

/// S3: an SI metre whose prefix argument is missing read as a plain metre
/// (or, simple and without a `LENGTH_UNIT` record, as no unit).
#[test]
fn an_si_metre_without_its_prefix_argument_is_refused() {
    for written in [
        "#1001 = ( LENGTH_UNIT() NAMED_UNIT(*) SI_UNIT(.METRE.) );\n",
        "#1001 = ( NAMED_UNIT(*) SI_UNIT(.METRE.) );\n",
        "#1001 = SI_UNIT(.METRE.);\n",
        "#1001 = SI_UNIT(*,.METRE.);\n",
    ] {
        let src = replaced(&box_file(METRE), METRE_1001, written);
        assert_unknown_unit(&src, "SI_UNIT(", written);
    }
}

/// S4: a conversion without a `LENGTH_UNIT` record whose measure is in the
/// unit itself, simple and complex. It counted as no unit and the box read
/// as mm.
#[test]
fn a_conversion_without_a_length_unit_record_that_is_its_own_base_is_refused() {
    let measure = "#1006 = LENGTH_MEASURE_WITH_UNIT(LENGTH_MEASURE(2.),#1001);\n";
    for loop_unit in [
        "#1001 = CONVERSION_BASED_UNIT(#1007,'LOOP',#1006);\n",
        "#1001 = ( CONVERSION_BASED_UNIT('LOOP',#1006) NAMED_UNIT(#1007) );\n",
    ] {
        let file = replaced(&box_file(MM), MM_1001, loop_unit);
        let src = with_entities(&file, &format!("#1007 = {LENGTH_DIMENSIONS};\n{measure}"));
        assert_unknown_unit(&src, "LOOP", loop_unit);
    }
}

/// S4: two conversions without `LENGTH_UNIT` records, each the base of the
/// other's measure.
#[test]
fn two_conversions_that_are_each_others_base_are_refused() {
    let chain = format!(
        "#1001 = CONVERSION_BASED_UNIT(#1007,'LOOP_A',#1006);\n\
         #1006 = LENGTH_MEASURE_WITH_UNIT(LENGTH_MEASURE(2.),#1100);\n\
         #1100 = CONVERSION_BASED_UNIT(#1007,'LOOP_B',#1101);\n\
         #1101 = LENGTH_MEASURE_WITH_UNIT(LENGTH_MEASURE(3.),#1001);\n\
         #1007 = {LENGTH_DIMENSIONS};\n"
    );
    let src = replaced(&box_file(MM), MM_1001, &chain);
    assert_unknown_unit(&src, "LOOP_A", "a two-unit loop");
}

/// S4: a self-referring conversion listed after a readable millimetre in
/// one context. The millimetre was taken and the loop ignored.
#[test]
fn a_conversion_that_is_its_own_base_beside_a_millimetre_is_refused() {
    let loop_unit = "#1100 = ( CONVERSION_BASED_UNIT('LOOP',#1101) LENGTH_UNIT() \
                     NAMED_UNIT(*) );\n\
                     #1101 = LENGTH_MEASURE_WITH_UNIT(LENGTH_MEASURE(2.),#1100);\n";
    let listed = "GLOBAL_UNIT_ASSIGNED_CONTEXT((#1001,#1100,#1002,#1003))";
    assert_unknown_unit(&mm_box_listing(listed, loop_unit), "LOOP", "beside mm");
}

/// S5: a metre without a `LENGTH_UNIT` record and with an unknown prefix
/// counted as no unit, so the box read as mm.
#[test]
fn a_metre_without_a_length_unit_record_and_an_unknown_prefix_is_refused() {
    for written in [
        "#1001 = SI_UNIT(*,.WIBBLE.,.METRE.);\n",
        "#1001 = ( NAMED_UNIT(*) SI_UNIT(.WIBBLE.,.METRE.) );\n",
    ] {
        let src = replaced(&box_file(MM), MM_1001, written);
        assert_unknown_unit(&src, "SI_UNIT(.WIBBLE.,.METRE.)", written);
    }
}
