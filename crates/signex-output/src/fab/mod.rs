//! Fabrication outputs (#2388): Gerber RS-274X images with X2 attributes,
//! Excellon drill files and their table, the pick-and-place CSV, the
//! IPC-D-356 test netlist, the IPC-2581 file (#2484), the ODB++ job
//! (#2485) and a job file listing them.
//!
//! [`generate`] is pure: it reads the board and returns the files' bytes,
//! and the app writes them only when the user presses Generate. One board
//! gives the same bytes every time. Frame, units and formats:
//! `docs/FABRICATION_OUTPUTS.md`.
//!
//! Inputs the board does not hold as items come through [`FabExtras`]: the
//! zones' copper ([`FabExtras::of_board`] computes the pour fills, #2216)
//! and extra strokes. Without the fills the files leave zones out and
//! [`FabSet::notes`] says so. Text is written in the board stroke font
//! (#2368).

mod build;
mod centroid;
mod collect;
mod documents;
mod draw;
mod drill;
mod end_caps;
mod extras;
mod frame;
mod gerber;
mod ipc2581;
mod ipc356;
mod job;
mod layers;
mod legend_clip;
mod marks;
mod messages;
mod naming;
mod net_names;
mod notes;
mod odb;
mod parts;
mod pockets;
mod roles;
mod text;
mod unknown_layers;
mod via_mask;

#[cfg(test)]
mod build_tests;
#[cfg(test)]
pub(crate) mod tests;

use pcb_geom::{FailedFill, PointNm};
pub use signex_drc::{UnbuildableOpening, UnbuildablePad};
use signex_types::output_job::{DrcStatus, GERBER_ALL_COPPER, GerberSettings, GerberZeros};
use signex_types::pcb::{PcbBoard, Point, Zone};
use signex_types::pcb_layer::{CopperLayer, PcbLayer};
use signex_types::zone_keepout::KEEPOUT_FILL;
use thiserror::Error;
use uuid::Uuid;

pub use build::{
    BuildProblem, BuildRequest, Built, GaplessPours, MadeFile, build_files, fab_board, fab_files,
    fab_options, kinds_of, lists_parts, no_edge_gaps, pour_edge_gaps, variant_refusal,
};
pub use frame::FabFrame;
pub use messages::{
    FabMessage, failed_fills_list, failed_zones_list, note_message, panel_refused_message,
    refused_message, unbuildable_openings_list, unbuildable_pads_list, unknown_layers_list,
};
pub use notes::{DrawnCopperItem, FabNote, stale_stock_land_notes, stroke_font_text_notes};
pub use pcb_geom::DrawnCopperFault;
pub use unknown_layers::{UnknownLayerItem, UnknownLayerKind, unknown_layer_items};

use layers::{CopperStack, FabLayer, Face, file_function, file_polarity, file_suffix, layer_id};
use notes::Tally;

/// Which files to generate, and the name every file starts with.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FabOptions {
    /// The file-name stem: `<name>-copper-l1-top.gbr`, `<name>-pth.drl`, ...
    pub name: String,
    pub gerber: bool,
    pub drill: bool,
    pub centroid: bool,
    pub test_netlist: bool,
    /// The IPC-2581 file: the whole job in one file (#2484).
    pub ipc2581: bool,
    /// The ODB++ job (#2485), and whether it is a folder or one archive;
    /// `None` writes none.
    pub odb: Option<OdbForm>,
    /// The designator standard the board's designators are shown under
    /// (`show_board_references`, #1416); the test netlist writes them
    /// stored. `None`: as they are.
    pub designator_standard: Option<signex_types::designator::DesignatorStandard>,
    /// How the Gerber images are written (#1299): the writer's own
    /// units, format, zeros, layers and apertures by default.
    pub gerber_settings: GerberSettings,
    /// The design rule check status the job file states (#4259): the
    /// board's last check while the board is as it saw it, else not
    /// checked. Generate runs no check of its own.
    pub drc: DrcStatus,
}

