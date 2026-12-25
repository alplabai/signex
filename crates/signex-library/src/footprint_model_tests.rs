//! The model reader runs with no window and no session: it is handed
//! library files and finds the footprints in them.

use std::path::{Path, PathBuf};

use super::*;
use crate::adapters::local_git::{LibraryInitOptions, LocalGitAdapter};
use crate::library_file::{FORMAT_TOKEN, LibrarySection, SnxlibManifest};
use crate::manifest::{LibraryMode, UsersConfig, WorkflowConfig};
use crate::{Footprint, FootprintFile};

/// One triangle: the smallest STEP the importer tessellates.
const TRIANGLE_STEP: &str = "ISO-10303-21;
HEADER;
FILE_DESCRIPTION(('simple triangle'),'2;1');
ENDSEC;
DATA;
#1 = CARTESIAN_POINT('',(0.,0.,0.));
#2 = CARTESIAN_POINT('',(1.,0.,0.));
#3 = CARTESIAN_POINT('',(0.,1.,0.));
#10 = VERTEX_POINT('',#1);
#11 = VERTEX_POINT('',#2);
#12 = VERTEX_POINT('',#3);
#20 = POLY_LOOP('',(#10,#11,#12));
#21 = FACE_OUTER_BOUND('',#20,.T.);
#30 = ADVANCED_FACE('',(#21),#999,.T.);
ENDSEC;
END-ISO-10303-21;
";

/// A library `name` under `dir` with the id `id`, holding `file` as the
/// envelope of its footprint; the `.snxlib` file and the footprint's source.
fn library_with(
    dir: &Path,
    name: &str,
    id: Uuid,
    file: &FootprintFile,
) -> (PathBuf, FootprintSourceRef) {
    let manifest = SnxlibManifest {
        format: FORMAT_TOKEN.into(),
        library_id: id,
        library: LibrarySection {
            name: name.into(),
            description: None,
            ..Default::default()
        },
        mode: LibraryMode::default(),
        workflow: WorkflowConfig::default(),
        users: UsersConfig::default(),
        classes: Vec::new(),
    };
    let lib = dir.join(name).join(format!("{name}.snxlib"));
    LocalGitAdapter::init(
        &lib,
        manifest,
        LibraryInitOptions {
            enable_git: false,
            use_lfs: false,
        },
    )
    .expect("library");
    let footprints = dir.join(name).join("footprints");
    std::fs::create_dir_all(&footprints).unwrap();
    let uuid = file.footprints[0].uuid;
    std::fs::write(
        footprints.join(format!("{uuid}.snxfpt")),
        file.to_toml_string().unwrap(),
    )
    .unwrap();
    let source = FootprintSourceRef {
        library: id,
        footprint: uuid,
        version: "1.0.0".into(),
    };
    (lib, source)
}

fn triangle_footprint() -> FootprintFile {
    let mut file = FootprintFile::from_footprint(Footprint::empty("TRI"));
    let uuid = file.footprints[0].uuid;
    file.attach_step_model(uuid, "tri.step", TRIANGLE_STEP.as_bytes());
    file
}

/// Two coloured shapes: a VRML model whose meshes, colours and height a
/// read must keep.
const TWO_SHAPE_WRL: &str = "#VRML V2.0 utf8
Shape {
  appearance Appearance { material Material { diffuseColor 0.1 0.2 0.3 } }
  geometry IndexedFaceSet {
    coord Coordinate { point [ 0 0 0, 2 0 0, 2 1 0, 0 1 0 ] }
    coordIndex [ 0 1 2 -1, 0 2 3 -1 ]
  }
}
Shape {
  appearance Appearance { material Material { diffuseColor 0.8 0.6 0.0 } }
  geometry IndexedFaceSet {
    coord Coordinate { point [ 0 0 0, 1 0 1.5, 0 1 1.5 ] }
    coordIndex [ 0 1 2 -1 ]
  }
}
";

/// A footprint attaching `bytes` as `name` by hash only, the model left
/// to a side file (`step/<hash>.step`, as libraries before #3107 keep it).
fn side_file_footprint(name: &str, bytes: &[u8]) -> FootprintFile {
    let mut footprint = Footprint::empty("SIDE");
    footprint.step_attachment = Some(crate::StepAttachment {
        content_hash: crate::step_model_hash(bytes),
        filename: name.into(),
        offset_xyz: [0.25, 0.0, 0.5],
        rotation_xyz: [0.0, 0.0, 90.0],
    });
    FootprintFile::from_footprint(footprint)
}

