//! The read of the frame template folders (#3510): the project's and the
//! libraries' `templates/frames`, the menu groups, a bad file said and the
//! others kept, and an id kept once (Project, Library, Built-in).

use std::path::{Path, PathBuf};

use signex_output::template::{Template, TemplateId, all_builtin_ids, emit_template, load_builtin};
use signex_types::reuse::ReuseKind;

use super::listing::read_frame_templates;
use super::sync::problem_line;
use super::{FrameListing, FrameProblem, FrameRoot, SheetTemplates, TemplateOrigin, menu_groups};
use crate::panels::PageTemplateGroupKind;

/// A template like the built-in `iso_a3_portrait`, under `id` and `name`.
pub(super) fn template(id: &str, name: &str) -> Template {
    let base = TemplateId::from("iso_a3_portrait");
    let mut template = load_builtin(&base).expect("built-in");
    template.id = TemplateId::from(id);
    template.display_name = name.to_string();
    template
}

/// Write `template` as `<stem>.snxsht` in the frames folder under `root`.
fn write(root: &Path, stem: &str, template: &Template) -> PathBuf {
    let text = emit_template(template).expect("a template writes");
    write_text(root, stem, &text)
}

fn write_text(root: &Path, stem: &str, text: &str) -> PathBuf {
    let folder = ReuseKind::FrameTemplate.folder(root);
    std::fs::create_dir_all(&folder).expect("frames folder");
    let file = folder.join(format!("{stem}.snxsht"));
    std::fs::write(&file, text).expect("template file");
    file
}

fn project(dir: &Path) -> FrameRoot {
    FrameRoot {
        origin: TemplateOrigin::Project,
        dir: dir.to_path_buf(),
    }
}

fn library(name: &str, dir: &Path) -> FrameRoot {
    FrameRoot {
        origin: TemplateOrigin::Library(name.to_string()),
        dir: dir.to_path_buf(),
    }
}

fn ids(listing: &FrameListing) -> Vec<(&str, TemplateOrigin)> {
    (listing.templates.iter())
        .map(|user| (user.template.id.0.as_str(), user.origin.clone()))
        .collect()
}

fn group_kinds(listing: &FrameListing) -> Vec<(PageTemplateGroupKind, Vec<String>)> {
    menu_groups(&listing.templates)
        .into_iter()
        .filter(|group| group.kind != PageTemplateGroupKind::BuiltIn)
        .map(|group| {
            let ids = group.rows.into_iter().map(|row| row.id).collect();
            (group.kind, ids)
        })
        .collect()
}

#[test]
fn the_project_and_library_frames_folders_are_read_and_grouped() {
    let project_dir = tempfile::tempdir().expect("tempdir");
    let library_dir = tempfile::tempdir().expect("tempdir");
    write(project_dir.path(), "acme", &template("acme_a3", "Acme A3"));
    write(library_dir.path(), "lab", &template("lab_a3", "Lab A3"));
    // A circuit template of `templates/sheets` is not a frame template.
    let sheets = ReuseKind::SheetTemplate.folder(library_dir.path());
    std::fs::create_dir_all(&sheets).expect("sheets folder");
    std::fs::write(sheets.join("power.snxsch"), "").unwrap();

    let listing = read_frame_templates(&[
        project(project_dir.path()),
        library("Lab", library_dir.path()),
    ]);
    assert_eq!(
        ids(&listing),
        [
            ("acme_a3", TemplateOrigin::Project),
            ("lab_a3", TemplateOrigin::Library("Lab".to_string())),
        ]
    );
    assert!(listing.problems.is_empty(), "{:?}", listing.problems);
    assert_eq!(
        group_kinds(&listing),
        [
            (
                PageTemplateGroupKind::Library(None),
                vec!["lab_a3".to_string()],
            ),
            (PageTemplateGroupKind::Project, vec!["acme_a3".to_string()]),
        ]
    );
    let builtins = &menu_groups(&listing.templates)[0];
    assert_eq!(builtins.kind, PageTemplateGroupKind::BuiltIn);
    assert_eq!(
        builtins.rows.len(),
        all_builtin_ids().len(),
        "every built-in is listed"
    );
}

#[test]
fn two_libraries_with_templates_each_get_a_group_by_name() {
    let first = tempfile::tempdir().expect("tempdir");
    let second = tempfile::tempdir().expect("tempdir");
    write(first.path(), "a", &template("a_frame", "A"));
    write(second.path(), "b", &template("b_frame", "B"));
    let listing = read_frame_templates(&[
        library("Alpha", first.path()),
        library("Beta", second.path()),
    ]);
    assert_eq!(
        group_kinds(&listing),
        [
            (
                PageTemplateGroupKind::Library(Some("Alpha".to_string())),
                vec!["a_frame".to_string()],
            ),
            (
                PageTemplateGroupKind::Library(Some("Beta".to_string())),
                vec!["b_frame".to_string()],
            ),
        ]
    );
}