/// How the ODB++ job is written.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OdbForm {
    /// A folder `<name>-odb/` holding the archive's tree, the job folder
    /// named by the job name; each file's name is its path under the
    /// output folder, `/` separated.
    Directory,
    /// One uncompressed tar archive, `<name>-odb.tar`.
    Archive,
}

impl FabOptions {
    /// Every output, named `name`; the ODB++ job as one archive.
    pub fn all(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            gerber: true,
            drill: true,
            centroid: true,
            test_netlist: true,
            ipc2581: true,
            odb: Some(OdbForm::Archive),
            designator_standard: None,
            gerber_settings: GerberSettings::default(),
            drc: DrcStatus::NotChecked,
        }
    }

    fn any(&self) -> bool {
        self.gerber
            || self.drill
            || self.centroid
            || self.test_netlist
            || self.ipc2581
            || self.odb.is_some()
    }
}

/// A filled copper area, from zone filling (#2216). Board mm, model frame.
#[derive(Debug, Clone, PartialEq)]
pub struct FilledRegion {
    pub layer: PcbLayer,
    /// The net's name, empty for none.
    pub net_name: String,
    pub outline: Vec<Point>,
    pub holes: Vec<Vec<Point>>,
}

/// An open polyline drawn with a round pen, such as a stroked text glyph
/// from board text drawing (#2387). Board mm, model frame.
#[derive(Debug, Clone, PartialEq)]
pub struct FabStroke {
    pub layer: PcbLayer,
    pub width_mm: f64,
    pub points: Vec<Point>,
}

/// What the board model does not hold yet but the images draw.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct FabExtras {
    pub zone_fills: Vec<FilledRegion>,
    pub strokes: Vec<FabStroke>,
    /// The pours whose fill could not be computed (#4012): the copper
    /// outputs are refused while any is listed.
    pub failed_fills: Vec<FailedFill>,
    /// The solid zones whose outline the geometry cannot hold (#4211): the
    /// copper outputs are refused while any is listed.
    pub failed_zones: Vec<FailedZone>,
}

/// A copper zone filled solid whose outline the geometry cannot hold
/// (#4211): its copper is in no image.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FailedZone {
    pub zone: Uuid,
    pub copper: CopperLayer,
    /// The number of `copper` in the stack the set is built with, the one
    /// in its file names (#2569, #4232).
    pub number: u32,
}

/// What a file holds.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FabFileKind {
    /// A Gerber image, with its X2 file function and polarity.
    Gerber {
        function: String,
        polarity: &'static str,
    },
    /// An Excellon drill file, with its X2 file function and polarity.
    Drill {
        function: String,
        polarity: &'static str,
    },
    DrillTable,
    Centroid,
    TestNetlist,
    /// The IPC-2581 file (#2484).
    Ipc2581,
    /// The ODB++ archive, or one file of the ODB++ folder (#2485).
    Odb,
    Job,
}

impl FabFileKind {
    /// The job file's word for a file that is not an image or a drill file.
    fn content(&self) -> &'static str {
        match self {
            FabFileKind::DrillTable => "DrillTable",
            FabFileKind::Centroid => "PickAndPlace",
            FabFileKind::TestNetlist => "TestNetlist",
            FabFileKind::Ipc2581 => "IPC2581",
            FabFileKind::Odb => "ODB++",
            FabFileKind::Gerber { .. } | FabFileKind::Drill { .. } | FabFileKind::Job => "",
        }
    }
}

/// One generated file: its name in the output folder and its bytes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FabFile {
    pub name: String,
    pub kind: FabFileKind,
    pub contents: String,
}

/// Everything one generation produced.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FabSet {
    /// Images top to bottom, then drill, table, centroid, test netlist,
    /// IPC-2581, ODB++, job.
    pub files: Vec<FabFile>,
    pub notes: Vec<FabNote>,
}

