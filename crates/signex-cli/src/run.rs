//! The `run` subcommand (#1923): read commands, print one result line each.
//! The commands run in a Signex that has the project open (#1924), or in a
//! headless session booted here (#1923) that holds the project for the run.

use std::io::{BufRead, Write};
use std::path::PathBuf;

use signex_app::config_root::set_config_root_override;
use signex_app::diagnostics;
use signex_app::fonts::catalog::{FontSet, install_before_boot};
use signex_app::headless::InstalledCommands;

use crate::attach::Attached;
use crate::channel::Connection;
use crate::cli::RunOptions;
use crate::confine::canonical;
use crate::input::{Line, read_line};
use crate::policy::Policy;
use crate::protocol::{Request, ResultLine, parse_request, request_from_args};
use crate::route::{Placement, place};
use crate::session::Session;
use signex_commands::AppCommandId;
use signex_commands::capability::Capability;
use signex_commands::catalog::{CommandMetadata, metadata_for};

/// `--dry-run`: `request` with `dry_run=true`, or why it cannot be one: only a
/// command with a `dry_run` operand can promise to change nothing. A read-only
/// query and `open_document` (it opens a sheet, changes none) run as given.
/// `runner` says what the command is.
fn with_dry_run(
    mut request: Request,
    dry_run: bool,
    runner: &impl Runner,
) -> Result<Request, String> {
    if !dry_run {
        return Ok(request);
    }
    let command = AppCommandId::new(request.id.as_str()).ok();
    let is_query = command.as_ref().is_some_and(|id| runner.is_query(id));
    if request.id == "open_document" || is_query {
        return Ok(request);
    }
    let takes_it = command
        .and_then(|id| runner.row(&id))
        .is_some_and(|meta| meta.operands.iter().any(|op| op.name == "dry_run"));
    if !takes_it {
        return Err(format!(
            "--dry-run needs a command with a `dry_run` operand; `{}` has none, so it would change the document",
            request.id
        ));
    }
    request.operands.retain(|(name, _)| name != "dry_run");
    request.operands.push(("dry_run".into(), "true".into()));
    Ok(request)
}

/// Whether the answer of `line` says `"status": "ok"`.
fn answer_status_ok(line: &ResultLine) -> bool {
    line.data
        .as_ref()
        .and_then(|data| data.get("status"))
        .is_some_and(|status| status == "ok")
}

/// What a finished run did.
#[derive(Debug)]
pub struct RunReport {
    /// Command lines read.
    pub commands: u64,
    /// Lines whose status was not ok.
    pub not_ok: u64,
    /// Typed timing sources a headless run ended with unwritten (#3579): the
    /// run exits 1 when there is any.
    pub unwritten_drafts: u64,
    /// The lines naming them that `main` prints on standard error: set only
    /// when the log level hid the app's own warning line, so each is said
    /// once (`unwritten_lines_to_print`).
    pub unwritten_lines: Vec<String>,
}

impl RunReport {
    /// Whether the run exits 0: every line ok and nothing typed left
    /// unwritten.
    #[must_use]
    pub fn is_ok(&self) -> bool {
        self.not_ok == 0 && self.unwritten_drafts == 0
    }
}

/// Where the commands of a run go, and what it knows of each.
trait Runner {
    /// The catalog row of `command`, when this runner has one.
    fn row(&self, command: &AppCommandId) -> Option<&'static CommandMetadata>;
    fn is_query(&self, command: &AppCommandId) -> bool;
    fn execute(&mut self, seq: u64, request: &Request, raw: &str) -> ResultLine;
    fn reject(&self, seq: u64, raw: &str, reason: String) -> ResultLine;
}

impl Runner for Session {
    fn row(&self, command: &AppCommandId) -> Option<&'static CommandMetadata> {
        Session::row(self, command)
    }
    fn is_query(&self, command: &AppCommandId) -> bool {
        Session::is_query(self, command)
    }
    fn execute(&mut self, seq: u64, request: &Request, raw: &str) -> ResultLine {
        Session::execute(self, seq, request, raw)
    }
    fn reject(&self, seq: u64, raw: &str, reason: String) -> ResultLine {
        Session::reject(self, seq, raw, reason)
    }
}

