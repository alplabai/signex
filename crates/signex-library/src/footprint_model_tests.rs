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
