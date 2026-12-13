//! `netlist` over in-memory projects: the two formats, the refusal for a
//! netlist with a hole (nothing written, exit 1), and the exits for a bad
//! variant, a project that cannot be read and a write that fails.

use std::path::PathBuf;

use crate::args::{NetlistArgs, NetlistFormat};
use crate::exit::ExitStatus;
use crate::outcome::Outcome;
use crate::project::read_project;
use crate::testing::{MemoryFiles, flat_fixture, hier_fixture, missing_child_project};

/// `netlist` over the project read as `run` reads it.
fn run_netlist(args: &NetlistArgs, files: &MemoryFiles) -> Outcome {
    super::run_netlist(args, files, read_project(files, &args.project))
}

fn args(
    project: &str,
    format: NetlistFormat,
    variant: Option<&str>,
    out: Option<&str>,
) -> NetlistArgs {
    NetlistArgs {
        project: PathBuf::from(project),
        format,
        variant: variant.map(str::to_string),
        out: out.map(PathBuf::from),
    }
}

#[test]
fn the_listing_goes_to_standard_output_with_the_nets_of_the_sheet() {
    let files = flat_fixture();

    let outcome = run_netlist(
        &args("p/flat.snxprj", NetlistFormat::Listing, None, None),
        &files,
    );

    assert_eq!(outcome.status, ExitStatus::Clean, "{:?}", outcome.stderr);
    assert!(files.written().is_empty());
    let listing = String::from_utf8(outcome.stdout).expect("a listing is UTF-8");
    for net in ["VIN", "GND", "OUT"] {
        assert!(listing.contains(net), "{net} is missing from:\n{listing}");
    }
}

#[test]
fn the_net_file_goes_to_out_through_the_port() {
    let files = flat_fixture();

    let outcome = run_netlist(
        &args("p/flat.snxprj", NetlistFormat::Net, None, Some("flat.net")),
        &files,
    );

    assert_eq!(outcome.status, ExitStatus::Clean, "{:?}", outcome.stderr);
    assert!(outcome.stdout.is_empty());
    assert_eq!(files.written(), [PathBuf::from("/work/flat.net")]);
    let net = files.get("/work/flat.net").expect("the file was written");
    assert!(String::from_utf8_lossy(&net).contains("VIN"));
}

#[test]
fn a_child_file_placed_twice_is_one_netlist_with_both_placements() {
    let files = hier_fixture();

    let outcome = run_netlist(
        &args("p/hier.snxprj", NetlistFormat::Net, None, Some("hier.net")),
        &files,
    );

    assert_eq!(outcome.status, ExitStatus::Clean, "{:?}", outcome.stderr);
    let net = files.get("/work/hier.net").expect("the file was written");
    let net = String::from_utf8_lossy(&net);
    for reference in ["R1", "R2", "C1", "C2"] {
        assert!(
            net.contains(reference),
            "{reference} is missing from:\n{net}"
        );
    }
}

#[test]
fn a_netlist_with_a_hole_is_refused_with_exit_one_and_nothing_is_written() {
    let files = missing_child_project();

    for format in [NetlistFormat::Listing, NetlistFormat::Net] {
        let outcome = run_netlist(&args("p/p.snxprj", format, None, Some("p.net")), &files);

        assert_eq!(outcome.status, ExitStatus::Failed, "{format:?}");
        assert!(outcome.stdout.is_empty());
        let said = outcome.stderr.join("\n");
        assert!(said.contains("could not be found"), "{said}");
        assert!(said.contains("refused"), "{said}");
    }
    assert!(files.written().is_empty());
}

#[test]
fn a_variant_is_refused_with_exit_two_and_nothing_is_written() {
    let files = crate::testing::variant_fixture();

    for variant in ["Lite", "Base", "Unknown"] {
        let outcome = run_netlist(
            &args(
                "p/variant.snxprj",
                NetlistFormat::Net,
                Some(variant),
                Some("v.net"),
            ),
            &files,
        );

        assert_eq!(outcome.status, ExitStatus::Usage, "{variant}");
        assert!(outcome.stdout.is_empty());
        assert!(
            outcome
                .stderr
                .join("\n")
                .contains("netlist has no variants"),
            "{:?}",
            outcome.stderr
        );
    }
    assert!(files.written().is_empty());
}

#[test]
fn a_project_that_cannot_be_read_exits_two() {
    let files = MemoryFiles::new();

    let outcome = run_netlist(
        &args("p/none.snxprj", NetlistFormat::Net, None, Some("x.net")),
        &files,
    );

    assert_eq!(outcome.status, ExitStatus::Usage);
    assert!(files.written().is_empty());
}

#[test]
fn a_write_that_fails_exits_two() {
    let files = flat_fixture().read_only();

    let outcome = run_netlist(
        &args("p/flat.snxprj", NetlistFormat::Net, None, Some("flat.net")),
        &files,
    );

    assert_eq!(outcome.status, ExitStatus::Usage);
    assert!(outcome.stderr.join("\n").contains("cannot write"));
}