/// An attached run with the built-in commands, all it knows: the window's app
/// is not here to ask.
struct AttachedRun {
    run: Attached,
    built_in: InstalledCommands,
}

impl Runner for AttachedRun {
    fn row(&self, command: &AppCommandId) -> Option<&'static CommandMetadata> {
        metadata_for(command)
    }
    fn is_query(&self, command: &AppCommandId) -> bool {
        self.built_in.is_query(command)
    }
    fn execute(&mut self, seq: u64, request: &Request, _raw: &str) -> ResultLine {
        self.run.execute(seq, request)
    }
    fn reject(&self, seq: u64, _raw: &str, reason: String) -> ResultLine {
        self.run.reject(seq, reason)
    }
}

/// Run `options` once per process. A headless run sets up what is
/// process-wide (the config root override, the font set, the logger) here.
/// Result lines go to `out`.
pub fn run(
    options: RunOptions,
    input: &mut impl BufRead,
    out: &mut impl Write,
) -> Result<RunReport, String> {
    let project = canonical(&options.project)
        .map_err(|error| format!("{}: {error}", options.project.display()))?;
    let size = std::fs::metadata(&project)
        .map_err(|error| format!("{}: {error}", project.display()))?
        .len();
    if !project.is_file() || size > options.limits.max_file_bytes {
        return Err(format!(
            "{} is not a project file within --max-file-bytes",
            project.display()
        ));
    }
    let allow_paths = options
        .allow_paths
        .iter()
        .map(|dir| {
            canonical(dir)
                .ok()
                .filter(|resolved| resolved.is_dir())
                .ok_or_else(|| format!("--allow-path {} is not a folder", dir.display()))
        })
        .collect::<Result<Vec<PathBuf>, _>>()?;
    let policy = Policy {
        mode: options.mode,
        capabilities: options.capabilities.clone(),
        allow_paths,
        limits: options.limits,
    };
    let run_id = uuid::Uuid::now_v7().to_string();

    // The hold lives to the end of the run, however it ends.
    match place(options.route, &project)? {
        Placement::Attach { lease, app } => {
            if !options.trust_origins.is_empty() {
                return Err(
                    "--trust-origin applies to a headless run; a running Signex uses the \
                            origins its person confirmed"
                        .into(),
                );
            }
            if options.rules.is_some() {
                return Err(
                    "--rules applies to a headless run; a running Signex checks with \
                            its own rules"
                        .into(),
                );
            }
            // The app writes the access and edit journals; `Attached` names
            // this program, its rights and the policy's mode to it so they
            // are recorded there.
            let connection = Connection::to(&*lease, &app)?;
            let mut attached = AttachedRun {
                run: Attached::new(connection, "signex-cli", policy, run_id, &project)?,
                built_in: InstalledCommands::built_in()?,
            };
            drive(&mut attached, &options, input, out)
        }
        Placement::Headless(_hold) => run_headless(project, policy, run_id, &options, input, out),
    }
}