#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum FabError {
    #[error("no output is selected")]
    NothingSelected,
    #[error("the file name is empty or holds a character a file name cannot")]
    BadName,
    #[error("the board has no outline")]
    NoOutline,
    /// An Export Job's Gerber layer list names ids this board has no layer
    /// for (#3247); they are listed.
    #[error("the board has no Gerber layer {}", .0.join(", "))]
    UnknownGerberLayers(Vec<String>),
    /// Trailing or no zero suppression would cut the integer digits of a
    /// coordinate: the board needs `needed` integer digits (#3247).
    #[error("the board needs {needed} integer digits, more than the Gerber format has")]
    GerberFormatTooNarrow { needed: u8 },
    /// Pours whose fill could not be computed (#4012): Gerber, IPC-2581
    /// and ODB++ would leave their copper out. Listed in board order.
    #[error("the fill of {} pour(s) could not be computed", .0.len())]
    PourFillsFailed(Vec<FailedFill>),
    /// Solid zones whose outline the geometry cannot hold (#4211): the same
    /// outputs would leave their copper out. Listed in board order; a board
    /// that also has failed pours reports those first.
    #[error("the outline of {} copper zone(s) could not be converted", .0.len())]
    ZoneOutlinesFailed(Vec<FailedZone>),
    /// Pads whose shape cannot be built (#4288): Gerber, the test netlist,
    /// IPC-2581 and ODB++ would leave them out. Listed as
    /// [`signex_drc::unbuildable_pads`] lists them.
    #[error("the shape of {} pad(s) cannot be built", .0.len())]
    PadsUnbuildable(Vec<UnbuildablePad>),
    /// Mask or paste openings that cannot be built (#4328): the images
    /// would leave the opening out. Each pad's copper can be built.
    #[error("{} mask or paste opening(s) cannot be built", .0.len())]
    OpeningsUnbuildable(Vec<UnbuildableOpening>),
    /// Copper items on a layer name this build does not know (#4216):
    /// Gerber, IPC-2581 and ODB++ would leave them out, and the name could
    /// be copper. Listed as [`unknown_layer_items`] lists them.
    #[error("{} copper item(s) are on a layer name this build does not know", .0.len())]
    UnknownLayers(Vec<UnknownLayerItem>),
}

/// Characters a file-name stem may not hold on any platform.
const NAME_FORBIDDEN: [char; 9] = ['/', '\\', ':', '*', '?', '"', '<', '>', '|'];

/// The file-name stem `name` trimmed, when it can name files and `board`
/// has an outline: the checks every output of a generation shares.
pub fn check_job<'a>(board: &PcbBoard, name: &'a str) -> Result<&'a str, FabError> {
    let name = name.trim();
    if name.is_empty() || name.contains(NAME_FORBIDDEN) || name.chars().any(char::is_control) {
        return Err(FabError::BadName);
    }
    if board.outline.len() < 3 {
        return Err(FabError::NoOutline);
    }
    Ok(name)
}

/// Refuse the set when a pour whose fill could not be computed (#4012), or a
/// solid zone the geometry cannot hold (#4211), is on copper it writes:
/// IPC-2581 and ODB++ write every copper layer, the Gerber images the copper
/// its layer list names. Neither clears anything, so the other layers hold
/// what they would hold anyway, and their numbers too: the layer of such
/// copper still counts toward the stack (`collect::used_copper`, #4232).
fn check_failed_copper(
    board: &PcbBoard,
    extras: &FabExtras,
    stack: &CopperStack,
    options: &FabOptions,
) -> Result<(), FabError> {
    let every_copper = options.ipc2581 || options.odb.is_some();
    let written = |copper: CopperLayer| {
        every_copper
            || (options.gerber
                && (options.gerber_settings)
                    .writes_layer(&layer_id(FabLayer::Copper(copper)), true))
    };
    // A pour the board does not hold is refused: its layer is unknown.
    let layer_of = |zone| {
        board
            .zones
            .iter()
            .find(|z| z.uuid == zone)?
            .pcb_layer()?
            .copper()
    };
    let refused: Vec<FailedFill> = (extras.failed_fills.iter())
        .filter(|failed| layer_of(failed.zone).is_none_or(written))
        .copied()
        .collect();
    if !refused.is_empty() {
        return Err(FabError::PourFillsFailed(refused));
    }
    // Each zone is named by its layer's number in the stack the set is
    // built with, so the refusal and the file names agree (#4232).
    let refused: Vec<FailedZone> = (extras.failed_zones.iter())
        .filter(|failed| written(failed.copper))
        .map(|failed| FailedZone {
            number: stack.name_number(failed.copper),
            ..failed.clone()
        })
        .collect();
    match refused.is_empty() {
        true => Ok(()),
        false => Err(FabError::ZoneOutlinesFailed(refused)),
    }
}

