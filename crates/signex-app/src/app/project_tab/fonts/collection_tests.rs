//! #3453: a collection loads face by face, and only for the families the
//! project lists. Each test takes its own family tags (see `spare_font`).

use std::collections::HashSet;
use std::path::Path;

use sha2::{Digest, Sha256};
use signex_types::project::{FontEmbedding, ProjectFontFamily, ProjectFontFile};

use signex_i18n::RenderTranslatable;

use super::collection::{
    CutRefusal, FaceFile, MAX_COLLECTION_ENTRIES, MAX_FACES_PER_COLLECTION, faces_to_load,
    header_fits, is_collection, registered_families, single_face,
};
use super::load::{ProjectFontRead, ReadPlan, present_families, read_font_files};
use super::tests::{collection, spare_font};
use crate::fonts::project_fonts::{self, LoadedContent};

fn listed(name: &str, path: &str) -> ProjectFontFamily {
    ProjectFontFamily {
        family: name.into(),
        files: vec![ProjectFontFile {
            path: path.into(),
            style: String::new(),
            embedding: FontEmbedding::Installable,
            unknown: Default::default(),
        }],
        license: None,
        unknown: Default::default(),
    }
}

/// A project folder holding `bytes` as a hash-named `.ttc`, and its path.
fn folder_with(bytes: &[u8]) -> (tempfile::TempDir, String) {
    folder_with_extension(bytes, "ttc")
}

/// [`folder_with`] under another extension: Add font file keeps the
/// source's, so a collection may be stored as `.ttf`.
pub(super) fn folder_with_extension(bytes: &[u8], extension: &str) -> (tempfile::TempDir, String) {
    let dir = tempfile::tempdir().expect("a folder");
    std::fs::create_dir_all(dir.path().join("assets/fonts")).expect("fonts folder");
    let path = format!("assets/fonts/{:x}.{extension}", Sha256::digest(bytes));
    std::fs::write(dir.path().join(&path), bytes).expect("a font");
    (dir, path)
}

fn no_reserved(_: &str) -> bool {
    false
}

fn read(
    dir: &Path,
    fonts: &[ProjectFontFamily],
    loaded: &dyn Fn(&str) -> Option<LoadedContent>,
    held: &dyn Fn(&str, Option<&str>) -> bool,
) -> ProjectFontRead {
    let none = HashSet::new();
    let plan = ReadPlan {
        held_elsewhere: held,
        ..ReadPlan::new(fonts, &none, loaded)
    };
    read_font_files(dir, &plan, &no_reserved)
}

/// Whether another open project than the one in `dir` holds a family from
/// other content, as the load worker asks it.
fn held_by_other(dir: &'static Path) -> impl Fn(&str, Option<&str>) -> bool {
    move |name, content| project_fonts::registered_by_other(dir, name, content)
}

fn names_of(bytes: &[u8]) -> Vec<String> {
    let mut names: Vec<String> = registered_families(bytes)
        .expect("names within the bounds")
        .into_iter()
        .flat_map(|(_, names)| names)
        .collect();
    names.sort();
    names.dedup();
    names
}

#[test]
fn a_face_cut_from_a_collection_is_a_font_of_its_own() {
    let both = collection(&[spare_font('a'), spare_font('b')]);
    assert!(is_collection(&both));
    let second = single_face(&both, 1).expect("face 1");
    assert!(!is_collection(&second));
    let names = names_of(&second);
    assert!(names.iter().any(|name| name == "Robotb"), "{names:?}");
    assert!(!names.iter().any(|name| name == "Robota"), "{names:?}");
    assert_eq!(
        registered_families(&second)
            .expect("names within the bounds")
            .len(),
        1
    );
    assert!(single_face(&both, 2).is_none(), "no such face");
    assert!(single_face(&both[..40], 0).is_none(), "cut short");
    assert!(
        single_face(&spare_font('a'), 0).is_none(),
        "not a collection"
    );
}

