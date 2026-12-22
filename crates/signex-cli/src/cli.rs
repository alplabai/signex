//! The command line of `signex-cli` (#1923), parsed by hand: a few
//! subcommands and a handful of flags.

use std::collections::BTreeSet;
use std::path::PathBuf;

use crate::input::Limits;
use signex_app::keymap::capability::{self, Capability};
use signex_app::keymap::permission::AgentPermissionMode;

pub mod library;
pub mod library_check;
pub mod library_render;
pub mod library_token;
mod notebook;

pub const USAGE: &str = "\
signex-cli: run Signex commands without a window

USAGE:
    signex-cli run <project> [OPTIONS] < commands.jsonl
    signex-cli run <project> <command-id> [--arg key=value]... [OPTIONS]
    signex-cli commands [--json]
    signex-cli agent-log <project> [--access]
    signex-cli library check <library> [--with <library>]... [--strict] [--json]
    signex-cli notebook generate --project <project> [--force] [--fail-on requirements,checks]
               [--sections <list>|all] [--variant <name>] [--template <name>]
               [--document <number>] [--revision <rev>] [--checks run|last] [OPTIONS]
    signex-cli notebook export-pdf --project <project> [--out <file>] [--overwrite]
               [--notebook <file>]
               [--pages all|current|3-7] [--paper document|a4|letter] [--variant <name>]
               [--annotations <kinds>] [--stale warn|fail] [--no-title-block]
               [--no-contents] [--no-bookmarks] [--print-block-source] [OPTIONS]
    signex-cli library render <library> [--out <dir>] [--symbol <uuid|name>]...
               [--footprint <uuid|name>]... [--png]
    signex-cli library textconv <file.snxfpt>
    signex-cli library token set|remove <server-url> <name>   (token on standard input)
    signex-cli --help | --version

run reads one JSON command per line from standard input
({\"id\": \"place_junction\", \"args\": {\"at\": [10.16, 5.08]}}) and prints one
JSON result line per command. It stops at the first command that is not ok.

If a running Signex has the project open (Preferences > Allow agent
connections), run works through it and the person sees the change live; with
no such Signex it runs headless and holds the project for the run.

OPTIONS (run):
    --attach                only work through a running Signex; fail if none
                            has the project open
    --headless              only run headless; fail if a running Signex has
                            the project open
    --keep-going            run the rest after a refused or failed command
    --mode <mode>           what the run may do without a person's yes: plan
                            (read only), manual (edits and writes ask the person
                            in a running Signex; refused headless), auto-edit
                            (edits; the default) or full-auto (edits and saves)
    --save                  the same as --mode full-auto (capability `save`)
    --dry-run               run every command with dry_run=true (a wire or bus run,
                            a label, a power port or a junction reports and
                            changes nothing); not with --save
    --allow <caps>          also allow capabilities: read, edit, save, export,
                            delete, library-write, network-read, run-cells
                            (default: read,edit; a run is offline)
    --allow-path <dir>      also allow paths inside <dir> (repeatable)
    --trust-origin <origin> trust the library server scheme://host[:port] for a
                            library on a server, so its token (a keychain entry,
                            ${env:SIGNEX_NAME} or one in the file) is sent there
                            (repeatable, headless runs only); an origin named
                            only in a file is never trusted
    --rules <profile>       check a project that stores no rules with your rule
                            profile: user_default, or a profile's name (read
                            only, headless runs only); without it the built-in
                            defaults
    --max-line-bytes <n>   longest command line (default 65536)
    --max-commands <n>      most commands per run (default 10000)
    --max-file-bytes <n>    largest file a command may read (default 67108864)

notebook generate writes the project's design report into
notebook/generated/design-report.snxnbk (never over one that is there without
--force); it runs as `run <project> generate_design_notebook --arg save=true
... --allow save` and exits 1 when a --fail-on condition holds.

notebook export-pdf writes the project's Design Notebook as a PDF file (the
default name in Project Outputs/notebook/ without --out); it runs as
`run <project> export_notebook_pdf --arg ... --allow export` and takes the
run options.

library check checks a library folder (or its .snxlib) as Signex would load
and save it; exit 1 on an error (with --strict also on a warning), else 0.

library render writes each symbol and footprint of a library (or the ones named)
as an SVG, and a PNG with --png, with the editors' drawing, into --out. It
writes only there.

library textconv prints a footprint file with each embedded 3D model's data
block as one summary line, for git's textconv diff driver. It only reads.

