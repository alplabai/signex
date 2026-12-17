//! The hand-written command-line parser: `<subcommand> <project> [options]`.

use std::collections::BTreeMap;
use std::ffi::OsString;
use std::path::PathBuf;

use crate::args::{
    BomArgs, BomFormat, Command, ErcArgs, ErcFormat, FailOn, NetlistArgs, NetlistFormat,
    OutjobArgs, OutjobFormat, PdfArgs,
};
use crate::error::UsageError;

const FORMAT: &str = "--format";
const OUT: &str = "--out";
const FAIL_ON: &str = "--fail-on";
const VARIANT: &str = "--variant";
const PAGES: &str = "--pages";

/// The project and the option values of one subcommand, before they are typed.
struct Scanned {
    project: PathBuf,
    /// The second file, for the subcommand that takes one (`outjob`).
    job: Option<PathBuf>,
    values: BTreeMap<&'static str, String>,
}

impl Scanned {
    fn text(&mut self, option: &'static str) -> Option<String> {
        self.values.remove(option)
    }

    fn path(&mut self, option: &'static str) -> Option<PathBuf> {
        self.text(option).map(PathBuf::from)
    }

    fn choice<T: Copy + Default>(
        &mut self,
        option: &'static str,
        table: &[(&str, T)],
    ) -> Result<T, UsageError> {
        let Some(value) = self.text(option) else {
            return Ok(T::default());
        };
        match table.iter().find(|(name, _)| *name == value) {
            Some((_, chosen)) => Ok(*chosen),
            None => Err(UsageError::BadValue {
                option,
                value,
                expected: table
                    .iter()
                    .map(|(name, _)| *name)
                    .collect::<Vec<_>>()
                    .join("|"),
            }),
        }
    }
}

/// Parse the arguments after the program name as the process hands them. An
/// argument that is not valid Unicode is a usage error, not a panic.
pub fn parse_os(args: &[OsString]) -> Result<Command, UsageError> {
    let mut text = Vec::with_capacity(args.len());
    for arg in args {
        match arg.to_str() {
            Some(valid) => text.push(valid.to_string()),
            None => return Err(UsageError::NotUnicode(arg.to_string_lossy().into_owned())),
        }
    }
    parse(&text)
}

/// Parse the arguments after the program name.
pub fn parse(args: &[String]) -> Result<Command, UsageError> {
    let Some((name, rest)) = args.split_first() else {
        return Err(UsageError::NoCommand);
    };
    match name.as_str() {
        "--help" | "-h" => Err(UsageError::HelpRequested),
        "erc" => erc(rest),
        "bom" => bom(rest),
        "pdf" => pdf(rest),
        "netlist" => netlist(rest),
        "outjob" => outjob(rest),
        other => Err(UsageError::UnknownCommand(other.to_string())),
    }
}

fn erc(rest: &[String]) -> Result<Command, UsageError> {
    let mut scanned = scan("erc", &[FORMAT, OUT, FAIL_ON], rest)?;
    let format = scanned.choice(
        FORMAT,
        &[("text", ErcFormat::Text), ("json", ErcFormat::Json)],
    )?;
    let fail_on = scanned.choice(
        FAIL_ON,
        &[("error", FailOn::Error), ("warning", FailOn::Warning)],
    )?;
    Ok(Command::Erc(ErcArgs {
        format,
        fail_on,
        out: scanned.path(OUT),
        project: scanned.project,
    }))
}

fn bom(rest: &[String]) -> Result<Command, UsageError> {
    let mut scanned = scan("bom", &[FORMAT, VARIANT, OUT], rest)?;
    let format = scanned.choice(
        FORMAT,
        &[
            ("csv", BomFormat::Csv),
            ("html", BomFormat::Html),
            ("xlsx", BomFormat::Xlsx),
        ],
    )?;
    Ok(Command::Bom(BomArgs {
        format,
        variant: scanned.text(VARIANT),
        out: scanned.path(OUT),
        project: scanned.project,
    }))
}

fn pdf(rest: &[String]) -> Result<Command, UsageError> {
    let mut scanned = scan("pdf", &[PAGES, VARIANT, OUT], rest)?;
    Ok(Command::Pdf(PdfArgs {
        pages: scanned.text(PAGES),
        variant: scanned.text(VARIANT),
        out: scanned.path(OUT),
        project: scanned.project,
    }))
}

fn netlist(rest: &[String]) -> Result<Command, UsageError> {
    let mut scanned = scan("netlist", &[FORMAT, VARIANT, OUT], rest)?;
    let format = scanned.choice(
        FORMAT,
        &[
            ("net", NetlistFormat::Net),
            ("listing", NetlistFormat::Listing),
        ],
    )?;
    Ok(Command::Netlist(NetlistArgs {
        format,
        variant: scanned.text(VARIANT),
        out: scanned.path(OUT),
        project: scanned.project,
    }))
}

fn outjob(rest: &[String]) -> Result<Command, UsageError> {
    let mut scanned = scan_files("outjob", &[FORMAT, OUT], rest, true)?;
    let format = scanned.choice(
        FORMAT,
        &[("text", OutjobFormat::Text), ("json", OutjobFormat::Json)],
    )?;
    let job = scanned
        .job
        .take()
        .ok_or(UsageError::MissingJob { command: "outjob" })?;
    Ok(Command::Outjob(OutjobArgs {
        format,
        job,
        out: scanned.path(OUT),
        project: scanned.project,
    }))
}

/// Split one subcommand's arguments into its project and its option values.
/// An option takes `--name value` or `--name=value`, at most once.
fn scan(
    command: &'static str,
    allowed: &[&'static str],
    rest: &[String],
) -> Result<Scanned, UsageError> {
    scan_files(command, allowed, rest, false)
}

/// [`scan`], for a subcommand that also takes a second file when `takes_job`:
/// the first plain argument is the project, the second the job.
fn scan_files(
    command: &'static str,
    allowed: &[&'static str],
    rest: &[String],
    takes_job: bool,
) -> Result<Scanned, UsageError> {
    let mut project: Option<PathBuf> = None;
    let mut job: Option<PathBuf> = None;
    let mut values = BTreeMap::new();
    let mut items = rest.iter();
    while let Some(item) = items.next() {
        if item == "--help" || item == "-h" {
            return Err(UsageError::HelpRequested);
        }
        if !item.starts_with('-') || item == "-" {
            if project.is_some() && takes_job && job.is_none() {
                job = Some(PathBuf::from(item));
                continue;
            }
            if project.is_some() {
                return Err(UsageError::UnexpectedArgument {
                    command,
                    argument: item.clone(),
                });
            }
            project = Some(PathBuf::from(item));
            continue;
        }
        let (name, inline) = match item.split_once('=') {
            Some((name, value)) if name.starts_with("--") => (name, Some(value.to_string())),
            _ => (item.as_str(), None),
        };
        let Some(&option) = allowed.iter().find(|candidate| **candidate == name) else {
            return Err(UsageError::UnknownOption {
                command,
                option: name.to_string(),
            });
        };
        let value = match inline {
            Some(value) => value,
            None => match items.next() {
                Some(next) if !next.starts_with("--") => next.clone(),
                _ => return Err(UsageError::MissingValue { option }),
            },
        };
        if value.is_empty() {
            return Err(UsageError::MissingValue { option });
        }
        if values.insert(option, value).is_some() {
            return Err(UsageError::DuplicateOption { option });
        }
    }
    let project = project.ok_or(UsageError::MissingProject { command })?;
    Ok(Scanned {
        project,
        job,
        values,
    })
}

#[cfg(test)]
mod tests;
