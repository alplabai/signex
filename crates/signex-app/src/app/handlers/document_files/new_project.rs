//! File ▸ New Project: where the project lives and the off-thread writes.
//!
//! The Save-As dialog yields `<parent>/<stem>.snxprj`; the project itself is
//! the folder `<parent>/<stem>/` holding `<stem>.snxprj` and `<stem>.snxsch`.
//! Writing into `<parent>` directly would turn a shared folder (a Desktop) into
//! the project directory (#1205).

use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use anyhow::{Context, Result};

use signex_library::vcs_target_guard::{KnownFolders, enclosing_project};

use super::store_create::StoreFiles;
use crate::app::rule_profile_ui::EndedWrites;

/// OS-generated files that do not make a folder "in use".
const OS_CLUTTER: [&str; 3] = [".DS_Store", "Thumbs.db", "desktop.ini"];

/// The `.snxprj` must end in `.snxprj`, have a parent and a UTF-8 stem.
pub(crate) fn new_project_parts(project_path: &Path) -> Result<(&Path, String)> {
    if project_path
        .extension()
        .and_then(|e| e.to_str())
        .map(|e| e.eq_ignore_ascii_case("snxprj"))
        != Some(true)
    {
        anyhow::bail!(
            "new project path must end in .snxprj (got {})",
            project_path.display()
        );
    }
    let dir = project_path
        .parent()
        .ok_or_else(|| anyhow::anyhow!("project path has no parent directory"))?;
    let stem = project_path
        .file_stem()
        .and_then(|s| s.to_str())
        .ok_or_else(|| anyhow::anyhow!("project path has no file stem"))?
        .to_string();
    Ok((dir, stem))
}

/// Where the `.snxprj` goes relative to the path the project was asked for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) enum NewProjectLayout {
    /// A Save-As pick `<parent>/<stem>.snxprj`: the project is the folder
    /// `<parent>/<stem>/`, reusing a same-named empty `<parent>` (#1205).
    #[default]
    Picked,
    /// The dialog's "Create folder" on: always `<parent>/<stem>/<stem>.snxprj`.
    NamedFolder,
    /// The dialog's "Create folder" off: `<parent>/<stem>.snxprj` in a folder
    /// the user already made.
    InPlace,
}

/// What a New Project writes besides the blank project: where it goes and the
/// setup the dialog chose (#2232). The default is the plain pick.
#[derive(Debug, Clone, Default)]
pub(crate) struct NewProjectPlan {
    pub layout: NewProjectLayout,
    pub setup: Option<signex_types::project::ProjectSetup>,
    /// The folder of a project template of the library (#1283): read before
    /// anything is made, and put on the project and its first sheet.
    pub template: Option<PathBuf>,
    /// What the extensions' steps chose (#3073), stored with the setup as
    /// each extension's project data, by extension name.
    pub extension_data: std::collections::BTreeMap<String, serde_json::Value>,
}

/// Where a New Project lands: its folder, its `.snxprj`, and whether the
/// folder is already there (an empty one the user made).
pub(crate) struct NewProjectTarget {
    pub(crate) folder: PathBuf,
    pub(crate) project_path: PathBuf,
    pub(crate) folder_exists: bool,
    /// The user's same-named parent was not usable, so the project went into
    /// `<parent>/<stem>/` instead of the parent itself.
    nested_in_same_named_parent: bool,
}

/// Where a New Project chosen at `chosen` lands. Reads the disk, so it runs on
/// the blocking worker. Refuses a folder that is not empty, already holds a
/// project, or sits inside another project; never creates anything.
pub(crate) fn resolve_new_project(
    chosen: &Path,
    layout: NewProjectLayout,
) -> Result<NewProjectTarget> {
    resolve_new_project_with(chosen, &KnownFolders::from_system(), layout)
}

/// The `.snxprj` of project `stem` under `parent`: `<parent>/<stem>/<stem>.snxprj`
/// in its own folder, else `<parent>/<stem>.snxprj`. Reads no disk, so the
/// New Project dialog shows the path the resolver below lands on.
pub(crate) fn project_file_in(parent: &Path, stem: &str, own_folder: bool) -> PathBuf {
    let file = format!("{stem}.snxprj");
    if own_folder {
        parent.join(stem).join(file)
    } else {
        parent.join(file)
    }
}

fn resolve_in_place(parent: &Path, stem: &str, known: &KnownFolders) -> Result<NewProjectTarget> {
    if !parent.is_dir() {
        anyhow::bail!("{} is not a folder", parent.display());
    }
    if let Some(outer) = enclosing_project(parent, known) {
        anyhow::bail!(
            "{} is inside the project in {} — pick a location outside it",
            parent.display(),
            outer.display()
        );
    }
    // `enclosing_project` looks above the folder; the folder itself may be a
    // project already.
    if holds_a_project(parent)? {
        anyhow::bail!(
            "a project already exists in {} — open it instead of creating a new one over it",
            parent.display()
        );
    }
    let project_path = project_file_in(parent, stem, false);
    if project_path.exists() {
        anyhow::bail!("{} already exists", project_path.display());
    }
    Ok(NewProjectTarget {
        folder: parent.to_path_buf(),
        project_path,
        folder_exists: true,
        nested_in_same_named_parent: false,
    })
}