library token set <server-url> <name> reads a library-server token from standard
input (never an argument) and stores it in the OS keychain for the library
whose auth is \"@signex-keychain:<name>\"; library token remove deletes it. It
prints one JSON line with the account, never the token.

agent-log prints the project's agent journal as a table (the edits agents made;
with --access, who connected and with what rights). It only reads.

Nothing is written without --save. See docs/CLI.md.";

#[derive(Debug, PartialEq, Eq)]
pub enum Invocation {
    Help,
    Version,
    Commands,
    Run(RunOptions),
    /// `agent-log <project> [--access]`.
    AgentLog(PathBuf, crate::agent_log::Which),
    /// `library <verb> ...`: a library tool, no project.
    Library(library::LibraryCommand),
}

/// Where a run may work (#1924): through a running Signex that has the
/// project open, or on its own with no window.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Route {
    /// Attach if a running Signex has the project open, else headless.
    Auto,
    /// `--attach`: attach, or fail.
    Attach,
    /// `--headless`: headless, or fail if a running Signex has the project.
    Headless,
}

#[derive(Debug, PartialEq, Eq)]
pub struct RunOptions {
    pub project: PathBuf,
    pub route: Route,
    /// A command id and its `key=value` arguments, instead of reading stdin.
    pub single: Option<(String, Vec<String>)>,
    pub keep_going: bool,
    /// Every command runs with `dry_run=true` (#2199).
    pub dry_run: bool,
    /// The run's permission mode (#2274): `--mode`, `--save` for full-auto,
    /// auto-edit when neither is given.
    pub mode: AgentPermissionMode,
    pub capabilities: BTreeSet<Capability>,
    pub allow_paths: Vec<PathBuf>,
    /// The library-server origins this run trusts (`--trust-origin`), as the
    /// keychain account binds them. The only origins it ever trusts.
    pub trust_origins: Vec<String>,
    /// The rule profile a headless run checks a project that stores no rules
    /// with (`--rules`, #3625); without it, the built-in defaults.
    pub rules: Option<String>,
    pub limits: Limits,
    /// The single command's answer is not ok unless its `status` is `ok`
    /// (`notebook generate --fail-on`).
    pub status_exit: bool,
}

pub fn parse(args: impl IntoIterator<Item = String>) -> Result<Invocation, String> {
    let mut args = args.into_iter();
    match args.next().as_deref() {
        None | Some("--help" | "-h" | "help") => Ok(Invocation::Help),
        Some("--version" | "-V") => Ok(Invocation::Version),
        Some("commands") => match args.collect::<Vec<_>>().as_slice() {
            [] => Ok(Invocation::Commands),
            [flag] if flag == "--json" => Ok(Invocation::Commands),
            [other, ..] => Err(format!("`commands` takes only --json, not `{other}`")),
        },
        Some("run") => parse_run(args).map(Invocation::Run),
        Some("notebook") => notebook::parse(args).map(Invocation::Run),
        Some("agent-log") => parse_agent_log(args),
        Some("library") => library::parse(args).map(Invocation::Library),
        Some(other) => Err(format!("unknown subcommand `{other}`")),
    }
}

fn parse_agent_log(args: impl Iterator<Item = String>) -> Result<Invocation, String> {
    let mut which = crate::agent_log::Which::Edits;
    let mut project = None;
    for arg in args {
        match arg.as_str() {
            "--access" => which = crate::agent_log::Which::Access,
            flag if flag.starts_with("--") => return Err(format!("unknown option `{flag}`")),
            _ if project.is_none() => project = Some(PathBuf::from(arg)),
            _ => return Err(format!("unexpected argument `{arg}`")),
        }
    }
    let project = project.ok_or("`agent-log` needs a project path")?;
    Ok(Invocation::AgentLog(project, which))
}

