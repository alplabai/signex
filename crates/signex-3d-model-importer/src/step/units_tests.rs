//! A STEP model's points are read in the length unit of the representation
//! context its faces hang off, and given in mm.

use super::p21::{StepMeshResult, parse_to_meshes};

/// A length unit as files write it.
#[derive(Clone, Copy, Debug)]
enum Unit {
    Millimetre,
    Centimetre,
    Metre,
    Inch,
    /// A conversion based unit whose measure is not in the file.
    Foot,
    /// An SI prefix no table holds.
    Picometre,
}

impl Unit {
    /// mm per unit; what a written value is divided by.
    fn mm(self) -> f64 {
        match self {
            Unit::Millimetre => 1.0,
            Unit::Centimetre => 10.0,
            Unit::Metre => 1000.0,
            Unit::Inch => 25.4,
            Unit::Foot => 304.8,
            Unit::Picometre => 1e-9,
        }
    }
}

/// The geometric representation context `#ctx` with its units, numbered
/// `ctx + 1` up.
fn context(ctx: u32, unit: Unit) -> String {
    let (len, ang, sol, unc, mm, measure, dim) =
        (ctx + 1, ctx + 2, ctx + 3, ctx + 4, ctx + 5, ctx + 6, ctx + 7);
    let length = match unit {
        Unit::Millimetre => format!("#{len} = ( LENGTH_UNIT() NAMED_UNIT(*) SI_UNIT(.MILLI.,.METRE.) );\n"),
        Unit::Centimetre => format!("#{len} = ( LENGTH_UNIT() NAMED_UNIT(*) SI_UNIT(.CENTI.,.METRE.) );\n"),
        Unit::Metre => format!("#{len} = ( LENGTH_UNIT() NAMED_UNIT(*) SI_UNIT($,.METRE.) );\n"),
        Unit::Picometre => format!("#{len} = ( LENGTH_UNIT() NAMED_UNIT(*) SI_UNIT(.PICO.,.METRE.) );\n"),
        Unit::Inch => format!(
            "#{len} = ( CONVERSION_BASED_UNIT('INCH',#{measure}) LENGTH_UNIT() NAMED_UNIT(#{dim}) );\n\
             #{measure} = LENGTH_MEASURE_WITH_UNIT(LENGTH_MEASURE(25.4),#{mm});\n\
             #{mm} = ( LENGTH_UNIT() NAMED_UNIT(*) SI_UNIT(.MILLI.,.METRE.) );\n\
             #{dim} = DIMENSIONAL_EXPONENTS(1.,0.,0.,0.,0.,0.,0.);\n"
        ),
        Unit::Foot => format!(
            "#{len} = ( CONVERSION_BASED_UNIT('FOOT',#{measure}) LENGTH_UNIT() NAMED_UNIT(#{dim}) );\n\
             #{dim} = DIMENSIONAL_EXPONENTS(1.,0.,0.,0.,0.,0.,0.);\n"
        ),
    };
    format!(
        "{length}#{ang} = ( NAMED_UNIT(*) PLANE_ANGLE_UNIT() SI_UNIT($,.RADIAN.) );\n\
         #{sol} = ( NAMED_UNIT(*) SI_UNIT($,.STERADIAN.) SOLID_ANGLE_UNIT() );\n\
         #{unc} = UNCERTAINTY_MEASURE_WITH_UNIT(LENGTH_MEASURE(1.E-07),#{len},\
         'distance_accuracy_value','confusion accuracy');\n\
         #{ctx} = ( GEOMETRIC_REPRESENTATION_CONTEXT(3) GLOBAL_UNCERTAINTY_ASSIGNED_CONTEXT((#{unc})) \
         GLOBAL_UNIT_ASSIGNED_CONTEXT((#{len},#{ang},#{sol})) REPRESENTATION_CONTEXT('','') );\n"
    )
}

/// The corners of a box at `origin` (mm), `size` (mm), corner `c` at bit 0
/// = x, bit 1 = y, bit 2 = z.
fn corners(origin: [f64; 3], size: [f64; 3]) -> Vec<[f64; 3]> {
    (0..8)
        .map(|c| {
            [0usize, 1, 2].map(|d| origin[d] + if (c >> d) & 1 == 1 { size[d] } else { 0.0 })
        })
        .collect()
}