fn resolve_new_project_with(
    chosen: &Path,
    known: &KnownFolders,
    layout: NewProjectLayout,
) -> Result<NewProjectTarget> {
    let (parent, stem) = new_project_parts(chosen)?;
    if layout == NewProjectLayout::InPlace {
        return resolve_in_place(parent, &stem, known);
    }
    // ASCII case-insensitive on every volume: on a case-sensitive one this
    // only reuses a `foo` folder for project `Foo`, which is harmless.
    let parent_is_the_project_folder = layout == NewProjectLayout::Picked
        && parent
            .file_name()
            .and_then(|n| n.to_str())
            .is_some_and(|n| n.eq_ignore_ascii_case(&stem));
    // The user already made `<stem>/` and picked inside it: use it as is
    // rather than nesting `<stem>/<stem>/`.
    if parent_is_the_project_folder && holds_a_project(parent)? {
        anyhow::bail!(
            "a project already exists in {} — open it instead of creating a new one over it",
            parent.display()
        );
    }
    let reuse_parent = parent_is_the_project_folder && is_unused(parent)?;
    let project_path = project_file_in(parent, &stem, !reuse_parent);
    let folder = project_path.parent().unwrap_or(parent).to_path_buf();
    if let Some(outer) = enclosing_project(&folder, known) {
        anyhow::bail!(
            "{} would be inside the project in {} — pick a location outside it",
            folder.display(),
            outer.display()
        );
    }
    let folder_exists = folder.exists();
    if folder_exists {
        if !folder.is_dir() {
            anyhow::bail!("{} exists and is not a folder", folder.display());
        }
        if holds_a_project(&folder)? {
            anyhow::bail!(
                "a project already exists in {} — open it instead of creating a new one over it",
                folder.display()
            );
        }
        if !is_unused(&folder)? {
            anyhow::bail!(
                "the folder {} is not empty — pick another name or location",
                folder.display()
            );
        }
    }
    Ok(NewProjectTarget {
        folder,
        project_path,
        folder_exists,
        nested_in_same_named_parent: parent_is_the_project_folder && !reuse_parent,
    })
}

fn entries_of(dir: &Path) -> Result<Vec<std::ffi::OsString>> {
    std::fs::read_dir(dir)
        .with_context(|| format!("read folder {}", dir.display()))?
        .map(|e| {
            e.map(|e| e.file_name())
                .with_context(|| format!("read folder {}", dir.display()))
        })
        .collect()
}

/// No entries other than OS clutter.
fn is_unused(dir: &Path) -> Result<bool> {
    Ok(entries_of(dir)?
        .iter()
        .all(|name| OS_CLUTTER.iter().any(|c| name.as_os_str() == *c)))
}

fn holds_a_project(dir: &Path) -> Result<bool> {
    Ok(entries_of(dir)?.iter().any(|name| {
        Path::new(name)
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("snxprj"))
    }))
}

/// What one New Project call put on disk, so a failure can take it back.
#[derive(Default)]
struct Created {
    /// This call made the project folder.
    folder: bool,
    /// The files this call wrote and the subfolders it made for them.
    files: crate::app::design_reuse::Made,
}

impl Created {
    /// Remove what this call created: its own files, then its subfolders (a
    /// template's sheets, #3519), deepest first, and the folder when this
    /// call made it. In a folder that was already there only the subfolders
    /// this call made go, never one the user made earlier (#3580, #3581).
    /// Each goes with a non-recursive `remove_dir` (it fails safely if
    /// something else landed there). Best effort; a leftover would make a
    /// retry refuse.
    fn roll_back(&self, root: &Path) {
        for file in self.files.files() {
            if let Err(e) = std::fs::remove_file(file) {
                crate::diagnostics::log_warning(format!(
                    "[new project] could not remove {} after a failure: {e}",
                    file.display()
                ));
            }
        }
        let subfolders = if self.folder {
            self.files.subfolders_within(root)
        } else {
            self.files.made_within(root)
        };
        for dir in subfolders.iter().map(PathBuf::as_path).chain([root]) {
            if self.made(dir, root)
                && let Err(e) = std::fs::remove_dir(dir)
            {
                crate::diagnostics::log_warning(format!(
                    "[new project] could not remove {} after a failure: {e}",
                    dir.display()
                ));
            }
        }
    }

    /// Whether `dir` is this call's to take back: every subfolder of `root`
    /// picked above, and `root` itself only when this call made it.
    fn made(&self, dir: &Path, root: &Path) -> bool {
        self.folder || dir != root
    }
}

/// Create the project folder, the empty `.snxprj` marker (`parse_project` is
/// directory-driven and ignores its content) and the blank companion
/// `<stem>.snxsch`, then the managed `.gitignore` block (#1117). Returns the
/// `.snxprj` actually written. A failure removes what this call created.
/// Runs on a blocking worker, never in `update`.
#[cfg(test)]
pub(super) fn write_new_project_files(chosen: &Path, seed: &RuleSeed) -> Result<PathBuf> {
    write_new_project_files_with(chosen, seed, &NewProjectPlan::default())
}

/// The New Project writes for a dialog-made plan: the layout, the setup
/// stored in the `.snxprj` and applied to the first sheet, and the project
/// template put on both after it (#1283). A template that cannot be read
/// refuses the project before anything is made. Returns the `.snxprj`
/// written, how each queued profile write it ran first ended (#4197), and
/// the user profile its rules were copied from, if any (#4268).
pub(crate) fn write_new_project_files_reporting(
    chosen: &Path,
    seed: &RuleSeed,
    plan: &NewProjectPlan,
) -> Result<(PathBuf, Option<EndedWrites>, Option<String>)> {
    let ran = OnceLock::new();
    let copied = OnceLock::new();
    let written = write_new_project(chosen, seed, plan, None, &ran, &copied)?;
    Ok((written, ran.into_inner(), copied.into_inner()))
}

/// [`write_new_project_files_reporting`], through the document store when
/// `store` is given: its creation takes back what a failure leaves. How the
/// queued profile writes it ran ended is put in `ran`, which a failure after
/// them keeps; the user profile the rules were copied from goes in `copied`.
pub(crate) fn write_new_project(
    chosen: &Path,
    seed: &RuleSeed,
    plan: &NewProjectPlan,
    store: Option<&mut StoreFiles>,
    ran: &OnceLock<EndedWrites>,
    copied: &OnceLock<String>,
) -> Result<PathBuf> {
    let (_, stem) = new_project_parts(chosen)?;
    let template = plan
        .template
        .as_deref()
        .map(crate::app::design_reuse::read_project_template)
        .transpose()
        .map_err(anyhow::Error::msg)?;
    let target = resolve_new_project(chosen, plan.layout)?;
    let result = if let Some(files) = store {
        let made = (ran, copied);
        write_into_store(files, &target, &stem, seed, plan, template.as_ref(), made)
    } else {
        let mut created = Created::default();
        let result = write_into(
            &target,
            &stem,
            &mut created,
            plan,
            template.as_ref(),
            &|dir| signex_types::project_vcs_files::ensure_project_gitignore(dir),
        );
        if result.is_err() {
            created.roll_back(&target.folder);
        }
        if result.is_ok() {
            let tier = plan.setup.as_ref().and_then(|setup| setup.fab);
            run_queued_profile_writes(seed, ran);
            if let Some(name) = seed_project_rules(&target.project_path, seed, tier) {
                copied.get_or_init(|| name);
            }
        }
        result
    };
    if result.is_ok() && target.nested_in_same_named_parent {
        crate::diagnostics::log_info(format!(
            "[new project] {} was not empty, so the project was created in {}",
            target
                .folder
                .parent()
                .map_or_else(String::new, |p| p.display().to_string()),
            target.folder.display()
        ));
    }
    result.map(|()| target.project_path)
}

