//! #3665: `erc` measures each sheet's layout with the helper Run ERC calls,
//! its frame read on the project's own frame templates.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use signex_erc::LayoutText;
use signex_output::template::{Template, TemplateId, emit_template};
use signex_types::schematic::{Aabb, Label, LabelType, Point, SchematicSheet};
use uuid::Uuid;

use super::erc_layouts;
use crate::testing::{MemoryFiles, shown};

/// A template `id` with a 40 mm margin, as its `.snxsht` file.
fn wide_file(id: &str) -> String {
    let mut wide = Template::standard();
    wide.id = TemplateId::from(id);
    wide.frame.border_margin_mm = 40.0;
    emit_template(&wide).expect("a built template writes")
}

fn a4(template: Option<&str>) -> SchematicSheet {
    SchematicSheet {
        paper_size: "A4".into(),
        page_template: template.map(str::to_string),
        ..SchematicSheet::default()
    }
}

#[test]
fn the_frame_is_read_on_the_projects_templates() {
    let files = MemoryFiles::new()
        .with(
            "/work/p/templates/frames/acme_wide.snxsht",
            wide_file("acme_wide"),
        )
        .with(
            "/work/p/templates/frames/copy.snxsht",
            wide_file("acme_wide"),
        );
    let sheets = HashMap::from([
        (PathBuf::from("/work/p/wide.snxsch"), a4(Some("acme_wide"))),
        (PathBuf::from("/work/p/plain.snxsch"), a4(None)),
    ]);
    let mut notes = Vec::new();

    let measured = erc_layouts(&files, Path::new("/work/p"), &sheets, &mut notes);
    let layouts = &measured.layouts;

    assert!(!measured.frames_incomplete, "every sheet's frame was found");
    assert_eq!(
        layouts[&PathBuf::from("/work/p/wide.snxsch")].inner_border,
        Some(Aabb::new(40.0, 40.0, 257.0, 170.0))
    );
    assert_eq!(
        layouts[&PathBuf::from("/work/p/plain.snxsch")].inner_border,
        Some(Aabb::new(10.0, 10.0, 287.0, 200.0)),
        "no template: the standard frame it draws"
    );
    assert_eq!(notes.len(), 1, "{notes:?}");
    assert!(
        notes[0].starts_with("ERC: frame template") && notes[0].contains("acme_wide"),
        "{notes:?}"
    );
}

/// What batch says for a sheet whose template it cannot find.
fn skipped(path: &str, id: &str) -> String {
    format!(
        "ERC: sheet {path} names frame template '{id}', which batch cannot find; \
         its border and title-block checks were skipped"
    )
}

/// A template neither the project nor the built-ins hold (an open library's
/// in the app) is not guessed: no border or title block, the rest measured,
/// and the skip is said.
#[test]
fn an_unresolved_template_leaves_only_the_frame_out() {
    let mut sheet = a4(Some("a_library_frame"));
    let label = Label::with_id(
        Uuid::from_u128(0x3665_0200),
        "SCL",
        Point::new(60.0, 40.0),
        LabelType::Net,
    );
    sheet.labels = vec![label.clone()];
    let path = PathBuf::from("/work/p/lib.snxsch");
    let sheets = HashMap::from([(path.clone(), sheet)]);
    let mut notes = Vec::new();

    let measured = erc_layouts(
        &MemoryFiles::new(),
        Path::new("/work/p"),
        &sheets,
        &mut notes,
    );
    let layouts = &measured.layouts;
    assert!(measured.frames_incomplete);

    let layout = &layouts[&path];
    assert_eq!(layout.inner_border, None);
    assert_eq!(layout.title_block, None);
    assert!(
        layout
            .text_boxes
            .contains_key(&(label.uuid, LayoutText::Label)),
        "the label is still measured"
    );
    assert_eq!(notes, [skipped("/work/p/lib.snxsch", "a_library_frame")]);
}