/// Refuse the set when a pad's shape (#4288) or one of its mask or paste
/// openings (#4328) cannot be built and an output that draws or places
/// pads is chosen: the images, the test netlist, IPC-2581 and ODB++ would
/// leave it out. The drill files and the pick-and-place file read no pad
/// shape.
fn check_pad_shapes(board: &PcbBoard, options: &FabOptions) -> Result<(), FabError> {
    let draws_pads =
        options.gerber || options.test_netlist || options.ipc2581 || options.odb.is_some();
    if !draws_pads {
        return Ok(());
    }
    let unbuildable = signex_drc::unbuildable_pads(board);
    if !unbuildable.is_empty() {
        return Err(FabError::PadsUnbuildable(unbuildable));
    }
    // The one judgement Run DRC reads too (#4335).
    let openings = signex_drc::unbuildable_openings(board);
    match openings.is_empty() {
        true => Ok(()),
        false => Err(FabError::OpeningsUnbuildable(openings)),
    }
}

/// The fabrication files of `board`.
pub fn generate(
    board: &PcbBoard,
    extras: &FabExtras,
    options: &FabOptions,
) -> Result<FabSet, FabError> {
    if !options.any() {
        return Err(FabError::NothingSelected);
    }
    let name = check_job(board, &options.name)?;
    let pours = options.gerber || options.ipc2581 || options.odb.is_some();
    // Refusal order when both apply: failed copper, then unknown layers.
    let stack = CopperStack::of(board, collect::used_copper(board, extras).into_iter());
    check_failed_copper(board, extras, &stack, options)?;
    let unknown = unknown_layer_items(board);
    unknown_layers::check(&stack, &unknown, options)?;
    check_pad_shapes(board, options)?;
    let mut tally = Tally::default();
    let mut skipped = 0;
    let mut files = Vec::new();
    if options.gerber {
        let settings = &options.gerber_settings;
        check_gerber_settings(board, &stack, settings)?;
        gerber_files(
            board, extras, &stack, name, settings, &mut tally, &mut files,
        )?;
        skipped = skipped.max(tally.skipped);
    }
    if options.drill {
        let mut drill_skipped = 0;
        drill_files(board, &stack, name, &mut drill_skipped, &mut files);
        skipped = skipped.max(drill_skipped);
    }
    if options.centroid {
        let mut centroid_skipped = 0;
        files.push(FabFile {
            name: format!("{name}-centroid.csv"),
            kind: FabFileKind::Centroid,
            contents: centroid::write_centroid(
                board,
                &mut tally.unnamed_parts,
                &mut centroid_skipped,
            ),
        });
        skipped = skipped.max(centroid_skipped);
    }
    if options.test_netlist {
        let mut ipc_skipped = 0;
        files.push(FabFile {
            name: format!("{name}-netlist.ipc"),
            kind: FabFileKind::TestNetlist,
            contents: ipc356::write_ipc356(
                board,
                &stack,
                name,
                options.designator_standard,
                &mut ipc_skipped,
            ),
        });
        skipped = skipped.max(ipc_skipped);
    }
    if options.ipc2581 {
        let mut own = Tally::default();
        files.push(FabFile {
            name: format!("{name}-ipc2581.xml"),
            kind: FabFileKind::Ipc2581,
            contents: ipc2581::write_ipc2581(board, extras, &stack, name, &mut own),
        });
        skipped = skipped.max(own.skipped);
        tally.merge_named(&own);
    }
    if let Some(form) = options.odb {
        let mut own = Tally::default();
        let job = odb::write_odb(board, extras, &stack, name, &mut own);
        odb_files(form, name, job, &mut files);
        skipped = skipped.max(own.skipped);
        tally.merge_named(&own);
    }
    let facts = job::JobFacts {
        name: name.to_string(),
        extent: outline_extent(board),
        copper_layers: stack.count(),
        thickness_mm: board.effective_thickness_mm(),
        drc: options.drc.clone(),
    };
    let job = job::write_job(&facts, &files);
    files.push(FabFile {
        name: format!("{name}-job.gbrjob"),
        kind: FabFileKind::Job,
        contents: job,
    });
    tally.skipped = skipped;
    // A keepout (#2373) is a zone on a copper layer with no copper to fill,
    // as is a pour cutout (#2871), and a shelved pour (#2523) holds none by
    // choice. An unfilled pour (#2506) holds none until Repour and is
    // counted as not filled even when the fills are supplied.
    let on_copper = |z: &&Zone| z.pcb_layer().is_some_and(PcbLayer::is_copper);
    let copper_zones = board
        .zones
        .iter()
        .filter(|z| z.fill_type != KEEPOUT_FILL && !z.is_pour_cutout() && !z.is_shelved_pour())
        .filter(on_copper)
        .count();
    let unfilled_pours = board
        .zones
        .iter()
        .filter(|z| z.is_unfilled_pour())
        .filter(on_copper)
        .count();
    let zones_not_filled = match (pours, extras.zone_fills.is_empty()) {
        (true, true) => copper_zones,
        (true, false) => unfilled_pours,
        (false, _) => 0,
    };
    // A pour holding its source file's fill (#4540) is written with it.
    let source_fills = match (pours, extras.zone_fills.is_empty()) {
        (true, false) => (board.zones.iter())
            .filter(|z| z.fills_from_source())
            .filter(on_copper)
            .count(),
        _ => 0,
    };
    let mut notes = tally.notes((zones_not_filled, source_fills));
    notes.extend(unknown_layers::notes(&unknown));
    Ok(FabSet { files, notes })
}