/// [`write_new_project_files_reporting`] without the profile writes' ends.
#[cfg(test)]
pub(crate) fn write_new_project_files_with(
    chosen: &Path,
    seed: &RuleSeed,
    plan: &NewProjectPlan,
) -> Result<PathBuf> {
    write_new_project_files_reporting(chosen, seed, plan).map(|(written, _, _)| written)
}

/// What the files of a new project hold, its `.snxprj` last.
fn new_project_files(
    target: &NewProjectTarget,
    stem: &str,
    seed: &RuleSeed,
    plan: &NewProjectPlan,
    template: Option<&crate::app::design_reuse::ProjectTemplate>,
    ran: &OnceLock<EndedWrites>,
    copied: &OnceLock<String>,
) -> Result<Vec<(PathBuf, Vec<u8>)>> {
    let setup = plan.setup.as_ref();
    let sheet_name = format!("{stem}.snxsch");
    let sch_path = target.folder.join(&sheet_name);
    let mut sheet = super::blank_schematic_sheet();
    if let Some(setup) = setup {
        setup.sheet.apply(&mut sheet);
    }
    // The empty marker reads as the project of the sheet about to be made.
    let mut data = signex_types::project::parse_project_bytes(&target.project_path, b"", |name| {
        name == sheet_name
    })
    .with_context(|| format!("read the new project {}", target.project_path.display()))?;
    if let Some(setup) = setup {
        put_setup(&mut data, setup, &plan.extension_data)?;
    }
    let mut others = Vec::new();
    if let Some(template) = template {
        others = crate::app::design_reuse::put_project_template(
            template,
            &target.project_path,
            &sch_path,
            &mut data,
        )
        .map_err(anyhow::Error::msg)?;
        sheet = template.first_sheet(sheet.uuid).unwrap_or(sheet);
    }
    run_queued_profile_writes(seed, ran);
    let rules = rules_from_seed(seed, setup.and_then(|setup| setup.fab));
    if let Some(name) = copied_user_profile(&rules) {
        copied.get_or_init(|| name);
    }
    put_seed(&mut data, seed, rules);
    let sheet = signex_types::format::SnxSchematic::new(sheet)
        .write_string()
        .context("serialise blank schematic")?;
    let project = signex_types::project::encode_project(&data)
        .with_context(|| format!("write project file {}", target.project_path.display()))?;
    others.push((sch_path, sheet.into_bytes()));
    others.push((target.project_path.clone(), project));
    Ok(others)
}

/// Where a new project's rule set comes from (#1608). Captured on the UI
/// thread; the worker reads the profile file.
#[derive(Debug, Clone, Default)]
pub(crate) struct RuleSeed {
    /// The profile library folder, `None` when the platform has none.
    pub dir: Option<PathBuf>,
    /// The profile the user chose as the default, if any.
    pub selected: Option<String>,
    /// Profile writes still queued when New Project was chosen. The worker runs
    /// them before it reads the library, so an edit made a moment ago is in
    /// the profile the new project copies.
    pub pending: Vec<crate::app::rule_profile_ui::Dispatch>,
    /// This machine's Annotate undo preference, stored in the new project as
    /// its own choice (#1692); `None` stores none.
    pub annotate_undo: Option<crate::annotate_undo::AnnotateUndo>,
    /// Preferences ▸ PCB Defaults, stored in the new project as its own
    /// dimension defaults (#2868); `None` stores none.
    pub dimension: Option<signex_types::pcb_dimension_style::DimensionDefaults>,
}

/// The user profile (a library profile or the machine's rules, `User
/// Default`) `rules` were copied from; `None` for the shipped profile, also
/// when a picked one could not be read (#4268).
fn copied_user_profile(rules: &signex_types::project::ProjectRules) -> Option<String> {
    let profile = rules.profile.as_ref()?;
    let user = profile.source == signex_erc::project_rules::profile::SOURCE_USER;
    user.then(|| profile.name.clone())
}

/// The `.snxprj` writers' records: how the queued profile writes ended, and
/// the user profile the rules were copied from.
type Made<'a> = (&'a OnceLock<EndedWrites>, &'a OnceLock<String>);

/// Run the profile writes still queued when New Project was chosen, before
/// the library is read, so an edit made a moment ago is in the profile the
/// new project copies. A failure does not stop the project; each is logged
/// here with its profile, unless another runner that met it logged it
/// first. How every write it ran ended, landed or failed, is put in `ran`
/// for the UI thread, which ends them as the queue's worker would.
fn run_queued_profile_writes(seed: &RuleSeed, ran: &OnceLock<EndedWrites>) {
    let Some(dir) = seed.dir.as_deref() else {
        return;
    };
    let ended = crate::app::rule_profile_ui::run_in_order(dir, &seed.pending);
    let first_to_log = |seq: u64| {
        let write = seed.pending.iter().find(|write| write.seq == seq);
        write.is_none_or(crate::app::rule_profile_ui::Dispatch::claim_log)
    };
    let failed = ended
        .0
        .iter()
        .filter_map(|write| Some((&write.key, write.seq, write.failed.as_ref()?)));
    for (key, _, why) in failed.filter(|(_, seq, _)| first_to_log(*seq)) {
        crate::diagnostics::log_warning(format!(
            "[new project] a queued profile change was not saved first: {why} (profile {key:?})"
        ));
    }
    ran.get_or_init(|| ended);
}

