//! `--out` naming the project or a sheet: refused, nothing written.

use crate::exit::ExitStatus;
use crate::outcome::run;
use crate::parse::parse;
use crate::testing::{MemoryFiles, one_part_project, project_file, sheet_file};
use signex_types::schematic::SchematicSheet;

fn command(line: &str) -> crate::args::Command {
    let words: Vec<String> = line.split_whitespace().map(String::from).collect();
    parse(&words).expect("the line parses")
}

/// Run `line` over the one-sheet project and check the refusal: exit 2, the
/// reason named, no write, and both files as they were.
fn assert_refused(line: &str) {
    let files = one_part_project(None);
    let project = files.get("/work/p/p.snxprj").expect("project");
    let sheet = files.get("/work/p/root.snxsch").expect("sheet");

    let outcome = run(&command(line), &files);

    assert_eq!(outcome.status, ExitStatus::Usage, "{line}");
    let said = outcome.stderr.join("\n");
    assert!(said.contains("refusing to replace"), "{line}: {said}");
    assert!(outcome.stdout.is_empty(), "{line}");
    assert!(files.written().is_empty(), "{line}");
    assert_eq!(files.get("/work/p/p.snxprj"), Some(project), "{line}");
    assert_eq!(files.get("/work/p/root.snxsch"), Some(sheet), "{line}");
}

#[test]
fn erc_refuses_the_project_file_as_its_out() {
    assert_refused("erc p/p.snxprj --out p/p.snxprj");
}

#[test]
fn bom_refuses_the_project_file_as_its_out() {
    assert_refused("bom p/p.snxprj --out p/p.snxprj");
}

#[test]
fn erc_refuses_a_sheet_as_its_out() {
    assert_refused("erc p/p.snxprj --out p/root.snxsch");
}

#[test]
fn bom_refuses_a_sheet_as_its_out() {
    assert_refused("bom p/p.snxprj --out p/root.snxsch");
}

#[test]
fn a_differently_spelled_path_to_the_same_file_is_refused() {
    assert_refused("erc p/p.snxprj --out ./x/../p/p.snxprj");
    assert_refused("erc p/p.snxprj --out p/x/../p.snxprj");
    assert_refused("bom p/p.snxprj --out ./p/./root.snxsch");
    assert_refused("bom p/p.snxprj --out p/sub/../root.snxsch");
    assert_refused("erc p/p.snxprj --out /work/p/p.snxprj");
}

#[test]
fn netlist_and_pdf_refuse_them_too() {
    assert_refused("netlist p/p.snxprj --out p/p.snxprj");
    assert_refused("pdf p/p.snxprj --out p/root.snxsch");
}

#[test]
fn a_sheet_reached_only_through_a_child_reference_is_protected() {
    let files = crate::testing::hier_fixture();
    let before = files.get("/work/p/stage.snxsch").expect("child sheet");

    let outcome = run(&command("erc p/hier.snxprj --out p/stage.snxsch"), &files);

    assert_eq!(outcome.status, ExitStatus::Usage);
    assert!(files.written().is_empty());
    assert_eq!(files.get("/work/p/stage.snxsch"), Some(before));
}

#[test]
fn another_file_is_still_written() {
    let files: MemoryFiles = one_part_project(None);

    let outcome = run(&command("erc p/p.snxprj --out p/report.txt"), &files);

    assert!(!outcome.stderr.join("\n").contains("refusing"));
    assert_eq!(files.written().len(), 1);
    assert!(files.get("/work/p/report.txt").is_some());
}

/// A project declaring `entry` as a page that #3638 refuses to read, with
/// the sheet it names on disk; `--out` naming that sheet is refused.
fn assert_refused_page_is_protected(entry: &str, sheet_path: &str, out: &str) {
    let files = MemoryFiles::new()
        .with(
            "/work/p/p.snxprj",
            project_file(&["root.snxsch", entry], None),
        )
        .with(
            "/work/p/root.snxsch",
            sheet_file(&SchematicSheet::default()),
        )
        .with(sheet_path, sheet_file(&SchematicSheet::default()));
    let before = files.get(sheet_path).expect("the refused sheet");

    let outcome = run(&command(&format!("erc p/p.snxprj --out {out}")), &files);

    assert_eq!(outcome.status, ExitStatus::Usage, "{out}");
    let said = outcome.stderr.join("\n");
    assert!(
        said.contains(&format!(
            "--out {} is a sheet of the project; refusing to replace it",
            std::path::Path::new(out).display()
        )),
        "{out}: {said}"
    );
    assert!(files.written().is_empty(), "{out}");
    assert_eq!(files.get(sheet_path), Some(before), "{out}");
}

#[test]
fn a_declared_page_above_the_project_folder_is_protected_though_never_read() {
    assert_refused_page_is_protected(
        "../shared/power.snxsch",
        "/work/shared/power.snxsch",
        "/work/shared/power.snxsch",
    );
    assert_refused_page_is_protected(
        "../shared/power.snxsch",
        "/work/shared/power.snxsch",
        "shared/power.snxsch",
    );
}

#[test]
fn an_absolute_declared_page_is_protected_though_never_read() {
    assert_refused_page_is_protected(
        "/home/u/lib/x.snxsch",
        "/home/u/lib/x.snxsch",
        "/home/u/lib/x.snxsch",
    );
}

#[test]
fn a_declared_page_that_climbs_past_the_root_is_protected_as_the_os_resolves_it() {
    assert_refused_page_is_protected("../../../x.snxsch", "/x.snxsch", "/x.snxsch");
    assert_refused_page_is_protected("../../../x.snxsch", "/x.snxsch", "../../../x.snxsch");
}

