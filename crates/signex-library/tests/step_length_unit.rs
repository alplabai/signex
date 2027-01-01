//! The height DRC measures of a STEP model does not depend on the length
//! unit the file is written in.

use signex_3d_model_importer::step::p21::parse_to_meshes;
use signex_drc::BodyModel;
use signex_library::footprint_model::{AttachedModel, FootprintModel, ModelMesh, body_model};

/// The length unit entities of `#len`, and mm per unit.
fn length_unit(unit: &str) -> (String, f64) {
    match unit {
        "mm" => (
            "#101 = ( LENGTH_UNIT() NAMED_UNIT(*) SI_UNIT(.MILLI.,.METRE.) );\n".to_owned(),
            1.0,
        ),
        "metre" => (
            "#101 = ( LENGTH_UNIT() NAMED_UNIT(*) SI_UNIT($,.METRE.) );\n".to_owned(),
            1000.0,
        ),
        "inch" => (
            "#101 = ( CONVERSION_BASED_UNIT('INCH',#106) LENGTH_UNIT() NAMED_UNIT(#107) );\n\
             #106 = LENGTH_MEASURE_WITH_UNIT(LENGTH_MEASURE(25.4),#105);\n\
             #105 = ( LENGTH_UNIT() NAMED_UNIT(*) SI_UNIT(.MILLI.,.METRE.) );\n\
             #107 = DIMENSIONAL_EXPONENTS(1.,0.,0.,0.,0.,0.,0.);\n"
                .to_owned(),
            25.4,
        ),
        // A conversion based unit whose measure is not in the file.
        "foot" => (
            "#101 = ( CONVERSION_BASED_UNIT('FOOT',#106) LENGTH_UNIT() NAMED_UNIT(#107) );\n\
             #107 = DIMENSIONAL_EXPONENTS(1.,0.,0.,0.,0.,0.,0.);\n"
                .to_owned(),
            304.8,
        ),
        other => panic!("no unit {other}"),
    }
}

/// A 1 x 2 x 3 mm box written in `unit`: six POLY_LOOP faces, a closed
/// shell, a manifold solid and an advanced B-rep shape representation.
fn box_file(unit: &str) -> String {
    let (length, mm) = length_unit(unit);
    let mut src = String::from("DATA;\n");
    for c in 0..8u32 {
        let p = [1.0, 2.0, 3.0]
            .iter()
            .enumerate()
            .map(|(d, size)| if (c >> d) & 1 == 1 { size / mm } else { 0.0 });
        let p: Vec<String> = p.map(|v: f64| format!("{v:?}")).collect();
        src += &format!("#{} = CARTESIAN_POINT('',({}));\n", c + 1, p.join(","));
    }
    let quads = [
        [0, 1, 3, 2],
        [4, 5, 7, 6],
        [0, 1, 5, 4],
        [2, 3, 7, 6],
        [0, 2, 6, 4],
        [1, 3, 7, 5],
    ];
    let mut faces = Vec::new();
    for (k, quad) in quads.iter().enumerate() {
        let refs: Vec<String> = quad.iter().map(|i| format!("#{}", i + 1)).collect();
        src += &format!("#{} = POLY_LOOP('',({}));\n", 11 + k, refs.join(","));
        src += &format!("#{} = FACE_OUTER_BOUND('',#{},.T.);\n", 21 + k, 11 + k);
        src += &format!("#{} = ADVANCED_FACE('',(#{}),#49,.T.);\n", 31 + k, 21 + k);
        faces.push(format!("#{}", 31 + k));
    }
    src += &format!(
        "#40 = CLOSED_SHELL('',({}));\n#41 = MANIFOLD_SOLID_BREP('',#40);\n\
         #42 = AXIS2_PLACEMENT_3D('',#43,$,$);\n#43 = CARTESIAN_POINT('',(0.,0.,0.));\n\
         #49 = PLANE('',#42);\n\
         #50 = ADVANCED_BREP_SHAPE_REPRESENTATION('',(#41,#42),#100);\n{length}\
         #102 = ( NAMED_UNIT(*) PLANE_ANGLE_UNIT() SI_UNIT($,.RADIAN.) );\n\
         #103 = ( NAMED_UNIT(*) SI_UNIT($,.STERADIAN.) SOLID_ANGLE_UNIT() );\n\
         #104 = UNCERTAINTY_MEASURE_WITH_UNIT(LENGTH_MEASURE(1.E-07),#101,\
         'distance_accuracy_value','confusion accuracy');\n\
         #100 = ( GEOMETRIC_REPRESENTATION_CONTEXT(3) GLOBAL_UNCERTAINTY_ASSIGNED_CONTEXT((#104)) \
         GLOBAL_UNIT_ASSIGNED_CONTEXT((#101,#102,#103)) REPRESENTATION_CONTEXT('','') );\n\
         ENDSEC;\n",
        faces.join(",")
    );
    src
}

fn attached(unit: &str) -> FootprintModel {
    let result = parse_to_meshes(&box_file(unit)).expect("parse");
    let meshes = result
        .meshes
        .into_iter()
        .map(|mesh| ModelMesh {
            positions: mesh
                .positions
                .chunks(3)
                .map(|p| [p[0], p[1], p[2]])
                .collect(),
            triangles: mesh.indices.chunks(3).map(|t| [t[0], t[1], t[2]]).collect(),
            color: mesh.color,
        })
        .collect();
    FootprintModel::Model(AttachedModel {
        meshes,
        offset_mm: [0.0; 3],
        rotation_deg: [0.0; 3],
    })
}

