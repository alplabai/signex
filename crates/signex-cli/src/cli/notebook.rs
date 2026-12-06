//! `signex-cli notebook <verb> --project <project> [options]` (mockup
//! rows 201 and 202): a Design Notebook command by its own name, run as
//! `run <project> <command-id> --arg ...` runs it, with the capability it
//! needs. Every option `run` takes is taken here too. The one command-line
//! front end of the Design Notebook: `generate` and `export-pdf`.

use signex_app::keymap::permission::AgentPermissionMode;

use super::{RunOptions, parse_run};

/// Whether `passed` names a mode that asks for what it does not run
/// unasked (`--mode plan` or `--mode manual`): the verb's capability is
/// then not granted for it, so the run gives the mode's own refusal (or
/// asks an attached Signex) instead of naming an `--allow` nobody typed
/// (#3320).
fn asks_for_its_writes(passed: &[String]) -> bool {
    passed.windows(2).any(|pair| {
        pair[0] == "--mode"
            && matches!(
                AgentPermissionMode::from_name(&pair[1]),
                Some(AgentPermissionMode::Plan | AgentPermissionMode::Manual)
            )
    })
}

/// A verb and the catalog command it runs.
struct Verb {
    name: &'static str,
    command: &'static str,
    /// The capabilities the command needs beyond `run`'s default.
    allow: &'static str,
    /// Operands every run of the verb passes.
    fixed: &'static [&'static str],
    /// `--flag value` options and the operand each sets.
    values: &'static [(&'static str, &'static str)],
    /// `--flag` switches, the operand each sets and to what.
    switches: &'static [(&'static str, &'static str, bool)],
    /// The answer's `status` decides the exit code: anything but `ok` is
    /// not ok (`generate --fail-on`).
    status_exit: bool,
}

/// Every notebook verb.
const VERBS: &[Verb] = &[
    Verb {
        name: "export-pdf",
        command: "export_notebook_pdf",
        allow: "export",
        fixed: &[],
        values: &[
            ("--out", "path"),
            ("--notebook", "notebook"),
            ("--pages", "pages"),
            ("--paper", "paper"),
            ("--variant", "variant"),
            ("--annotations", "annotations"),
            ("--stale", "stale"),
        ],
        switches: &[
            ("--overwrite", "overwrite", true),
            ("--no-title-block", "title_block", false),
            ("--no-contents", "contents", false),
            ("--no-bookmarks", "bookmarks", false),
            // Print block source (#3522); --python-source is its old name.
            ("--print-block-source", "block_source", true),
            ("--python-source", "python_source", true),
        ],
        status_exit: false,
    },
    // Mockup row 201: the design report into
    // notebook/generated/design-report.snxnbk, never over one that is there
    // without --force.
    Verb {
        name: "generate",
        command: "generate_design_notebook",
        allow: "save",
        fixed: &["save=true"],
        values: &[
            ("--sections", "sections"),
            ("--variant", "variant"),
            ("--template", "template"),
            ("--document", "document_number"),
            ("--revision", "revision"),
            ("--checks", "checks"),
            ("--fail-on", "fail_on"),
        ],
        switches: &[("--force", "update", true)],
        status_exit: true,
    },
];

/// The verbs, for the usage error.
fn verb_names() -> String {
    VERBS
        .iter()
        .map(|verb| verb.name)
        .collect::<Vec<_>>()
        .join(", ")
}

