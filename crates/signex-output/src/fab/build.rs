//! The board outputs of a job, made once for every caller (#3646): the
//! Fabrication Outputs writer and an Export Job in the app, and
//! `signex-batch outjob`. Pure: the board in, the files' bytes out, nothing
//! written. The STEP model and the assembly drawings are not here; they need
//! the app's 3D and print code.

use pcb_geom::{EdgeGaps, FailedFill};
use signex_types::designator::DesignatorStandard;
use signex_types::output_job::{DrcStatus, GerberSettings, OutputKind};
use signex_types::pcb::PcbBoard;
use signex_types::project::{FabOutputKinds, is_base_variant};
use uuid::Uuid;

use super::messages::{FabMessage, panel_refused_message, refused_message};
use super::notes::{stale_stock_land_notes, stroke_font_text_notes};
use super::{
    FabError, FabExtras, FabFileKind, FabNote, FabOptions, FailedZone, OdbForm, UnknownLayerItem,
    check_job, generate,
};

/// One made file: its name in the output folder (`/`-separated for the
/// ODB++ folder form), its kind as the `fabrication_outputs` answer names it
/// (`gerber`, `assembly_pdf`, ...) and its bytes.
pub struct MadeFile {
    pub name: String,
    pub kind: &'static str,
    pub bytes: Vec<u8>,
}

/// Why a board's files could not be made.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BuildProblem {
    /// A file could not be made (no outline, a bad name, ...).
    Refused(FabError),
    /// The board's panel does not lay out (#2410); the reason.
    PanelRefused(String),
}

impl BuildProblem {
    /// The problem as a catalog message.
    pub fn message(&self) -> FabMessage {
        match self {
            Self::Refused(error) => refused_message(error),
            Self::PanelRefused(why) => panel_refused_message(why),
        }
    }
}

/// What to make from a board.
pub struct BuildRequest<'a> {
    pub kinds: &'a FabOutputKinds,
    /// The file-name stem every file starts with.
    pub name: &'a str,
    /// Make the files from the board's panel (#2410) when it has one.
    pub whole_panel: bool,
    /// The standard the board's designators are shown under (#1416).
    pub designator_standard: Option<DesignatorStandard>,
    /// How the Gerber images are written (#1299).
    pub gerber: &'a GerberSettings,
    /// The board-edge clearance each pour of the board keeps (#4299):
    /// `signex_drc::DrcRules::pour_edge_gaps` of the rules its check
    /// applies, so the files hold the copper the check measured. A panel's
    /// copy of a pour keeps its source pour's gap from its own copy's
    /// outline.
    pub edge_gaps: &'a EdgeGaps,
    /// The design rule check status the job file states (#4259): that of
    /// the board itself, also when the files are made from its panel.
    pub drc: &'a DrcStatus,
}

/// The files of a [`BuildRequest`].
pub struct Built {
    /// The board the files were made from: its panel when asked for and it
    /// has one. The documents the app makes beside the files read it.
    pub board: PcbBoard,
    /// The edge gaps `board`'s pours keep (#4299): a document drawn from
    /// it draws the copper the files hold.
    pub edge_gaps: EdgeGaps,
    /// The checked, trimmed file-name stem.
    pub name: String,
    pub files: Vec<MadeFile>,
    pub notes: Vec<FabNote>,
}

/// Make the fabrication files `request` asks for. The name and the outline
/// are checked even when no fabrication file is chosen, so a caller that
/// goes on to make documents from [`Built::board`] has a checked board.
pub fn build_files(board: PcbBoard, request: &BuildRequest<'_>) -> Result<Built, BuildProblem> {
    let pours: Vec<Uuid> = board.zones.iter().map(|zone| zone.uuid).collect();
    let pads: Vec<Uuid> = (board.footprints.iter().flat_map(|f| &f.pads))
        .chain(&board.free.pads)
        .map(|pad| pad.uuid)
        .collect();
    let parts: Vec<Uuid> = board.footprints.iter().map(|f| f.uuid).collect();
    let items = item_ids(&board);
    // Named on the board itself, once, not on each panel copy (#4244).
    let mut board_notes = stale_stock_land_notes(&board);
    // Strings whose font was not found are written in the stroke font, and
    // said once per string (#4383).
    board_notes.extend(stroke_font_text_notes(&board));
    let edge_gaps = gaps_on(&board, request.whole_panel, request.edge_gaps);
    let board = fab_board(board, request.whole_panel)?;
    let name = check_job(&board, request.name)
        .map_err(BuildProblem::Refused)?
        .to_string();
    let mut files = Vec::new();
    let mut notes = if request.kinds.has_fab_files() {
        let options = FabOptions {
            designator_standard: request.designator_standard,
            gerber_settings: request.gerber.clone(),
            drc: request.drc.clone(),
            ..fab_options(request.kinds, &name)
        };
        let notes = fab_files(&board, &edge_gaps, &options, &mut files).map_err(|error| {
            BuildProblem::Refused(on_source_board(error, (&pours, &pads, &parts), &items))
        })?;
        notes_on_source_board(notes, &items)
    } else {
        Vec::new()
    };
    // Also when only the assembly drawings or the STEP model are asked for:
    // they show the parts on the same mirrored pads (#4244).
    notes.extend(board_notes);
    Ok(Built {
        board,
        edge_gaps,
        name,
        files,
        notes,
    })
}