fn run_headless(
    project: PathBuf,
    policy: Policy,
    run_id: String,
    options: &RunOptions,
    input: &mut impl BufRead,
    out: &mut impl Write,
) -> Result<RunReport, String> {
    if let Err(error) = diagnostics::init_logging() {
        eprintln!("[signex-cli] logging was already set up: {error:#}");
    }
    // A throwaway config root: otherwise the run never reads or writes the
    // user's.
    let config_root = tempfile::Builder::new()
        .prefix("signex-cli-")
        .tempdir()
        .map_err(|error| format!("creating the config root: {error}"))?;
    set_config_root_override(config_root.path().to_path_buf())
        .map_err(|error| error.to_string())?;
    install_before_boot(FontSet::BundledOnly).map_err(|_| "fonts were already installed")?;
    // Library servers are trusted only by `--trust-origin`: the throwaway
    // root holds those origins and none read from a file or the user's own.
    signex_app::headless::trust_library_origins(&options.trust_origins)?;
    // #3625: the one profile `--rules` names, read once before the run boots;
    // a name that does not read refuses the whole run.
    let rules = options
        .rules
        .as_deref()
        .map(signex_app::headless::read_run_rule_profile)
        .transpose()?;

    // The CLI's configurator: the native ports of a run that commits nothing
    // (ADR-0006 H6). A run attached to a window uses the window's ports, so
    // only a headless run builds them.
    let ports = signex_app::configure::native::headless_ports();
    let mut session = Session::start(project, policy, run_id.clone(), rules.as_ref(), ports)?;
    session.start_with_the_persons_result_record();
    // #2977 (M4 of the 2026-11-27 security review): only a run that holds
    // `run-cells` runs notebook cells, and then only those the person
    // allowed for this project folder in Signex.
    if options.capabilities.contains(&Capability::RunCells) {
        session.allow_cells(signex_app::headless::user_cell_trust_answers());
    }
    // The session ends whether or not the drive did: its journals get their
    // end entry and the unsaved documents are named, then the drive's error
    // is the run's error.
    let driven = drive(&mut session, options, input, out);
    let finished = session.finish();
    let mut report = match driven {
        Ok(report) => report,
        Err(error) => {
            if let Ok((unsaved, _)) = &finished {
                diagnostics::log_info(format!(
                    "[run {run_id}] stopped: {error}; {}",
                    unsaved_note(unsaved, options)
                ));
            }
            return Err(error);
        }
    };
    let (unsaved, unwritten) = finished?;
    // Each was said at the end, in Messages and on standard error, as every
    // worded warning is (#3579). A log level that hides warnings hid it, so
    // `main` prints it then: the reason before the exit 1, once.
    report.unwritten_drafts = unwritten.len() as u64;
    report.unwritten_lines =
        unwritten_lines_to_print(diagnostics::configured_level_label(), unwritten);
    diagnostics::log_info(format!(
        "[run {run_id}] done: {} command(s), {} not ok; {}",
        report.commands,
        report.not_ok,
        unsaved_note(&unsaved, options)
    ));
    Ok(report)
}

/// The log line's account of the documents left with unsaved changes.
fn unsaved_note(unsaved: &[PathBuf], options: &RunOptions) -> String {
    if unsaved.is_empty() {
        return "no unsaved changes".to_string();
    }
    let names: Vec<_> = unsaved.iter().map(|p| p.display().to_string()).collect();
    let why = if options.capabilities.contains(&Capability::Save) {
        "no save command ran for them".to_string()
    } else {
        format!("--save was not given; the run's mode is {}", options.mode)
    };
    format!("changes NOT written ({why}): {}", names.join(", "))
}

/// Whether the log level `label` (`configured_level_label`) prints a
/// warning on standard error.
fn shows_warnings(label: &str) -> bool {
    !matches!(label, "off" | "error")
}

/// The unwritten-draft `lines` `main` must print itself at the log level
/// `label`: all of them when it hides warnings, else none (the app's
/// warning line already said each).
fn unwritten_lines_to_print(label: &str, lines: Vec<String>) -> Vec<String> {
    if shows_warnings(label) {
        Vec::new()
    } else {
        lines
    }
}

/// Read the commands (one, or a line each from `input`) and print one result
/// line for each, stopping at the first that is not ok unless `--keep-going`.
fn drive(
    runner: &mut impl Runner,
    options: &RunOptions,
    input: &mut impl BufRead,
    out: &mut impl Write,
) -> Result<RunReport, String> {
    let mut report = RunReport {
        commands: 0,
        not_ok: 0,
        unwritten_drafts: 0,
        unwritten_lines: Vec::new(),
    };
    let mut emit_line = |line: &ResultLine| -> Result<(), String> {
        report.commands += 1;
        report.not_ok += u64::from(!line.status.is_ok());
        serde_json::to_writer(&mut *out, line)
            .map_err(|error| error.to_string())
            .and_then(|()| out.write_all(b"\n").map_err(|error| error.to_string()))
            .and_then(|()| out.flush().map_err(|error| error.to_string()))
            .map_err(|error| format!("writing a result line: {error}"))
    };

    if let Some((id, args)) = &options.single {
        let line = match request_from_args(id, args)
            .and_then(|request| with_dry_run(request, options.dry_run, &*runner))
        {
            Ok(request) => runner.execute(1, &request, id),
            Err(reason) => runner.reject(1, id, reason),
        };
        emit_line(&line)?;
        if options.status_exit && line.status.is_ok() && !answer_status_ok(&line) {
            report.not_ok += 1;
        }
    } else {
        let mut seq = 0u64;
        while let Some(read) = read_line(input, options.limits.max_line_bytes)
            .map_err(|error| format!("reading commands: {error}"))?
        {
            if matches!(&read, Line::Text(text) if text.trim().is_empty()) {
                continue;
            }
            seq += 1;
            let over_limit = seq > options.limits.max_commands;
            let text = match read {
                Line::Text(text) => Ok(text),
                Line::TooLong => Err(format!(
                    "the line is longer than {} bytes (--max-line-bytes)",
                    options.limits.max_line_bytes
                )),
                Line::NotUtf8 => Err("the line is not valid UTF-8".to_string()),
            };
            let raw = text.as_deref().unwrap_or_default().to_string();
            let line = if over_limit {
                let reason = format!(
                    "more than {} commands in one run (--max-commands)",
                    options.limits.max_commands
                );
                runner.reject(seq, &raw, reason)
            } else {
                match text
                    .and_then(|text| parse_request(&text))
                    .and_then(|request| with_dry_run(request, options.dry_run, &*runner))
                {
                    Ok(request) => runner.execute(seq, &request, &raw),
                    Err(reason) => runner.reject(seq, &raw, reason),
                }
            };
            emit_line(&line)?;
            if over_limit || (!line.status.is_ok() && !options.keep_going) {
                break;
            }
        }
    }
    Ok(report)
}

