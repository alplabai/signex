//! #1304 U7: the files the GUI's export handlers write and the files
//! `signex-batch` writes are the same bytes, for the BOM (csv, html, xlsx),
//! the netlist (`.net` and listing) and the PDF, over the three parity
//! fixtures in `crates/signex-batch/tests/fixtures` (flat; hierarchical with a
//! sheet placed twice; one with the variant `Lite`), and, for the BOM's
//! library columns (#3639), over `bom_lib`, whose project declares a library
//! the app mounts and the CLI reads; the DRC of a rule that measures part
//! bodies (#3663) is compared over `board_models`, whose declared library
//! holds a 3D model. They sit under `export` so the private
//! scope builder is in reach; signex-batch is a dev-dependency. Where the CLI
//! differs on purpose (clock pinned to noon on [`DAY`], PDF palette and 300
//! dpi, the listing on the handler's scope, xlsx `created`/`modified` stamps
//! blanked), the GUI side takes the CLI's inputs: see `docs/BATCH_CLI.md`,
//! "Parity tests".

use std::io::Read;
use std::path::PathBuf;

use signex_batch::{BomFormat, NetlistFormat};

mod board_jobs;
mod cli;
mod disk;
mod drc_notes;
mod erc;
mod gui;
mod job_image;
mod job_ports;
mod library;
mod outjob;
mod package;
mod project_font;
mod skipped_sheet_parity;

/// The day both clocks are pinned to.
const DAY: (i32, u32, u32) = (2026, 11, 27);

macro_rules! fixture_file {
    ($relative:literal) => {
        &include_bytes!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../signex-batch/tests/fixtures/",
            $relative
        ))[..]
    };
}

/// A parity fixture project.
#[derive(Clone, Copy, Debug)]
pub(super) enum Fixture {
    Flat,
    Hier,
    Variant,
    /// One finding hidden by a net waiver (the ERC parity tests only).
    ErcWaived,
    /// One unwaived ERC error (the ERC parity tests only).
    ErcError,
    /// One placed image whose file is not there (the ERC parity tests only).
    ErcImage,
    /// One finding of each layout rule (#3665) on two sheets, one on the
    /// project's frame template and one on a built-in (the ERC parity tests
    /// only).
    ErcLayout,
    /// One finding of each layout policy rule (#3666) on a top sheet and the
    /// child it places (the ERC parity tests only).
    ErcPolicy,
    /// Parts placed from a library the project declares (the BOM's library
    /// columns, `library.rs`).
    BomLib,
    /// The flat project with one placed image whose file is there (the job
    /// parity test: a job's PDF and PNG draw it, #3650).
    JobImage,
    /// The flat project with one placed image whose file is not there (the
    /// job parity test: both sides say so and still write, #3650).
    JobImageMissing,
    /// The hierarchical project whose sheet placed twice holds a Global
    /// label the top sheet has too (the job parity test: the pages print
    /// the cross references, #3650).
    JobPorts,
    /// The flat sheet over a saved board with an outline, parts (one not in
    /// the BOM), a track and a via (the board job parity tests).
    Board,
    /// [`Self::Board`] with two tracks of different nets 0.05 mm apart: a DRC
    /// clearance error.
    BoardCrowded,
    /// [`Self::Board`] whose C1 came from a library the project declares,
    /// whose footprint embeds a 6 mm tall 3D model, and whose project stores
    /// a rule capping part height at 5 mm (the DRC body parity, #3663).
    BoardModels,
    /// [`Self::Board`] whose project stores DRC rules that make run notes
    /// and no finding (the DRC note parity test, #3675).
    BoardNotes,
    /// [`Self::Board`] whose project stores a rules section with no DRC
    /// rule in it, so both sides check against the project's rules (#4259)
    /// and state the same source (the board job byte parity).
    BoardRules,
    /// [`Self::Hier`] with no child sheet file (the Validate parity, #3920).
    HierMissingChild,
    /// [`Self::Flat`] whose project also lists a page that is not on disk and
    /// that no symbol places (the Validate parity, #3920).
    FlatMissingPage,
}