/// An `--out` that climbs past the root names the file the OS resolves it to.
#[test]
fn an_out_that_climbs_past_the_root_to_the_project_is_refused() {
    assert_refused("erc p/p.snxprj --out ../../../work/p/p.snxprj");
    assert_refused("erc p/p.snxprj --out ../../../work/p/root.snxsch");
}

/// The same on a Windows drive: `C:\..\x` is `C:\x`, for the project file, a
/// sheet and a refused page, and another drive's file is another file.
#[cfg(windows)]
#[test]
fn an_out_that_climbs_past_a_drive_root_is_refused() {
    let files = || {
        MemoryFiles::new()
            .with(
                r"C:\work\p\p.snxprj",
                project_file(&["root.snxsch", "../../../x.snxsch"], None),
            )
            .with(
                r"C:\work\p\root.snxsch",
                sheet_file(&SchematicSheet::default()),
            )
            .with(r"C:\x.snxsch", sheet_file(&SchematicSheet::default()))
    };
    for out in [
        r"C:\..\work\p\p.snxprj",
        r"C:\..\..\work\p\root.snxsch",
        r"C:\work\p\..\..\..\x.snxsch",
        r"C:\..\x.snxsch",
        r"C:\x.snxsch",
    ] {
        let files = files();
        let outcome = run(
            &command(&format!(r"erc C:\work\p\p.snxprj --out {out}")),
            &files,
        );
        let said = outcome.stderr.join("\n");
        assert_eq!(outcome.status, ExitStatus::Usage, "{out}: {said}");
        assert!(said.contains("refusing to replace"), "{out}: {said}");
        assert!(files.written().is_empty(), "{out}");
    }

    let files = files();
    let outcome = run(
        &command(r"erc C:\work\p\p.snxprj --out D:\..\x.snxsch"),
        &files,
    );
    // Refused as any design file is (#3767), not as the sheet `C:\x.snxsch`.
    let said = outcome.stderr.join("\n");
    assert_eq!(outcome.status, ExitStatus::Usage, "{said}");
    assert!(said.contains("is a design file"), "{said}");
    assert!(!said.contains("a sheet of the project"), "{said}");
    assert!(files.written().is_empty(), "{said}");
}

#[test]
fn a_blank_declared_page_does_not_protect_the_project_folder() {
    let files = MemoryFiles::new()
        .with(
            "/work/p/p.snxprj",
            project_file(&["root.snxsch", " "], None),
        )
        .with(
            "/work/p/root.snxsch",
            sheet_file(&SchematicSheet::default()),
        );

    let outcome = run(&command("erc p/p.snxprj --out p"), &files);

    let said = outcome.stderr.join("\n");
    assert!(!said.contains("is a sheet of the project"), "{said}");
    // The run got past the guard: the in-memory port wrote the report there.
    assert_eq!(files.written(), [std::path::PathBuf::from("/work/p")]);
}

/// Run `line` over the one-sheet project plus a design file at `/work/p/<name>`
/// and check it is refused and left as it was.
fn assert_design_file_refused(name: &str) {
    let files = one_part_project(None).with(&format!("/work/p/{name}"), b"design".to_vec());

    let outcome = run(&command(&format!("erc p/p.snxprj --out p/{name}")), &files);

    assert_eq!(outcome.status, ExitStatus::Usage, "{name}");
    let said = outcome.stderr.join("\n");
    assert!(said.contains("refusing to replace"), "{name}: {said}");
    assert!(files.written().is_empty(), "{name}");
    assert_eq!(
        files.get(&format!("/work/p/{name}")),
        Some(b"design".to_vec()),
        "{name}"
    );
}

#[test]
fn a_board_library_or_export_job_is_refused_as_out() {
    assert_design_file_refused("board.snxpcb");
    assert_design_file_refused("parts.snxlib");
    assert_design_file_refused("job.snxout");
    assert_design_file_refused("BOARD.SNXPCB");
}

#[test]
fn a_design_file_not_yet_on_disk_is_refused_as_out() {
    let files = one_part_project(None);

    let outcome = run(&command("erc p/p.snxprj --out p/new.snxpcb"), &files);

    assert_eq!(outcome.status, ExitStatus::Usage);
    assert!(files.written().is_empty());
}

#[test]
fn the_project_reached_through_a_symlinked_folder_is_refused_as_out() {
    let files = one_part_project(None).linked("/work/alias", "/work/p");
    let project = files.get("/work/p/p.snxprj").expect("project");

    let outcome = run(&command("erc p/p.snxprj --out alias/p.snxprj"), &files);

    assert_eq!(outcome.status, ExitStatus::Usage);
    assert!(files.written().is_empty());
    assert_eq!(files.get("/work/p/p.snxprj"), Some(project));
}

#[test]
fn a_sheet_reached_through_a_symlinked_folder_is_refused_as_out() {
    let files = one_part_project(None).linked("/work/alias", "/work/p");

    let outcome = run(&command("bom p/p.snxprj --out alias/root.snxsch"), &files);

    assert_eq!(outcome.status, ExitStatus::Usage);
    assert!(files.written().is_empty());
}

/// #3767: a run with `--out` reads the project file and each sheet once; the
/// guard checks the read the run then uses.
#[test]
fn a_run_with_out_reads_the_project_and_its_sheets_once() {
    for line in [
        "erc p/p.snxprj --out p/report.txt",
        "bom p/p.snxprj --out p/report.csv",
    ] {
        let files = one_part_project(None);

        run(&command(line), &files);

        let asked = files.asked_to_read();
        for path in ["/work/p/p.snxprj", "/work/p/root.snxsch"] {
            let reads = asked
                .iter()
                .filter(|asked| asked.as_path() == std::path::Path::new(path))
                .count();
            assert_eq!(reads, 1, "{line}: {path} in {asked:?}");
        }
    }
}