/// The id of every Gerber image a board can have but its inner copper
/// layers (`copper-inner<n>`, which follow the stack): what an Export Job's
/// layer list may name besides those (#1299).
pub fn gerber_layer_ids() -> Vec<String> {
    layers::listed_layers().into_iter().map(layer_id).collect()
}

/// Refuse Gerber settings that would write a wrong set rather than say
/// nothing (#3247): a layer id this board has no image for (a typo would
/// leave the image out), and a format whose integer digits cannot hold the
/// board outline with trailing or no zero suppression. Marks outside the
/// outline are measured as each file is written (`gerber::write_image`).
fn check_gerber_settings(
    board: &PcbBoard,
    stack: &CopperStack,
    settings: &GerberSettings,
) -> Result<(), FabError> {
    if let Some(listed) = &settings.layers {
        let mut known: Vec<String> = stack
            .layers()
            .iter()
            .map(|copper| layer_id(FabLayer::Copper(*copper)))
            .collect();
        known.extend(gerber_layer_ids());
        let unknown: Vec<String> = listed
            .iter()
            .filter(|id| id.as_str() != GERBER_ALL_COPPER && !known.contains(id))
            .cloned()
            .collect();
        if !unknown.is_empty() {
            return Err(FabError::UnknownGerberLayers(unknown));
        }
    }
    if settings.zeros != GerberZeros::Leading
        && let Some((min, max)) = outline_extent(board)
    {
        let widest = [min.x, min.y, max.x, max.y]
            .into_iter()
            .map(i64::unsigned_abs)
            .max()
            .unwrap_or(0);
        let needed = gerber::integer_digits(settings, widest);
        if needed > settings.format.integer {
            return Err(FabError::GerberFormatTooNarrow { needed });
        }
    }
    Ok(())
}