/// Store a copy of the default rule profile in the new `.snxprj`, with its
/// provenance. The project already exists, so a failure here is reported and
/// the project is left as created: it then uses the machine's rules until
/// the user stores some.
fn seed_project_rules(
    project_path: &Path,
    seed: &RuleSeed,
    tier: Option<signex_types::project::FabTemplate>,
) -> Option<String> {
    let rules = rules_from_seed(seed, tier);
    let copied = copied_user_profile(&rules);
    let stored = signex_types::project::parse_project(project_path).and_then(|mut data| {
        put_seed(&mut data, seed, rules);
        signex_types::project::write_project(project_path, &data)
    });
    let copied = copied.filter(|_| stored.is_ok());
    if let Err(e) = stored {
        crate::diagnostics::log_warning(format!(
            "[new project] the default rule profile was not stored in {}: {e}",
            project_path.display()
        ));
    }
    copied
}

/// Put `rules` and the choices `seed` carries on a new project.
fn put_seed(
    data: &mut signex_types::project::ProjectData,
    seed: &RuleSeed,
    rules: signex_types::project::ProjectRules,
) {
    data.rules = Some(rules);
    if let Some(choice) = seed.annotate_undo {
        data.set_annotate_undo(Some(choice));
    }
    if let Some(dimension) = &seed.dimension {
        data.project_defaults.dimension = Some(dimension.clone());
    }
    data.document_id
        .get_or_insert_with(signex_types::document_id::DocumentId::new);
}

/// The rules a new project starts with: a copy of the default profile. A fab
/// tier picked in the setup adds its `fab_*` rules (#2311) and its min slot
/// (mockup row 179d) to the copy.
fn rules_from_seed(
    seed: &RuleSeed,
    tier: Option<signex_types::project::FabTemplate>,
) -> signex_types::project::ProjectRules {
    let (mut rules, mut notes) =
        crate::rule_profiles::rules_for_new_project(seed.dir.as_deref(), seed.selected.as_deref());
    if let Some(tier) = tier {
        rules.set_min_slot(Some(tier.capabilities().min_slot));
        match signex_drc_dsl::table::presets::with_tier(&rules.drc, tier) {
            Ok(drc) => rules.drc = drc,
            Err(why) => notes.push(format!(
                "the {} fab tier rules were not added, the profile's rule text has an error: {}",
                tier.token(),
                crate::app::rules_tab::edit_refusal(&why)
            )),
        }
    }
    for note in notes {
        crate::diagnostics::log_warning(format!("[new project] {note}"));
    }
    rules
}

/// The first content of a dialog-made `.snxprj`: the project as the folder
/// shows it, with the chosen defaults and designator standard and its id,
/// and the picked fab tier's router tool (mockup row 179d), and what the
/// extensions' steps chose (#3073). Part of the creation: a failure takes
/// the project back.
fn write_setup(
    project_path: &Path,
    setup: &signex_types::project::ProjectSetup,
    extension_data: &std::collections::BTreeMap<String, serde_json::Value>,
) -> Result<()> {
    let mut data = signex_types::project::parse_project_bytes(
        project_path,
        b"",
        signex_types::project::files_on_disk(project_path),
    )
    .with_context(|| format!("read the new project {}", project_path.display()))?;
    put_setup(&mut data, setup, extension_data)?;
    signex_types::project::write_project(project_path, &data)
        .with_context(|| format!("write project file {}", project_path.display()))
}

/// What the dialog's setup and the extensions' steps put on a new project.
fn put_setup(
    data: &mut signex_types::project::ProjectData,
    setup: &signex_types::project::ProjectSetup,
    extension_data: &std::collections::BTreeMap<String, serde_json::Value>,
) -> Result<()> {
    for (extension, value) in extension_data {
        data.set_extension_data(extension, Some(value))
            .with_context(|| format!("store the data of extension {extension}"))?;
    }
    data.project_defaults = setup.defaults();
    if let Some(tier) = setup.fab {
        data.set_router_tool_diameter(Some(tier.capabilities().router_tool_diameter));
    }
    data.annotation = Some(signex_types::project::AnnotationSettings {
        designator_standard: Some(setup.designators),
        ..Default::default()
    });
    data.document_id
        .get_or_insert_with(signex_types::document_id::DocumentId::new);
    Ok(())
}

/// The same new project through the document store: each file written once
/// and whole.
fn write_into_store(
    files: &mut StoreFiles,
    target: &NewProjectTarget,
    stem: &str,
    seed: &RuleSeed,
    plan: &NewProjectPlan,
    template: Option<&crate::app::design_reuse::ProjectTemplate>,
    (ran, copied): Made<'_>,
) -> Result<()> {
    for (path, bytes) in new_project_files(target, stem, seed, plan, template, ran, copied)? {
        files
            .create_with_folders(&path, &bytes)
            .map_err(|why| anyhow::anyhow!("write {}: {why}", path.display()))?;
    }
    if let Err(why) = ignore_in_store(files, &target.folder) {
        crate::diagnostics::log_warning(format!("[git] .gitignore not updated: {why}"));
    }
    Ok(())
}

/// Put the managed block (#1117) in the `.gitignore` of `folder`.
fn ignore_in_store(files: &mut StoreFiles, folder: &Path) -> Result<(), String> {
    use signex_types::managed_block::merge_managed_block;
    use signex_types::project_vcs_files::GITIGNORE_BLOCK_BODY;

    let path = folder.join(".gitignore");
    let Some(bytes) = files.read(&path)? else {
        let block =
            merge_managed_block(None, GITIGNORE_BLOCK_BODY).map_err(|error| error.to_string())?;
        return files
            .create(&path, block.as_bytes())
            .map_err(|why| why.to_string());
    };
    let text = std::str::from_utf8(&bytes).map_err(|error| error.to_string())?;
    let merged =
        merge_managed_block(Some(text), GITIGNORE_BLOCK_BODY).map_err(|error| error.to_string())?;
    if merged == text {
        return Ok(());
    }
    let seen = crate::persist::ContentHash::of(&bytes);
    if files.replace(&path, merged.as_bytes(), seen)? {
        return Ok(());
    }
    Err("another program changed it meanwhile".into())
}