/// An empty `id` in the file falls back to the file's stem.
#[test]
fn a_template_without_an_id_takes_its_file_name() {
    let dir = tempfile::tempdir().expect("tempdir");
    write(dir.path(), "plain", &template("", "Plain"));
    let listing = read_frame_templates(&[project(dir.path())]);
    assert_eq!(ids(&listing), [("plain", TemplateOrigin::Project)]);
}

#[test]
fn a_bad_file_is_reported_and_the_others_are_kept() {
    let dir = tempfile::tempdir().expect("tempdir");
    write(dir.path(), "good", &template("good_a3", "Good"));
    let bad = write_text(dir.path(), "broken", "this is not a template");
    let listing = read_frame_templates(&[project(dir.path())]);
    assert_eq!(ids(&listing), [("good_a3", TemplateOrigin::Project)]);
    let [FrameProblem::Unreadable { file, error }] = listing.problems.as_slice() else {
        panic!("one unreadable file: {:?}", listing.problems);
    };
    assert_eq!(file, &bad);
    assert!(!error.is_empty());

    // Messages names the file and the parse error's own words.
    let en = signex_i18n::I18n::en_us();
    let line = problem_line(&en, &listing.problems[0]);
    assert!(line.contains(&bad.display().to_string()), "{line}");
    assert!(line.contains(error.as_str()), "{line}");
}

/// To confirm (Caner): an id is listed once, from the first group in the
/// order Project, Library, Built-in; Messages names the file hidden.
#[test]
fn a_duplicate_id_is_listed_once_and_the_hidden_file_is_named() {
    let project_dir = tempfile::tempdir().expect("tempdir");
    let library_dir = tempfile::tempdir().expect("tempdir");
    let kept = write(project_dir.path(), "acme", &template("acme_a3", "Project"));
    let hidden = write(library_dir.path(), "acme", &template("acme_a3", "Library"));
    let listing = read_frame_templates(&[
        project(project_dir.path()),
        library("Lab", library_dir.path()),
    ]);
    assert_eq!(ids(&listing), [("acme_a3", TemplateOrigin::Project)]);
    assert_eq!(
        listing.problems,
        [FrameProblem::Shadowed {
            hidden: hidden.display().to_string(),
            kept: kept.clone(),
            id: "acme_a3".to_string(),
        }]
    );
    let en = signex_i18n::I18n::en_us();
    let line = problem_line(&en, &listing.problems[0]);
    assert!(line.contains(&hidden.display().to_string()), "{line}");
    assert!(line.contains(&kept.display().to_string()), "{line}");
}

#[test]
fn a_user_template_hides_the_built_in_of_its_id() {
    let dir = tempfile::tempdir().expect("tempdir");
    let file = write(dir.path(), "a4", &template("iso_a4_landscape", "House A4"));
    let listing = read_frame_templates(&[project(dir.path())]);
    assert_eq!(
        listing.problems,
        [FrameProblem::Shadowed {
            hidden: "ISO A4 landscape".to_string(),
            kept: file,
            id: "iso_a4_landscape".to_string(),
        }]
    );
    let groups = menu_groups(&listing.templates);
    let builtin_ids: Vec<&str> = groups[0].rows.iter().map(|row| row.id.as_str()).collect();
    assert!(
        !builtin_ids.contains(&"iso_a4_landscape"),
        "{builtin_ids:?}"
    );
    assert_eq!(builtin_ids.len(), all_builtin_ids().len() - 1);
}

#[test]
fn a_stale_listing_is_dropped_and_a_problem_is_said_once() {
    let mut templates = SheetTemplates::default();
    let listing = FrameListing {
        templates: Vec::new(),
        problems: vec![FrameProblem::Folder("x: denied".to_string())],
    };
    let old = templates.begin_listing(Vec::new());
    let new = templates.begin_listing(Vec::new());
    assert!(templates.take_listing(old, &listing).is_none());
    let taken = templates.take_listing(new, &listing).expect("the newest");
    assert_eq!(taken.new_problems, listing.problems);
    let again = templates.begin_listing(Vec::new());
    let taken = templates.take_listing(again, &listing).expect("the newest");
    assert_eq!(taken.new_problems, Vec::new());
    assert!(templates.is_listed_for(&[]));
}

/// #3665: a listing says whether it changed the templates found, which is
/// what re-checks every open sheet's layout; the same listing again does not.
#[test]
fn a_listing_says_whether_it_changed_the_templates_found() {
    let mut templates = SheetTemplates::default();
    let listing = FrameListing {
        templates: vec![super::UserTemplate {
            origin: TemplateOrigin::Project,
            file: PathBuf::from("/p/templates/frames/mine.snxsht"),
            template: template("mine", "Mine"),
        }],
        problems: Vec::new(),
    };
    let first = templates.begin_listing(Vec::new());
    let taken = templates.take_listing(first, &listing).expect("the newest");
    assert!(taken.set_changed);
    let again = templates.begin_listing(Vec::new());
    let taken = templates.take_listing(again, &listing).expect("the newest");
    assert!(!taken.set_changed);
    let emptied = templates.begin_listing(Vec::new());
    let taken = (templates.take_listing(emptied, &FrameListing::default()))
        .expect("the newest");
    assert!(taken.set_changed);
}
