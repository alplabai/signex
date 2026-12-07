use std::path::PathBuf;

use super::*;

fn words(line: &str) -> Vec<String> {
    line.split_whitespace().map(String::from).collect()
}

fn parsed(line: &str) -> Command {
    parse(&words(line)).expect("the line parses")
}

fn refused(line: &str) -> UsageError {
    parse(&words(line)).expect_err("the line is refused")
}

#[test]
fn erc_defaults_to_text_and_fail_on_error() {
    let Command::Erc(args) = parsed("erc board.snxprj") else {
        panic!("not erc");
    };
    assert_eq!(args.project, PathBuf::from("board.snxprj"));
    assert_eq!(args.format, ErcFormat::Text);
    assert_eq!(args.fail_on, FailOn::Error);
    assert_eq!(args.out, None);
}

#[test]
fn erc_reads_every_option() {
    let Command::Erc(args) =
        parsed("erc board.snxprj --format json --out report.json --fail-on warning")
    else {
        panic!("not erc");
    };
    assert_eq!(args.format, ErcFormat::Json);
    assert_eq!(args.out, Some(PathBuf::from("report.json")));
    assert_eq!(args.fail_on, FailOn::Warning);
}

#[test]
fn options_may_come_before_the_project_and_take_equals() {
    let Command::Erc(args) = parsed("erc --fail-on=error --format=json board.snxprj") else {
        panic!("not erc");
    };
    assert_eq!(args.project, PathBuf::from("board.snxprj"));
    assert_eq!(args.format, ErcFormat::Json);
    assert_eq!(args.fail_on, FailOn::Error);
}

#[test]
fn bom_defaults_to_csv_and_reads_variant_and_out() {
    let Command::Bom(args) = parsed("bom board.snxprj") else {
        panic!("not bom");
    };
    assert_eq!(args.format, BomFormat::Csv);
    assert_eq!(args.variant, None);
    assert_eq!(args.out, None);

    let Command::Bom(args) = parsed("bom board.snxprj --format xlsx --variant Lite --out out/bom")
    else {
        panic!("not bom");
    };
    assert_eq!(args.format, BomFormat::Xlsx);
    assert_eq!(args.variant.as_deref(), Some("Lite"));
    assert_eq!(args.out, Some(PathBuf::from("out/bom")));
}

#[test]
fn bom_accepts_html() {
    let Command::Bom(args) = parsed("bom board.snxprj --format html") else {
        panic!("not bom");
    };
    assert_eq!(args.format, BomFormat::Html);
}

#[test]
fn pdf_carries_the_pages_string_untouched() {
    let Command::Pdf(args) = parsed("pdf board.snxprj --pages 1,3-5 --variant A --out b.pdf")
    else {
        panic!("not pdf");
    };
    assert_eq!(args.pages.as_deref(), Some("1,3-5"));
    assert_eq!(args.variant.as_deref(), Some("A"));
    assert_eq!(args.out, Some(PathBuf::from("b.pdf")));

    let Command::Pdf(args) = parsed("pdf board.snxprj") else {
        panic!("not pdf");
    };
    assert_eq!(args.pages, None);
}

#[test]
fn netlist_defaults_to_net_and_accepts_listing() {
    let Command::Netlist(args) = parsed("netlist board.snxprj") else {
        panic!("not netlist");
    };
    assert_eq!(args.format, NetlistFormat::Net);

    let Command::Netlist(args) =
        parsed("netlist board.snxprj --format listing --variant V --out x.net")
    else {
        panic!("not netlist");
    };
    assert_eq!(args.format, NetlistFormat::Listing);
    assert_eq!(args.variant.as_deref(), Some("V"));
    assert_eq!(args.out, Some(PathBuf::from("x.net")));
}

#[test]
fn no_arguments_is_no_command() {
    assert_eq!(parse(&[]), Err(UsageError::NoCommand));
}

#[test]
fn help_is_not_a_fault() {
    assert_eq!(refused("--help"), UsageError::HelpRequested);
    assert_eq!(refused("-h"), UsageError::HelpRequested);
    assert_eq!(refused("erc --help"), UsageError::HelpRequested);
    assert_eq!(refused("bom board.snxprj -h"), UsageError::HelpRequested);
}

#[test]
fn unknown_subcommand_is_refused() {
    assert_eq!(
        refused("serve board.snxprj"),
        UsageError::UnknownCommand("serve".into())
    );
    assert_eq!(
        refused("--verbose"),
        UsageError::UnknownCommand("--verbose".into())
    );
}

#[test]
fn outjob_takes_a_project_and_a_job_and_defaults_to_text() {
    let Command::Outjob(args) = parsed("outjob board.snxprj fab.snxout") else {
        panic!("not outjob");
    };
    assert_eq!(args.project, PathBuf::from("board.snxprj"));
    assert_eq!(args.job, PathBuf::from("fab.snxout"));
    assert_eq!(args.out, None);
    assert_eq!(args.format, OutjobFormat::Text);
}

#[test]
fn outjob_reads_out_and_format_before_or_after_the_files() {
    let Command::Outjob(args) =
        parsed("outjob --out=release board.snxprj fab.snxout --format json")
    else {
        panic!("not outjob");
    };
    assert_eq!(args.project, PathBuf::from("board.snxprj"));
    assert_eq!(args.job, PathBuf::from("fab.snxout"));
    assert_eq!(args.out, Some(PathBuf::from("release")));
    assert_eq!(args.format, OutjobFormat::Json);
}