#[cfg(test)]
mod tests {
    use serde_json::json;
    use signex_commands::catalog::{all_command_ids, metadata_for_str};

    use super::*;
    use crate::cli::{Invocation, parse};
    use crate::protocol::{Mode, Status};

    fn report(not_ok: u64, unwritten_drafts: u64) -> RunReport {
        RunReport {
            commands: 1,
            not_ok,
            unwritten_drafts,
            unwritten_lines: Vec::new(),
        }
    }

    /// #3579: a run that ends with a typed timing source unwritten exits 1
    /// (`main` maps `is_ok` to the exit code); a clean run exits 0.
    #[test]
    fn an_unwritten_timing_draft_fails_the_run() {
        assert!(report(0, 0).is_ok(), "exit 0");
        assert!(!report(0, 1).is_ok(), "exit 1: a draft left unwritten");
        assert!(!report(1, 0).is_ok(), "exit 1: a line not ok");
    }

    /// #3579: at a level that hides warnings the CLI prints the unwritten
    /// drafts itself; where the worded warning shows, it does not again.
    #[test]
    fn the_unwritten_lines_are_printed_once_at_any_level() {
        let lines = || vec!["one".to_string(), "two".to_string()];
        for label in ["off", "error"] {
            let printed = unwritten_lines_to_print(label, lines());
            assert_eq!(printed, lines(), "{label}: the CLI prints them");
        }
        for label in ["warn", "info", "debug", "trace"] {
            let printed = unwritten_lines_to_print(label, lines());
            assert!(printed.is_empty(), "{label}: the warning said them");
        }
    }

    /// A query and a command that only [`Answers`] has a row of.
    static ASK: CommandMetadata = CommandMetadata {
        id: "ext.sample.ask",
        ..CommandMetadata::DEFAULT
    };
    static SAY: CommandMetadata = CommandMetadata {
        id: "ext.sample.say",
        ..CommandMetadata::DEFAULT
    };

    /// A runner that answers every command with `data`; it knows the built-in
    /// commands, [`ASK`] and [`SAY`].
    struct Answers {
        data: serde_json::Value,
        built_in: InstalledCommands,
    }

    fn answers(data: serde_json::Value) -> Answers {
        Answers {
            data,
            built_in: built_in(),
        }
    }

    impl Answers {
        fn line(&self, seq: u64) -> ResultLine {
            ResultLine {
                run: "run".into(),
                seq,
                mode: Mode::Headless,
                id: Some("generate_design_notebook".into()),
                status: Status::Answered,
                reason: None,
                code: None,
                data: Some(self.data.clone()),
                messages: Vec::new(),
                changed: Vec::new(),
                events: Vec::new(),
            }
        }
    }

