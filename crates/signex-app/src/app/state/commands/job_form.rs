//! The edits a form on an Export Job makes, one field at a time (#1299,
//! mockup row 114). They differ from the commands' (`job_edits.rs`): a value
//! the job could not be saved with is kept while it is typed, and the edit
//! acts on the profile on show, which the caller names.

use signex_types::output_job::{
    BeforeClose, DEFAULT_SAVE_WAIT_SECONDS, GERBER_ALL_COPPER, GerberApertures, GerberFormat,
    GerberUnits, GerberZeros, JobOutput, JobProfile, MAX_PNG_DPI, MAX_SAVE_WAIT_SECONDS,
    MIN_PNG_DPI, OnErrors, OnWarnings, OutputJob, OutputKind,
};

use super::job_edits::{fresh_output_name, kind_base_name};

/// One edit of a job from a form. An output is meant by its name; a profile
/// edit is one of the profile on show.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum JobFormEdit {
    OutputEnabledToggled(String),
    /// Ticked or unticked in the profile on show.
    OutputTicked(String),
    OutputAdded(OutputKind),
    OutputRemoved(String),
    OutputFileEdited {
        name: String,
        text: String,
    },
    OutputDpiEdited {
        name: String,
        text: String,
    },
    OdbFolderToggled(String),
    GerberEdited {
        name: String,
        edit: GerberEdit,
    },
    /// A copy of the profile under this name.
    ProfileSavedAs(String),
    ProfileRenamed(String),
    ProfileDuplicated,
    ProfileDeleted,
    ProfileMadeDefault,
    VariantPicked(String),
    FolderEdited(String),
    NamingEdited(String),
    PackagingToggled(PackagingSwitch),
    OnErrorsPicked(OnErrors),
    OnWarningsPicked(OnWarnings),
    TriggerEdited(TriggerEdit),
}

/// A trigger edit of the shown profile (mockup row 114, "Automation").
#[derive(Debug, Clone, PartialEq)]
pub enum TriggerEdit {
    OnSaveToggled,
    SourcesEdited(String),
    WaitEdited(String),
    KeepUpToDateToggled,
    BeforeClosePicked(BeforeClose),
    TagEdited(String),
}

/// An edit of a Gerber output's settings (#1299, mockup row 114, the
/// Gerber output's form): one per setting.
#[derive(Debug, Clone, PartialEq)]
pub enum GerberEdit {
    UnitsPicked(GerberUnits),
    FormatPicked(GerberFormat),
    ZerosPicked(GerberZeros),
    /// A layer id ticked or unticked in the list; `None` is "Every layer".
    LayerToggled(Option<String>),
    AperturesPicked(GerberApertures),
    /// "Clip legend at mask openings" ticked or unticked (#4426).
    LegendClipToggled,
}

/// A switch of the shown profile's container (mockup row 114, "Output
/// container").
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PackagingSwitch {
    Zip,
    GroupFolders,
    ReleaseFolder,
    ClearFolder,
    Validate,
}

/// Apply one form edit to `job`. `shown` is the profile on show. Answers the
/// name of an output it added.
pub(crate) fn apply_form_edit(
    job: &mut OutputJob,
    edit: JobFormEdit,
    shown: Option<&str>,
) -> Result<Option<String>, String> {
    use JobFormEdit as E;
    match edit {
        E::OutputAdded(kind) => return Ok(Some(add_output(job, kind, shown))),
        E::OutputEnabledToggled(name) => {
            let output = named_output(job, &name)?;
            output.enabled = !output.enabled;
        }
        E::OutputRemoved(name) => remove_output(job, &name),
        E::OutputFileEdited { name, text } => named_output(job, &name)?.file = filled(&text),
        E::OutputDpiEdited { name, text } => {
            let dpi = typed_dpi(&text)?;
            named_output(job, &name)?.dpi = dpi;
        }
        E::OdbFolderToggled(name) => {
            let output = named_output(job, &name)?;
            output.odb_folder = Some(!output.odb_folder.unwrap_or(false));
        }
        E::GerberEdited { name, edit } => apply_gerber(named_output(job, &name)?, edit),
        E::ProfileSavedAs(name) => {
            let name = profile_name(&name)?;
            copy_profile(job, shown, |_, _| name);
        }
        E::ProfileRenamed(name) => rename_profile(job, shown, profile_name(&name)?),
        E::ProfileDuplicated => copy_profile(job, shown, fresh_profile_name),
        E::ProfileDeleted => delete_profile(job, shown.ok_or("no profile to delete")?),
        E::ProfileMadeDefault => {
            let name = profile_for_edit(job, shown).name.clone();
            job.default_profile = Some(name);
        }
        E::OutputTicked(name) => tick(profile_for_edit(job, shown), name),
        E::VariantPicked(variant) => profile_for_edit(job, shown).variant = Some(variant),
        E::FolderEdited(text) => profile_for_edit(job, shown).folder = filled(&text),
        E::NamingEdited(text) => profile_for_edit(job, shown).naming = filled(&text),
        E::PackagingToggled(which) => toggle_packaging(profile_for_edit(job, shown), which),
        E::OnErrorsPicked(policy) => profile_for_edit(job, shown).on_errors = policy,
        E::OnWarningsPicked(policy) => profile_for_edit(job, shown).on_warnings = policy,
        E::TriggerEdited(edit) => edit_trigger(profile_for_edit(job, shown), edit)?,
    }
    Ok(None)
}

