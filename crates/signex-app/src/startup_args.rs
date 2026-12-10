//! Command-line document arguments (#317).
//!
//! The installers register Signex as the handler for its native file
//! types (`signex.exe "%1"`, `Exec=signex %F`), so the OS launches the
//! binary with the document path(s) as positional arguments. This module
//! turns that argv tail into the paths to open — nothing else. Opening
//! goes through the ordinary `FileMsg::Opened` flow, which already knows
//! every supported extension and reports failures.

use std::ffi::OsString;
use std::io;
use std::path::{Component, Path, PathBuf};

/// Paths named on the command line, made absolute against `cwd`, the
/// working directory, or the error reading it.
///
/// `args` is argv *without* the program name. Anything starting with `-`
/// is a flag this app does not own and is skipped, as is an empty
/// argument, up to a literal `--`: every argument after it is a path, so
/// a file named `-a.snxsch` opens as `signex -- -a.snxsch`. Extensions are
/// deliberately not filtered: an unsupported file must reach the open flow
/// so the user sees an error rather than an empty workspace.
///
/// A relative path is never passed on as relative: a sheet opened from one
/// has no folder, so its child-sheet references resolve against nothing.
/// When the working directory cannot be read, the first relative path is
/// refused with a message saying why; absolute paths need no working
/// directory.
pub fn document_paths<I>(args: I, cwd: Result<&Path, &io::Error>) -> Result<Vec<PathBuf>, String>
where
    I: IntoIterator<Item = OsString>,
{
    let mut after_double_dash = false;
    args.into_iter()
        .filter(|arg| {
            if after_double_dash {
                return !arg.is_empty();
            }
            if arg == "--" {
                after_double_dash = true;
                return false;
            }
            !arg.is_empty() && !arg.to_string_lossy().starts_with('-')
        })
        .map(|arg| absolute(PathBuf::from(arg), cwd))
        .collect()
}

/// `path` as an absolute path, or why it cannot be made one.
///
/// A drive-relative Windows path (`C:foo`, a prefix without a root) is
/// resolved against that drive's working directory: `cwd.join` would
/// replace `cwd` with it and leave it relative.
fn absolute(path: PathBuf, cwd: Result<&Path, &io::Error>) -> Result<PathBuf, String> {
    if path.is_absolute() {
        return Ok(path);
    }
    let cwd = cwd.map_err(|why| unresolved(&path, "the working directory cannot be read", why))?;
    if matches!(path.components().next(), Some(Component::Prefix(_))) {
        return std::path::absolute(&path).map_err(|why| {
            unresolved(
                &path,
                "its drive's working directory cannot be resolved",
                &why,
            )
        });
    }
    Ok(cwd.join(path))
}

/// Why the relative `path` cannot be made absolute: `cause` says what failed.
fn unresolved(path: &Path, cause: &str, why: &io::Error) -> String {
    format!(
        "cannot open {}: it is a relative path and {cause} ({why}); pass an absolute path",
        path.display()
    )
}

/// What the command line asks the process to do.
#[derive(Debug, PartialEq, Eq)]
pub enum StartupAction {
    /// `--version` / `-V`: print the version and exit without a window.
    PrintVersion,
    /// `--help` / `-h`: print usage and exit without a window.
    PrintHelp,
    /// Launch the GUI, opening these documents (possibly none), every one
    /// an absolute path.
    Launch(Vec<PathBuf>),
    /// A document path cannot be resolved: print why and exit without a
    /// window.
    Refused(String),
}

/// Classify argv (without the program name). `--version` / `--help` win
/// over everything else before a literal `--`, in argument order, so the
/// early-exit paths never need a display or GPU.
pub fn startup_action<I>(args: I, cwd: Result<&Path, &io::Error>) -> StartupAction
where
    I: IntoIterator<Item = OsString>,
{
    let args: Vec<OsString> = args.into_iter().collect();
    for arg in &args {
        match arg.to_str() {
            Some("--version" | "-V") => return StartupAction::PrintVersion,
            Some("--help" | "-h") => return StartupAction::PrintHelp,
            Some("--") => break,
            _ => {}
        }
    }
    match document_paths(args, cwd) {
        Ok(paths) => StartupAction::Launch(paths),
        Err(why) => StartupAction::Refused(why),
    }
}

