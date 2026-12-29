//! `signex-textconv`: a footprint file on standard input, its diff text on
//! standard output (docs/CLI.md, "library textconv"). git runs it through the
//! command `signex_library::import_snapshot::textconv_program_command` writes.

use std::io::{self, Read, Write};
use std::process::ExitCode;

const USAGE: &str = "usage: signex-textconv < <file.snxfpt>";
/// A usage or stream error, as `signex-cli` exits.
const EXIT_ERROR: u8 = 2;

fn main() -> ExitCode {
    // A file name as an argument would otherwise wait on the terminal.
    if std::env::args_os().len() > 1 {
        eprintln!("{USAGE}");
        return ExitCode::from(EXIT_ERROR);
    }
    match filter(&mut io::stdin().lock(), &mut io::stdout().lock()) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("signex-textconv: {error}");
            ExitCode::from(EXIT_ERROR)
        }
    }
}

fn filter(input: &mut impl Read, output: &mut impl Write) -> io::Result<()> {
    let mut bytes = Vec::new();
    input.read_to_end(&mut bytes)?;
    output.write_all(&signex_library::textconv_footprint_bytes(bytes))?;
    output.flush()
}