/// Write `bytes` as the side file of the library `lib`.
fn write_side_file(lib: &Path, bytes: &[u8]) {
    let step = lib.parent().unwrap().join("step");
    std::fs::create_dir_all(&step).unwrap();
    let hash = crate::step_model_hash(bytes);
    std::fs::write(step.join(format!("{hash}.step")), bytes).unwrap();
}

/// The one model `source` reads as from the library `lib`; panics with
/// the failure when it is not read.
fn the_model(source: &FootprintSourceRef, lib: &Path) -> AttachedModel {
    let roots = [LibraryRoot::at(lib.to_path_buf())];
    let read = read_footprint_models(std::slice::from_ref(source), &roots, None);
    assert!(read.failures.is_empty(), "{:?}", read.failures);
    match read.models.into_iter().next() {
        Some((_, FootprintModel::Model(model))) => model,
        other => panic!("not an attached model: {other:?}"),
    }
}

/// The height DRC measures a model at: its highest point on the footprint.
fn height_of(model: &AttachedModel) -> f64 {
    match body_model(&FootprintModel::Model(model.clone())) {
        BodyModel::Points(points) => points.iter().map(|p| p[2]).fold(f64::MIN, f64::max),
        other => panic!("not points: {other:?}"),
    }
}

/// A `.wrl` side file of `bytes` reads as VRML, both shapes; a save
/// through the library embeds it in the footprint file, and from then on it
/// reads the same meshes, colours and height from there.
fn assert_side_wrl_reads_the_same_after_a_save(bytes: &[u8], id: u128) {
    let dir = tempfile::tempdir().unwrap();
    let file = side_file_footprint("part.wrl", bytes);
    let (lib, source) = library_with(dir.path(), "L", Uuid::from_u128(id), &file);
    write_side_file(&lib, bytes);
    let before = the_model(&source, &lib);
    assert_eq!(before.meshes.len(), 2);
    assert_eq!(before.meshes[1].color, [0.8, 0.6, 0.0, 1.0]);

    let adapter = LocalGitAdapter::open(&lib).expect("open");
    let mut footprint = file.footprints[0].clone();
    footprint.description = "edited".into();
    adapter.save_footprint(footprint, "edit").expect("save");
    let saved = adapter.read_footprint_file(source.footprint).unwrap();
    let embedded = saved.step_model(&saved.footprints[0]).unwrap();
    assert_eq!(embedded.as_deref(), Some(bytes), "the save embedded it");
    std::fs::remove_dir_all(lib.parent().unwrap().join("step")).unwrap();

    let after = the_model(&source, &lib);
    assert_eq!(after, before, "meshes, colours and placement");
    assert_eq!(height_of(&after), height_of(&before));
}

#[test]
fn a_side_file_vrml_model_reads_the_same_after_a_save_embeds_it() {
    assert_side_wrl_reads_the_same_after_a_save(TWO_SHAPE_WRL.as_bytes(), 11);
}

/// With no `#VRML` header the embedded copy reads by its `.wrl` name, as
/// the side file does.
#[test]
fn a_headerless_side_file_vrml_model_reads_the_same_after_a_save_embeds_it() {
    let headerless = TWO_SHAPE_WRL.strip_prefix("#VRML V2.0 utf8\n").unwrap();
    assert_side_wrl_reads_the_same_after_a_save(headerless.as_bytes(), 16);
}

/// A byte order mark before the header: the side file reads it as a stray
/// word, the embedded copy drops it; both give the same shapes.
#[test]
fn a_side_file_vrml_model_with_a_byte_order_mark_reads_the_same_after_a_save_embeds_it() {
    let marked = format!("\u{feff}{TWO_SHAPE_WRL}");
    assert_side_wrl_reads_the_same_after_a_save(marked.as_bytes(), 17);
}

/// An embedded `.wrl` whose byte order mark runs straight into its first
/// node, with no header, reads both shapes: the mark is dropped, not lexed
/// into the node's name, which would skip the node.
#[test]
fn an_embedded_vrml_model_whose_byte_order_mark_runs_into_a_node_reads_it() {
    let dir = tempfile::tempdir().unwrap();
    let headerless = TWO_SHAPE_WRL.strip_prefix("#VRML V2.0 utf8\n").unwrap();
    let marked = format!("\u{feff}{headerless}");
    let mut file = FootprintFile::from_footprint(Footprint::empty("BOM"));
    let uuid = file.footprints[0].uuid;
    file.attach_step_model(uuid, "part.wrl", marked.as_bytes());
    let (lib, source) = library_with(dir.path(), "L", Uuid::from_u128(18), &file);
    let model = the_model(&source, &lib);
    assert_eq!(model.meshes.len(), 2);
    assert_eq!(model.meshes[0].color, [0.1, 0.2, 0.3, 1.0]);
}