/// `error` naming the zones, pads and parts of the board itself, `zones`,
/// `pads` and `parts`: a panel's copy of a pour or a solid zone (#2410) is
/// named by the zone it copies, once (#4012, #4211), and so is a copy of a
/// pad whose shape cannot be built, with its part (#4288), and an item on a
/// layer name this build does not know (#4216), by `items`.
fn on_source_board(
    error: FabError,
    (zones, pads, parts): (&[Uuid], &[Uuid], &[Uuid]),
    items: &[Uuid],
) -> FabError {
    let source = |id| pcb_geom::panel::panel_source_uuid(zones, id).unwrap_or(id);
    let source_pad = |id| pcb_geom::panel::panel_source_uuid(pads, id).unwrap_or(id);
    // A part with no designator is named by its id, and a copy flips it.
    let source_part = |named: String| match Uuid::parse_str(&named).ok() {
        Some(id) => pcb_geom::panel::panel_source_uuid(parts, id).map_or(named, |s| s.to_string()),
        None => named,
    };
    match error {
        FabError::PourFillsFailed(failed) => {
            FabError::PourFillsFailed(each_once(failed.into_iter().map(|fill| FailedFill {
                zone: source(fill.zone),
                ..fill
            })))
        }
        FabError::ZoneOutlinesFailed(failed) => {
            FabError::ZoneOutlinesFailed(each_once(failed.into_iter().map(|zone| FailedZone {
                zone: source(zone.zone),
                ..zone
            })))
        }
        FabError::PadsUnbuildable(unbuildable) => {
            FabError::PadsUnbuildable(each_once((unbuildable.into_iter()).map(|pad| {
                signex_drc::UnbuildablePad {
                    pad: source_pad(pad.pad),
                    designator: pad.designator.map(source_part),
                    ..pad
                }
            })))
        }
        // A copy of a pad whose opening cannot be built, too (#4328).
        FabError::OpeningsUnbuildable(openings) => {
            FabError::OpeningsUnbuildable(each_once((openings.into_iter()).map(|opening| {
                super::UnbuildableOpening {
                    pad: source_pad(opening.pad),
                    designator: opening.designator.map(source_part),
                    ..opening
                }
            })))
        }
        FabError::UnknownLayers(unknown) => FabError::UnknownLayers(each_once(
            (unknown.into_iter()).map(|item| unknown_on_source(item, items)),
        )),
        other => other,
    }
}

/// The uuids of the board's own items an [`UnknownLayerItem`] can name:
/// tracks, arcs, vias, pads, zones, drawings, strings and parts (a
/// footprint drawing is named by its part).
fn item_ids(board: &PcbBoard) -> Vec<Uuid> {
    let pads = (board.footprints.iter().flat_map(|f| &f.pads)).chain(&board.free.pads);
    (board.segments.iter().map(|segment| segment.uuid))
        .chain(board.free.arcs.iter().map(|arc| arc.uuid))
        .chain(board.vias.iter().map(|via| via.uuid))
        .chain(pads.map(|pad| pad.uuid))
        .chain(board.zones.iter().map(|zone| zone.uuid))
        .chain(board.graphics.iter().map(|graphic| graphic.uuid))
        .chain(board.texts.iter().map(|text| text.uuid))
        .chain(board.footprints.iter().map(|footprint| footprint.uuid))
        .collect()
}

/// `item` named by the board's own item among `items`, not a panel copy's;
/// a footprint drawing (`<part>/graphic/<n>`) by its part.
fn unknown_on_source(item: UnknownLayerItem, items: &[Uuid]) -> UnknownLayerItem {
    let source = |named: &str| match Uuid::parse_str(named) {
        Ok(id) => pcb_geom::panel::panel_source_uuid(items, id)
            .unwrap_or(id)
            .to_string(),
        Err(_) => named.to_string(),
    };
    let id = match item.id.split_once('/') {
        Some((part, rest)) => format!("{}/{rest}", source(part)),
        None => source(&item.id),
    };
    UnknownLayerItem { id, ..item }
}