fn gerber_files(
    board: &PcbBoard,
    extras: &FabExtras,
    stack: &CopperStack,
    name: &str,
    settings: &GerberSettings,
    tally: &mut Tally,
    files: &mut Vec<FabFile>,
) -> Result<(), FabError> {
    let mut images = collect::collect(board, extras, stack, tally);
    for copper in stack.layers() {
        images.entry(FabLayer::Copper(*copper)).or_default();
    }
    // Each side's legend, mask and paste image is written even when it
    // holds nothing, so a board house always gets the full set (#4420).
    for face in [Face::Top, Face::Bottom] {
        for layer in [
            FabLayer::Legend(face),
            FabLayer::Mask(face),
            FabLayer::Paste(face),
        ] {
            images.entry(layer).or_default();
        }
    }
    // The output's legend clip, each part it leaves unset the board's.
    let legend_cut = settings.legend_cut_nm(&board.options.legend_clip);
    for (layer, marks) in &images {
        // An Export Job may write only some layers (#1299).
        if !settings.writes_layer(&layer_id(*layer), layer.is_copper()) {
            // A pocket image left out is said (#3301): no other Gerber
            // image carries the pockets.
            if let FabLayer::DepthRout(face) = layer
                && !marks.is_empty()
            {
                tally.pocket_image_not_listed(pockets::pocket_side(*face));
            }
            continue;
        }
        let cuts = legend_cut.map_or_else(Vec::new, |clearance| {
            legend_clip::cuts(&images, *layer, clearance)
        });
        files.push(FabFile {
            name: format!("{name}-{}.gbr", file_suffix(*layer, stack)),
            kind: FabFileKind::Gerber {
                function: file_function(*layer, stack),
                polarity: file_polarity(*layer),
            },
            contents: gerber::write_image(*layer, marks, &cuts, stack, settings)?,
        });
    }
    Ok(())
}

fn drill_files(
    board: &PcbBoard,
    stack: &CopperStack,
    name: &str,
    skipped: &mut usize,
    files: &mut Vec<FabFile>,
) {
    let holes = drill::collect_holes(board, stack, skipped);
    let layers = stack.count();
    let drill_files = drill::drill_files(&holes, layers);
    for drill_file in &drill_files {
        files.push(FabFile {
            name: format!("{name}-{}.drl", drill_file.suffix(layers)),
            kind: FabFileKind::Drill {
                function: drill_file.function(layers),
                polarity: "Positive",
            },
            contents: drill::write_drill(&holes, *drill_file, layers),
        });
    }
    if !holes.is_empty() {
        files.push(FabFile {
            name: format!("{name}-drill-table.csv"),
            kind: FabFileKind::DrillTable,
            contents: drill::write_table(&holes, &drill_files, layers),
        });
    }
}

/// The ODB++ job as one archive, or as one file per job file under
/// `<name>-odb/<job>/`: the archive's tree, whose job folder is the job
/// name a reader takes, an entity name.
fn odb_files(form: OdbForm, name: &str, job: Vec<odb::JobFile>, files: &mut Vec<FabFile>) {
    let job_name = odb::job_name(name);
    match form {
        OdbForm::Archive => files.push(FabFile {
            name: format!("{name}-odb.tar"),
            kind: FabFileKind::Odb,
            contents: odb::archive(&job_name, &job),
        }),
        OdbForm::Directory => files.extend(job.into_iter().map(|(path, contents)| FabFile {
            name: format!("{name}-odb/{job_name}/{path}"),
            kind: FabFileKind::Odb,
            contents,
        })),
    }
}

/// The outline's bounding box in the fabrication frame; `None` when a
/// vertex is not representable.
fn outline_extent(board: &PcbBoard) -> Option<(PointNm, PointNm)> {
    let fab_frame = frame::FabFrame::of(board);
    let points = board
        .outline
        .iter()
        .map(|p| fab_frame.of_mm(*p, "outline"))
        .collect::<Result<Vec<_>, _>>()
        .ok()?;
    let min = PointNm::new(
        points.iter().map(|p| p.x).min()?,
        points.iter().map(|p| p.y).min()?,
    );
    let max = PointNm::new(
        points.iter().map(|p| p.x).max()?,
        points.iter().map(|p| p.y).max()?,
    );
    Some((min, max))
}