fn named_output<'a>(job: &'a mut OutputJob, name: &str) -> Result<&'a mut JobOutput, String> {
    job.output_mut(name)
        .ok_or_else(|| "no such output".to_string())
}

/// The typed text, `None` when it is blank.
fn filled(text: &str) -> Option<String> {
    Some(text.trim().to_string()).filter(|text| !text.is_empty())
}

/// A resolution as typed. Out of range is kept: the job's fault names it.
fn typed_dpi(text: &str) -> Result<Option<u32>, String> {
    match text.trim() {
        "" => Ok(None),
        typed => (typed.parse::<u32>())
            .map(Some)
            .map_err(|_| format!("dpi is a whole number from {MIN_PNG_DPI} to {MAX_PNG_DPI}")),
    }
}

/// A new output of `kind` under a free name, ticked in the profile on show.
fn add_output(job: &mut OutputJob, kind: OutputKind, shown: Option<&str>) -> String {
    let name = fresh_output_name(job, kind_base_name(kind));
    job.outputs.push(JobOutput::new(&name, kind));
    if let Some(profile) = shown.and_then(|shown| job.profile_mut(shown)) {
        profile.outputs.push(name.clone());
    }
    name
}

fn remove_output(job: &mut OutputJob, name: &str) {
    job.outputs.retain(|o| o.name.trim() != name.trim());
    for profile in &mut job.profiles {
        profile.outputs.retain(|n| n.trim() != name.trim());
    }
}

fn tick(profile: &mut JobProfile, name: String) {
    if profile.ticks(&name) {
        profile.outputs.retain(|n| n.trim() != name.trim());
    } else {
        profile.outputs.push(name);
    }
}

/// The profile `name` of `job`, made when the job has none yet: a job
/// without profiles gets "Default", ticking every output.
fn profile_for_edit<'a>(job: &'a mut OutputJob, name: Option<&str>) -> &'a mut JobProfile {
    if job.profiles.is_empty() {
        let all = job.outputs.iter().map(|o| o.name.clone()).collect();
        let mut profile = JobProfile::new("Default", all);
        profile.variant = job.variant.clone();
        job.default_profile = Some(profile.name.clone());
        job.profiles.push(profile);
    }
    let index = name
        .and_then(|name| {
            job.profiles
                .iter()
                .position(|p| p.name.trim().eq_ignore_ascii_case(name.trim()))
        })
        .unwrap_or(0);
    &mut job.profiles[index]
}

fn profile_name(typed: &str) -> Result<String, String> {
    filled(typed).ok_or_else(|| "a profile needs a name".to_string())
}

/// A new profile's name, numbered when taken.
fn fresh_profile_name(job: &OutputJob, base: &str) -> String {
    let mut name = base.to_string();
    let mut n = 2;
    while job.profile(&name).is_some() {
        name = format!("{base} {n}");
        n += 1;
    }
    name
}

/// A copy of the profile on show, named from the job and the copied name.
fn copy_profile(
    job: &mut OutputJob,
    shown: Option<&str>,
    name: impl FnOnce(&OutputJob, &str) -> String,
) {
    let from = profile_for_edit(job, shown).clone();
    let name = name(job, &from.name);
    job.profiles.push(JobProfile { name, ..from });
}