/// `notes` with each item on an unknown layer name named by the board's own
/// item, once for a whole panel's copies.
fn notes_on_source_board(notes: Vec<FabNote>, items: &[Uuid]) -> Vec<FabNote> {
    notes.into_iter().fold(Vec::new(), |mut kept, note| {
        let note = match note {
            FabNote::UnknownLayer { item } => FabNote::UnknownLayer {
                item: unknown_on_source(item, items),
            },
            other => other,
        };
        let repeated = matches!(note, FabNote::UnknownLayer { .. }) && kept.contains(&note);
        if !repeated {
            kept.push(note);
        }
        kept
    })
}

/// The edge gaps of the pours of the board the files are made from, from
/// `gaps`, those of `board`'s own pours: on its whole panel (#2410) each
/// copy of a pour keeps its source pour's gap from its own copy's outline
/// (`pcb_geom::panel::panel_edge_gaps`); on the board itself they are
/// `gaps`. A panel that does not lay out is refused by [`fab_board`].
fn gaps_on(board: &PcbBoard, whole_panel: bool, gaps: &EdgeGaps) -> EdgeGaps {
    match &board.options.panel {
        Some(panel) if whole_panel => {
            pcb_geom::panel::panel_edge_gaps(board, panel, gaps).unwrap_or_default()
        }
        _ => gaps.clone(),
    }
}

/// What was done with a board's pours when its design rules do not compile,
/// or apply only in part.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GaplessPours {
    /// An output wrote them (#4299).
    Written,
    /// Compare with board compared them (#4382).
    Compared,
}

impl GaplessPours {
    /// The word a Messages line says it with.
    const fn word(self) -> &'static str {
        match self {
            Self::Written => "written",
            Self::Compared => "compared",
        }
    }
}

/// What is said when the board's design rules do not compile (`why`), so
/// its pours are `done` with no board-edge gap (#4299, #4382); the app and
/// `signex-batch` say it alike. What was done leads: a Messages row is cut
/// at 160 bytes, and `why` can be long.
pub fn no_edge_gaps(why: &str, done: GaplessPours) -> String {
    let done = done.word();
    format!(
        "the pours are {done} with no board-edge clearance: the design rules \
         do not compile ({why})"
    )
}

/// The board-edge gaps of `board`'s pours under its `compiled` design
/// rules (`Err`: why they do not compile), and the line to say when its
/// pours are `done` keeping less than the rule text asks (#4389): no gap
/// when the rules do not compile, or only the gaps of the rules that apply
/// when some rule text does not parse or some rules are not applied. The
/// app, the compare and `signex-batch` read the gaps through this alike.
pub fn pour_edge_gaps(
    board: &PcbBoard,
    compiled: Result<&signex_drc::DrcRules, &str>,
    done: GaplessPours,
) -> (EdgeGaps, Option<String>) {
    match compiled {
        Ok(rules) => (
            rules.pour_edge_gaps(board),
            edge_rules_left_out(board, rules, done),
        ),
        Err(why) => (EdgeGaps::none(), Some(no_edge_gaps(why, done))),
    }
}

/// What is said when some of `rules`' text or rules are not applied, so an
/// edge rule among them may not be kept; `None` when all apply or `board`
/// has no pour, whose copper no edge gap shapes.
fn edge_rules_left_out(
    board: &PcbBoard,
    rules: &signex_drc::DrcRules,
    done: GaplessPours,
) -> Option<String> {
    let (texts, written) = (rules.texts_not_applied, rules.rules_not_applied);
    let left_out = match (counted(texts, "rule text"), counted(written, "rule")) {
        (None, None) => return None,
        (Some(one), None) | (None, Some(one)) => one,
        (Some(texts), Some(written)) => format!("{texts} and {written}"),
    };
    if !board.zones.iter().any(|zone| zone.is_filling_pour()) {
        return None;
    }
    let verb = if texts + written == 1 { "is" } else { "are" };
    let done = done.word();
    Some(format!(
        "the pours are {done} with only the board-edge clearance of the rules \
         that apply: {left_out} {verb} not applied"
    ))
}

/// `count` `what`s, singular or plural ("1 rule", "2 rules"); `None` for
/// none.
fn counted(count: usize, what: &str) -> Option<String> {
    match count {
        0 => None,
        1 => Some(format!("1 {what}")),
        n => Some(format!("{n} {what}s")),
    }
}