#[test]
fn outjob_needs_both_files_and_refuses_a_third() {
    assert_eq!(
        refused("outjob"),
        UsageError::MissingProject { command: "outjob" }
    );
    assert_eq!(
        refused("outjob board.snxprj"),
        UsageError::MissingJob { command: "outjob" }
    );
    assert_eq!(
        refused("outjob board.snxprj fab.snxout more.snxout"),
        UsageError::UnexpectedArgument {
            command: "outjob",
            argument: "more.snxout".into()
        }
    );
    // The other subcommands still take one project.
    assert_eq!(
        refused("erc board.snxprj fab.snxout"),
        UsageError::UnexpectedArgument {
            command: "erc",
            argument: "fab.snxout".into()
        }
    );
}

#[test]
fn outjob_has_no_variant_or_pages() {
    assert_eq!(
        refused("outjob board.snxprj fab.snxout --variant A"),
        UsageError::UnknownOption {
            command: "outjob",
            option: "--variant".into()
        }
    );
}

#[test]
fn unknown_option_is_refused() {
    assert_eq!(
        refused("erc board.snxprj --color"),
        UsageError::UnknownOption {
            command: "erc",
            option: "--color".into()
        }
    );
    // `--variant` belongs to bom, pdf and netlist, not erc.
    assert_eq!(
        refused("erc board.snxprj --variant A"),
        UsageError::UnknownOption {
            command: "erc",
            option: "--variant".into()
        }
    );
    // `--format` is not a pdf option.
    assert_eq!(
        refused("pdf board.snxprj --format csv"),
        UsageError::UnknownOption {
            command: "pdf",
            option: "--format".into()
        }
    );
    assert_eq!(
        refused("bom board.snxprj -x"),
        UsageError::UnknownOption {
            command: "bom",
            option: "-x".into()
        }
    );
}

#[test]
fn missing_project_is_refused_for_every_subcommand() {
    for command in ["erc", "bom", "pdf", "netlist"] {
        assert_eq!(
            refused(command),
            UsageError::MissingProject { command },
            "{command}"
        );
    }
    assert_eq!(
        refused("erc --format json"),
        UsageError::MissingProject { command: "erc" }
    );
}

#[test]
fn a_second_project_is_refused() {
    assert_eq!(
        refused("erc a.snxprj b.snxprj"),
        UsageError::UnexpectedArgument {
            command: "erc",
            argument: "b.snxprj".into()
        }
    );
}

#[test]
fn bad_format_values_are_refused_with_the_choices() {
    assert_eq!(
        refused("erc board.snxprj --format csv"),
        UsageError::BadValue {
            option: "--format",
            value: "csv".into(),
            expected: "text|json".into()
        }
    );
    assert_eq!(
        refused("bom board.snxprj --format pdf"),
        UsageError::BadValue {
            option: "--format",
            value: "pdf".into(),
            expected: "csv|html|xlsx".into()
        }
    );
    assert_eq!(
        refused("netlist board.snxprj --format csv"),
        UsageError::BadValue {
            option: "--format",
            value: "csv".into(),
            expected: "net|listing".into()
        }
    );
}

#[test]
fn bad_fail_on_value_is_refused() {
    assert_eq!(
        refused("erc board.snxprj --fail-on info"),
        UsageError::BadValue {
            option: "--fail-on",
            value: "info".into(),
            expected: "error|warning".into()
        }
    );
}

#[test]
fn an_option_without_a_value_is_refused() {
    assert_eq!(
        refused("erc board.snxprj --out"),
        UsageError::MissingValue { option: "--out" }
    );
    assert_eq!(
        refused("erc board.snxprj --out --format json"),
        UsageError::MissingValue { option: "--out" }
    );
    assert_eq!(
        refused("bom board.snxprj --variant="),
        UsageError::MissingValue {
            option: "--variant"
        }
    );
}

#[test]
fn a_repeated_option_is_refused() {
    assert_eq!(
        refused("netlist board.snxprj --format net --format listing"),
        UsageError::DuplicateOption { option: "--format" }
    );
}

#[test]
fn valid_text_parses_the_same_through_the_os_entry() {
    let args: Vec<OsString> = words("erc board.snxprj")
        .into_iter()
        .map(Into::into)
        .collect();
    assert_eq!(parse_os(&args), Ok(parsed("erc board.snxprj")));
}

/// A project name that is not Unicode is a usage error (exit 2), not a panic.
#[cfg(unix)]
#[test]
fn an_argument_that_is_not_unicode_is_a_usage_error() {
    use std::os::unix::ffi::OsStringExt;

    let args = [
        OsString::from("erc"),
        OsString::from_vec(b"bo\xFFard.snxprj".to_vec()),
    ];
    let error = parse_os(&args).expect_err("refused");
    assert_eq!(
        error,
        UsageError::NotUnicode("bo\u{FFFD}ard.snxprj".to_string())
    );
}

#[test]
fn usage_errors_read_as_sentences() {
    let error = refused("erc board.snxprj --fail-on info");
    assert_eq!(
        error.to_string(),
        "`--fail-on` is `info`; expected error|warning"
    );
}