impl Fixture {
    /// The folder both sides hold the project in.
    pub(super) const DIR: &'static str = "/work/p";

    const ALL: [Self; 3] = [Self::Flat, Self::Hier, Self::Variant];

    fn name(self) -> &'static str {
        match self {
            Self::Flat | Self::JobImage | Self::JobImageMissing | Self::FlatMissingPage => "flat",
            Self::Hier | Self::JobPorts | Self::HierMissingChild => "hier",
            Self::Variant => "variant",
            Self::ErcWaived => "erc_waived",
            Self::ErcError => "erc_error",
            Self::ErcImage => "erc_image",
            Self::ErcLayout => "erc_layout",
            Self::ErcPolicy => "erc_policy",
            Self::BomLib => "bom_lib",
            Self::Board | Self::BoardCrowded | Self::BoardNotes | Self::BoardRules => "board",
            Self::BoardModels => "board_models",
        }
    }

    /// The fixture's folder on disk: what the GUI mounts its library from,
    /// and what the CLI side's library port reads, under [`Self::DIR`].
    pub(super) fn disk_dir(self) -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../signex-batch/tests/fixtures")
            .join(self.name())
    }

    pub(super) fn project_path(self) -> PathBuf {
        PathBuf::from(Self::DIR).join(format!("{}.snxprj", self.name()))
    }

    /// File name and bytes, the project file first.
    pub(super) fn files(self) -> Vec<(&'static str, &'static [u8])> {
        match self {
            Self::Flat => vec![
                ("flat.snxprj", fixture_file!("flat/flat.snxprj")),
                ("main.snxsch", fixture_file!("flat/main.snxsch")),
            ],
            Self::Hier => vec![
                ("hier.snxprj", fixture_file!("hier/hier.snxprj")),
                ("top.snxsch", fixture_file!("hier/top.snxsch")),
                ("stage.snxsch", fixture_file!("hier/stage.snxsch")),
            ],
            Self::Variant => vec![
                ("variant.snxprj", fixture_file!("variant/variant.snxprj")),
                ("main.snxsch", fixture_file!("variant/main.snxsch")),
            ],
            Self::ErcWaived => vec![
                (
                    "erc_waived.snxprj",
                    fixture_file!("erc_waived/erc_waived.snxprj"),
                ),
                ("main.snxsch", fixture_file!("erc_waived/main.snxsch")),
            ],
            Self::ErcError => vec![
                (
                    "erc_error.snxprj",
                    fixture_file!("erc_error/erc_error.snxprj"),
                ),
                ("main.snxsch", fixture_file!("erc_error/main.snxsch")),
            ],
            Self::ErcImage => vec![
                (
                    "erc_image.snxprj",
                    fixture_file!("erc_image/erc_image.snxprj"),
                ),
                ("main.snxsch", fixture_file!("erc_image/main.snxsch")),
            ],
            Self::ErcLayout => vec![
                (
                    "erc_layout.snxprj",
                    fixture_file!("erc_layout/erc_layout.snxprj"),
                ),
                ("main.snxsch", fixture_file!("erc_layout/main.snxsch")),
                ("builtin.snxsch", fixture_file!("erc_layout/builtin.snxsch")),
                (
                    "templates/frames/acme_a4.snxsht",
                    fixture_file!("erc_layout/templates/frames/acme_a4.snxsht"),
                ),
            ],
            Self::ErcPolicy => vec![
                (
                    "erc_policy.snxprj",
                    fixture_file!("erc_policy/erc_policy.snxprj"),
                ),
                ("top.snxsch", fixture_file!("erc_policy/top.snxsch")),
                ("child.snxsch", fixture_file!("erc_policy/child.snxsch")),
            ],
            Self::BomLib => vec![
                ("bom_lib.snxprj", fixture_file!("bom_lib/bom_lib.snxprj")),
                ("main.snxsch", fixture_file!("bom_lib/main.snxsch")),
            ],
            Self::JobImage => vec![
                ("flat.snxprj", fixture_file!("flat/flat.snxprj")),
                ("main.snxsch", job_image::sheet()),
                (job_image::LOGO_FILE, job_image::LOGO),
            ],
            Self::JobImageMissing => vec![
                ("flat.snxprj", fixture_file!("flat/flat.snxprj")),
                ("main.snxsch", job_image::sheet()),
            ],
            Self::JobPorts => vec![
                ("hier.snxprj", fixture_file!("hier/hier.snxprj")),
                ("top.snxsch", fixture_file!("hier/top.snxsch")),
                ("stage.snxsch", job_ports::stage()),
            ],
            Self::HierMissingChild => vec![
                ("hier.snxprj", fixture_file!("hier/hier.snxprj")),
                ("top.snxsch", fixture_file!("hier/top.snxsch")),
            ],
            Self::FlatMissingPage => vec![
                ("flat.snxprj", skipped_sheet_parity::DECLARED_PAGE_PROJECT),
                ("main.snxsch", fixture_file!("flat/main.snxsch")),
            ],
            Self::Board => vec![
                ("board.snxprj", fixture_file!("board/board.snxprj")),
                ("main.snxsch", fixture_file!("flat/main.snxsch")),
                ("board.snxpcb", fixture_file!("board/board.snxpcb")),
            ],
            Self::BoardCrowded => vec![
                ("board.snxprj", fixture_file!("board/board.snxprj")),
                ("main.snxsch", fixture_file!("flat/main.snxsch")),
                ("board.snxpcb", fixture_file!("board/crowded.snxpcb")),
            ],
            Self::BoardModels => vec![
                (
                    "board_models.snxprj",
                    fixture_file!("board_models/board_models.snxprj"),
                ),
                ("main.snxsch", fixture_file!("flat/main.snxsch")),
                ("board.snxpcb", fixture_file!("board_models/board.snxpcb")),
            ],
            Self::BoardNotes => vec![
                ("board.snxprj", drc_notes::project()),
                ("main.snxsch", fixture_file!("flat/main.snxsch")),
                ("board.snxpcb", fixture_file!("board/board.snxpcb")),
            ],
            Self::BoardRules => vec![
                ("board.snxprj", board_jobs::rules_project()),
                ("main.snxsch", fixture_file!("flat/main.snxsch")),
                ("board.snxpcb", fixture_file!("board/board.snxpcb")),
            ],
        }
    }

    /// The variants the export is run with: Base, and the project's own.
    fn variants(self) -> Vec<Option<&'static str>> {
        match self {
            Self::Variant => vec![None, Some("Lite")],
            Self::Flat
            | Self::Hier
            | Self::ErcWaived
            | Self::ErcError
            | Self::ErcImage
            | Self::ErcLayout
            | Self::ErcPolicy
            | Self::BomLib
            | Self::JobImage
            | Self::JobImageMissing
            | Self::JobPorts
            | Self::Board
            | Self::BoardCrowded
            | Self::BoardModels
            | Self::BoardNotes
            | Self::BoardRules
            | Self::HierMissingChild
            | Self::FlatMissingPage => vec![None],
        }
    }
}