/// `notebook <verb> ...` as the run it stands for.
pub(super) fn parse(mut args: impl Iterator<Item = String>) -> Result<RunOptions, String> {
    let name = args
        .next()
        .ok_or_else(|| format!("`notebook` needs a verb: {}", verb_names()))?;
    let verb = VERBS.iter().find(|verb| verb.name == name).ok_or_else(|| {
        format!(
            "unknown notebook verb `{name}`; the verbs are {}",
            verb_names()
        )
    })?;
    let mut project: Option<String> = None;
    let mut operands: Vec<String> = Vec::new();
    let mut passed: Vec<String> = Vec::new();
    while let Some(arg) = args.next() {
        let mut value = |flag: &str| args.next().ok_or_else(|| format!("{flag} needs a value"));
        if arg == "--project" {
            project = Some(value("--project")?);
        } else if arg == "--json" {
            // Every answer is a JSON line already.
        } else if let Some((flag, operand)) = verb.values.iter().find(|(flag, _)| *flag == arg) {
            operands.push(format!("{operand}={}", value(flag)?));
        } else if let Some((_, operand, on)) = verb.switches.iter().find(|(flag, ..)| *flag == arg)
        {
            operands.push(format!("{operand}={on}"));
        } else if !arg.starts_with("--") && project.is_none() {
            project = Some(arg);
        } else {
            passed.push(arg);
        }
    }
    let project = project.ok_or("`notebook` needs the project: --project <file>.snxprj")?;
    let mut run = vec![project.clone(), verb.command.to_string()];
    run.extend(["--arg".to_string(), format!("document={project}")]);
    let fixed = verb.fixed.iter().map(ToString::to_string);
    for operand in fixed.chain(operands) {
        run.extend(["--arg".to_string(), operand]);
    }
    if !asks_for_its_writes(&passed) {
        run.extend(["--allow".to_string(), verb.allow.to_string()]);
    }
    run.extend(passed);
    let mut options = parse_run(run.into_iter())?;
    options.status_exit = verb.status_exit;
    Ok(options)
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use super::*;
    use crate::cli::{Invocation, Route};
    use signex_app::keymap::capability::Capability;

    fn notebook(args: &[&str]) -> Result<RunOptions, String> {
        match super::super::parse(
            std::iter::once("notebook")
                .chain(args.iter().copied())
                .map(String::from),
        )? {
            Invocation::Run(options) => Ok(options),
            other => Err(format!("not a run: {other:?}")),
        }
    }

    #[test]
    fn export_pdf_runs_the_export_command_with_the_export_capability() {
        let options = notebook(&[
            "export-pdf",
            "--project",
            "buck-3v3.snxprj",
            "--notebook",
            "generated/design-report",
            "--json",
        ])
        .expect("parses");
        assert_eq!(options.project, std::path::PathBuf::from("buck-3v3.snxprj"));
        assert_eq!(
            options.single,
            Some((
                "export_notebook_pdf".to_string(),
                vec![
                    "document=buck-3v3.snxprj".to_string(),
                    "notebook=generated/design-report".to_string(),
                ]
            ))
        );
        let want = BTreeSet::from([Capability::Read, Capability::Edit, Capability::Export]);
        assert_eq!(options.capabilities, want);
        assert!(
            !options.capabilities.contains(&Capability::Save),
            "nothing else is written"
        );
    }

    /// M4 of the 2026-11-27 security review: the export alone does not hold
    /// `run-cells`, so it runs no Python cell; naming it is the only way.
    #[test]
    fn export_pdf_runs_cells_only_when_run_cells_is_named() {
        let plain = notebook(&["export-pdf", "--project", "p.snxprj"]).expect("parses");
        assert!(!plain.capabilities.contains(&Capability::RunCells));
        let named = notebook(&[
            "export-pdf",
            "--project",
            "p.snxprj",
            "--allow",
            "run-cells",
        ])
        .expect("parses");
        assert!(named.capabilities.contains(&Capability::RunCells));
        assert!(named.capabilities.contains(&Capability::Export));
    }

    #[test]
    fn the_settings_become_operands_and_run_options_pass_through() {
        let options = notebook(&[
            "export-pdf",
            "p.snxprj",
            "--out",
            "/tmp/nb.pdf",
            "--pages",
            "3-7",
            "--stale",
            "fail",
            "--no-bookmarks",
            "--python-source",
            "--headless",
            "--allow-path",
            "/tmp",
        ])
        .expect("parses");
        let (_, operands) = options.single.expect("one command");
        assert_eq!(
            operands,
            [
                "document=p.snxprj",
                "path=/tmp/nb.pdf",
                "pages=3-7",
                "stale=fail",
                "bookmarks=false",
                "python_source=true",
            ]
        );
        assert_eq!(options.route, Route::Headless);
        assert_eq!(options.allow_paths, [std::path::PathBuf::from("/tmp")]);
    }

    /// #3522, Q-N6: --print-block-source is the option's name; the old
    /// --python-source above is still read.
    #[test]
    fn print_block_source_becomes_its_operand() {
        let options =
            notebook(&["export-pdf", "p.snxprj", "--print-block-source"]).expect("parses");
        let (_, operands) = options.single.expect("one command");
        assert_eq!(operands, ["document=p.snxprj", "block_source=true"]);
    }

    #[test]
    fn a_bad_notebook_line_says_what_is_wrong() {
        for (args, wanted) in [
            (&[][..], "needs a verb: export-pdf"),
            (&["publish"], "unknown notebook verb `publish`"),
            (&["export-pdf"], "needs the project"),
            (&["export-pdf", "p.snxprj", "--out"], "--out needs a value"),
            (
                &["export-pdf", "p.snxprj", "--frob"],
                "unknown option `--frob`",
            ),
        ] {
            let err = notebook(args).unwrap_err();
            assert!(err.contains(wanted), "{args:?}: {err}");
        }
    }

    /// Mockup row 201: `notebook generate --project <file>.snxprj --json`
    /// saves the design report, with the save capability and nothing more,
    /// and its exit follows the summary's status.
    #[test]
    fn generate_runs_the_generate_command_saving_with_the_save_capability() {
        let options =
            notebook(&["generate", "--project", "buck-3v3.snxprj", "--json"]).expect("parses");
        assert_eq!(
            options.single,
            Some((
                "generate_design_notebook".to_string(),
                vec![
                    "document=buck-3v3.snxprj".to_string(),
                    "save=true".to_string(),
                ]
            ))
        );
        let want = BTreeSet::from([Capability::Read, Capability::Edit, Capability::Save]);
        assert_eq!(options.capabilities, want);
        assert!(options.status_exit, "--fail-on decides the exit");
        let export = notebook(&["export-pdf", "p.snxprj"]).expect("parses");
        assert!(!export.status_exit);
    }

    #[test]
    fn the_generate_options_become_the_commands_operands() {
        let options = notebook(&[
            "generate",
            "--project",
            "/p/buck.snxprj",
            "--force",
            "--fail-on",
            "requirements",
            "--sections",
            "summary,checks",
            "--document",
            "DN-0043",
            "--revision",
            "A",
            "--checks",
            "last",
            "--variant",
            "Lite",
            "--template",
            "design-report-a4",
        ])
        .expect("parses");
        let (_, operands) = options.single.expect("one command");
        assert_eq!(
            operands,
            [
                "document=/p/buck.snxprj",
                "save=true",
                "update=true",
                "fail_on=requirements",
                "sections=summary,checks",
                "document_number=DN-0043",
                "revision=A",
                "checks=last",
                "variant=Lite",
                "template=design-report-a4",
            ]
        );
        for (args, wanted) in [
            (&["generate", "--json"][..], "needs the project"),
            (&["generate", "p", "--revision"], "--revision needs a value"),
            (&["generate", "p", "--bogus"], "unknown option `--bogus`"),
        ] {
            let err = notebook(args).unwrap_err();
            assert!(err.contains(wanted), "{args:?}: {err}");
        }
    }

    /// #3320: `--mode plan|manual` takes the verb without granting its
    /// capability, so the run is the mode's own (reads only, refused or
    /// asked at the command), never an error about an `--allow` nobody
    /// typed. Auto-edit and full-auto still get the verb's capability.
    #[test]
    fn a_mode_that_asks_takes_the_verb_without_its_capability() {
        for (verb, needed) in [
            ("export-pdf", Capability::Export),
            ("generate", Capability::Save),
        ] {
            for mode in ["plan", "manual"] {
                let options = notebook(&[verb, "--project", "p.snxprj", "--mode", mode])
                    .unwrap_or_else(|e| panic!("{verb} --mode {mode}: {e}"));
                assert_eq!(options.mode.name(), mode);
                assert_eq!(
                    options.capabilities,
                    BTreeSet::from([Capability::Read]),
                    "{verb} --mode {mode}"
                );
            }
            for mode in ["auto-edit", "full-auto"] {
                let options = notebook(&[verb, "--project", "p.snxprj", "--mode", mode])
                    .unwrap_or_else(|e| panic!("{verb} --mode {mode}: {e}"));
                assert!(
                    options.capabilities.contains(&needed),
                    "{verb} --mode {mode}: {:?}",
                    options.capabilities
                );
            }
        }
    }

    /// An `--allow` the person typed with `--mode plan` is still refused,
    /// naming their own flag.
    #[test]
    fn a_typed_allow_with_mode_plan_is_still_refused() {
        let err = notebook(&[
            "export-pdf",
            "--project",
            "p.snxprj",
            "--mode",
            "plan",
            "--allow",
            "export",
        ])
        .unwrap_err();
        assert!(err.contains("--mode plan"), "{err}");
        assert!(err.contains("--allow export"), "{err}");
    }
}