#[test]
fn the_drc_height_of_a_step_model_is_the_same_in_mm_inch_and_metre() {
    for unit in ["mm", "inch", "metre"] {
        let BodyModel::Points(points) = body_model(&attached(unit)) else {
            panic!("{unit}: an attached model is measured by its points");
        };
        let top = points.iter().map(|p| p[2]).fold(f64::MIN, f64::max);
        assert!((top - 3.0).abs() < 1e-4, "{unit}: top {top} mm, want 3 mm");
    }
}

/// A library under `dir` holding one footprint with the STEP `step`
/// embedded; the `.snxlib` file and the footprint's source.
#[cfg(feature = "local-git")]
fn library_with_model(
    dir: &std::path::Path,
    id: uuid::Uuid,
    step: &str,
) -> (std::path::PathBuf, signex_types::part::FootprintSourceRef) {
    use signex_library::adapters::local_git::{LibraryInitOptions, LocalGitAdapter};
    use signex_library::library_file::{FORMAT_TOKEN, LibrarySection, SnxlibManifest};
    use signex_library::manifest::{LibraryMode, UsersConfig, WorkflowConfig};
    use signex_library::{Footprint, FootprintFile};

    let manifest = SnxlibManifest {
        format: FORMAT_TOKEN.into(),
        library_id: id,
        library: LibrarySection {
            name: "L".into(),
            description: None,
            ..Default::default()
        },
        mode: LibraryMode::default(),
        workflow: WorkflowConfig::default(),
        users: UsersConfig::default(),
        classes: Vec::new(),
    };
    let lib = dir.join("L").join("L.snxlib");
    LocalGitAdapter::init(
        &lib,
        manifest,
        LibraryInitOptions {
            enable_git: false,
            use_lfs: false,
        },
    )
    .expect("library");
    let mut file = FootprintFile::from_footprint(Footprint::empty("BOX"));
    let uuid = file.footprints[0].uuid;
    file.attach_step_model(uuid, "box.step", step.as_bytes())
        .expect("attached");
    let footprints = dir.join("L").join("footprints");
    std::fs::create_dir_all(&footprints).unwrap();
    std::fs::write(
        footprints.join(format!("{uuid}.snxfpt")),
        file.to_toml_string().unwrap(),
    )
    .unwrap();
    let source = signex_types::part::FootprintSourceRef {
        library: id,
        footprint: uuid,
        version: "1.0.0".into(),
    };
    (lib, source)
}

/// A placed part from `source` with a stored height of `height_mm`.
#[cfg(feature = "local-git")]
fn placed_part(
    source: signex_types::part::FootprintSourceRef,
    height_mm: f64,
) -> signex_types::pcb::Footprint {
    let mut part = signex_types::pcb::Footprint {
        uuid: uuid::Uuid::from_u128(1000),
        reference: "U1".into(),
        value: String::new(),
        footprint_id: String::new(),
        position: signex_types::pcb::Point::new(0.0, 0.0),
        rotation: 0.0,
        layer: "TopCopper".into(),
        locked: false,
        pads: Vec::new(),
        graphics: Vec::new(),
        cutouts: Vec::new(),
        keepouts: Vec::new(),
        properties: Vec::new(),
        schematic_link: None,
        library_ref: Some(source),
        component: Default::default(),
        unknown: Default::default(),
        unknown_columns: Default::default(),
    };
    part.component.height_mm = height_mm;
    part
}

/// A model refused for its length unit is an unread model: Messages and the
/// DRC note name it, and DRC measures the part by its stored height (or not
/// at all without one), never by an empty or zero-height model.
#[cfg(feature = "local-git")]
#[test]
fn a_model_refused_for_its_length_unit_never_counts_as_zero_height() {
    use signex_drc::{HeightSource, part_body};
    use signex_library::footprint_model::{LibraryRoot, body_models, read_footprint_models};

    let dir = tempfile::tempdir().unwrap();
    let id = uuid::Uuid::from_u128(7);
    let (lib, source) = library_with_model(dir.path(), id, &box_file("foot"));
    let read = read_footprint_models(
        std::slice::from_ref(&source),
        &[LibraryRoot::known(id, lib)],
        None,
    );
    assert!(read.models.is_empty(), "the model is refused");
    assert_eq!(read.failures.len(), 1, "{:?}", read.failures);
    assert!(read.failures[0].1.contains("FOOT"), "{:?}", read.failures);

    let (models, unread) = body_models(&read);
    assert!(!models.contains_key(&source), "no body for a refused model");
    assert_eq!(unread.len(), 1, "the DRC run notes the unread model");

    let body = part_body(&placed_part(source.clone(), 5.0), &models)
        .expect("measured")
        .expect("a body from the stored height");
    assert_eq!(body.source, HeightSource::Stored);
    assert_eq!(body.top_nm, 5_000_000);

    let none = part_body(&placed_part(source, 0.0), &models).expect("measured");
    assert!(none.is_none(), "no stored height: not checked, not 0 mm");
}