/// A CI run never skips the frame checks silently: each sheet whose template
/// batch cannot find (a library's, a typo, a deleted file) is named once,
/// with its template id, in path order; a sheet on a template batch knows,
/// or on none, is not.
#[test]
fn each_skipped_sheet_is_said_once_with_its_template_id() {
    let files = MemoryFiles::new().with(
        "/work/p/templates/frames/acme_wide.snxsht",
        wide_file("acme_wide"),
    );
    let sheets = HashMap::from([
        (
            PathBuf::from("/work/p/b_typo.snxsch"),
            a4(Some("acme_wdie")),
        ),
        (PathBuf::from("/work/p/a_lib.snxsch"), a4(Some("lib_frame"))),
        (PathBuf::from("/work/p/wide.snxsch"), a4(Some("acme_wide"))),
        (PathBuf::from("/work/p/plain.snxsch"), a4(None)),
    ]);
    let mut notes = Vec::new();

    erc_layouts(&files, Path::new("/work/p"), &sheets, &mut notes);

    assert_eq!(
        notes,
        [
            skipped("/work/p/a_lib.snxsch", "lib_frame"),
            skipped("/work/p/b_typo.snxsch", "acme_wdie"),
        ]
    );
}

/// #4014: a frame check skipped for a template batch cannot find leaves
/// part of the design unchecked, so the run exits 1, as Validate's ERC
/// fails on that line; with the template there, the same run exits 0.
#[test]
fn a_skipped_frame_check_exits_one() {
    use crate::args::{ErcArgs, ErcFormat, FailOn};
    use crate::exit::ExitStatus;
    use crate::project::read_project;
    use crate::testing::{project_file, sheet_file};

    let project = || {
        MemoryFiles::new()
            .with("/work/p/p.snxprj", project_file(&["root.snxsch"], None))
            .with("/work/p/root.snxsch", sheet_file(&a4(Some("acme_wide"))))
    };
    let files = project();
    let found = project().with(
        "/work/p/templates/frames/acme_wide.snxsht",
        wide_file("acme_wide"),
    );
    let args = ErcArgs {
        project: PathBuf::from("p/p.snxprj"),
        format: ErcFormat::Text,
        out: None,
        fail_on: FailOn::Error,
    };
    let run =
        |files: &MemoryFiles| super::run_erc(&args, files, read_project(files, &args.project));

    let skipped_run = run(&files);
    let found_run = run(&found);

    assert_eq!(
        skipped_run.status,
        ExitStatus::Failed,
        "{:?}",
        skipped_run.stderr
    );
    assert_eq!(
        skipped_run.stderr,
        [
            skipped(&shown("/work/p/root.snxsch"), "acme_wide"),
            "ERC: incomplete result, exit 1: the ERC did not check the whole design; \
             the lines above say what it left out"
                .to_string(),
        ]
    );
    assert_eq!(
        found_run.status,
        ExitStatus::Clean,
        "{:?}",
        found_run.stderr
    );
}

/// `erc` over `/work/p/p.snxprj`, one A4 sheet drawn on `template`, with
/// `files` added; the run's exit and standard error.
fn frame_run(
    template: &str,
    files: impl FnOnce(MemoryFiles) -> MemoryFiles,
) -> crate::outcome::Outcome {
    use crate::args::{ErcArgs, ErcFormat, FailOn};
    use crate::project::read_project;
    use crate::testing::{project_file, sheet_file};

    let files = files(
        MemoryFiles::new()
            .with("/work/p/p.snxprj", project_file(&["root.snxsch"], None))
            .with("/work/p/root.snxsch", sheet_file(&a4(Some(template)))),
    );
    let args = ErcArgs {
        project: PathBuf::from("p/p.snxprj"),
        format: ErcFormat::Text,
        out: None,
        fail_on: FailOn::Error,
    };
    super::run_erc(&args, &files, read_project(&files, &args.project))
}

/// #4014: a second template file with an id an earlier file has is not used,
/// and the sheet is still checked on the first: said, and no gap.
#[test]
fn a_duplicate_template_id_is_said_and_keeps_exit_zero() {
    let outcome = frame_run("acme_wide", |files| {
        files
            .with("/work/p/templates/frames/a.snxsht", wide_file("acme_wide"))
            .with("/work/p/templates/frames/b.snxsht", wide_file("acme_wide"))
    });

    assert_eq!(
        outcome.status,
        crate::exit::ExitStatus::Clean,
        "{:?}",
        outcome.stderr
    );
    assert_eq!(outcome.stderr.len(), 1, "{:?}", outcome.stderr);
    assert!(
        outcome.stderr[0].contains("is not used"),
        "{:?}",
        outcome.stderr
    );
}