/// An unlisted sibling family never reaches the font system: the one face
/// handed over names the listed family only, and the other does not resolve.
#[test]
fn a_collection_hands_over_only_the_listed_faces() {
    let both = collection(&[spare_font('c'), spare_font('d')]);
    let (dir, path) = folder_with(&both);
    let fonts = [listed("Robotc", &path)];

    let read = read(dir.path(), &fonts, &|_| None, &|_, _| false);

    assert!(read.refused.is_empty(), "{:?}", read.refused);
    assert_eq!(read.files.len(), 1, "one face, not the file");
    let face = &read.files[0];
    assert_eq!(face.file_bytes, both.len() as u64);
    assert!(!is_collection(&face.bytes));
    let held = names_of(&face.bytes);
    assert!(held.iter().any(|name| name == "Robotc"));
    assert!(
        !held.iter().any(|name| name == "Robotd"),
        "the sibling is not in what the font system gets: {held:?}"
    );
    assert_eq!(present_families(&fonts, &read), ["Robotc"]);
    let unlisted = [listed("Robotd", &path)];
    assert!(present_families(&unlisted, &read).is_empty());
}

/// Two projects each list a different family of one collection: neither is
/// refused, each loads its own face, and the first project's read afterwards
/// loads nothing again.
#[test]
fn two_projects_list_different_families_of_one_collection() {
    let both = collection(&[spare_font('e'), spare_font('f')]);
    let (dir_a, path) = folder_with(&both);
    let (dir_b, same) = folder_with(&both);
    assert_eq!(path, same);
    let (a, b) = (dir_a.path(), dir_b.path());
    let a_dir = Path::new("/collection-test/two-a");
    let b_dir = Path::new("/collection-test/two-b");
    let held = |dir: &'static Path| held_by_other(dir);

    let first = read(a, &[listed("Robote", &path)], &|_| None, &held(a_dir));
    assert_eq!(first.files.len(), 1);
    project_fonts::register_sourced(a_dir, vec![("Robote".into(), vec![path.clone()])]);
    let mut noted = first.files[0].loaded_content();
    assert_eq!(noted.bytes, both.len() as u64);

    let fonts_b = [listed("Robotf", &path)];
    let loaded = |name: &str| (name == path).then(|| noted.clone());
    let second = read(b, &fonts_b, &loaded, &held(b_dir));
    assert!(second.refused.is_empty(), "{:?}", second.refused);
    assert!(second.warnings.is_empty(), "{:?}", second.warnings.len());
    assert_eq!(second.files.len(), 1, "its own face is loaded");
    assert!(names_of(&second.files[0].bytes).contains(&"Robotf".to_string()));
    assert!(!names_of(&second.files[0].bytes).contains(&"Robote".to_string()));
    assert_eq!(present_families(&fonts_b, &second), ["Robotf"]);
    project_fonts::register_sourced(b_dir, vec![("Robotf".into(), vec![path.clone()])]);

    // Both are in the font system now; project A reads again: nothing to load.
    noted.families.extend(second.files[0].families.clone());
    noted.faces.extend(second.files[0].loaded_content().faces);
    let loaded = |name: &str| (name == path).then(|| noted.clone());
    let again = read(a, &[listed("Robote", &path)], &loaded, &held(a_dir));
    assert!(again.files.is_empty() && again.refused.is_empty());
    assert_eq!(again.kept, [path]);
    project_fonts::forget(a_dir);
    project_fonts::forget(b_dir);
}

/// A second project reading the collection before it was loaded anywhere,
/// while another project holds its sibling family, is not refused either.
#[test]
fn a_sibling_family_another_project_holds_does_not_refuse_the_file() {
    let both = collection(&[spare_font('g'), spare_font('h')]);
    let (dir, path) = folder_with(&both);
    let a_dir = Path::new("/collection-test/sibling-a");
    let b_dir = Path::new("/collection-test/sibling-b");
    project_fonts::register_sourced(a_dir, vec![("Robotg".into(), vec![path.clone()])]);
    let held = held_by_other(b_dir);

    let fonts = [listed("Roboth", &path)];
    let read = read(dir.path(), &fonts, &|_| None, &held);

    assert!(read.refused.is_empty(), "{:?}", read.refused);
    assert_eq!(read.files.len(), 1);
    assert_eq!(present_families(&fonts, &read), ["Roboth"]);
    project_fonts::forget(a_dir);
}

