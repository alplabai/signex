//! The worker half of Back Annotate: read the project's design (the read
//! Update PCB uses, `app/design_read`), find each part's sheet file, resolve
//! its footprint and diff the board against the design. Everything it reads
//! is owned, so it runs on a blocking thread.

use std::collections::{BTreeMap, HashMap};
use std::path::PathBuf;

use signex_engine::pcb::eco::{
    BackChangeList, BackInput, BackPart, EcoPart, design_eco_parts_named, diff_schematic,
};
use signex_types::pcb::PcbBoard;
use signex_types::project::ChannelNaming;
use signex_types::schematic::{InstancePath, SchematicSheet};
use uuid::Uuid;

use crate::app::agent::RunFolders;
use crate::app::design_read::{DesignGraph, LibraryRows, Resolver};
use crate::app::project_sheets::{DiskStamps, ProjectSheetPlan};
use crate::app::saved_channel_naming::SavedChannelNaming;
use crate::app::update_pcb::design::part_outside_run;

/// Where one part lives: the sheet file its placement reads, and whether
/// that file is placed only once in the project.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct PartFile {
    pub file: PathBuf,
    pub single: bool,
}

/// What one read produced.
#[derive(Debug)]
pub struct BackRead {
    pub(crate) list: BackChangeList,
    /// The file of each part, by placement and units.
    pub(crate) files: HashMap<(InstancePath, Vec<Uuid>), PartFile>,
    /// Every sheet the read used, with its open engine's revision then
    /// (`None`: read from disk). A different engine state now makes the
    /// list stale.
    pub(crate) sheet_revisions: Vec<(PathBuf, Option<u64>)>,
    /// The sheets no engine held, as read, for Execute to load.
    pub(crate) loaded: HashMap<PathBuf, SchematicSheet>,
    /// The stamp of each `loaded` file, taken just before it was read.
    pub(crate) stamps: DiskStamps,
    /// Libraries whose adapter did not open, with why.
    pub(crate) library_errors: Vec<(PathBuf, String)>,
}

/// Everything the worker reads, taken on the update thread.
pub(crate) struct BackRequest {
    pub plan: ProjectSheetPlan,
    pub project_dir: PathBuf,
    pub board: PcbBoard,
    pub revision: u64,
    pub libraries: Vec<LibraryRows>,
    /// Revision of every open sheet engine, by path.
    pub open_revisions: Vec<(PathBuf, u64)>,
    /// The list before a Refresh, whose ticks the new one keeps.
    pub previous: Option<BackChangeList>,
    /// The project's saved channel naming.
    pub naming: SavedChannelNaming,
    /// A headless run's folders and the open libraries outside them
    /// (`run_outside_reasons`); `None` in the window and an attached run.
    pub run: Option<(RunFolders, BTreeMap<Uuid, String>)>,
}

/// Read the design and diff it against the board. `Err` says why there is
/// no list. For a headless run's command client a sheet or a part's library
/// outside the run's folders refuses the whole read, with why, as Update
/// PCB's does.
pub(crate) fn compute(request: BackRequest) -> Result<BackRead, String> {
    compute_with(request, |_, _, _, _| ((), Vec::new())).map(|(read, ())| read)
}

/// [`compute`], with `extra` read from the same design: Compare Board with
/// Schematic reads its takes this way (#2691), so the design is read once.
/// `extra` returns its result and the sheet files it writes, which the read
/// loads (when closed) like a part's file.
pub(crate) fn compute_with<T>(
    request: BackRequest,
    extra: impl FnOnce(&DesignGraph, &ChannelNaming, &[BackPart], &PcbBoard) -> (T, Vec<PathBuf>),
) -> Result<(BackRead, T), String> {
    let folders = request.run.as_ref().map(|(folders, _)| folders);
    let (set, mut stamps) = request.plan.assemble_stamped_within(folders)?;
    let design = DesignGraph::read(&set, &request.project_dir)?;
    let naming = request
        .naming
        .for_design(&design.project())
        .map_err(|refused| refused.to_string())?;
    let placed = design.placed();
    let mut placements: HashMap<&PathBuf, usize> = HashMap::new();
    for (_, _, file) in &placed {
        *placements.entry(*file).or_default() += 1;
    }
    let sheets: Vec<(InstancePath, &SchematicSheet)> = placed
        .iter()
        .map(|(path, sheet, _)| (path.clone(), *sheet))
        .collect();
    if let Some((_, outside)) = &request.run
        && let Some(why) = part_outside_run(&sheets, &request.libraries, outside)
    {
        return Err(why);
    }
    let resolver = Resolver::open(&request.libraries);
    let channels = signex_net::ChannelDesignators::of_project(&design.project(), naming);
    let eco_parts =
        design_eco_parts_named(&sheets, &channels, |_, symbol| resolver.resolve(symbol));
    let mut files = HashMap::new();
    let parts: Vec<BackPart> = eco_parts
        .into_iter()
        .map(|eco| {
            let file = part_file(&placed, &eco);
            let shared_sheet = file.is_some_and(|f| placements.get(f).copied().unwrap_or(0) > 1);
            if let Some(file) = file {
                files.insert(
                    (eco.part.sheet.clone(), eco.part.units.clone()),
                    PartFile {
                        file: file.clone(),
                        single: !shared_sheet,
                    },
                );
            }
            BackPart { eco, shared_sheet }
        })
        .collect();
    let mut list = diff_schematic(&BackInput {
        board: &request.board,
        revision: request.revision,
        parts: &parts,
        unreadable: &design.unreadable,
    });
    list.block_channel_designators(|sheet| channels.is_channel(sheet));
    if let Some(previous) = &request.previous {
        list.keep_choices_from(previous);
    }
    let (more, extra_files) = extra(&design, naming, &parts, &request.board);
    let open: HashMap<PathBuf, u64> = request.open_revisions.into_iter().collect();
    let sheet_revisions = design.sheet_revisions(&open);
    let loaded: HashMap<PathBuf, SchematicSheet> = files
        .values()
        .map(|f: &PartFile| &f.file)
        .chain(&extra_files)
        .filter(|file| !open.contains_key(*file))
        .filter_map(|file| Some((file.clone(), set.sheets.get(file)?.clone())))
        .collect();
    let stamps = loaded
        .keys()
        .map(|path| (path.clone(), stamps.remove(path).flatten()))
        .collect();
    let read = BackRead {
        list,
        files,
        sheet_revisions,
        loaded,
        stamps,
        library_errors: resolver.errors,
    };
    Ok((read, more))
}

/// The file of the placement that holds `part`'s first unit.
fn part_file<'a>(
    placed: &'a [(InstancePath, &SchematicSheet, &PathBuf)],
    part: &EcoPart,
) -> Option<&'a PathBuf> {
    let first = part.part.units.first()?;
    placed
        .iter()
        .find(|(path, sheet, _)| {
            *path == part.part.sheet && sheet.symbols.iter().any(|s| s.uuid == *first)
        })
        .map(|(_, _, file)| *file)
}

/// One read is equal only to itself: messages compare reads by identity,
/// never by the sheets they hold.
impl PartialEq for BackRead {
    fn eq(&self, other: &Self) -> bool {
        std::ptr::eq(self, other)
    }
}