/// An xlsx workbook as its parts, name and text, in file order, with the
/// `created` and `modified` stamps of `docProps/core.xml` blanked.
fn workbook_parts(bytes: &[u8]) -> Vec<(String, String)> {
    let mut archive = zip::ZipArchive::new(std::io::Cursor::new(bytes)).expect("a workbook zip");
    let mut parts = Vec::new();
    for index in 0..archive.len() {
        let mut entry = archive.by_index(index).expect("a workbook part");
        let name = entry.name().expect("a part name").into_owned();
        let mut raw = Vec::new();
        entry.read_to_end(&mut raw).expect("the part reads");
        let mut text = String::from_utf8_lossy(&raw).into_owned();
        if name == "docProps/core.xml" {
            for tag in ["dcterms:created", "dcterms:modified"] {
                text = blank_element(&text, tag);
            }
        }
        parts.push((name, text));
    }
    parts
}

/// `xml` with the text inside the first `<tag ..>..</tag>` removed.
fn blank_element(xml: &str, tag: &str) -> String {
    let close = format!("</{tag}>");
    let found = xml.find(&format!("<{tag}")).and_then(|start| {
        let body = start + xml[start..].find('>')? + 1;
        let end = body + xml[body..].find(&close)?;
        Some((body, end))
    });
    match found {
        Some((body, end)) => format!("{}{}", &xml[..body], &xml[end..]),
        None => xml.to_string(),
    }
}