    impl Runner for Answers {
        fn row(&self, command: &AppCommandId) -> Option<&'static CommandMetadata> {
            let own = [&ASK, &SAY].into_iter();
            own.chain(metadata_for(command))
                .find(|row| row.id == command.as_str())
        }
        fn is_query(&self, command: &AppCommandId) -> bool {
            command.as_str() == ASK.id || self.built_in.is_query(command)
        }
        fn execute(&mut self, seq: u64, _request: &Request, _raw: &str) -> ResultLine {
            self.line(seq)
        }
        fn reject(&self, seq: u64, _raw: &str, _reason: String) -> ResultLine {
            self.line(seq)
        }
    }

    fn not_ok(line: &[&str], status: &str) -> u64 {
        let Ok(Invocation::Run(options)) = parse(line.iter().map(|arg| arg.to_string())) else {
            panic!("{line:?} is a run");
        };
        let mut runner = answers(json!({ "status": status }));
        let (mut input, mut out) = (&b""[..], Vec::new());
        let report = drive(&mut runner, &options, &mut input, &mut out);
        report.expect("runs").not_ok
    }

    fn built_in() -> InstalledCommands {
        InstalledCommands::built_in().expect("no built-in id is registered twice")
    }

    /// What `--dry-run` makes of `id` given with no operand to `runner`.
    fn dry_run_of(runner: &Answers, id: &str) -> Result<Request, String> {
        let request = request_from_args(id, &[]).expect("a request");
        with_dry_run(request, true, runner)
    }

    /// `--dry-run` passes a query on as given and refuses a command that has
    /// no `dry_run` operand.
    #[test]
    fn a_dry_run_lets_a_query_through_as_it_is() {
        let runner = answers(json!({}));
        for id in ["document_info", "notebook_timeline", "rules_list"] {
            let request = dry_run_of(&runner, id).expect("a query changes nothing");
            assert!(request.operands.is_empty(), "{id}");
        }
        let why = dry_run_of(&runner, "delete_selection").expect_err("it changes the document");
        assert!(why.contains("--dry-run needs a command"), "{why}");
    }

    /// Every built-in row, by its kind: a query and `open_document` as given,
    /// a command with a `dry_run` operand with it set, any other refused, as
    /// an id no row has is.
    #[test]
    fn a_dry_run_answers_every_built_in_row_by_its_kind() {
        let runner = answers(json!({}));
        let refusal = |id: &str| {
            format!(
                "--dry-run needs a command with a `dry_run` operand; `{id}` has none, so it would change the document"
            )
        };
        let set = vec![("dry_run".to_string(), "true".to_string())];
        for row in all_command_ids().filter_map(metadata_for_str) {
            let command = AppCommandId::new(row.id).expect("a catalog id");
            let expected = if row.id == "open_document" || runner.built_in.is_query(&command) {
                Ok(Vec::new())
            } else if row.operands.iter().any(|operand| operand.name == "dry_run") {
                Ok(set.clone())
            } else {
                Err(refusal(row.id))
            };
            let operands = dry_run_of(&runner, row.id).map(|request| request.operands);
            assert_eq!(operands, expected);
        }
        for id in ["no_such_command", "ext.sample.other"] {
            let why = dry_run_of(&runner, id).expect_err("no row");
            assert_eq!(why, refusal(id));
        }
    }

    /// A query and a command only the runner knows are told apart by it.
    #[test]
    fn a_dry_run_reads_the_rows_of_its_runner() {
        let runner = answers(json!({}));
        assert!(dry_run_of(&runner, ASK.id).is_ok());
        let why = dry_run_of(&runner, SAY.id).expect_err("it has no `dry_run` operand");
        assert!(why.contains(SAY.id), "{why}");
    }

    /// Mockup row 201: `notebook generate` exits 1 when the summary's
    /// status is not `ok` (a `--fail-on` condition held, or the report did
    /// not compile); other answers keep their exit.
    #[test]
    fn generate_is_not_ok_unless_its_summary_is() {
        let generate = ["notebook", "generate", "p.snxprj"];
        assert_eq!(not_ok(&generate, "ok"), 0);
        assert_eq!(not_ok(&generate, "fail"), 1);
        assert_eq!(not_ok(&generate, "error"), 1);
        let run = ["run", "p.snxprj", "generate_design_notebook"];
        assert_eq!(not_ok(&run, "fail"), 0, "a plain run reads the answer");
    }
}
