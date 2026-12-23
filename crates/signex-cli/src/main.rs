//! `signex-cli`: thin entry over the library; see `docs/CLI.md`.

use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use signex_cli::cli::{self, Invocation, USAGE};
use signex_cli::{agent_log, catalog, run};

/// A usage or boot error: the command line or the project is wrong.
const EXIT_ERROR: u8 = 2;
/// The run finished and a command was refused or failed, or a headless run
/// ended with a typed timing source unwritten (#3579).
const EXIT_NOT_OK: u8 = 1;
/// The run's thread stack: the app's update path runs deep, and the main
/// thread's stack is 1 MB on Windows (#2325).
const RUN_STACK_BYTES: usize = 16 << 20;

fn main() -> ExitCode {
    match cli::parse(std::env::args().skip(1)) {
        Ok(Invocation::Help) => print_line(USAGE),
        Ok(Invocation::Version) => print_line(&format!("signex-cli {}", env!("CARGO_PKG_VERSION"))),
        Ok(Invocation::Commands) => print_line(&catalog::catalog_json().to_string()),
        Ok(Invocation::Run(options)) => {
            let spawned = std::thread::Builder::new()
                .name("signex-cli-run".into())
                .stack_size(RUN_STACK_BYTES)
                .spawn(move || run(options, &mut io::stdin().lock(), &mut io::stdout().lock()));
            let joined = match spawned {
                Ok(handle) => handle.join(),
                Err(error) => return fail(&format!("starting the run thread: {error}")),
            };
            match joined {
                Ok(Ok(report)) => {
                    // The drafts a log level kept from standard error (#3579).
                    for line in &report.unwritten_lines {
                        eprintln!("[signex-cli] {line}");
                    }
                    if report.is_ok() {
                        ExitCode::SUCCESS
                    } else {
                        ExitCode::from(EXIT_NOT_OK)
                    }
                }
                Ok(Err(error)) => fail(&error),
                // The panic message is already on stderr (the default hook).
                Err(_) => fail("the run stopped on an internal error (panic)"),
            }
        }
        Ok(Invocation::AgentLog(project, which)) => {
            let folder = match journal_folder(&project) {
                Ok(folder) => folder,
                Err(error) => return fail(&error),
            };
            let mut out = io::stdout().lock();
            match agent_log::run(&folder, which, &mut out, &mut io::stderr().lock()) {
                Ok(()) => ExitCode::SUCCESS,
                Err(error) => fail(&error),
            }
        }
        Ok(Invocation::Library(command)) => {
            if let Err(error) = check_listing(&command) {
                return fail(&error);
            }
            match cli::library::run(&command, &mut io::stdout().lock()) {
                Ok(true) => ExitCode::SUCCESS,
                Ok(false) => ExitCode::from(EXIT_NOT_OK),
                Err(error) => fail(&error),
            }
        }
        Err(error) => fail(&format!("{error}\n\n{USAGE}")),
    }
}

/// `library render` lists the library's folders, and a wrong path must fail,
/// not render nothing and succeed (#3767). The listing is this shell's IO;
/// the decision on each answer is `library_render::listing_failure`.
fn check_listing(command: &cli::library::LibraryCommand) -> Result<(), String> {
    use cli::library_render::{library_root, listing_failure};
    let cli::library::LibraryCommand::Render(options) = command else {
        return Ok(());
    };
    let list = |dir: &std::path::Path| std::fs::read_dir(dir).map(drop);
    let root = library_root(&options.library, options.library.is_file());
    if let Some(error) = listing_failure(&root, &list(&root), false) {
        return Err(error);
    }
    for sub in ["symbols", "footprints"] {
        let dir = root.join(sub);
        if let Some(error) = listing_failure(&dir, &list(&dir), true) {
            return Err(error);
        }
    }
    Ok(())
}

/// The project folder `agent-log` reads: `project` when it is a folder, a
/// project file's folder otherwise, as the file system names it. A path
/// that does not exist is an error and never falls back to its parent. The
/// look at the path is this shell's IO; the read goes through the port.
fn journal_folder(project: &Path) -> Result<PathBuf, String> {
    let is_folder = std::fs::metadata(project)
        .map_err(|error| format!("{}: {error}", project.display()))?
        .is_dir();
    let folder = if is_folder {
        project.to_path_buf()
    } else {
        project
            .parent()
            .filter(|dir| !dir.as_os_str().is_empty())
            .map_or_else(|| PathBuf::from("."), Path::to_path_buf)
    };
    signex_cli::confine::canonical(&folder)
        .map_err(|error| format!("{}: {error}", folder.display()))
}

fn print_line(text: &str) -> ExitCode {
    match writeln!(io::stdout().lock(), "{text}") {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => fail(&format!("writing to standard output: {error}")),
    }
}

fn fail(message: &str) -> ExitCode {
    eprintln!("signex-cli: {message}");
    ExitCode::from(EXIT_ERROR)
}