/// A collection of `faces` entries that all point at one table directory.
fn shared_directory(font: &[u8], faces: usize) -> Vec<u8> {
    let start = (12 + 4 * faces).next_multiple_of(4);
    let mut out = b"ttcf".to_vec();
    out.extend(0x0001_0000_u32.to_be_bytes());
    out.extend((faces as u32).to_be_bytes());
    for _ in 0..faces {
        out.extend((start as u32).to_be_bytes());
    }
    let mut moved = font.to_vec();
    let tables = usize::from(u16::from_be_bytes([moved[4], moved[5]]));
    for record in (0..tables).map(|i| 12 + 16 * i) {
        let at = &moved[record + 8..record + 12];
        let offset = u32::from_be_bytes([at[0], at[1], at[2], at[3]]) + start as u32;
        moved[record + 8..record + 12].copy_from_slice(&offset.to_be_bytes());
    }
    out.resize(start, 0);
    out.extend(moved);
    out
}

fn all_faces(bytes: &[u8], budget: u64) -> Result<Vec<FaceFile>, CutRefusal> {
    let faces = registered_families(bytes).expect("names within the bounds");
    faces_to_load(bytes.to_vec(), &faces, &|_| true, &[], budget)
}

/// Indices that point at one table directory are one face: one cut, not one
/// copy of the tables per index.
#[test]
fn faces_sharing_one_table_directory_are_cut_once() {
    let many = shared_directory(&spare_font('m'), 5);
    assert_eq!(
        registered_families(&many)
            .expect("names within the bounds")
            .len(),
        5,
        "five faces to the database"
    );
    let cut = all_faces(&many, u64::MAX).expect("cut");
    assert_eq!(cut.len(), 1, "one cut");
    assert!(names_of(&cut[0].bytes).contains(&"Robotm".to_string()));
}

#[test]
fn more_faces_than_the_limit_are_refused_with_the_too_many_notice() {
    let fonts = vec![spare_font('p'); MAX_FACES_PER_COLLECTION + 1];
    let many = collection(&fonts);
    assert_eq!(
        all_faces(&many, u64::MAX).unwrap_err(),
        CutRefusal::TooManyFaces
    );
    let at_limit = collection(&fonts[..MAX_FACES_PER_COLLECTION]);
    assert_eq!(
        all_faces(&at_limit, u64::MAX).expect("cut").len(),
        MAX_FACES_PER_COLLECTION
    );

    let (dir, path) = folder_with(&many);
    let fonts = [listed("Robotp", &path)];
    let read = read(dir.path(), &fonts, &|_| None, &|_, _| false);
    assert_eq!(read.refused, [path]);
    assert!(read.files.is_empty(), "nothing reaches the font system");
    let said = read.warnings[0].why.render_en_us();
    assert!(said.contains("at most 16"), "{said}");
    assert!(
        said.contains("font faces"),
        "the cap counts faces, not files: {said}"
    );
}

/// What is cut counts toward the project's byte budget, on top of the file
/// it came from: a budget the file fits in but its cut faces do not refuses
/// it, and a budget with room for both loads it.
#[test]
fn the_cut_faces_count_toward_the_byte_budget() {
    let font = spare_font('q');
    let both = collection(&[font.clone(), font.clone()]);
    assert_eq!(
        all_faces(&both, font.len() as u64 / 2).unwrap_err(),
        CutRefusal::OverBudget
    );
    let (dir, path) = folder_with(&both);
    let fonts = [listed("Robotq", &path)];
    let none = HashSet::new();
    let run = |max_total_bytes: u64| {
        let plan = ReadPlan {
            max_total_bytes,
            ..ReadPlan::new(&fonts, &none, &|_| None)
        };
        read_font_files(dir.path(), &plan, &no_reserved)
    };

    let tight = run(both.len() as u64 + font.len() as u64 / 2);
    assert_eq!(
        tight.refused,
        std::slice::from_ref(&path),
        "the file fits, its cuts do not"
    );
    assert!(tight.files.is_empty());
    let said = tight.warnings[0].why.render_en_us();
    assert!(said.contains("MiB"), "{said}");

    let roomy = run(both.len() as u64 + 3 * font.len() as u64);
    assert!(roomy.refused.is_empty(), "{:?}", roomy.refused);
    assert_eq!(roomy.files.len(), 2);
}

