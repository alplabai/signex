//! #4383 review item 3: the one rule the app and `signex-batch` read to
//! take a project font file's faces for board strings, and to pick one.

use std::sync::Arc;

use signex_types::image_asset::content_hash;

use super::*;

const ROBOTO: &[u8] = include_bytes!("../../signex-app/assets/fonts/Roboto-Regular.ttf");

fn hashed() -> String {
    format!("assets/fonts/{}.ttf", content_hash(ROBOTO))
}

fn wanted(family: &str) -> FaceWanted {
    FaceWanted {
        family: family.into(),
        bold: false,
        italic: false,
    }
}

#[test]
fn probe_a_plain_string_is_drawn_in_the_regular_weight() {
    let regular: &[u8] = include_bytes!("../../signex-app/assets/fonts/JetBrainsMono-Regular.ttf");
    let medium: &[u8] = include_bytes!("../../signex-app/assets/fonts/JetBrainsMono-Medium.ttf");
    let name = |b: &[u8]| format!("assets/fonts/{}.ttf", content_hash(b));
    let regular_faces = project_faces(&name(regular), Arc::new(regular.to_vec()));
    let medium_faces = project_faces(&name(medium), Arc::new(medium.to_vec()));
    let listed = vec![listed_family("JetBrains Mono")];
    let files = [&regular_faces, &medium_faces].map(|faces| ListedFile {
        faces,
        listed: &listed,
    });
    let FaceLookup::Ready(face) = project_face_lookup(files, &wanted("jetbrains mono")) else {
        panic!("a face");
    };
    assert_eq!(face.id(), regular_faces[0].face.id(), "Regular is drawn");
}

#[test]
fn a_file_named_by_its_hash_gives_its_face_with_the_names_it_registers() {
    let faces = project_faces(&hashed(), Arc::new(ROBOTO.to_vec()));

    assert_eq!(faces.len(), 1);
    assert!(faces[0].families.contains(&"roboto".to_string()));
    assert_eq!(faces[0].face.id().index, 0);
}

/// A bold string takes the face nearest 700: Medium over Regular, in
/// whichever order the files come.
#[test]
fn a_bold_string_takes_the_weight_nearest_bold() {
    let regular: &[u8] = include_bytes!("../../signex-app/assets/fonts/JetBrainsMono-Regular.ttf");
    let medium: &[u8] = include_bytes!("../../signex-app/assets/fonts/JetBrainsMono-Medium.ttf");
    let name = |b: &[u8]| format!("assets/fonts/{}.ttf", content_hash(b));
    let regular_faces = project_faces(&name(regular), Arc::new(regular.to_vec()));
    let medium_faces = project_faces(&name(medium), Arc::new(medium.to_vec()));
    let listed = vec![listed_family("JetBrains Mono")];
    let bold = FaceWanted {
        bold: true,
        ..wanted("jetbrains mono")
    };
    for order in [
        [&regular_faces, &medium_faces],
        [&medium_faces, &regular_faces],
    ] {
        let files = order.map(|faces| ListedFile {
            faces,
            listed: &listed,
        });
        let FaceLookup::Ready(face) = project_face_lookup(files, &bold) else {
            panic!("a face");
        };
        assert_eq!(face.id(), medium_faces[0].face.id());
    }
}

#[test]
fn a_file_not_named_by_its_hash_gives_none() {
    let faces = project_faces("assets/fonts/renamed.ttf", Arc::new(ROBOTO.to_vec()));
    assert!(faces.is_empty());
}

/// A crafted collection header counting u32::MAX faces in a 12-byte file,
/// named by its hash, gives no face and never reaches the font parser
/// (whose range checks it would break).
#[test]
fn a_collection_counting_more_faces_than_it_holds_gives_none() {
    let crafted: [u8; 12] = [
        0x74, 0x74, 0x63, 0x66, 0x00, 0x01, 0x00, 0x00, 0xFF, 0xFF, 0xFF, 0xFF,
    ];
    let path = format!("assets/fonts/{}.ttc", content_hash(&crafted));
    assert!(project_faces(&path, Arc::new(crafted.to_vec())).is_empty());
}

#[test]
fn a_face_is_picked_only_for_a_family_the_project_lists_for_its_file() {
    let faces = project_faces(&hashed(), Arc::new(ROBOTO.to_vec()));
    let listed = vec![listed_family(" Roboto ")];
    let other = vec![listed_family("Other Sans")];

    let found = project_face_lookup(
        [ListedFile {
            faces: &faces,
            listed: &listed,
        }],
        &wanted("roboto"),
    );
    assert!(matches!(found, FaceLookup::Ready(_)));

    // Listed under a name the file does not register: not drawn from.
    let wrong = project_face_lookup(
        [ListedFile {
            faces: &faces,
            listed: &other,
        }],
        &wanted("other sans"),
    );
    assert!(matches!(wrong, FaceLookup::Missing));

    // A family the project does not list for the file.
    let unlisted = project_face_lookup(
        [ListedFile {
            faces: &faces,
            listed: &other,
        }],
        &wanted("roboto"),
    );
    assert!(matches!(unlisted, FaceLookup::Missing));
}

#[test]
fn the_order_files_are_found_in_decides_nothing() {
    let face_in = |file: &str| ProjectFace {
        families: vec!["roboto".into()],
        face: FaceBytes::checked(file, Arc::new(ROBOTO.to_vec()), 0).expect("a font"),
    };
    let (a, b) = (
        vec![face_in("assets/fonts/a.ttf")],
        vec![face_in("assets/fonts/b.ttf")],
    );
    let listed = vec![listed_family("Roboto")];
    let both = |first: &[ProjectFace], second: &[ProjectFace]| {
        let found = project_face_lookup(
            [
                ListedFile {
                    faces: first,
                    listed: &listed,
                },
                ListedFile {
                    faces: second,
                    listed: &listed,
                },
            ],
            &wanted("roboto"),
        );
        match found {
            FaceLookup::Ready(face) => face.id().clone(),
            _ => panic!("not found"),
        }
    };
    assert_eq!(both(&a, &b), both(&b, &a));
}