/// Text printed by `--version`, led by the binary's name `binary_name`.
pub fn version_text(binary_name: &str) -> String {
    format!("{binary_name} {}", env!("CARGO_PKG_VERSION"))
}

/// Text printed by `--help`, naming the binary `binary_name`.
pub fn help_text(binary_name: &str) -> String {
    [
        version_text(binary_name).as_str(),
        "",
        &format!("Usage: {binary_name} [OPTIONS] [FILE]..."),
        "",
        "Arguments:",
        "  [FILE]...  Documents to open at startup (.snxsch, .snxpcb, .snxprj, ...)",
        "",
        "Options:",
        "  -V, --version  Print the version and exit",
        "  -h, --help     Print this help and exit",
    ]
    .join(
        "
",
    )
}

/// [`startup_action`] over the real process argv and working directory.
/// An unreadable working directory only refuses relative paths: absolute
/// paths (what every OS launcher passes) still work.
pub fn startup_action_from_env() -> StartupAction {
    let cwd = std::env::current_dir();
    startup_action(std::env::args_os().skip(1), cwd.as_deref())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(list: &[&str]) -> Vec<OsString> {
        list.iter().map(OsString::from).collect()
    }

    #[test]
    fn no_arguments_opens_nothing() {
        assert_eq!(
            document_paths(args(&[]), Ok(Path::new("/work"))),
            Ok(vec![])
        );
    }

    #[test]
    fn relative_path_resolves_against_cwd() {
        let cwd = Path::new("/work");
        assert_eq!(
            document_paths(args(&["a/b.snxsch"]), Ok(cwd)),
            Ok(vec![cwd.join("a/b.snxsch")])
        );
    }

    #[test]
    fn absolute_path_is_kept_as_is() {
        let abs = std::env::temp_dir().join("p.snxprj");
        let got = document_paths(
            vec![abs.clone().into_os_string()],
            Ok(Path::new("/somewhere/else")),
        );
        assert_eq!(got, Ok(vec![abs]));
    }

    #[test]
    fn flags_and_empty_arguments_are_ignored() {
        let cwd = Path::new("/work");
        assert_eq!(
            document_paths(args(&["--foo", "", "-x", "a.snxsch"]), Ok(cwd)),
            Ok(vec![cwd.join("a.snxsch")])
        );
    }

    /// After a literal `--` every argument is a path, even one that starts
    /// with "-" (#3749).
    #[test]
    fn arguments_after_a_double_dash_are_paths() {
        let cwd = Path::new("/work");
        assert_eq!(
            document_paths(args(&["-x", "--", "-a.snxsch", "--", "b.snxsch"]), Ok(cwd)),
            Ok(vec![
                cwd.join("-a.snxsch"),
                cwd.join("--"),
                cwd.join("b.snxsch")
            ])
        );
        assert_eq!(
            startup_action(args(&["--", "--help"]), Ok(cwd)),
            StartupAction::Launch(vec![cwd.join("--help")])
        );
    }

    #[test]
    fn several_paths_keep_their_order() {
        let cwd = Path::new("/work");
        assert_eq!(
            document_paths(args(&["b.snxsch", "a.snxpcb", "p.snxprj"]), Ok(cwd)),
            Ok(vec![
                cwd.join("b.snxsch"),
                cwd.join("a.snxpcb"),
                cwd.join("p.snxprj")
            ])
        );
    }

    #[test]
    fn unsupported_extension_is_passed_through_for_the_open_flow_to_report() {
        let cwd = Path::new("/work");
        assert_eq!(
            document_paths(args(&["notes.txt"]), Ok(cwd)),
            Ok(vec![cwd.join("notes.txt")])
        );
    }

    #[test]
    fn version_flag_requests_version_even_with_paths() {
        let cwd = Path::new("/work");
        assert_eq!(
            startup_action(args(&["a.snxsch", "--version"]), Ok(cwd)),
            StartupAction::PrintVersion
        );
        assert_eq!(
            startup_action(args(&["-V"]), Ok(cwd)),
            StartupAction::PrintVersion
        );
    }

    #[test]
    fn help_flag_requests_help() {
        let cwd = Path::new("/work");
        assert_eq!(
            startup_action(args(&["--help"]), Ok(cwd)),
            StartupAction::PrintHelp
        );
        assert_eq!(
            startup_action(args(&["-h"]), Ok(cwd)),
            StartupAction::PrintHelp
        );
    }

    #[test]
    fn no_early_exit_flag_launches_with_the_paths() {
        let cwd = Path::new("/work");
        assert_eq!(
            startup_action(args(&["--foo", "a.snxsch"]), Ok(cwd)),
            StartupAction::Launch(vec![cwd.join("a.snxsch")])
        );
        assert_eq!(
            startup_action(args(&[]), Ok(cwd)),
            StartupAction::Launch(vec![])
        );
    }

    /// #2619: with no readable working directory a relative sheet path is
    /// refused by name, never passed on relative.
    #[test]
    fn a_relative_path_is_refused_when_the_working_directory_cannot_be_read() {
        let unreadable = io::Error::new(io::ErrorKind::NotFound, "the folder was removed");
        let why = document_paths(args(&["sheets/top.snxsch"]), Err(&unreadable))
            .expect_err("a relative path has nothing to resolve against");
        let shown = Path::new("sheets/top.snxsch").display().to_string();
        assert!(why.contains(&shown), "{why}");
        assert!(why.contains("working directory cannot be read"), "{why}");
        assert!(why.contains("the folder was removed"), "{why}");
        assert_eq!(
            startup_action(args(&["top.snxsch"]), Err(&unreadable)),
            StartupAction::Refused(
                document_paths(args(&["top.snxsch"]), Err(&unreadable)).expect_err("refused")
            )
        );
    }

    /// #2619: an absolute path needs no working directory.
    #[test]
    fn an_absolute_path_opens_when_the_working_directory_cannot_be_read() {
        let unreadable = io::Error::new(io::ErrorKind::NotFound, "the folder was removed");
        let abs = std::env::temp_dir().join("top.snxsch");
        assert_eq!(
            startup_action(vec![abs.clone().into_os_string()], Err(&unreadable)),
            StartupAction::Launch(vec![abs])
        );
    }

    /// Every launched path is absolute, so a sheet always has a folder for
    /// its child-sheet references.
    #[test]
    fn launched_paths_are_absolute() {
        let cwd = std::env::temp_dir();
        let StartupAction::Launch(paths) =
            startup_action(args(&["a.snxsch", "sub/b.snxpcb"]), Ok(cwd.as_path()))
        else {
            panic!("expected a launch");
        };
        assert!(paths.iter().all(|path| path.is_absolute()), "{paths:?}");
    }

    /// #2646: a drive-relative path (`C:foo`) is made absolute too; a
    /// rooted path takes the working directory's drive, and UNC and
    /// verbatim paths pass through unchanged.
    #[cfg(windows)]
    #[test]
    fn windows_path_shapes_launch_absolute() {
        let cwd = std::env::current_dir().expect("working directory");
        let resolve = |arg: &str| absolute(PathBuf::from(arg), Ok(cwd.as_path()));
        let drive_relative = resolve("C:foo.snxsch").expect("resolved");
        assert!(drive_relative.is_absolute(), "{drive_relative:?}");
        assert!(drive_relative.ends_with("foo.snxsch"), "{drive_relative:?}");
        let rooted = resolve(r"\foo.snxsch").expect("resolved");
        assert!(rooted.is_absolute(), "{rooted:?}");
        for kept in [r"\\server\share\foo.snxsch", r"\\?\C:\foo.snxsch"] {
            assert_eq!(resolve(kept), Ok(PathBuf::from(kept)));
        }
    }

    #[test]
    fn version_text_carries_the_crate_version() {
        assert!(version_text("signex").ends_with(env!("CARGO_PKG_VERSION")));
        assert!(help_text("signex").contains("--version"));
    }

    /// #2958: the Community names are what they were, and another binary's
    /// name replaces them in the version and the usage line.
    #[test]
    fn help_and_version_name_the_binary() {
        assert_eq!(
            version_text("signex"),
            format!("signex {}", env!("CARGO_PKG_VERSION"))
        );
        assert!(help_text("signex").contains("Usage: signex [OPTIONS] [FILE]..."));

        let help = help_text("acme-eda");
        assert!(help.starts_with(&version_text("acme-eda")), "{help}");
        assert!(
            help.contains("Usage: acme-eda [OPTIONS] [FILE]..."),
            "{help}"
        );
        assert!(!help.contains("signex"), "{help}");
    }
}