/// `ensure_gitignore` writes the managed `.gitignore` block; it is a
/// parameter so a failing writer can be tested. A project `template`
/// (#1283) is put on the project and its sheet once both are written.
fn write_into(
    target: &NewProjectTarget,
    stem: &str,
    created: &mut Created,
    plan: &NewProjectPlan,
    template: Option<&crate::app::design_reuse::ProjectTemplate>,
    ensure_gitignore: &dyn Fn(
        &Path,
    ) -> Result<(), signex_types::project_vcs_files::ManagedFileError>,
) -> Result<()> {
    let setup = plan.setup.as_ref();
    let dir = &target.folder;
    if !target.folder_exists {
        // `create_dir`, not `_all`: fail if the folder appeared since the
        // check instead of writing into someone else's folder.
        std::fs::create_dir(dir)
            .with_context(|| format!("create project directory {}", dir.display()))?;
        created.folder = true;
    }
    // `create_new` never truncates: a racing writer makes this fail rather
    // than clobber its file.
    std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&target.project_path)
        .with_context(|| format!("write project file {}", target.project_path.display()))?;
    created.files.push(target.project_path.clone());

    let sch_path = dir.join(format!("{stem}.snxsch"));
    let mut sheet = super::blank_schematic_sheet();
    if let Some(setup) = setup {
        setup.sheet.apply(&mut sheet);
    }
    let serialised = signex_types::format::SnxSchematic::new(sheet)
        .write_string()
        .context("serialise blank schematic")?;
    // No-clobber publish; a schematic that appeared meanwhile is not ours.
    super::super::dock::project_navigation::add_io::create_noclobber(&sch_path, |f| {
        std::io::Write::write_all(f, serialised.as_bytes())
    })
    .map_err(|e| anyhow::anyhow!("write blank schematic {}: {e}", sch_path.display()))?;
    created.files.push(sch_path.clone());
    if let Some(setup) = setup {
        write_setup(&target.project_path, setup, &plan.extension_data)?;
    }
    if let Some(template) = template {
        crate::app::design_reuse::apply_project_template_to(
            template,
            &target.project_path,
            &sch_path,
            &mut created.files,
        )
        .map_err(anyhow::Error::msg)?;
    }
    // The project exists now; a `.gitignore` problem is reported but never
    // fails the creation.
    if let Err(e) = ensure_gitignore(dir) {
        crate::diagnostics::log_warning(format!("[git] .gitignore not updated: {e}"));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_failed_gitignore_is_logged_and_the_project_is_still_created() {
        let _ = crate::diagnostics::init_logging();
        let tmp = tempfile::tempdir().unwrap();
        let chosen = tmp.path().join("GI.snxprj");
        let target =
            resolve_new_project_with(&chosen, &KnownFolders::default(), NewProjectLayout::Picked)
                .unwrap();
        let mut created = Created::default();

        let result = write_into(
            &target,
            "GI",
            &mut created,
            &NewProjectPlan::default(),
            None,
            &|_| {
                Err(
                    signex_types::project_vcs_files::ManagedFileError::NotRegularFile {
                        path: ".gitignore".into(),
                    },
                )
            },
        );

        assert!(result.is_ok(), "{result:?}");
        assert!(target.folder.join("GI.snxprj").is_file());
        assert!(target.folder.join("GI.snxsch").is_file());
        assert!(
            crate::diagnostics::recent_entries()
                .iter()
                .any(|e| e.message.starts_with("[git] .gitignore not updated")),
            "the failure must reach the Messages panel"
        );
    }

    fn library_with_company() -> (tempfile::TempDir, signex_types::project::RuleProfile) {
        let lib = tempfile::tempdir().unwrap();
        let mut erc = signex_types::project::ErcRules::default();
        erc.severity.insert("unused_pin".into(), "off".into());
        let profile = signex_types::project::RuleProfile::new("Company", "4", erc);
        std::fs::write(lib.path().join("company.snxrules"), profile.to_json_bytes()).unwrap();
        (lib, profile)
    }

    #[test]
    fn a_new_project_stores_a_copy_of_the_selected_profile() {
        let tmp = tempfile::tempdir().unwrap();
        let (lib, profile) = library_with_company();
        let seed = RuleSeed {
            dir: Some(lib.path().to_path_buf()),
            selected: Some("Company".into()),
            pending: Vec::new(),
            annotate_undo: None,
            dimension: None,
        };

        let written = write_new_project_files(&tmp.path().join("Seeded.snxprj"), &seed).unwrap();
        let data = signex_types::project::parse_project(&written).unwrap();
        let rules = data.rules.expect("the new project stores rules");
        assert_eq!(rules.erc, profile.erc);
        let reference = rules.profile.expect("provenance");
        assert_eq!(
            (
                reference.name.as_str(),
                reference.source.as_str(),
                reference.version.as_str()
            ),
            ("Company", "user", "4")
        );
        assert_eq!(reference.sha256, profile.content_sha256());
        assert!(written.parent().unwrap().join("Seeded.snxsch").is_file());

        // A copy, not a link: editing the profile later leaves the project's
        // rules as they were, and the recorded hash shows the drift.
        let mut edited = profile.clone();
        edited
            .erc
            .severity
            .insert("unused_pin".into(), "error".into());
        std::fs::write(lib.path().join("company.snxrules"), edited.to_json_bytes()).unwrap();
        let again = signex_types::project::parse_project(&written).unwrap();
        assert_eq!(again.rules.unwrap().erc, profile.erc);
    }

    #[test]
    fn a_new_project_with_no_profile_chosen_gets_the_shipped_one() {
        let tmp = tempfile::tempdir().unwrap();
        let seed = RuleSeed {
            dir: Some(tmp.path().join("no-library-yet")),
            selected: None,
            pending: Vec::new(),
            annotate_undo: None,
            dimension: None,
        };
        let written = write_new_project_files(&tmp.path().join("Plain.snxprj"), &seed).unwrap();
        let rules = signex_types::project::parse_project(&written)
            .unwrap()
            .rules
            .expect("rules stored");
        let reference = rules.profile.expect("provenance");
        assert_eq!(
            (reference.name.as_str(), reference.source.as_str()),
            ("Signex Default", "builtin")
        );
        assert_eq!(
            rules.erc,
            signex_erc::project_rules::profile::builtin_profile().erc
        );
    }

    #[test]
    fn a_chosen_profile_that_is_gone_does_not_stop_the_project_being_created() {
        let _ = crate::diagnostics::init_logging();
        let tmp = tempfile::tempdir().unwrap();
        let lib = tempfile::tempdir().unwrap();
        let seed = RuleSeed {
            dir: Some(lib.path().to_path_buf()),
            selected: Some("Missing".into()),
            pending: Vec::new(),
            annotate_undo: None,
            dimension: None,
        };
        let written = write_new_project_files(&tmp.path().join("Fallback.snxprj"), &seed).unwrap();
        let rules = signex_types::project::parse_project(&written)
            .unwrap()
            .rules
            .unwrap();
        assert_eq!(rules.profile.unwrap().name, "Signex Default");
        assert!(
            crate::diagnostics::recent_entries().iter().any(
                |e| e.message.contains("\"Missing\"") && e.message.starts_with("[new project]")
            ),
            "the fallback must reach the Messages panel"
        );
    }

    #[test]
    fn a_new_project_copies_the_machine_rules_including_an_edit_still_queued() {
        use crate::app::rule_profile_ui::{ProfileWriteQueue, QueuedWrite};
        let tmp = tempfile::tempdir().unwrap();
        let lib = tempfile::tempdir().unwrap();
        // The machine's rules on disk, then an edit that has not been written.
        crate::rule_profiles::write_user_default(lib.path(), {
            let mut erc = signex_types::project::ErcRules::default();
            erc.severity.insert("unused_pin".into(), "error".into());
            erc
        })
        .unwrap();
        let mut queue = ProfileWriteQueue::default();
        let mut edited = signex_types::project::ErcRules::default();
        edited.severity.insert("unused_pin".into(), "off".into());
        let dispatch = queue
            .submit("User Default", QueuedWrite::UserDefault(edited))
            .unwrap();
        let seed = RuleSeed {
            dir: Some(lib.path().to_path_buf()),
            selected: None,
            pending: queue.pending(),
            annotate_undo: None,
            dimension: None,
        };

        let written = write_new_project_files(&tmp.path().join("Queued.snxprj"), &seed).unwrap();
        let rules = signex_types::project::parse_project(&written)
            .unwrap()
            .rules
            .expect("rules stored");
        assert_eq!(
            rules.erc.severity["unused_pin"], "off",
            "the queued edit is in the copy"
        );

        // The queue's own worker then finds its write already done.
        assert_eq!(
            dispatch.run(lib.path()).unwrap(),
            crate::app::rule_profile_ui::WriteOutcome::Skipped
        );
    }

    #[test]
    fn a_rollback_removes_our_files_and_the_folder_this_call_created() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("P");
        std::fs::create_dir(&dir).unwrap();
        let ours = dir.join("P.snxprj");
        std::fs::write(&ours, b"").unwrap();
        let created = Created {
            folder: true,
            files: written(vec![ours]),
        };
        created.roll_back(&dir);
        assert!(!dir.exists());
    }

    fn written(files: Vec<PathBuf>) -> crate::app::design_reuse::Made {
        let mut made = crate::app::design_reuse::Made::default();
        for file in files {
            made.push(file);
        }
        made
    }

    #[test]
    fn a_rollback_never_deletes_a_foreign_file_that_appeared() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("P");
        std::fs::create_dir(&dir).unwrap();
        let ours = dir.join("P.snxprj");
        std::fs::write(&ours, b"").unwrap();
        std::fs::write(dir.join("notes.txt"), b"theirs").unwrap();
        let created = Created {
            folder: true,
            files: written(vec![ours.clone()]),
        };
        created.roll_back(&dir);
        assert!(!ours.exists());
        assert_eq!(std::fs::read(dir.join("notes.txt")).unwrap(), b"theirs");
    }

    /// #3519: a template sheet in a subfolder leaves no empty folder behind
    /// to block a retry.
    #[test]
    fn a_rollback_removes_the_subfolders_our_files_are_in() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("P");
        let sub = dir.join("sheets").join("power");
        std::fs::create_dir_all(&sub).unwrap();
        let ours = dir.join("P.snxprj");
        std::fs::write(&ours, b"").unwrap();
        let sheet = sub.join("Power.snxsch");
        std::fs::write(&sheet, b"").unwrap();
        let created = Created {
            folder: true,
            files: written(vec![ours, sheet]),
        };
        created.roll_back(&dir);
        assert!(!dir.exists(), "the folder and its subfolders are gone");
    }

    /// #3580: in a folder the user made, the subfolders this call made go
    /// too, the folder stays; a subfolder asked for whose file then failed
    /// is taken back as well.
    #[test]
    fn a_rollback_in_the_users_folder_removes_the_subfolders_and_keeps_the_folder() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("P");
        let sub = dir.join("sheets").join("power");
        let failed = dir.join("fresh");
        std::fs::create_dir(&dir).unwrap();
        let mut files = crate::app::design_reuse::Made::default();
        files.make_folder(&sub).unwrap();
        files.make_folder(&failed).unwrap();
        let sheet = sub.join("Power.snxsch");
        std::fs::write(&sheet, b"").unwrap();
        files.push(sheet);
        let created = Created {
            folder: false,
            files,
        };
        created.roll_back(&dir);
        assert!(dir.is_dir(), "the user's folder stays");
        assert_eq!(
            std::fs::read_dir(&dir).unwrap().count(),
            0,
            "no subfolder left"
        );
    }

    /// #3581: in a folder the user made, an empty subfolder the user made
    /// earlier stays even when this call's file went into it; only the
    /// level this call made below it goes.
    #[test]
    fn a_rollback_in_the_users_folder_keeps_the_users_empty_subfolder() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("P");
        let theirs = dir.join("sheets");
        std::fs::create_dir_all(&theirs).unwrap();
        let mut files = crate::app::design_reuse::Made::default();
        let ours = theirs.join("power");
        files.make_folder(&ours).unwrap();
        let sheet = ours.join("Power.snxsch");
        std::fs::write(&sheet, b"").unwrap();
        files.push(sheet);
        let created = Created {
            folder: false,
            files,
        };
        created.roll_back(&dir);
        assert!(!ours.exists(), "the subfolder this call made goes");
        assert!(theirs.is_dir(), "the user's empty subfolder stays");
    }

    #[test]
    fn a_rollback_keeps_a_folder_the_user_made() {
        let tmp = tempfile::tempdir().unwrap();
        let ours = tmp.path().join("P.snxprj");
        std::fs::write(&ours, b"").unwrap();
        std::fs::write(tmp.path().join(".DS_Store"), b"x").unwrap();
        let created = Created {
            folder: false,
            files: written(vec![ours.clone()]),
        };
        created.roll_back(tmp.path());
        assert!(!ours.exists());
        assert!(tmp.path().join(".DS_Store").exists());
    }

    #[test]
    fn a_loose_project_on_the_desktop_does_not_block_new_projects_there() {
        let home = tempfile::tempdir().unwrap();
        let desktop = home.path().join("Desktop");
        std::fs::create_dir_all(&desktop).unwrap();
        std::fs::write(desktop.join("Untitled.snxprj"), b"").unwrap();
        let known = KnownFolders {
            home: Some(home.path().to_path_buf()),
            shared: vec![desktop.clone()],
        };
        for chosen in [
            desktop.join("Foo.snxprj"),
            desktop.join("work").join("X.snxprj"),
        ] {
            let target =
                resolve_new_project_with(&chosen, &known, NewProjectLayout::Picked).unwrap();
            assert!(target.folder.ends_with(chosen.file_stem().unwrap()));
        }
    }

    #[test]
    fn without_its_own_folder_a_project_is_not_created_in_a_project_folder() {
        let tmp = tempfile::tempdir().unwrap();
        std::fs::write(tmp.path().join("Old.snxprj"), b"").unwrap();
        let err = resolve_new_project_with(
            &tmp.path().join("New.snxprj"),
            &KnownFolders::default(),
            NewProjectLayout::InPlace,
        );
        assert!(
            err.is_err_and(|e| e.to_string().contains("a project already exists")),
            "the location is itself a project"
        );
    }

    #[test]
    fn the_setup_is_in_the_first_write_of_the_project_file() {
        let tmp = tempfile::tempdir().unwrap();
        let target = resolve_new_project_with(
            &tmp.path().join("First.snxprj"),
            &KnownFolders::default(),
            NewProjectLayout::NamedFolder,
        )
        .unwrap();
        let mut setup = signex_types::project::ProjectSetup::default();
        setup.set_layers(6);
        let mut created = Created::default();
        let plan = NewProjectPlan {
            setup: Some(setup.clone()),
            ..NewProjectPlan::default()
        };
        write_into(&target, "First", &mut created, &plan, None, &|_| Ok(())).unwrap();
        let data = signex_types::project::parse_project(&target.project_path).unwrap();
        assert_eq!(data.project_defaults, setup.defaults());
        assert!(data.designator_standard().is_some());
        assert!(
            data.rules.is_none(),
            "the rules are added after, best effort"
        );
        assert!(data.extensions.is_empty(), "no step, no extension data");
    }

    /// #3073: what the extensions' steps chose is in the first write, as each
    /// extension's project data.
    #[test]
    fn the_steps_values_are_in_the_first_write_of_the_project_file() {
        let tmp = tempfile::tempdir().unwrap();
        let target = resolve_new_project_with(
            &tmp.path().join("Steps.snxprj"),
            &KnownFolders::default(),
            NewProjectLayout::NamedFolder,
        )
        .unwrap();
        let plan = NewProjectPlan {
            setup: Some(signex_types::project::ProjectSetup::default()),
            extension_data: [("sample".to_owned(), serde_json::json!({"board": "A"}))].into(),
            ..NewProjectPlan::default()
        };
        let mut created = Created::default();
        write_into(&target, "Steps", &mut created, &plan, None, &|_| Ok(())).unwrap();
        let data = signex_types::project::parse_project(&target.project_path).unwrap();
        assert_eq!(
            data.extensions.value("sample"),
            Some(serde_json::json!({"board": "A"}))
        );
    }

    #[test]
    fn a_project_folder_still_blocks_a_new_project_inside_it() {
        let tmp = tempfile::tempdir().unwrap();
        let alpha = tmp.path().join("Alpha");
        std::fs::create_dir(&alpha).unwrap();
        std::fs::write(alpha.join("Alpha.snxprj"), b"").unwrap();
        let err = resolve_new_project_with(
            &alpha.join("Beta.snxprj"),
            &KnownFolders::default(),
            NewProjectLayout::Picked,
        );
        assert!(err.is_err_and(|e| e.to_string().contains("inside the project")));
    }

    /// #1692: this machine's Annotate undo preference seeds a new project as
    /// the project's own choice.
    #[test]
    fn a_new_project_stores_the_annotate_undo_preference() {
        let tmp = tempfile::tempdir().unwrap();
        let seed = RuleSeed {
            dir: Some(tmp.path().join("no-library-yet")),
            selected: None,
            pending: Vec::new(),
            annotate_undo: Some(crate::annotate_undo::AnnotateUndo::PerSheet),
            dimension: None,
        };
        let written = write_new_project_files(&tmp.path().join("Seeded.snxprj"), &seed).unwrap();
        let data = signex_types::project::parse_project(&written).unwrap();
        assert_eq!(
            data.annotate_undo(),
            Some(crate::annotate_undo::AnnotateUndo::PerSheet)
        );
    }

    /// #2868 (Caner 2026-11-24): a new project stores the Preferences
    /// dimension defaults as its own, with or without a dialog setup.
    #[test]
    fn a_new_project_stores_the_preferences_dimension_defaults() {
        use signex_types::pcb_dimension_style::{ArrowStyle, DimensionDefaults};
        use signex_types::project::ProjectSetup;
        let tmp = tempfile::tempdir().unwrap();
        let mut dimension = DimensionDefaults::default();
        dimension.style.arrow_style = ArrowStyle::Filled;
        dimension.precision = 3;
        let seed = RuleSeed {
            dir: Some(tmp.path().join("no-library-yet")),
            dimension: Some(dimension.clone()),
            ..RuleSeed::default()
        };
        let plain = write_new_project_files(&tmp.path().join("Plain.snxprj"), &seed).unwrap();
        let data = signex_types::project::parse_project(&plain).unwrap();
        assert_eq!(data.project_defaults.dimension, Some(dimension.clone()));

        let plan = NewProjectPlan {
            layout: NewProjectLayout::NamedFolder,
            setup: Some(ProjectSetup::default()),
            template: None,
            extension_data: Default::default(),
        };
        let other = tempfile::tempdir().unwrap();
        let chosen = other.path().join("Setup.snxprj");
        let written = write_new_project_files_with(&chosen, &seed, &plan).unwrap();
        let data = signex_types::project::parse_project(&written).unwrap();
        assert_eq!(data.project_defaults.dimension, Some(dimension));
        assert!(data.project_defaults.pcb.is_some(), "the setup is kept");
    }

    /// #2311: a fab tier picked in the setup adds its `fab_*` rules to the
    /// stored rules, beside the profile's, and they read back as written.
    #[test]
    fn a_new_project_with_a_fab_tier_stores_its_fab_rules() {
        use signex_types::project::{FabTemplate, ProjectSetup};
        let tmp = tempfile::tempdir().unwrap();
        let seed = RuleSeed {
            dir: Some(tmp.path().join("no-library-yet")),
            ..RuleSeed::default()
        };
        let mut setup = ProjectSetup::default();
        setup.apply_fab(FabTemplate::Advanced);
        let plan = NewProjectPlan {
            layout: NewProjectLayout::NamedFolder,
            setup: Some(setup),
            template: None,
            extension_data: Default::default(),
        };
        let written =
            write_new_project_files_with(&tmp.path().join("Fab.snxprj"), &seed, &plan).unwrap();
        let data = signex_types::project::parse_project(&written).unwrap();
        let rules = data.rules.clone().expect("rules stored");
        let shipped = signex_erc::project_rules::profile::builtin_profile();
        assert_eq!(rules.erc, shipped.erc, "the profile's rules are kept");
        let expected =
            signex_drc_dsl::table::presets::with_tier(&shipped.drc, FabTemplate::Advanced).unwrap();
        assert_eq!(rules.drc, expected);
        let dsl = rules.drc.dsl.unwrap_or_default();
        assert!(
            dsl.contains("rule fab_clearance on clearance require clearance >= 0.1mm then error"),
            "{dsl}"
        );
        // Saved again, the project reads back the same.
        signex_types::project::write_project(&written, &data).unwrap();
        let again = signex_types::project::parse_project(&written).unwrap();
        assert_eq!(again.rules, data.rules);

        // No tier picked: no fab rule.
        let plain = NewProjectPlan {
            layout: NewProjectLayout::NamedFolder,
            setup: Some(ProjectSetup::default()),
            template: None,
            extension_data: Default::default(),
        };
        let written =
            write_new_project_files_with(&tmp.path().join("Plain.snxprj"), &seed, &plain).unwrap();
        let rules = signex_types::project::parse_project(&written)
            .unwrap()
            .rules;
        let dsl = rules.and_then(|r| r.drc.dsl).unwrap_or_default();
        assert!(!dsl.contains("fab_"), "{dsl}");
    }

    /// mockup row 179d: a fab tier picked in the setup stores its router tool in the
    /// project; no tier stores none.
    #[test]
    fn a_new_project_with_a_fab_tier_stores_its_router_tool() {
        use signex_types::project::{FabTemplate, ProjectSetup};
        let tmp = tempfile::tempdir().unwrap();
        let seed = RuleSeed {
            dir: Some(tmp.path().join("no-library-yet")),
            ..RuleSeed::default()
        };
        for (tier, diameter) in [
            (FabTemplate::Standard, 2.0),
            (FabTemplate::Advanced, 1.6),
            (FabTemplate::Hdi, 1.0),
        ] {
            let mut setup = ProjectSetup::default();
            setup.apply_fab(tier);
            let plan = NewProjectPlan {
                layout: NewProjectLayout::NamedFolder,
                setup: Some(setup),
                template: None,
                extension_data: Default::default(),
            };
            let name = format!("{tier:?}.snxprj");
            let written =
                write_new_project_files_with(&tmp.path().join(name), &seed, &plan).unwrap();
            let data = signex_types::project::parse_project(&written).unwrap();
            assert_eq!(data.router_tool_diameter(), Some(diameter), "{tier:?}");
        }
        let plain = NewProjectPlan {
            layout: NewProjectLayout::NamedFolder,
            setup: Some(ProjectSetup::default()),
            template: None,
            extension_data: Default::default(),
        };
        let written =
            write_new_project_files_with(&tmp.path().join("Plain.snxprj"), &seed, &plain).unwrap();
        let data = signex_types::project::parse_project(&written).unwrap();
        assert_eq!(data.router_tool_diameter(), None);
    }

    /// mockup row 179d: a fab tier picked in the setup stores its min slot
    /// with the rules, at rules schema 2; no tier stores none.
    #[test]
    fn a_new_project_with_a_fab_tier_stores_its_min_slot_with_the_rules() {
        use signex_types::project::{FabTemplate, ProjectSetup, RULES_SCHEMA_V2};
        let tmp = tempfile::tempdir().unwrap();
        let seed = RuleSeed {
            dir: Some(tmp.path().join("no-library-yet")),
            ..RuleSeed::default()
        };
        for (tier, min_slot) in [
            (FabTemplate::Standard, 0.8),
            (FabTemplate::Advanced, 0.6),
            (FabTemplate::Hdi, 0.5),
        ] {
            let mut setup = ProjectSetup::default();
            setup.apply_fab(tier);
            let plan = NewProjectPlan {
                layout: NewProjectLayout::NamedFolder,
                setup: Some(setup),
                template: None,
                extension_data: Default::default(),
            };
            let name = format!("Slot{tier:?}.snxprj");
            let written =
                write_new_project_files_with(&tmp.path().join(name), &seed, &plan).unwrap();
            let data = signex_types::project::parse_project(&written).unwrap();
            let rules = data.rules.expect("rules stored");
            assert_eq!(rules.min_slot(), Some(min_slot), "{tier:?}");
            assert_eq!(rules.schema, Some(RULES_SCHEMA_V2), "{tier:?}");
        }
        let plain = NewProjectPlan {
            layout: NewProjectLayout::NamedFolder,
            setup: Some(ProjectSetup::default()),
            template: None,
            extension_data: Default::default(),
        };
        let written =
            write_new_project_files_with(&tmp.path().join("SlotPlain.snxprj"), &seed, &plain)
                .unwrap();
        let data = signex_types::project::parse_project(&written).unwrap();
        assert_eq!(data.rules.and_then(|rules| rules.min_slot()), None);
    }
}