/// An embedded STEP reads as it always has: the meshes the STEP parser
/// gives for its text.
#[test]
fn an_embedded_step_model_reads_as_the_step_parser_gives_it() {
    let dir = tempfile::tempdir().unwrap();
    let (lib, source) = library_with(dir.path(), "L", Uuid::from_u128(12), &triangle_footprint());
    let model = the_model(&source, &lib);
    let parsed = signex_3d_model_importer::step::p21::parse_to_meshes(TRIANGLE_STEP).unwrap();
    let expected: Vec<ModelMesh> = parsed.meshes.into_iter().filter_map(model_mesh).collect();
    assert!(!expected.is_empty());
    assert_eq!(model.meshes, expected);
}

/// A broken embedded VRML is the part's failure, with the reason, not a
/// panic; the part falls back to its stored height in DRC.
#[test]
fn a_broken_embedded_vrml_model_is_a_failure_with_its_reason() {
    let dir = tempfile::tempdir().unwrap();
    let mut file = FootprintFile::from_footprint(Footprint::empty("BAD"));
    let uuid = file.footprints[0].uuid;
    let broken = b"#VRML V2.0 utf8
Shape { geometry IndexedFaceSet { coord Coordinate { point [ 0 0";
    file.attach_step_model(uuid, "bad.wrl", broken);
    let (lib, source) = library_with(dir.path(), "L", Uuid::from_u128(13), &file);
    let read = read_footprint_models(&[source], &[LibraryRoot::at(lib)], None);
    assert!(read.models.is_empty());
    assert!(
        read.failures[0].1.contains("VRML parse error"),
        "{:?}",
        read.failures
    );
    let (_, unread) = body_models(&read);
    assert_eq!(unread.len(), 1, "the unread-model note");
}

/// An embedded model has the cap a side file has: over it, it is refused
/// with the importer's message, and the same bytes within it read.
#[test]
fn an_embedded_model_over_the_read_cap_is_refused() {
    let bytes = TWO_SHAPE_WRL.as_bytes();
    let len = bytes.len() as u64;
    assert_eq!(model_meshes(bytes, "part.wrl", len).unwrap().len(), 2);
    let refused = model_meshes(bytes, "part.wrl", len - 1).unwrap_err();
    assert!(refused.contains("read cap"), "{refused}");
}

/// The bytes pick the format before the name: STEP text reads as STEP and
/// `#VRML` text as VRML under any name. Text with neither header is read
/// by its name, in any case: `.WRL` and `.vrml` read VRML, a STEP name or
/// none reads STEP.
#[test]
fn the_bytes_then_the_attached_name_pick_vrml_or_step() {
    let step = TRIANGLE_STEP.as_bytes();
    let vrml = TWO_SHAPE_WRL.as_bytes();
    let as_step = model_meshes(step, "m.step", u64::MAX).unwrap();
    let as_vrml = model_meshes(vrml, "m.wrl", u64::MAX).unwrap();
    assert_eq!(as_vrml.len(), 2);
    for name in ["m.wrl", "M.WRL", "m.vrml", "m.step", "m.stp", "m", ""] {
        let read = model_meshes(step, name, u64::MAX);
        assert_eq!(read, Ok(as_step.clone()), "STEP text as {name:?}");
        let read = model_meshes(vrml, name, u64::MAX);
        assert_eq!(read, Ok(as_vrml.clone()), "VRML text as {name:?}");
    }
    let headerless = TWO_SHAPE_WRL.strip_prefix("#VRML V2.0 utf8\n").unwrap();
    let headerless = headerless.as_bytes();
    for name in ["m.wrl", "M.WRL", "m.vrml"] {
        let read = model_meshes(headerless, name, u64::MAX);
        assert_eq!(read, Ok(as_vrml.clone()), "{name}");
    }
    for name in ["m.step", "m.stp", "m", ""] {
        assert!(
            model_meshes(headerless, name, u64::MAX).is_err(),
            "{name:?} reads STEP"
        );
    }
}

/// A STEP model attached under a `.wrl` name (read as STEP before embedded
/// VRML was read) still reads as STEP once embedded: its triangles, not an
/// empty model.
#[test]
fn step_bytes_attached_under_a_vrml_name_read_as_step() {
    let meshes = model_meshes(TRIANGLE_STEP.as_bytes(), "m.wrl", u64::MAX).unwrap();
    assert!(!meshes.is_empty());
    let parsed = signex_3d_model_importer::step::p21::parse_to_meshes(TRIANGLE_STEP).unwrap();
    let expected: Vec<ModelMesh> = parsed.meshes.into_iter().filter_map(model_mesh).collect();
    assert_eq!(meshes, expected);
}

/// VRML bytes attached under a STEP name read as VRML: both shapes.
#[test]
fn vrml_bytes_attached_under_a_step_name_read_as_vrml() {
    let meshes = model_meshes(TWO_SHAPE_WRL.as_bytes(), "m.step", u64::MAX).unwrap();
    assert_eq!(meshes.len(), 2);
    assert_eq!(meshes[1].color, [0.8, 0.6, 0.0, 1.0]);
}

/// VRML bytes attached with no name read as VRML.
#[test]
fn vrml_bytes_attached_with_no_name_read_as_vrml() {
    let meshes = model_meshes(TWO_SHAPE_WRL.as_bytes(), "", u64::MAX).unwrap();
    assert_eq!(meshes.len(), 2);
    assert_eq!(meshes[0].color, [0.1, 0.2, 0.3, 1.0]);
}

/// A VRML whose only shape is a `Box` primitive: it parses, but this
/// reader gives it no triangles.
const BOX_ONLY_WRL: &str = "#VRML V2.0 utf8
Shape {
  appearance Appearance { material Material { diffuseColor 0.8 0.6 0.0 } }
  geometry Box { size 2 1 1.5 }
}
";

/// The failure `source` from the library `lib` gives; panics when its
/// model is read.
fn the_failure(source: &FootprintSourceRef, lib: &Path) -> String {
    let roots = [LibraryRoot::at(lib.to_path_buf())];
    let read = read_footprint_models(std::slice::from_ref(source), &roots, None);
    assert!(read.models.is_empty(), "{:?}", read.models);
    let (_, unread) = body_models(&read);
    assert_eq!(unread.len(), 1, "the unread-model note");
    read.failures[0].1.clone()
}

/// An embedded VRML that gives no triangles is the part's failure, with the
/// reason, not an empty model: the part is reported and DRC falls back to
/// its stored height.
#[test]
fn an_embedded_vrml_model_with_no_geometry_is_a_failure_with_its_reason() {
    let dir = tempfile::tempdir().unwrap();
    let mut file = FootprintFile::from_footprint(Footprint::empty("BOX"));
    let uuid = file.footprints[0].uuid;
    file.attach_step_model(uuid, "box.wrl", BOX_ONLY_WRL.as_bytes());
    let (lib, source) = library_with(dir.path(), "L", Uuid::from_u128(14), &file);
    assert_eq!(the_failure(&source, &lib), NO_GEOMETRY);
}

/// A `.wrl` side file that gives no triangles still reads as an empty
/// model, as it always has.
#[test]
fn a_side_file_vrml_model_with_no_geometry_reads_as_an_empty_model() {
    let dir = tempfile::tempdir().unwrap();
    let file = side_file_footprint("box.wrl", BOX_ONLY_WRL.as_bytes());
    let (lib, source) = library_with(dir.path(), "L", Uuid::from_u128(15), &file);
    write_side_file(&lib, BOX_ONLY_WRL.as_bytes());
    assert!(the_model(&source, &lib).meshes.is_empty());
}

#[test]
fn a_model_is_read_from_a_library_whose_id_is_known() {
    let dir = tempfile::tempdir().unwrap();
    let id = Uuid::from_u128(7);
    let (lib, source) = library_with(dir.path(), "L", id, &triangle_footprint());
    let read = read_footprint_models(&[source], &[LibraryRoot::known(id, lib)], None);
    assert!(read.failures.is_empty(), "{:?}", read.failures);
    assert!(matches!(
        &read.models[0].1,
        FootprintModel::Model(m) if !m.meshes.is_empty()
    ));
}

#[test]
fn a_library_named_by_its_file_alone_is_found_by_its_id() {
    let dir = tempfile::tempdir().unwrap();
    let (other, _) = library_with(
        dir.path(),
        "Other",
        Uuid::from_u128(1),
        &FootprintFile::from_footprint(Footprint::empty("X")),
    );
    let id = Uuid::from_u128(2);
    let (lib, source) = library_with(dir.path(), "L", id, &triangle_footprint());
    let roots = [LibraryRoot::at(other), LibraryRoot::at(lib)];
    let read = read_footprint_models(&[source], &roots, None);
    assert!(read.failures.is_empty(), "{:?}", read.failures);
    assert_eq!(read.models.len(), 1);
}

#[test]
fn a_footprint_without_a_model_reads_as_its_body() {
    let dir = tempfile::tempdir().unwrap();
    let id = Uuid::from_u128(3);
    let file = FootprintFile::from_footprint(Footprint::empty("BOX"));
    let (lib, source) = library_with(dir.path(), "L", id, &file);
    let read = read_footprint_models(&[source], &[LibraryRoot::at(lib)], None);
    assert!(matches!(read.models[0].1, FootprintModel::Body(_)));
}

#[test]
fn a_file_the_host_refuses_is_not_read_and_its_part_is_a_failure() {
    let dir = tempfile::tempdir().unwrap();
    let id = Uuid::from_u128(5);
    let (lib, source) = library_with(dir.path(), "L", id, &triangle_footprint());
    let roots = [LibraryRoot::at(lib)];
    let refuse = |_: &Path, _: &Path| false;
    let read = read_footprint_models(std::slice::from_ref(&source), &roots, Some(&refuse));
    assert!(read.models.is_empty());
    assert!(
        read.failures[0].1.contains("it is not read"),
        "{:?}",
        read.failures
    );
    let allow = |_: &Path, _: &Path| true;
    let read = read_footprint_models(&[source], &roots, Some(&allow));
    assert_eq!(read.models.len(), 1);
}

#[test]
fn a_library_not_among_the_roots_is_a_failure_with_its_reason() {
    let dir = tempfile::tempdir().unwrap();
    let (_, source) = library_with(dir.path(), "L", Uuid::from_u128(4), &triangle_footprint());
    let read = read_footprint_models(&[source], &[], None);
    assert!(read.models.is_empty());
    assert!(
        read.failures[0].1.contains("is not open"),
        "{:?}",
        read.failures
    );
}

#[test]
fn an_attached_model_is_placed_by_its_offset_with_y_down_the_board() {
    let model = AttachedModel {
        meshes: Vec::new(),
        offset_mm: [0.5, 0.5, 1.0],
        rotation_deg: [0.0; 3],
    };
    assert_eq!(model.point_on_footprint([1.0, 2.0, 3.0]), [1.5, -2.5, 4.0]);
}

/// An attached model is measured where the 3D view draws it: its offset
/// applied and its y turned to point down the board. (Moved here from the
/// app's `pcb_drc_bodies` with `body_model`, #3663.)
#[test]
fn a_model_is_measured_where_the_3d_view_draws_it() {
    let model = FootprintModel::Model(AttachedModel {
        meshes: vec![ModelMesh {
            positions: vec![[1.0, 2.0, 3.0]],
            triangles: Vec::new(),
            color: [1.0; 4],
        }],
        offset_mm: [0.5, 0.5, 1.0],
        rotation_deg: [0.0; 3],
    });
    assert_eq!(
        body_model(&model),
        BodyModel::Points(vec![[1.5, -2.5, 4.0]])
    );
    let body = FootprintModel::Body(BodyExtrusion {
        outline: None,
        height_mm: 2.0,
        offset_z_mm: 0.25,
        colors: None,
    });
    assert_eq!(
        body_model(&body),
        BodyModel::Extrusion {
            outline: None,
            offset_z_mm: 0.25,
            height_mm: 2.0,
        }
    );
}

/// A model read is a body; one that could not be read is the run's note,
/// worded once for the app and `signex-batch` (#3663).
#[test]
fn body_models_keys_each_model_by_its_source_and_notes_each_failure() {
    let source = FootprintSourceRef {
        library: Uuid::from_u128(1),
        footprint: Uuid::from_u128(2),
        version: "1.0.0".into(),
    };
    let body = BodyExtrusion {
        outline: None,
        height_mm: 3.0,
        offset_z_mm: 0.0,
        colors: None,
    };
    let read = ModelsRead {
        models: vec![(source.clone(), FootprintModel::Body(body))],
        failures: vec![("lib:U1".into(), "bad file".into())],
    };

    let (models, unread) = body_models(&read);

    assert_eq!(
        models.get(&source),
        Some(&BodyModel::Extrusion {
            outline: None,
            offset_z_mm: 0.0,
            height_mm: 3.0,
        })
    );
    // The catalog message with its two arguments; its en-US text is pinned
    // where it is rendered (signex-batch `board_tests.rs`).
    let note = Translatable::new(ids::DRC_MODEL_UNREAD)
        .arg("source", "lib:U1")
        .arg("why", "bad file");
    assert_eq!(unread, [note]);
}
