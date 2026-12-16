//! The adapter that runs a Tools ▸ External Tools program (`crate::external_tools`):
//! start it, drain its output, wait for it. Shell IO, like the launchers in
//! [`super::native`]: the program is one the person listed, and what it does
//! to a document it does through `signex-cli` and the agent socket.

use std::io::Read;
use std::path::Path;
use std::process::{Command, Stdio};

use crate::external_tools::ToolOutcome;

/// Bound on what is kept of a tool's stdout and of its stderr: the end of
/// each, which is where a summary or an error usually is.
const OUTPUT_TAIL: usize = 4 << 10;

/// Run `argv` in `dir` and wait for it. Blocking; call from a worker job.
#[allow(
    clippy::disallowed_methods,
    reason = "runs a program the person listed under Tools ▸ External Tools, not a browser or viewer"
)]
pub(crate) fn run_external_tool(
    name: String,
    argv: &[String],
    dir: Option<&Path>,
) -> Result<ToolOutcome, String> {
    let (program, args) = argv
        .split_first()
        .ok_or_else(|| format!("\"{name}\" names no program"))?;
    let mut command = Command::new(program);
    command
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    if let Some(dir) = dir {
        command.current_dir(dir);
    }
    let mut child = command
        .spawn()
        .map_err(|e| format!("External tool \"{name}\" could not start {program}: {e}"))?;
    let stdout = drain_tail(child.stdout.take());
    let stderr = drain_tail(child.stderr.take());
    let status = child
        .wait()
        .map_err(|e| format!("External tool \"{name}\": could not wait for it: {e}"))?;
    let text = |handle: std::thread::JoinHandle<Vec<u8>>| {
        String::from_utf8_lossy(&handle.join().unwrap_or_default()).into_owned()
    };
    Ok(ToolOutcome {
        name,
        code: status.code(),
        stdout: text(stdout),
        stderr: text(stderr),
    })
}

/// Read `pipe` to its end on a thread, keeping its last [`OUTPUT_TAIL`]
/// bytes, so a chatty tool never blocks on a full pipe.
fn drain_tail<R: Read + Send + 'static>(pipe: Option<R>) -> std::thread::JoinHandle<Vec<u8>> {
    // A blocking pipe read of a child process, inside the tool's job: the
    // child would stall on a full pipe if nobody drained it.
    // ast-grep-ignore: no-raw-spawn
    std::thread::spawn(move || {
        let mut kept = Vec::new();
        let Some(mut pipe) = pipe else {
            return kept;
        };
        let mut chunk = [0u8; 8192];
        loop {
            match pipe.read(&mut chunk) {
                Ok(0) | Err(_) => break,
                Ok(n) => {
                    kept.extend_from_slice(&chunk[..n]);
                    let excess = kept.len().saturating_sub(OUTPUT_TAIL);
                    kept.drain(..excess);
                }
            }
        }
        kept
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(unix)]
    #[test]
    fn run_waits_for_the_tool_and_keeps_its_output() {
        let dir = tempfile::tempdir().unwrap();
        let argv: Vec<String> = ["sh", "-c", "pwd; echo oops >&2; exit 3"]
            .iter()
            .map(|s| s.to_string())
            .collect();
        let outcome = run_external_tool("T".into(), &argv, Some(dir.path())).unwrap();
        assert_eq!(outcome.code, Some(3));
        let pwd = std::fs::canonicalize(dir.path()).unwrap();
        assert_eq!(
            std::fs::canonicalize(outcome.stdout.trim()).unwrap(),
            pwd,
            "it runs in the folder it was given"
        );
        assert_eq!(outcome.stderr.trim(), "oops");
    }

    #[test]
    fn a_program_that_does_not_exist_is_a_reason_not_a_panic() {
        let argv = vec!["signex-no-such-external-tool-3951".to_string()];
        let err = run_external_tool("T".into(), &argv, None).unwrap_err();
        assert!(
            err.contains("could not start signex-no-such-external-tool-3951"),
            "{err}"
        );
    }
}