fn parse_run(mut args: impl Iterator<Item = String>) -> Result<RunOptions, String> {
    let mut positional: Vec<String> = Vec::new();
    let mut operands: Vec<String> = Vec::new();
    let (mut attach, mut headless) = (false, false);
    // The flag that set the mode, and the mode.
    let mut mode: Option<(String, AgentPermissionMode)> = None;
    let mut allowed = BTreeSet::new();
    let mut options = RunOptions {
        project: PathBuf::new(),
        route: Route::Auto,
        single: None,
        keep_going: false,
        dry_run: false,
        mode: AgentPermissionMode::AutoEdit,
        capabilities: BTreeSet::new(),
        allow_paths: Vec::new(),
        trust_origins: Vec::new(),
        rules: None,
        limits: Limits::default(),
        status_exit: false,
    };
    while let Some(arg) = args.next() {
        let mut value = |flag: &str| args.next().ok_or_else(|| format!("{flag} needs a value"));
        match arg.as_str() {
            "--attach" => attach = true,
            "--headless" => headless = true,
            "--keep-going" => options.keep_going = true,
            "--dry-run" => options.dry_run = true,
            "--save" => pick_mode(&mut mode, "--save", AgentPermissionMode::FullAuto)?,
            "--mode" => {
                let name = value("--mode")?;
                let picked = AgentPermissionMode::from_name(&name).ok_or_else(|| {
                    format!("--mode is one of plan, manual, auto-edit or full-auto, not `{name}`")
                })?;
                pick_mode(&mut mode, &format!("--mode {name}"), picked)?;
            }
            "--allow" => allowed.extend(capability::parse_list(&value("--allow")?)?),
            "--allow-path" => options
                .allow_paths
                .push(PathBuf::from(value("--allow-path")?)),
            "--trust-origin" => {
                let origin = signex_app::headless::trusted_origin_of(&value("--trust-origin")?)?;
                if !options.trust_origins.contains(&origin) {
                    options.trust_origins.push(origin);
                }
            }
            "--rules" => {
                let name = value("--rules")?;
                if options.rules.replace(name).is_some() {
                    return Err("--rules names one rule profile; give it once".into());
                }
            }
            "--arg" => operands.push(value("--arg")?),
            "--max-line-bytes" => {
                options.limits.max_line_bytes =
                    number("--max-line-bytes", &value("--max-line-bytes")?)?
            }
            "--max-commands" => {
                options.limits.max_commands = number("--max-commands", &value("--max-commands")?)?
            }
            "--max-file-bytes" => {
                options.limits.max_file_bytes =
                    number("--max-file-bytes", &value("--max-file-bytes")?)?
            }
            flag if flag.starts_with("--") => return Err(format!("unknown option `{flag}`")),
            _ => positional.push(arg),
        }
    }
    options.mode = mode.map_or(AgentPermissionMode::AutoEdit, |(_, mode)| mode);
    options.capabilities = mode_capabilities(options.mode, allowed)?;
    if options.dry_run && options.capabilities.contains(&Capability::Save) {
        return Err(
            "--dry-run changes nothing, so it cannot be combined with --save or --mode full-auto"
                .into(),
        );
    }
    options.route = match (attach, headless) {
        (true, true) => return Err("--attach and --headless exclude each other".into()),
        (true, false) => Route::Attach,
        (false, true) => Route::Headless,
        (false, false) => Route::Auto,
    };
    let mut positional = positional.into_iter();
    options.project = positional
        .next()
        .map(PathBuf::from)
        .ok_or("`run` needs a project path")?;
    if let Some(id) = positional.next() {
        options.single = Some((id, operands));
    } else if !operands.is_empty() {
        return Err("--arg needs a command id after the project".into());
    }
    if let Some(extra) = positional.next() {
        return Err(format!("unexpected argument `{extra}`"));
    }
    Ok(options)
}

/// Take the mode `flag` asks for; a second flag that asks for another one
/// is refused (`--save` is `--mode full-auto`).
fn pick_mode(
    mode: &mut Option<(String, AgentPermissionMode)>,
    flag: &str,
    picked: AgentPermissionMode,
) -> Result<(), String> {
    match mode {
        Some((earlier, was)) if *was != picked => {
            Err(format!("{earlier} and {flag} ask for different modes"))
        }
        Some(_) => Ok(()),
        None => {
            *mode = Some((flag.to_string(), picked));
            Ok(())
        }
    }
}

/// What a run in `mode` holds (#2274), with the groups `--allow` adds. Plan
/// reads; Manual reads unasked, and its edits and writes go to the person of
/// an attached Signex (`Policy::authorize_in`); Auto-edit edits; Full auto
/// also saves, as `--save` did. Plan and Manual take no `--allow` of a group
/// they would ask about.
fn mode_capabilities(
    mode: AgentPermissionMode,
    allowed: BTreeSet<Capability>,
) -> Result<BTreeSet<Capability>, String> {
    let preset: &[Capability] = match mode {
        AgentPermissionMode::Plan | AgentPermissionMode::Manual => &[Capability::Read],
        AgentPermissionMode::AutoEdit => &Capability::DEFAULT,
        AgentPermissionMode::FullAuto => &[Capability::Read, Capability::Edit, Capability::Save],
    };
    let asks = matches!(
        mode,
        AgentPermissionMode::Plan | AgentPermissionMode::Manual
    );
    if let Some(cap) = allowed.iter().find(|cap| asks && **cap != Capability::Read) {
        return Err(format!(
            "--mode {mode} does not run `{cap}` unasked, so it cannot be combined with --allow {cap}"
        ));
    }
    Ok(preset.iter().copied().chain(allowed).collect())
}