/// #3580: a collection kept from an earlier read is charged what that read
/// charged, the file and its cut faces, so a font past the budget when the
/// project opened is still past it after a font change (and one that fits
/// fits both times).
#[test]
fn a_kept_collection_charges_its_cut_faces_as_the_first_read_did() {
    let both = collection(&[spare_font('i'), spare_font('j')]);
    let other = spare_font('n');
    let (dir, path) = folder_with(&both);
    let other_path = format!("assets/fonts/{:x}.ttf", Sha256::digest(&other));
    std::fs::write(dir.path().join(&other_path), &other).expect("a font");
    let fonts = [
        listed("Roboti", &path),
        listed("Robotj", &path),
        listed("Robotn", &other_path),
    ];
    let none = HashSet::new();
    let run = |max_total_bytes: u64, loaded: &dyn Fn(&str) -> Option<LoadedContent>| {
        let plan = ReadPlan {
            max_total_bytes,
            ..ReadPlan::new(&fonts, &none, loaded)
        };
        read_font_files(dir.path(), &plan, &no_reserved)
    };
    let nothing_loaded = |_: &str| -> Option<LoadedContent> { None };

    let first = run(u64::MAX, &nothing_loaded);
    let faces: Vec<_> = (first.files.iter())
        .filter(|file| file.path == path)
        .collect();
    assert_eq!(faces.len(), 2, "both listed faces are cut");
    let cut: u64 = faces.iter().map(|face| face.cut_bytes).sum();
    assert!(cut > 0);
    // Noted as the load worker notes it once the faces are in the font system.
    for face in faces {
        project_fonts::note_loaded(&path, face.loaded_content());
    }
    let charged = both.len() as u64 + cut;

    let budget = charged + other.len() as u64;
    for (max_total_bytes, loads) in [(budget - 1, false), (budget, true)] {
        let opened = run(max_total_bytes, &nothing_loaded);
        let changed = run(max_total_bytes, &project_fonts::loaded_content);
        assert!(changed.files.iter().all(|file| file.path != path));
        assert_eq!(changed.kept, std::slice::from_ref(&path), "kept, not read");
        for (when, read) in [("open", &opened), ("font change", &changed)] {
            let other_loads = read.files.iter().any(|file| file.path == other_path);
            assert_eq!(other_loads, loads, "{when}, budget {max_total_bytes}");
        }
    }
}

/// #3580: collection bytes stored as `.ttf` (Add font file keeps the
/// source's extension) are read again for a second project's family, decided
/// on the content, not refused for lacking it.
#[test]
fn a_collection_stored_as_ttf_loads_a_second_projects_family() {
    let both = collection(&[spare_font('1'), spare_font('2')]);
    let (dir, path) = folder_with_extension(&both, "ttf");
    let a_dir = Path::new("/collection-test/ttf-a");
    let b_dir = Path::new("/collection-test/ttf-b");

    let first = read(
        dir.path(),
        &[listed("Robot1", &path)],
        &|_| None,
        &held_by_other(a_dir),
    );
    assert_eq!(first.files.len(), 1);
    project_fonts::register_sourced(a_dir, vec![("Robot1".into(), vec![path.clone()])]);
    let noted = first.files[0].loaded_content();
    let loaded = |name: &str| (name == path).then(|| noted.clone());

    let fonts_b = [listed("Robot2", &path)];
    let second = read(dir.path(), &fonts_b, &loaded, &held_by_other(b_dir));
    assert!(second.refused.is_empty(), "{:?}", second.refused);
    assert!(second.warnings.is_empty(), "{:?}", second.warnings.len());
    assert_eq!(second.files.len(), 1, "its own face is cut");
    assert!(names_of(&second.files[0].bytes).contains(&"Robot2".to_string()));
    assert_eq!(present_families(&fonts_b, &second), ["Robot2"]);
    project_fonts::forget(a_dir);
}