fn label(fixture: Fixture, variant: Option<&str>) -> String {
    format!("{fixture:?} / {}", variant.unwrap_or("Base"))
}

#[test]
fn the_bom_is_the_same_file_as_csv_html_and_xlsx() {
    let formats = [
        (BomFormat::Csv, "csv"),
        (BomFormat::Html, "html"),
        (BomFormat::Xlsx, "xlsx"),
    ];
    for fixture in Fixture::ALL {
        for variant in fixture.variants() {
            for (format, extension) in formats {
                let what = format!("{} as {extension}", label(fixture, variant));
                let mut app = gui::open(fixture);
                let from_gui = gui::bom(&mut app, variant, extension);
                let from_cli = cli::bom(fixture, variant, format, &format!("bom.{extension}"));
                assert!(!from_gui.is_empty(), "{what}: the GUI wrote nothing");
                if extension == "xlsx" {
                    let parts = workbook_parts(&from_gui);
                    assert!(
                        parts
                            .iter()
                            .any(|(name, _)| name == "xl/worksheets/sheet1.xml"),
                        "{what}: not a workbook"
                    );
                    assert_eq!(parts, workbook_parts(&from_cli), "{what}");
                } else {
                    assert_eq!(from_gui, from_cli, "{what}");
                }
            }
        }
    }
}

#[test]
fn a_variant_changes_the_bom_on_both_sides() {
    let mut base = gui::open(Fixture::Variant);
    let mut lite = gui::open(Fixture::Variant);
    assert_ne!(
        gui::bom(&mut base, None, "csv"),
        gui::bom(&mut lite, Some("Lite"), "csv"),
        "the variant fixture's two BOMs differ, or the parity above proves nothing"
    );
}

#[test]
fn the_netlist_is_the_same_file_as_net_and_listing() {
    for fixture in Fixture::ALL {
        let mut app = gui::open(fixture);
        let net = gui::netlist_net(&mut app);
        let listing = gui::netlist_listing(&mut app);
        assert_ne!(net, listing, "{fixture:?}: the two formats differ");
        assert_eq!(
            net,
            cli::netlist(fixture, NetlistFormat::Net, "out.net"),
            "{fixture:?} as net"
        );
        assert_eq!(
            listing,
            cli::netlist(fixture, NetlistFormat::Listing, "out.txt"),
            "{fixture:?} as listing"
        );
    }
}

#[test]
fn the_pdf_is_the_same_file() {
    for fixture in Fixture::ALL {
        for variant in fixture.variants() {
            let what = label(fixture, variant);
            let mut app = gui::open(fixture);
            let from_gui = gui::pdf(&mut app, variant);
            let from_cli = cli::pdf(fixture, variant);
            assert!(from_gui.starts_with(b"%PDF-"), "{what}: not a PDF");
            assert_eq!(from_gui, from_cli, "{what}");
        }
    }
}

#[test]
fn a_variant_changes_the_pdf_on_both_sides() {
    let base = gui::pdf(&mut gui::open(Fixture::Variant), None);
    let lite = gui::pdf(&mut gui::open(Fixture::Variant), Some("Lite"));
    assert_ne!(base, lite, "the variant fixture's two PDFs differ");
    assert_ne!(
        cli::pdf(Fixture::Variant, None),
        cli::pdf(Fixture::Variant, Some("Lite"))
    );
}