fn number<T: std::str::FromStr>(flag: &str, text: &str) -> Result<T, String> {
    text.parse()
        .map_err(|_| format!("{flag} needs a whole number, got `{text}`"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse_args(args: &[&str]) -> Result<Invocation, String> {
        parse(args.iter().map(ToString::to_string))
    }

    fn run(args: &[&str]) -> RunOptions {
        match parse_args(args).unwrap() {
            Invocation::Run(options) => options,
            other => panic!("expected run, got {other:?}"),
        }
    }

    #[test]
    fn the_subcommands_and_the_help_and_version_flags_parse() {
        assert_eq!(parse_args(&[]).unwrap(), Invocation::Help);
        assert_eq!(parse_args(&["--help"]).unwrap(), Invocation::Help);
        assert_eq!(parse_args(&["--version"]).unwrap(), Invocation::Version);
        assert_eq!(
            parse_args(&["commands", "--json"]).unwrap(),
            Invocation::Commands
        );
        assert_eq!(parse_args(&["commands"]).unwrap(), Invocation::Commands);
        assert!(
            parse_args(&["commands", "--xml"])
                .unwrap_err()
                .contains("only --json")
        );
        assert!(parse_args(&["commands", "--json", "x"]).is_err());
        assert!(
            parse_args(&["frobnicate"])
                .unwrap_err()
                .contains("unknown subcommand")
        );
    }

    #[test]
    fn a_run_holds_read_and_edit_until_it_names_more() {
        let plain = run(&["run", "p.snxprj"]);
        assert_eq!(plain.capabilities, BTreeSet::from(Capability::DEFAULT));
        assert!(plain.single.is_none() && !plain.keep_going);
        assert_eq!(plain.limits, Limits::default());

        let more = run(&[
            "run",
            "p.snxprj",
            "--save",
            "--allow",
            "export,delete",
            "--keep-going",
        ]);
        let want = BTreeSet::from([
            Capability::Read,
            Capability::Edit,
            Capability::Save,
            Capability::Export,
            Capability::Delete,
        ]);
        assert_eq!(more.capabilities, want);
        assert!(more.keep_going && !more.dry_run);
        assert!(run(&["run", "p.snxprj", "--dry-run"]).dry_run);
    }

    /// #3625: `--rules` names one profile, kept as written.
    #[test]
    fn rules_names_one_profile_as_written() {
        let options = run(&["run", "p.snxprj", "--rules", "Strict Rules"]);
        assert_eq!(options.rules.as_deref(), Some("Strict Rules"));
        assert_eq!(run(&["run", "p.snxprj"]).rules, None);
        let twice = parse_args(&["run", "p.snxprj", "--rules", "a", "--rules", "b"]).unwrap_err();
        assert!(twice.contains("--rules"), "{twice}");
        let bare = parse_args(&["run", "p.snxprj", "--rules"]).unwrap_err();
        assert!(bare.contains("--rules needs a value"), "{bare}");
    }

    #[test]
    fn trust_origin_is_repeatable_normalised_and_only_an_origin() {
        let options = run(&[
            "run",
            "p.snxprj",
            "--trust-origin",
            "https://lib.example:443",
            "--trust-origin",
            "https://lib.example:8443/",
            "--trust-origin",
            "https://lib.example",
        ]);
        assert_eq!(
            options.trust_origins,
            ["https://lib.example", "https://lib.example:8443"]
        );
        let none = run(&["run", "p.snxprj"]);
        assert!(none.trust_origins.is_empty());
        for bad in ["lib.example", "https://lib.example/api"] {
            let err = parse_args(&["run", "p.snxprj", "--trust-origin", bad]).unwrap_err();
            assert!(err.contains("--trust-origin"), "{err}");
        }
    }

    #[test]
    fn paths_limits_and_a_single_command_parse() {
        let options = run(&[
            "run",
            "p.snxprj",
            "--allow-path",
            "a",
            "--allow-path",
            "b",
            "--max-line-bytes",
            "10",
            "--max-commands",
            "2",
            "--max-file-bytes",
            "3",
            "place_junction",
            "--arg",
            "at=1,2",
        ]);
        assert_eq!(
            options.allow_paths,
            [PathBuf::from("a"), PathBuf::from("b")]
        );
        assert_eq!(
            options.limits,
            Limits {
                max_line_bytes: 10,
                max_commands: 2,
                max_file_bytes: 3
            }
        );
        assert_eq!(
            options.single,
            Some(("place_junction".to_string(), vec!["at=1,2".to_string()]))
        );
    }

    #[test]
    fn a_run_attaches_if_it_can_unless_a_flag_forces_one_way() {
        assert_eq!(run(&["run", "p.snxprj"]).route, Route::Auto);
        assert_eq!(run(&["run", "p.snxprj", "--attach"]).route, Route::Attach);
        assert_eq!(
            run(&["run", "--headless", "p.snxprj"]).route,
            Route::Headless
        );
        let both = parse_args(&["run", "p", "--attach", "--headless"]).unwrap_err();
        assert!(both.contains("exclude each other"), "{both}");
    }

    /// #2274: `--mode` picks what the run holds; a run that names none is
    /// auto-edit (read and edit, as before).
    #[test]
    fn a_mode_sets_the_runs_capabilities() {
        use AgentPermissionMode as M;
        use Capability as C;
        for (name, mode, held) in [
            ("plan", M::Plan, &[C::Read][..]),
            ("manual", M::Manual, &[C::Read][..]),
            ("auto-edit", M::AutoEdit, &[C::Read, C::Edit][..]),
            ("full-auto", M::FullAuto, &[C::Read, C::Edit, C::Save][..]),
        ] {
            let options = run(&["run", "p.snxprj", "--mode", name]);
            assert_eq!(options.mode, mode, "{name}");
            assert_eq!(
                options.capabilities,
                held.iter().copied().collect::<BTreeSet<_>>(),
                "{name}"
            );
        }
        assert_eq!(run(&["run", "p.snxprj"]).mode, M::AutoEdit);
        let wrong = parse_args(&["run", "p", "--mode", "yolo"]).unwrap_err();
        assert!(wrong.contains("not `yolo`"), "{wrong}");
    }

    /// #2274: `--save` stays, as `--mode full-auto`.
    #[test]
    fn save_is_the_full_auto_mode() {
        let save = run(&["run", "p.snxprj", "--save"]);
        let full = run(&["run", "p.snxprj", "--mode", "full-auto"]);
        assert_eq!(save, full);
        let both = run(&["run", "p.snxprj", "--save", "--mode", "full-auto"]);
        assert_eq!(both, full);
        let clash = parse_args(&["run", "p", "--save", "--mode", "plan"]).unwrap_err();
        assert!(clash.contains("ask for different modes"), "{clash}");
    }

    /// #2274: a dry run with full-auto is refused as one with `--save` is,
    /// and Plan or Manual take no `--allow` of a group they ask about.
    #[test]
    fn a_mode_refuses_what_contradicts_it() {
        for args in [
            &["run", "p", "--dry-run", "--mode", "full-auto"][..],
            &["run", "p", "--mode", "full-auto", "--dry-run"][..],
        ] {
            let err = parse_args(args).unwrap_err();
            assert!(err.contains("--dry-run changes nothing"), "{args:?}: {err}");
        }
        let err = parse_args(&["run", "p", "--mode", "plan", "--allow", "edit"]).unwrap_err();
        assert!(
            err.contains("cannot be combined with --allow edit"),
            "{err}"
        );
        let read = run(&["run", "p.snxprj", "--mode", "manual", "--allow", "read"]);
        assert_eq!(read.capabilities, BTreeSet::from([Capability::Read]));
    }

    #[test]
    fn a_bad_run_line_says_what_is_wrong() {
        for (args, wanted) in [
            (&["run"][..], "needs a project path"),
            (&["run", "p", "--allow"], "--allow needs a value"),
            (&["run", "p", "--allow", "nuke"], "not a capability"),
            (&["run", "p", "--save2"], "unknown option `--save2`"),
            (&["run", "p", "--arg", "a=b"], "--arg needs a command id"),
            (&["run", "p", "id", "extra"], "unexpected argument `extra`"),
            (
                &["run", "p", "--dry-run", "--save"],
                "--dry-run changes nothing",
            ),
            (
                &["run", "p", "--save", "--dry-run"],
                "--dry-run changes nothing",
            ),
            (
                &["run", "p", "--allow", "save", "--dry-run"],
                "--dry-run changes nothing",
            ),
            (
                &["run", "p", "--max-commands", "many"],
                "needs a whole number",
            ),
        ] {
            let err = parse_args(args).unwrap_err();
            assert!(err.contains(wanted), "{args:?}: {err}");
        }
    }
}
