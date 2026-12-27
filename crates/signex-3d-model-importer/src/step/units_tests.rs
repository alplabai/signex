//! A STEP model's points are read in the length unit of the representation
//! context its faces hang off, and given in mm.

use super::p21::{StepMeshResult, parse_to_meshes};

/// A conversion based unit `name` of `mm` mm over the measure entity
/// `measure` (`None`: its ref points at nothing), whose unit is the entity
/// `base`. In `measure`, `#B` stands for the base's id and `#L` for the
/// unit's own.
#[derive(Clone, Copy, Debug)]
pub(super) struct Conversion {
    pub(super) name: &'static str,
    pub(super) measure: Option<&'static str>,
    pub(super) base: Option<&'static str>,
    pub(super) mm: f64,
}

/// A length unit as files write it.
#[derive(Clone, Copy, Debug)]
pub(super) enum Unit {
    /// `SI_UNIT(prefix,.METRE.)`, and mm per unit.
    Si(&'static str, f64),
    Converted(Conversion),
}

impl Unit {
    /// mm per unit; what a written value is divided by.
    pub(super) fn mm(self) -> f64 {
        match self {
            Unit::Si(_, mm) => mm,
            Unit::Converted(c) => c.mm,
        }
    }
}

pub(super) const MM: Unit = Unit::Si(".MILLI.", 1.0);
pub(super) const CM: Unit = Unit::Si(".CENTI.", 10.0);
pub(super) const METRE: Unit = Unit::Si("$", 1000.0);
pub(super) const MM_BASE: &str = "( LENGTH_UNIT() NAMED_UNIT(*) SI_UNIT(.MILLI.,.METRE.) )";
pub(super) const INCH: Unit = inch("LENGTH_MEASURE_WITH_UNIT(LENGTH_MEASURE(25.4),#B)");

/// An inch written with the measure entity `measure` over SI millimetres.
pub(super) const fn inch(measure: &'static str) -> Unit {
    Unit::Converted(Conversion {
        name: "INCH",
        measure: Some(measure),
        base: Some(MM_BASE),
        mm: 25.4,
    })
}

/// The length unit entity `#len` of `unit` and the entities it refers to,
/// numbered `len + 4` up.
fn length_entities(len: u32, unit: Unit) -> String {
    match unit {
        Unit::Si(prefix, _) => {
            format!("#{len} = ( LENGTH_UNIT() NAMED_UNIT(*) SI_UNIT({prefix},.METRE.) );\n")
        }
        Unit::Converted(c) => conversion_entities(len, c),
    }
}

/// The conversion based unit `#len` and its measure, base and dimensions.
fn conversion_entities(len: u32, c: Conversion) -> String {
    let (base, measure, dim) = (len + 4, len + 5, len + 6);
    let name = c.name;
    let mut src = format!(
        "#{len} = ( CONVERSION_BASED_UNIT('{name}',#{measure}) LENGTH_UNIT() \
         NAMED_UNIT(#{dim}) );\n#{dim} = DIMENSIONAL_EXPONENTS(1.,0.,0.,0.,0.,0.,0.);\n"
    );
    if let Some(written) = c.measure {
        let written = written
            .replace("#B", &format!("#{base}"))
            .replace("#L", &format!("#{len}"));
        src += &format!("#{measure} = {written};\n");
    }
    if let Some(written) = c.base {
        src += &format!("#{base} = {written};\n");
    }
    src
}

/// The geometric representation context `#ctx` with its units, numbered
/// `ctx + 1` up.
pub(super) fn context(ctx: u32, unit: Unit) -> String {
    context_written(ctx, &length_entities(ctx + 1, unit))
}

/// The context `#ctx` whose length unit `#ctx+1` is written in `length`.
pub(super) fn context_written(ctx: u32, length: &str) -> String {
    let (len, ang, sol, unc) = (ctx + 1, ctx + 2, ctx + 3, ctx + 4);
    format!(
        "{length}#{ang} = ( NAMED_UNIT(*) PLANE_ANGLE_UNIT() SI_UNIT($,.RADIAN.) );\n\
         #{sol} = ( NAMED_UNIT(*) SI_UNIT($,.STERADIAN.) SOLID_ANGLE_UNIT() );\n\
         #{unc} = UNCERTAINTY_MEASURE_WITH_UNIT(LENGTH_MEASURE(1.E-07),#{len},\
         'distance_accuracy_value','confusion accuracy');\n\
         #{ctx} = ( GEOMETRIC_REPRESENTATION_CONTEXT(3) \
         GLOBAL_UNCERTAINTY_ASSIGNED_CONTEXT((#{unc})) \
         GLOBAL_UNIT_ASSIGNED_CONTEXT((#{len},#{ang},#{sol})) REPRESENTATION_CONTEXT('','') );\n"
    )
}

/// The corners of a box at `origin` (mm), `size` (mm), corner `c` at bit 0
/// = x, bit 1 = y, bit 2 = z.
pub(super) fn corners(origin: [f64; 3], size: [f64; 3]) -> Vec<[f64; 3]> {
    (0..8u32)
        .map(|c| {
            let mut p = origin;
            for (d, (x, s)) in p.iter_mut().zip(size).enumerate() {
                if (c >> d) & 1 == 1 {
                    *x += s;
                }
            }
            p
        })
        .collect()
}

/// The six faces of a box, as corner indices around each.
pub(super) const BOX_FACES: [[usize; 4]; 6] = [
    [0, 1, 3, 2],
    [4, 5, 7, 6],
    [0, 1, 5, 4],
    [2, 3, 7, 6],
    [0, 2, 6, 4],
    [1, 3, 7, 5],
];

/// The size of the test box, mm.
pub(super) const BOX: [f64; 3] = [1.0, 2.0, 3.0];

/// Points (mm, written in `unit`) and `quads` as POLY_LOOP faces numbered
/// from `base`; returns the entities and the face ids.
pub(super) fn faces(
    base: u32,
    points: &[[f64; 3]],
    quads: &[[usize; 4]],
    unit: Unit,
) -> (String, Vec<u32>) {
    let mut src = String::new();
    for (k, p) in points.iter().enumerate() {
        let id = base + 1 + k as u32;
        let [x, y, z] = p.map(|v| v / unit.mm());
        src += &format!("#{id} = CARTESIAN_POINT('',({x:?},{y:?},{z:?}));\n");
    }
    let mut ids = Vec::new();
    for (k, face) in quads.iter().enumerate() {
        let k = k as u32;
        let refs: Vec<String> = face
            .iter()
            .map(|i| format!("#{}", base + 1 + *i as u32))
            .collect();
        let refs = refs.join(",");
        let (lp, bound, id, plane) = (base + 11 + k, base + 21 + k, base + 31 + k, base + 49);
        src += &format!("#{lp} = POLY_LOOP('',({refs}));\n");
        src += &format!("#{bound} = FACE_OUTER_BOUND('',#{lp},.T.);\n");
        src += &format!("#{id} = ADVANCED_FACE('',(#{bound}),#{plane},.T.);\n");
        ids.push(id);
    }
    let (plane, axis, origin) = (base + 49, base + 42, base + 43);
    src += &format!("#{plane} = PLANE('',#{axis});\n");
    src += &format!("#{origin} = CARTESIAN_POINT('',(0.,0.,0.));\n");
    src += &format!("#{axis} = AXIS2_PLACEMENT_3D('',#{origin},$,$);\n");
    (src, ids)
}

pub(super) fn refs(ids: &[u32]) -> String {
    ids.iter()
        .map(|i| format!("#{i}"))
        .collect::<Vec<_>>()
        .join(",")
}

/// The representation the box files use, over the context `#1000`.
pub(super) const BREP: &str = "ADVANCED_BREP_SHAPE_REPRESENTATION('',(#41,#42),#1000)";

/// A box of `size` mm written in `unit` as a closed shell, a manifold solid
/// and the representation `#50 = rep`, whose context `#1000` is in `unit`.
pub(super) fn box_src(unit: Unit, size: [f64; 3], rep: &str) -> String {
    let (body, ids) = faces(0, &corners([0.0; 3], size), &BOX_FACES, unit);
    let shell = refs(&ids);
    let context = context(1000, unit);
    format!(
        "DATA;\n{body}#40 = CLOSED_SHELL('',({shell}));\n#41 = MANIFOLD_SOLID_BREP('',#40);\n\
         #50 = {rep};\n{context}ENDSEC;\n"
    )
}

/// The 1 x 2 x 3 mm box written in `unit`.
pub(super) fn box_file(unit: Unit) -> String {
    box_src(unit, BOX, BREP)
}

pub(super) fn points(result: &StepMeshResult) -> Vec<[f64; 3]> {
    result
        .meshes
        .iter()
        .flat_map(|m| m.positions.chunks(3))
        .map(|p| [f64::from(p[0]), f64::from(p[1]), f64::from(p[2])])
        .collect()
}

/// max - min per axis.
pub(super) fn extents(result: &StepMeshResult) -> [f64; 3] {
    let pts = points(result);
    [0, 1, 2].map(|d| {
        let max = pts.iter().map(|p| p[d]).fold(f64::MIN, f64::max);
        let min = pts.iter().map(|p| p[d]).fold(f64::MAX, f64::min);
        max - min
    })
}

fn assert_close(got: [f64; 3], want: [f64; 3], what: &str) {
    for (g, w) in got.iter().zip(want) {
        let err = (g - w).abs() / w.abs().max(1e-12);
        assert!(err < 1e-4, "{what}: extents {got:?}, want {want:?}");
    }
}

/// `src` reads as the 1 x 2 x 3 mm box.
pub(super) fn assert_box_reads(src: &str, what: &str) {
    let result = match parse_to_meshes(src) {
        Ok(result) => result,
        Err(e) => panic!("{what}: {e}"),
    };
    assert_close(extents(&result), BOX, what);
}

/// The text of the error `src` is refused with.
pub(super) fn refusal(src: &str) -> String {
    parse_to_meshes(src).expect_err("refused").to_string()
}

#[test]
fn a_box_reads_the_same_in_mm_inch_metre_and_centimetre() {
    for (unit, what) in [(MM, "mm"), (INCH, "inch"), (METRE, "metre"), (CM, "cm")] {
        assert_box_reads(&box_file(unit), what);
    }
}

#[test]
fn every_si_prefix_of_the_metre_is_read() {
    let prefixes = [
        ("$", 1e3),
        (".EXA.", 1e21),
        (".PETA.", 1e18),
        (".TERA.", 1e15),
        (".GIGA.", 1e12),
        (".MEGA.", 1e9),
        (".KILO.", 1e6),
        (".HECTO.", 1e5),
        (".DECA.", 1e4),
        (".DECI.", 1e2),
        (".CENTI.", 1e1),
        (".MILLI.", 1.0),
        (".MICRO.", 1e-3),
        (".NANO.", 1e-6),
        (".PICO.", 1e-9),
        (".FEMTO.", 1e-12),
        (".ATTO.", 1e-15),
    ];
    for (prefix, mm) in prefixes {
        assert_box_reads(&box_file(Unit::Si(prefix, mm)), prefix);
    }
}

#[test]
fn a_file_without_a_length_unit_is_read_as_mm() {
    // A context with no unit, and faces no representation reaches.
    let (body, ids) = faces(0, &corners([0.0; 3], BOX), &BOX_FACES, MM);
    let shell = refs(&ids);
    let no_unit = format!(
        "DATA;\n{body}#40 = CLOSED_SHELL('',({shell}));\n#41 = MANIFOLD_SOLID_BREP('',#40);\n\
         #50 = {BREP};\n\
         #1000 = ( GEOMETRIC_REPRESENTATION_CONTEXT(3) REPRESENTATION_CONTEXT('','') );\n\
         ENDSEC;\n"
    );
    assert_box_reads(&no_unit, "unit-less context");
    let (bare, _) = faces(0, &corners([0.0; 3], BOX), &BOX_FACES, MM);
    assert_box_reads(&format!("DATA;\n{bare}ENDSEC;\n"), "no representation");
}

/// An mm context changes nothing: the same file with its representation
/// cut from the context gives the same meshes and the same report.
#[test]
fn an_mm_context_changes_nothing() {
    let with = box_file(MM);
    let without = with.replace(",#1000);", ",#999999);");
    assert_ne!(with, without);
    let a = parse_to_meshes(&with).expect("parse");
    let b = parse_to_meshes(&without).expect("parse");
    assert_eq!(a.meshes.len(), b.meshes.len());
    for (x, y) in a.meshes.iter().zip(&b.meshes) {
        assert_eq!(x.positions, y.positions);
        assert_eq!(x.indices, y.indices);
        assert_eq!(x.color, y.color);
    }
    assert_eq!(a.unsupported_entities, b.unsupported_entities);
}

#[test]
fn a_complex_length_measure_with_unit_is_read() {
    let unit = inch("( LENGTH_MEASURE_WITH_UNIT() MEASURE_WITH_UNIT(LENGTH_MEASURE(25.4),#B) )");
    assert_box_reads(&box_file(unit), "complex measure");
}

#[test]
fn a_positive_length_measure_is_read() {
    let unit = inch("LENGTH_MEASURE_WITH_UNIT(POSITIVE_LENGTH_MEASURE(25.4),#B)");
    assert_box_reads(&box_file(unit), "positive length measure");
}

#[test]
fn a_d_exponent_in_a_measure_is_read() {
    let unit = inch("LENGTH_MEASURE_WITH_UNIT(LENGTH_MEASURE(2.54D1),#B)");
    assert_box_reads(&box_file(unit), "2.54D1");
}

#[test]
fn a_plain_measure_with_unit_is_read() {
    for measure in [
        "MEASURE_WITH_UNIT(LENGTH_MEASURE(25.4),#B)",
        "MEASURE_WITH_UNIT(POSITIVE_LENGTH_MEASURE(25.4),#B)",
    ] {
        assert_box_reads(&box_file(inch(measure)), measure);
    }
}

#[test]
fn an_untyped_measure_value_is_read() {
    let unit = inch("LENGTH_MEASURE_WITH_UNIT(25.4,#B)");
    assert_box_reads(&box_file(unit), "untyped value");
}

#[test]
fn a_simple_si_unit_as_the_base_of_a_conversion_is_read() {
    let unit = Unit::Converted(Conversion {
        name: "INCH",
        measure: Some("LENGTH_MEASURE_WITH_UNIT(LENGTH_MEASURE(25.4),#B)"),
        base: Some("SI_UNIT(.MILLI.,.METRE.)"),
        mm: 25.4,
    });
    assert_box_reads(&box_file(unit), "simple SI base");
}

#[test]
fn a_complex_instance_split_over_lines_is_read() {
    let split = box_file(INCH)
        .replace(") ", ")\n    ")
        .replace("( ", "(\n    ");
    assert!(split.contains("(\n    CONVERSION_BASED_UNIT"), "{split}");
    assert_box_reads(&split, "split records");
}

#[test]
fn an_oriented_face_takes_its_context_unit() {
    let (body, ids) = faces(0, &corners([0.0; 3], BOX), &BOX_FACES, INCH);
    let mut oriented = String::new();
    let mut wrapped = Vec::new();
    for (k, face) in ids.iter().enumerate() {
        let id = 60 + k as u32;
        oriented += &format!("#{id} = ORIENTED_FACE('',*,#{face},.F.);\n");
        wrapped.push(id);
    }
    let shell = refs(&wrapped);
    let context = context(1000, INCH);
    let src = format!(
        "DATA;\n{body}{oriented}#40 = CLOSED_SHELL('',({shell}));\n\
         #41 = MANIFOLD_SOLID_BREP('',#40);\n#50 = {BREP};\n{context}ENDSEC;\n"
    );
    assert_box_reads(&src, "oriented faces");
}

#[test]
fn a_complex_shape_representation_takes_its_context_unit() {
    for rep in [
        "( REPRESENTATION('',(#41,#42),#1000) SHAPE_REPRESENTATION() )",
        "( ADVANCED_BREP_SHAPE_REPRESENTATION('',(#41,#42),#1000) REPRESENTATION_ITEM('') )",
    ] {
        assert_box_reads(&box_src(INCH, BOX, rep), rep);
    }
}

/// One 1 x 2 mm rectangle at x = `x0` mm in its own shell, surface model
/// and representation over its own context in `unit`.
pub(super) fn rectangle_part(base: u32, x0: f64, unit: Unit) -> String {
    let points = corners([x0, 0.0, 0.0], [1.0, 2.0, 0.0]);
    let (body, ids) = faces(base, &points, &BOX_FACES[..1], unit);
    let (s, m, r, a, ctx) = (base + 40, base + 41, base + 50, base + 42, base + 1000);
    let f = refs(&ids);
    let c = context(ctx, unit);
    format!(
        "{body}#{s} = OPEN_SHELL('',({f}));\n#{m} = SHELL_BASED_SURFACE_MODEL('',(#{s}));\n\
         #{r} = MANIFOLD_SURFACE_SHAPE_REPRESENTATION('',(#{m},#{a}),#{ctx});\n{c}"
    )
}

#[test]
fn a_model_whose_parts_use_different_units_scales_each_part() {
    let mm_part = rectangle_part(0, 0.0, MM);
    let inch_part = rectangle_part(10_000, 10.0, INCH);
    let src = format!("DATA;\n{mm_part}{inch_part}ENDSEC;\n");
    let result = parse_to_meshes(&src).expect("parse");
    let pts = points(&result);
    let max_x = pts.iter().map(|p| p[0]).fold(f64::MIN, f64::max);
    let max_y = pts.iter().map(|p| p[1]).fold(f64::MIN, f64::max);
    assert!((max_x - 11.0).abs() < 1e-3, "inch part right edge {max_x}");
    assert!(
        (max_y - 2.0).abs() < 1e-4,
        "both parts 2 mm tall, got {max_y}"
    );
    assert!(
        pts.iter().any(|p| (p[0] - 10.0).abs() < 1e-3),
        "inch part left edge at 10 mm: {pts:?}"
    );
    assert!(
        pts.iter().any(|p| (p[0] - 1.0).abs() < 1e-4),
        "mm part right edge at 1 mm: {pts:?}"
    );
}

/// The box in mm, reached by `#50` over the context `#1000` in `first` and
/// by `#51` over the context `#2000` in `second`.
pub(super) fn box_in_two_contexts(first: Unit, second: Unit) -> String {
    let (body, ids) = faces(0, &corners([0.0; 3], BOX), &BOX_FACES, MM);
    let shell = refs(&ids);
    let (a, b) = (context(1000, first), context(2000, second));
    format!(
        "DATA;\n{body}#40 = CLOSED_SHELL('',({shell}));\n#41 = MANIFOLD_SOLID_BREP('',#40);\n\
         #50 = ADVANCED_BREP_SHAPE_REPRESENTATION('',(#41,#42),#1000);\n\
         #51 = ADVANCED_BREP_SHAPE_REPRESENTATION('',(#41,#42),#2000);\n{a}{b}ENDSEC;\n"
    )
}

#[test]
fn a_face_reached_in_two_length_units_is_refused() {
    let text = refusal(&box_in_two_contexts(MM, INCH));
    assert!(text.contains("two length units"), "{text}");
    assert!(text.contains("INCH"), "{text}");
}

/// The same factor written two ways is one unit, not a disagreement.
#[test]
fn a_face_in_si_millimetres_and_in_a_millimetre_conversion_is_read() {
    let millimetre = Unit::Converted(Conversion {
        name: "MILLIMETRE",
        measure: Some("LENGTH_MEASURE_WITH_UNIT(LENGTH_MEASURE(1.),#B)"),
        base: Some(MM_BASE),
        mm: 1.0,
    });
    assert_box_reads(&box_in_two_contexts(MM, millimetre), "mm twice");
}

#[test]
fn an_unknown_length_unit_is_refused_with_its_name() {
    let foot = Unit::Converted(Conversion {
        name: "FOOT",
        measure: None,
        base: None,
        mm: 304.8,
    });
    let cubit = Unit::Converted(Conversion {
        name: "CUBIT",
        measure: Some("DIMENSIONAL_EXPONENTS(1.,0.,0.,0.,0.,0.,0.)"),
        base: None,
        mm: 457.2,
    });
    let wibble = Unit::Si(".WIBBLE.", 1.0);
    for (unit, name) in [(foot, "FOOT"), (cubit, "CUBIT"), (wibble, "WIBBLE")] {
        let text = refusal(&box_file(unit));
        assert!(text.contains(name), "{unit:?}: {text}");
    }
}

/// A conversion unit whose measure is given in that same unit: refused, not
/// followed for ever.
#[test]
fn a_conversion_unit_that_refers_to_itself_is_refused() {
    let unit = Unit::Converted(Conversion {
        name: "LOOP",
        measure: Some("LENGTH_MEASURE_WITH_UNIT(LENGTH_MEASURE(2.),#L)"),
        base: None,
        mm: 2.0,
    });
    let text = refusal(&box_file(unit));
    assert!(text.contains("LOOP"), "{text}");
}

#[test]
fn a_point_past_the_number_range_in_mm_is_refused() {
    // 3e38 inches is in f32 range; in mm it is not.
    let src = box_src(INCH, [3e38 * 25.4, 2.0, 3.0], BREP);
    let text = refusal(&src);
    assert!(text.contains("number range"), "{text}");
}