/// #3580: loaded faces are tracked by face, not by name: a face that shares
/// a name with a loaded one is still cut for a project listing it, and an
/// index pointing at a loaded face's table directory is that face.
#[test]
fn a_face_sharing_a_name_with_a_loaded_face_is_still_cut() {
    let both = collection(&[spare_font('3'), spare_font('4')]);
    let faces: [(usize, Vec<String>); 2] = [
        (0, vec!["Robot3".to_string(), "Shared".to_string()]),
        (1, vec!["Robot4".to_string(), "Shared".to_string()]),
    ];
    let wants_4 = |names: &[String]| names.iter().any(|name| name == "Robot4");

    let cut = faces_to_load(both.clone(), &faces, &wants_4, &[0], u64::MAX).expect("cut");
    assert_eq!(cut.len(), 1, "face 1 is not in the font system yet");
    assert_eq!(cut[0].index, 1);
    assert!(names_of(&cut[0].bytes).contains(&"Robot4".to_string()));
    let again = faces_to_load(both, &faces, &wants_4, &[1], u64::MAX).expect("cut");
    assert!(again.is_empty(), "face 1 is loaded");

    let many = shared_directory(&spare_font('5'), 3);
    let shared = registered_families(&many).expect("names within the bounds");
    let none = faces_to_load(many, &shared, &|_| true, &[0], u64::MAX).expect("cut");
    assert!(none.is_empty(), "every index is the loaded face");
}

/// #3580: a collection header counting more faces than the file can hold
/// never reaches the font database, which would allocate and parse one face
/// per count; the file is refused as unreadable.
#[test]
fn a_collection_header_counting_more_faces_than_the_file_holds_is_refused() {
    let crafted: [u8; 12] = [
        0x74, 0x74, 0x63, 0x66, 0x00, 0x01, 0x00, 0x00, 0xFF, 0xFF, 0xFF, 0xFF,
    ];
    assert!(!header_fits(&crafted));
    assert_eq!(registered_families(&crafted), Ok(Vec::new()));

    let (dir, path) = folder_with(&crafted);
    let read = read(
        dir.path(),
        &[listed("Robot6", &path)],
        &|_| None,
        &|_, _| false,
    );
    assert_eq!(read.refused, [path]);
    assert!(read.files.is_empty());
    let said = read.warnings[0].why.render_en_us();
    assert!(said.contains("not a font"), "{said}");
}

/// #3580: many entries over one table directory stay within the caps: up to
/// [`MAX_COLLECTION_ENTRIES`] they parse and cut once; one more and the file
/// is refused before the font database sees it.
#[test]
fn many_entries_over_one_table_directory_stay_within_the_caps() {
    let font = spare_font('7');
    let at_limit = shared_directory(&font, MAX_COLLECTION_ENTRIES);
    assert!(header_fits(&at_limit));
    let faces = registered_families(&at_limit).expect("names within the bounds");
    assert_eq!(faces.len(), MAX_COLLECTION_ENTRIES);
    assert_eq!(all_faces(&at_limit, u64::MAX).expect("cut").len(), 1);

    let past = shared_directory(&font, MAX_COLLECTION_ENTRIES + 1);
    assert!(!header_fits(&past));
    assert_eq!(registered_families(&past), Ok(Vec::new()));
    let (dir, path) = folder_with(&past);
    let read = read(
        dir.path(),
        &[listed("Robot7", &path)],
        &|_| None,
        &|_, _| false,
    );
    assert_eq!(read.refused, [path]);
    assert!(read.files.is_empty(), "nothing reaches the font system");
}
