//! A file without an assembly reads to the same bytes as before assemblies
//! were placed: the digests below were taken from the reader before.

use sha2::{Digest, Sha256};

use super::p21::parse_to_meshes;
use super::units_tests::{BOX, BOX_FACES, INCH, MM, box_file, context, corners, faces, refs};

/// A part as exporters write one: product, shape representation with a
/// placement, tied to its solid's representation without a transformation.
fn single_part() -> String {
    let (body, ids) = faces(0, &corners([0.5, -1.0, 2.0], BOX), &BOX_FACES, MM);
    format!(
        "DATA;\n{body}#60 = CLOSED_SHELL('',({}));\n#61 = MANIFOLD_SOLID_BREP('',#60);\n\
         #70 = ADVANCED_BREP_SHAPE_REPRESENTATION('',(#61,#80),#1000);\n\
         #80 = AXIS2_PLACEMENT_3D('',#81,#82,#83);\n#81 = CARTESIAN_POINT('',(7.,8.,9.));\n\
         #82 = DIRECTION('',(0.,1.,0.));\n#83 = DIRECTION('',(0.,0.,1.));\n\
         #90 = SHAPE_REPRESENTATION('',(#80),#1000);\n\
         #91 = SHAPE_REPRESENTATION_RELATIONSHIP('','',#90,#70);\n\
         #92 = PRODUCT('p','p','',(#9000));\n#93 = PRODUCT_DEFINITION_FORMATION('','',#92);\n\
         #94 = PRODUCT_DEFINITION('design','',#93,#9001);\n\
         #95 = PRODUCT_DEFINITION_SHAPE('','',#94);\n\
         #96 = SHAPE_DEFINITION_REPRESENTATION(#95,#90);\n{}ENDSEC;\n",
        refs(&ids),
        context(1000, MM)
    )
}

/// A part with a drawing whose `MAPPED_ITEM` sits in a draughting model,
/// not in a shape representation.
fn part_with_a_drawing() -> String {
    single_part().replace(
        "ENDSEC;",
        "#3000 = AXIS2_PLACEMENT_3D('',#81,#82,#83);\n\
         #3001 = REPRESENTATION_MAP(#3000,#70);\n\
         #3002 = AXIS2_PLACEMENT_2D('',#81,#82);\n\
         #3003 = MAPPED_ITEM('',#3001,#3002);\n\
         #3004 = DRAUGHTING_MODEL('',(#3003),#1000);\n\
         #3005 = ITEM_DEFINED_TRANSFORMATION('','',#80,#3000);\nENDSEC;",
    )
}

/// A square face with a square hole and an L face whose edges run both
/// ways, no representation.
fn faces_only() -> String {
    let mut src = String::from("DATA;\n#9 = LINE('',#1,#8);\n");
    let pts = [
        (0, 0),
        (10, 0),
        (10, 10),
        (0, 10),
        (2, 2),
        (2, 4),
        (4, 4),
        (4, 2),
    ];
    for (i, (x, y)) in pts.iter().enumerate() {
        src += &format!("#{} = CARTESIAN_POINT('',({x}.,{y}.,1.5));\n", i + 1);
    }
    src += "#20 = POLY_LOOP('',(#1,#2,#3,#4));\n#21 = POLY_LOOP('',(#5,#6,#7,#8));\n\
            #22 = FACE_OUTER_BOUND('',#20,.T.);\n#23 = FACE_BOUND('',#21,.T.);\n\
            #24 = ADVANCED_FACE('',(#22,#23),#999,.T.);\n";
    let corners = [(0, 0), (30, 0), (30, 10), (12, 10), (12, 25), (0, 25)];
    for (i, (x, y)) in corners.iter().enumerate() {
        src += &format!("#{} = CARTESIAN_POINT('',({x}.,{y}.,-3.));\n", 100 + i);
        src += &format!("#{} = VERTEX_POINT('',#{});\n", 110 + i, 100 + i);
    }
    for i in 0..6 {
        let (a, b) = (110 + i, 110 + (i + 1) % 6);
        let (from, to, flag) = if i % 2 == 0 {
            (b, a, ".F.")
        } else {
            (a, b, ".T.")
        };
        src += &format!("#{} = EDGE_CURVE('',#{from},#{to},#9,.T.);\n", 120 + i);
        src += &format!(
            "#{} = ORIENTED_EDGE('',*,*,#{},{flag});\n",
            130 + i,
            120 + i
        );
    }
    src += "#140 = EDGE_LOOP('',(#130,#131,#132,#133,#134,#135));\n\
            #141 = FACE_OUTER_BOUND('',#140,.T.);\n#142 = ADVANCED_FACE('',(#141),#999,.T.);\n\
            ENDSEC;\n";
    src
}

fn digest(src: &str) -> String {
    let result = match parse_to_meshes(src) {
        Ok(result) => result,
        Err(e) => panic!("{e}"),
    };
    let mut hash = Sha256::new();
    for mesh in &result.meshes {
        for v in &mesh.positions {
            hash.update(v.to_le_bytes());
        }
        for i in &mesh.indices {
            hash.update(i.to_le_bytes());
        }
        for c in &mesh.color {
            hash.update(c.to_le_bytes());
        }
    }
    hash.update(result.unsupported_entities.join("\n").as_bytes());
    hash.finalize().iter().map(|b| format!("{b:02x}")).collect()
}

#[test]
fn a_file_without_an_assembly_reads_to_the_same_bytes() {
    let got: Vec<String> = [
        box_file(MM),
        box_file(INCH),
        single_part(),
        part_with_a_drawing(),
        faces_only(),
    ]
    .iter()
    .map(|src| digest(src))
    .collect();
    let pinned = [
        "8e21d87fa5c42166a51a6c75c73c9c17e4d26109b0201e0272a65580790ea60f",
        "46d099ddc5a47aac2031722fbf201af1bcb11fac77a5d5aa0298897f03c02e6e",
        "71ed61c58087c3058c4a40db5887fd13386faefb01e38f4b1ebf99a180f8758d",
        "fa3d53ebbf20f7ec1e4370793dce3cf7ccacefbeedd03f06d9392042800ee9ec",
        "ef70c53b9e483c3c21c121b78bb791bc90ab2be844561a1e5cb9c8e2d1da9e0c",
    ];
    assert_eq!(got, pinned);
}