/// The six faces of a box, as corner indices around each.
const BOX_FACES: [[usize; 4]; 6] = [
    [0, 1, 3, 2],
    [4, 5, 7, 6],
    [0, 1, 5, 4],
    [2, 3, 7, 6],
    [0, 2, 6, 4],
    [1, 3, 7, 5],
];

/// Points (mm, written in `unit`) and `faces` as POLY_LOOP faces numbered
/// from `base`; returns the entities and the face ids.
fn faces(base: u32, points: &[[f64; 3]], quads: &[[usize; 4]], unit: Unit) -> (String, Vec<u32>) {
    let mut src = String::new();
    for (k, p) in points.iter().enumerate() {
        let [x, y, z] = p.map(|v| v / unit.mm());
        src += &format!("#{} = CARTESIAN_POINT('',({x:?},{y:?},{z:?}));\n", base + 1 + k as u32);
    }
    let mut ids = Vec::new();
    for (k, face) in quads.iter().enumerate() {
        let k = k as u32;
        let refs: Vec<String> = face.iter().map(|i| format!("#{}", base + 1 + *i as u32)).collect();
        let (lp, bound, id) = (base + 11 + k, base + 21 + k, base + 31 + k);
        src += &format!("#{lp} = POLY_LOOP('',({}));\n", refs.join(","));
        src += &format!("#{bound} = FACE_OUTER_BOUND('',#{lp},.T.);\n");
        src += &format!("#{id} = ADVANCED_FACE('',(#{bound}),#{},.T.);\n", base + 49);
        ids.push(id);
    }
    src += &format!("#{} = PLANE('',#{});\n", base + 49, base + 42);
    src += &format!("#{} = CARTESIAN_POINT('',(0.,0.,0.));\n", base + 43);
    src += &format!("#{} = AXIS2_PLACEMENT_3D('',#{},$,$);\n", base + 42, base + 43);
    (src, ids)
}

fn refs(ids: &[u32]) -> String {
    ids.iter().map(|i| format!("#{i}")).collect::<Vec<_>>().join(",")
}

/// A 1 x 2 x 3 mm box written in `unit` as a closed shell, a manifold solid
/// and an advanced B-rep shape representation over `#1000`.
fn box_file(unit: Unit) -> String {
    let (body, ids) = faces(0, &corners([0.0; 3], [1.0, 2.0, 3.0]), &BOX_FACES, unit);
    format!(
        "DATA;\n{body}#40 = CLOSED_SHELL('',({}));\n#41 = MANIFOLD_SOLID_BREP('',#40);\n\
         #50 = ADVANCED_BREP_SHAPE_REPRESENTATION('',(#41,#42),#1000);\n{}ENDSEC;\n",
        refs(&ids),
        context(1000, unit)
    )
}

fn points(result: &StepMeshResult) -> Vec<[f64; 3]> {
    result
        .meshes
        .iter()
        .flat_map(|m| m.positions.chunks(3))
        .map(|p| [f64::from(p[0]), f64::from(p[1]), f64::from(p[2])])
        .collect()
}

/// max - min per axis.
fn extents(result: &StepMeshResult) -> [f64; 3] {
    let pts = points(result);
    [0, 1, 2].map(|d| {
        let max = pts.iter().map(|p| p[d]).fold(f64::MIN, f64::max);
        let min = pts.iter().map(|p| p[d]).fold(f64::MAX, f64::min);
        max - min
    })
}

fn assert_close(got: [f64; 3], want: [f64; 3], what: &str) {
    for d in 0..3 {
        let err = (got[d] - want[d]).abs() / want[d].abs().max(1e-12);
        assert!(err < 1e-4, "{what}: extents {got:?}, want {want:?}");
    }
}

#[test]
fn a_box_reads_the_same_in_mm_inch_metre_and_centimetre() {
    for unit in [Unit::Millimetre, Unit::Inch, Unit::Metre, Unit::Centimetre] {
        let result = parse_to_meshes(&box_file(unit)).expect("parse");
        assert_close(extents(&result), [1.0, 2.0, 3.0], &format!("{unit:?}"));
    }
}