/// Rename the profile on show; the default follows.
fn rename_profile(job: &mut OutputJob, shown: Option<&str>, name: String) {
    let profile = profile_for_edit(job, shown);
    let old = std::mem::replace(&mut profile.name, name.clone());
    if is_default(job, &old) {
        job.default_profile = Some(name);
    }
}

fn delete_profile(job: &mut OutputJob, name: &str) {
    job.profiles
        .retain(|p| !p.name.trim().eq_ignore_ascii_case(name.trim()));
    if is_default(job, name) {
        job.default_profile = job.profiles.first().map(|p| p.name.clone());
    }
}

fn is_default(job: &OutputJob, name: &str) -> bool {
    (job.default_profile.as_deref()).is_some_and(|d| d.trim().eq_ignore_ascii_case(name.trim()))
}

fn toggle_packaging(profile: &mut JobProfile, which: PackagingSwitch) {
    let flag = match which {
        PackagingSwitch::Zip => &mut profile.zip,
        PackagingSwitch::GroupFolders => &mut profile.group_folders,
        PackagingSwitch::ReleaseFolder => &mut profile.release_folder,
        PackagingSwitch::ClearFolder => &mut profile.clear_folder,
        PackagingSwitch::Validate => &mut profile.validate,
    };
    *flag = !*flag;
}

fn edit_trigger(profile: &mut JobProfile, edit: TriggerEdit) -> Result<(), String> {
    let triggers = &mut profile.triggers;
    match edit {
        TriggerEdit::OnSaveToggled => triggers.on_save = !triggers.on_save,
        TriggerEdit::SourcesEdited(text) => {
            triggers.sources = text
                .split(',')
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_string)
                .collect();
        }
        TriggerEdit::WaitEdited(text) => {
            triggers.wait_seconds = match text.trim() {
                "" => DEFAULT_SAVE_WAIT_SECONDS,
                typed => typed
                    .parse::<u32>()
                    .ok()
                    .filter(|s| *s <= MAX_SAVE_WAIT_SECONDS)
                    .ok_or_else(|| {
                        format!(
                            "the wait is a whole number of seconds up to {MAX_SAVE_WAIT_SECONDS}"
                        )
                    })?,
            };
        }
        TriggerEdit::KeepUpToDateToggled => triggers.keep_up_to_date = !triggers.keep_up_to_date,
        TriggerEdit::BeforeClosePicked(when) => triggers.before_close = when,
        TriggerEdit::TagEdited(text) => triggers.on_tag = filled(&text),
    }
    Ok(())
}

/// Apply a Gerber settings edit to `output`. A value the writer takes by
/// default is stored as left out, so a job file only names what was
/// changed from the writer's own settings.
fn apply_gerber(output: &mut JobOutput, edit: GerberEdit) {
    match edit {
        GerberEdit::UnitsPicked(units) => {
            output.gerber_units = (units != GerberUnits::default()).then_some(units);
        }
        GerberEdit::FormatPicked(format) => {
            output.gerber_format = (format != GerberFormat::default()).then_some(format);
        }
        GerberEdit::ZerosPicked(zeros) => {
            output.gerber_zeros = (zeros != GerberZeros::default()).then_some(zeros);
        }
        GerberEdit::AperturesPicked(apertures) => {
            output.gerber_apertures =
                (apertures != GerberApertures::default()).then_some(apertures);
        }
        GerberEdit::LegendClipToggled => {
            // A tick stores on or off, as the command does: either wins
            // over the board's setting (#4426).
            output.gerber_clip_legend = Some(output.gerber_clip_legend != Some(true));
        }
        GerberEdit::LayerToggled(None) => {
            // Every layer, or back to the list it is a tick away from.
            output.gerber_layers = match output.gerber_layers {
                None => Some(vec![GERBER_ALL_COPPER.to_string()]),
                Some(_) => None,
            };
        }
        GerberEdit::LayerToggled(Some(id)) => {
            let mut layers = output.gerber_layers.clone().unwrap_or_default();
            match layers.iter().position(|known| *known == id) {
                Some(at) => {
                    layers.remove(at);
                }
                None => layers.push(id),
            }
            // An empty list writes nothing: unticking the last layer is
            // every layer again.
            output.gerber_layers = (!layers.is_empty()).then_some(layers);
        }
    }
}
