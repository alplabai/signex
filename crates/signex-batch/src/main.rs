//! `signex-batch`: thin entry over the library; the argument model is in `lib.rs`.

use std::process::ExitCode;

use signex_batch::{Command, ExitStatus, USAGE, UsageError, parse};

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let status = match parse(&args) {
        Ok(command) => {
            eprintln!("signex-batch: `{}` is not implemented yet", name(&command));
            ExitStatus::Usage
        }
        Err(UsageError::HelpRequested) => {
            print!("{USAGE}");
            ExitStatus::Clean
        }
        Err(UsageError::NoCommand) => {
            eprint!("{USAGE}");
            ExitStatus::Usage
        }
        Err(error) => {
            eprintln!("signex-batch: {error}");
            eprint!("{USAGE}");
            ExitStatus::Usage
        }
    };
    ExitCode::from(status.code())
}

fn name(command: &Command) -> &'static str {
    match command {
        Command::Erc(_) => "erc",
        Command::Bom(_) => "bom",
        Command::Pdf(_) => "pdf",
        Command::Netlist(_) => "netlist",
    }
}