/// `items` in order, each once.
fn each_once<T: PartialEq>(items: impl Iterator<Item = T>) -> Vec<T> {
    items.fold(Vec::new(), |mut once, item| {
        if !once.contains(&item) {
            once.push(item);
        }
        once
    })
}

/// The fabrication files of `board` into `made`, each pour kept the edge
/// `gaps` (#4299); their notes.
pub fn fab_files(
    board: &PcbBoard,
    gaps: &EdgeGaps,
    options: &FabOptions,
    made: &mut Vec<MadeFile>,
) -> Result<Vec<FabNote>, FabError> {
    let extras = FabExtras::of_board_keeping_edges(board, gaps);
    let set = generate(board, &extras, options)?;
    made.extend(set.files.into_iter().map(|file| MadeFile {
        kind: kind_id(&file.kind),
        name: file.name,
        bytes: file.contents.into_bytes(),
    }));
    Ok(set.notes)
}

/// The board the files are made from: its whole panel (#2410) when asked
/// and the board has one, else the board itself.
pub fn fab_board(board: PcbBoard, whole_panel: bool) -> Result<PcbBoard, BuildProblem> {
    match board.options.panel {
        Some(panel) if whole_panel => pcb_geom::panel::panel_board(&board, &panel)
            .map_err(|e| BuildProblem::PanelRefused(e.to_string())),
        _ => Ok(board),
    }
}

/// What `generate` writes for `kinds`, files named `name`.
pub fn fab_options(kinds: &FabOutputKinds, name: &str) -> FabOptions {
    let form = if kinds.odb_folder {
        OdbForm::Directory
    } else {
        OdbForm::Archive
    };
    FabOptions {
        name: name.to_string(),
        gerber: kinds.gerber,
        drill: kinds.drill,
        centroid: kinds.centroid,
        test_netlist: kinds.test_netlist,
        ipc2581: kinds.ipc2581,
        odb: kinds.odb.then_some(form),
        designator_standard: None,
        gerber_settings: Default::default(),
        drc: DrcStatus::NotChecked,
    }
}

/// The answer's word for a fabrication file's kind.
fn kind_id(kind: &FabFileKind) -> &'static str {
    match kind {
        FabFileKind::Gerber { .. } => "gerber",
        FabFileKind::Drill { .. } => "drill",
        FabFileKind::DrillTable => "drill_table",
        FabFileKind::Centroid => "centroid",
        FabFileKind::TestNetlist => "test_netlist",
        FabFileKind::Ipc2581 => "ipc2581",
        FabFileKind::Odb => "odb",
        FabFileKind::Job => "job",
    }
}

/// The writer's kinds for one board output: only `kind` on.
pub fn kinds_of(kind: OutputKind, odb_folder: bool) -> FabOutputKinds {
    let mut kinds = FabOutputKinds {
        gerber: false,
        drill: false,
        centroid: false,
        test_netlist: false,
        ipc2581: false,
        odb: false,
        odb_folder,
        assembly_pdf: false,
        assembly_svg: false,
        step: false,
    };
    match kind {
        OutputKind::Gerber => kinds.gerber = true,
        OutputKind::NcDrill => kinds.drill = true,
        OutputKind::PickAndPlace => kinds.centroid = true,
        OutputKind::TestPoints => kinds.test_netlist = true,
        OutputKind::Ipc2581 => kinds.ipc2581 = true,
        OutputKind::Odb => kinds.odb = true,
        OutputKind::Step => kinds.step = true,
        OutputKind::AssemblyPdf => kinds.assembly_pdf = true,
        OutputKind::SchematicPdf
        | OutputKind::SchematicPng
        | OutputKind::Bom
        | OutputKind::Netlist => {}
    }
    kinds
}

/// Whether the output lists the board's parts, which a variant changes.
pub fn lists_parts(kind: OutputKind) -> bool {
    matches!(
        kind,
        OutputKind::PickAndPlace
            | OutputKind::AssemblyPdf
            | OutputKind::Ipc2581
            | OutputKind::Odb
            | OutputKind::Step
    )
}

/// The refusal of board output `output` (of `kind`) for `variant`, when it
/// lists parts and `variant` is not the base one: the writer takes no
/// variant, so it would write the base variant's parts under another name
/// (docs/OUTPUT_JOBS.md, "Board outputs").
pub fn variant_refusal(kind: OutputKind, output: &str, variant: &str) -> Option<String> {
    (lists_parts(kind) && !is_base_variant(variant)).then(|| {
        format!(
            "{output}: the board writer does not apply variants yet, so it cannot write variant {variant}"
        )
    })
}