#[test]
fn a_file_without_a_length_unit_is_read_as_mm() {
    let (body, ids) = faces(0, &corners([0.0; 3], [1.0, 2.0, 3.0]), &BOX_FACES, Unit::Millimetre);
    // A context with no unit, and faces no representation reaches.
    let src = format!(
        "DATA;\n{body}#40 = CLOSED_SHELL('',({}));\n#41 = MANIFOLD_SOLID_BREP('',#40);\n\
         #50 = ADVANCED_BREP_SHAPE_REPRESENTATION('',(#41,#42),#1000);\n\
         #1000 = ( GEOMETRIC_REPRESENTATION_CONTEXT(3) REPRESENTATION_CONTEXT('','') );\nENDSEC;\n",
        refs(&ids)
    );
    let result = parse_to_meshes(&src).expect("parse");
    assert_close(extents(&result), [1.0, 2.0, 3.0], "unit-less context");
    let (bare, _) = faces(0, &corners([0.0; 3], [1.0, 2.0, 3.0]), &BOX_FACES, Unit::Millimetre);
    let result = parse_to_meshes(&format!("DATA;\n{bare}ENDSEC;\n")).expect("parse");
    assert_close(extents(&result), [1.0, 2.0, 3.0], "no representation");
}

/// One 1 x 2 mm rectangle at x = `x0` mm in its own shell, surface model
/// and representation over its own context in `unit`.
fn rectangle_part(base: u32, x0: f64, unit: Unit) -> String {
    let (body, ids) = faces(
        base,
        &corners([x0, 0.0, 0.0], [1.0, 2.0, 0.0]),
        &BOX_FACES[..1],
        unit,
    );
    let ctx = base + 1000;
    format!(
        "{body}#{s} = OPEN_SHELL('',({f}));\n#{m} = SHELL_BASED_SURFACE_MODEL('',(#{s}));\n\
         #{r} = MANIFOLD_SURFACE_SHAPE_REPRESENTATION('',(#{m},#{a}),#{ctx});\n{c}",
        s = base + 40,
        m = base + 41,
        r = base + 50,
        a = base + 42,
        f = refs(&ids),
        c = context(ctx, unit)
    )
}

#[test]
fn a_model_whose_parts_use_different_units_scales_each_part() {
    let src = format!(
        "DATA;\n{}{}ENDSEC;\n",
        rectangle_part(0, 0.0, Unit::Millimetre),
        rectangle_part(10_000, 10.0, Unit::Inch)
    );
    let result = parse_to_meshes(&src).expect("parse");
    let pts = points(&result);
    let max_x = pts.iter().map(|p| p[0]).fold(f64::MIN, f64::max);
    let max_y = pts.iter().map(|p| p[1]).fold(f64::MIN, f64::max);
    assert!((max_x - 11.0).abs() < 1e-3, "inch part right edge {max_x}");
    assert!((max_y - 2.0).abs() < 1e-4, "both parts 2 mm tall, got {max_y}");
    assert!(
        pts.iter().any(|p| (p[0] - 10.0).abs() < 1e-3),
        "inch part left edge at 10 mm: {pts:?}"
    );
    assert!(
        pts.iter().any(|p| (p[0] - 1.0).abs() < 1e-4),
        "mm part right edge at 1 mm: {pts:?}"
    );
}

#[test]
fn a_face_reached_in_two_length_units_is_refused() {
    let (body, ids) = faces(0, &corners([0.0; 3], [1.0, 2.0, 3.0]), &BOX_FACES, Unit::Millimetre);
    let src = format!(
        "DATA;\n{body}#40 = CLOSED_SHELL('',({}));\n#41 = MANIFOLD_SOLID_BREP('',#40);\n\
         #50 = ADVANCED_BREP_SHAPE_REPRESENTATION('',(#41,#42),#1000);\n\
         #51 = ADVANCED_BREP_SHAPE_REPRESENTATION('',(#41,#42),#2000);\n{}{}ENDSEC;\n",
        refs(&ids),
        context(1000, Unit::Millimetre),
        context(2000, Unit::Inch)
    );
    let err = parse_to_meshes(&src).expect_err("two units for one face");
    let text = err.to_string();
    assert!(text.contains("two length units"), "{text}");
    assert!(text.contains("INCH"), "{text}");
}

#[test]
fn an_unknown_length_unit_is_refused_with_its_name() {
    for (unit, name) in [(Unit::Foot, "FOOT"), (Unit::Picometre, "picometre")] {
        let err = parse_to_meshes(&box_file(unit)).expect_err("unknown unit");
        let text = err.to_string();
        assert!(text.contains(name), "{unit:?}: {text}");
    }
}