/// The last line of an incomplete `erc` run (#4014).
const INCOMPLETE: &str = "ERC: incomplete result, exit 1: the ERC did not check the whole design; \
                          the lines above say what it left out";

/// What batch says for a sheet checked on a frame it cannot be sure of.
fn unsure(path: &str, id: &str) -> String {
    format!(
        "ERC: sheet {path} uses frame template '{id}'; batch could not read every project \
         template, so its border and title-block findings may be against the wrong frame"
    )
}

/// `outcome` exits 1, its first line has `first` in it, and it ends with
/// `tail` then `INCOMPLETE`.
fn assert_frame_gap(outcome: &crate::outcome::Outcome, first: &str, tail: &str) {
    assert_eq!(
        outcome.status,
        crate::exit::ExitStatus::Failed,
        "{:?}",
        outcome.stderr
    );
    assert!(outcome.stderr[0].contains(first), "{:?}", outcome.stderr);
    let lines = outcome.stderr.len();
    assert!(lines >= 3, "{:?}", outcome.stderr);
    assert_eq!(outcome.stderr[lines - 2], tail);
    assert_eq!(outcome.stderr[lines - 1], INCOMPLETE);
}

/// #4014: the app reads a template file's own id, so any project template
/// file batch cannot read may be the one that replaces the template a sheet
/// names, whatever its file name. Fail closed (delta review of 36119e5c3,
/// item 1, reversing this test's earlier "no gap"): the run is marked
/// incomplete and says which sheet's frame is unsure.
#[test]
fn any_unreadable_template_marks_a_named_frame_unsure() {
    let outcome = frame_run("iso_a4_landscape", |files| {
        files.with("/work/p/templates/frames/broken.snxsht", "not a template")
    });

    assert_frame_gap(
        &outcome,
        "cannot be used",
        &unsure(&shown("/work/p/root.snxsch"), "iso_a4_landscape"),
    );
}

/// #4014: a project template file may replace a built-in of the same id, as
/// in the app; one that cannot be read leaves the sheet that names that id
/// on a frame that may not be the design's, so the run exits 1.
#[test]
fn a_broken_template_shadowing_a_built_in_id_exits_one() {
    let outcome = frame_run("iso_a4_landscape", |files| {
        files.with(
            "/work/p/templates/frames/iso_a4_landscape.snxsht",
            "not a template",
        )
    });

    assert_frame_gap(
        &outcome,
        "cannot be used",
        &unsure(&shown("/work/p/root.snxsch"), "iso_a4_landscape"),
    );
}

/// #4014: a renamed copy (`acme_a4.snxsht` carrying a built-in's id) that
/// cannot be read may replace that built-in, so the run exits 1.
#[test]
fn a_broken_renamed_copy_marks_the_frame_unsure() {
    let outcome = frame_run("iso_a4_landscape", |files| {
        files.with("/work/p/templates/frames/acme_a4.snxsht", "not a template")
    });

    assert_frame_gap(
        &outcome,
        "cannot be used",
        &unsure(&shown("/work/p/root.snxsch"), "iso_a4_landscape"),
    );
}

/// #4014: a frame folder that cannot be listed leaves batch unable to know
/// whether a project file replaces the template a sheet names, built-in or
/// not, so the run fails closed and exits 1 (review of 2b4845543, I-A).
#[test]
fn an_unlistable_frame_folder_is_a_gap_for_any_named_template() {
    let folder = "/work/p/templates/frames";
    let builtin = frame_run("iso_a4_landscape", |files| files.unlistable(folder));
    let project = frame_run("acme_wide", |files| files.unlistable(folder));

    assert_frame_gap(
        &builtin,
        "cannot be listed",
        &unsure(&shown("/work/p/root.snxsch"), "iso_a4_landscape"),
    );
    assert_frame_gap(
        &project,
        "cannot be listed",
        &skipped(&shown("/work/p/root.snxsch"), "acme_wide"),
    );
}
