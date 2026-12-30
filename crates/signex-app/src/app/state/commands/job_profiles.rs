//! What `set_job_profile` and `set_job_triggers` change in an Export Job
//! (#1299), read from their operands into a [`JobEdit`].

use serde_json::{Value, json};
use signex_types::output_job::{
    BeforeClose, JobProfile, MAX_SAVE_WAIT_SECONDS, OnErrors, OnWarnings, OutputJob,
};

use super::job_edits::{JobEdit, flag, trimmed_text};
use crate::app::core::operand_value::OperandValues;

/// A profile flag the edit sets, by the field it writes.
type ProfileSwitch = fn(&mut JobProfile) -> &mut bool;

/// The settings `set_job_profile` reads, taken from the operands.
struct ProfileSettings {
    from: Option<String>,
    to: Option<String>,
    remove: bool,
    default: Option<bool>,
    variant: Option<String>,
    outputs: Option<Vec<String>>,
    validate: Option<bool>,
    on_errors: Option<OnErrors>,
    on_warnings: Option<OnWarnings>,
    folder: Option<String>,
    naming: Option<String>,
    switches: [(Option<bool>, ProfileSwitch); 4],
}

fn policy<T>(text: Option<String>, name: &str, all: &[(&str, T)]) -> Result<Option<T>, String>
where
    T: Copy,
{
    let Some(text) = text else {
        return Ok(None);
    };
    all.iter()
        .find(|(id, _)| id.eq_ignore_ascii_case(&text))
        .map(|(_, value)| Some(*value))
        .ok_or_else(|| {
            let ids: Vec<&str> = all.iter().map(|(id, _)| *id).collect();
            format!("`{name}` is one of {}, not `{text}`", ids.join(", "))
        })
}

/// The names in a comma-separated list, blanks left out.
fn listed(text: &str) -> Vec<String> {
    text.split(',')
        .map(str::trim)
        .filter(|name| !name.is_empty())
        .map(str::to_string)
        .collect()
}

fn profile_settings(operands: &OperandValues) -> Result<ProfileSettings, String> {
    let on_errors = policy(
        trimmed_text(operands, "on_errors"),
        "on_errors",
        &[("stop", OnErrors::Stop), ("ask", OnErrors::Ask)],
    )?;
    let on_warnings = policy(
        trimmed_text(operands, "on_warnings"),
        "on_warnings",
        &[
            ("continue", OnWarnings::Continue),
            ("ask", OnWarnings::Ask),
            ("stop", OnWarnings::Stop),
        ],
    )?;
    Ok(ProfileSettings {
        from: trimmed_text(operands, "from"),
        to: trimmed_text(operands, "to"),
        remove: flag(operands, "remove").unwrap_or(false),
        default: flag(operands, "default"),
        variant: trimmed_text(operands, "variant"),
        outputs: trimmed_text(operands, "outputs").map(|list| listed(&list)),
        validate: flag(operands, "validate"),
        on_errors,
        on_warnings,
        folder: trimmed_text(operands, "folder"),
        naming: trimmed_text(operands, "naming"),
        switches: [
            (flag(operands, "zip"), zip_flag),
            (flag(operands, "group_folders"), group_folders_flag),
            (flag(operands, "release_folder"), release_folder_flag),
            (flag(operands, "clear_folder"), clear_folder_flag),
        ],
    })
}

fn zip_flag(profile: &mut JobProfile) -> &mut bool {
    &mut profile.zip
}

fn group_folders_flag(profile: &mut JobProfile) -> &mut bool {
    &mut profile.group_folders
}

fn release_folder_flag(profile: &mut JobProfile) -> &mut bool {
    &mut profile.release_folder
}

fn clear_folder_flag(profile: &mut JobProfile) -> &mut bool {
    &mut profile.clear_folder
}

/// `profile= [from=] [to=] [remove=] [default=] [variant=] [outputs=]
/// [validate=] [on_errors=] [on_warnings=] [folder=] [naming=] [zip=]
/// [group_folders=] [release_folder=] [clear_folder=]`: make a profile (a
/// copy of `from`, else empty), rename it (`to`), delete it, or set what it
/// runs and how.
pub(crate) fn change_profile(operands: &OperandValues) -> Result<JobEdit, String> {
    let name = trimmed_text(operands, "profile").ok_or("needs the operand `profile`")?;
    let settings = profile_settings(operands)?;
    Ok(Box::new(move |job: &mut OutputJob| {
        apply_profile(job, &name, settings)
    }))
}

fn is_default(job: &OutputJob, name: &str) -> bool {
    job.default_profile
        .as_deref()
        .is_some_and(|d| d.trim().eq_ignore_ascii_case(name))
}

fn remove_profile(job: &mut OutputJob, name: &str) -> Result<Value, String> {
    let before = job.profiles.len();
    job.profiles
        .retain(|p| !p.name.trim().eq_ignore_ascii_case(name));
    if job.profiles.len() == before {
        return Err(format!("the job has no profile named {name:?}"));
    }
    if is_default(job, name) {
        job.default_profile = job.profiles.first().map(|p| p.name.clone());
    }
    Ok(json!({"profile": name, "removed": true}))
}

fn apply_profile(job: &mut OutputJob, name: &str, s: ProfileSettings) -> Result<Value, String> {
    if s.remove {
        return remove_profile(job, name);
    }
    if job.profile(name).is_none() {
        let made = match &s.from {
            Some(from) => JobProfile {
                name: name.to_string(),
                ..job
                    .profile(from)
                    .ok_or_else(|| format!("the job has no profile named {from:?}"))?
                    .clone()
            },
            None => JobProfile::new(name, Vec::new()),
        };
        job.profiles.push(made);
    }
    if let Some(outputs) = &s.outputs
        && let Some(missing) = outputs.iter().find(|n| job.output(n).is_none())
    {
        return Err(format!("the job has no output named {missing:?}"));
    }
    let renamed = s.to.clone().unwrap_or_else(|| name.to_string());
    let was_default = is_default(job, name);
    let default = s.default;
    let profile = job.profile_mut(name).ok_or("no such profile")?;
    profile.name = renamed.clone();
    set_profile_fields(profile, s);
    let value = serde_json::to_value(&*profile).unwrap_or(Value::Null);
    if default == Some(true) || (was_default && default != Some(false)) {
        job.default_profile = Some(renamed);
    } else if default == Some(false) && was_default {
        job.default_profile = None;
    }
    Ok(value)
}

/// Write the settings given onto `profile`; the others stay.
fn set_profile_fields(profile: &mut JobProfile, s: ProfileSettings) {
    if let Some(variant) = s.variant {
        profile.variant = Some(variant).filter(|v| !v.is_empty());
    }
    if let Some(outputs) = s.outputs {
        profile.outputs = outputs;
    }
    if let Some(validate) = s.validate {
        profile.validate = validate;
    }
    if let Some(policy) = s.on_errors {
        profile.on_errors = policy;
    }
    if let Some(policy) = s.on_warnings {
        profile.on_warnings = policy;
    }
    if let Some(folder) = s.folder {
        profile.folder = Some(folder).filter(|f| !f.is_empty());
    }
    if let Some(naming) = s.naming {
        profile.naming = Some(naming).filter(|n| !n.is_empty());
    }
    for (value, switch) in s.switches {
        if let Some(on) = value {
            *switch(profile) = on;
        }
    }
}

/// `wait` as written: whole seconds up to the longest wait a job takes.
fn parse_wait(text: &str) -> Result<u32, String> {
    text.parse::<u32>()
        .ok()
        .filter(|s| *s <= MAX_SAVE_WAIT_SECONDS)
        .ok_or_else(|| {
            format!(
                "`wait` is a whole number of seconds up to {MAX_SAVE_WAIT_SECONDS}, not `{text}`"
            )
        })
}

/// `profile= [on_save=] [sources=] [wait=] [keep_up_to_date=]
/// [before_close=] [tag=]`: what starts a profile without a click.
pub(crate) fn change_triggers(operands: &OperandValues) -> Result<JobEdit, String> {
    let name = trimmed_text(operands, "profile").ok_or("needs the operand `profile`")?;
    let before_close = policy(
        trimmed_text(operands, "before_close"),
        "before_close",
        &[
            ("off", BeforeClose::Off),
            ("ask", BeforeClose::Ask),
            ("always", BeforeClose::Always),
        ],
    )?;
    let wait = trimmed_text(operands, "wait")
        .map(|text| parse_wait(&text))
        .transpose()?;
    let on_save = flag(operands, "on_save");
    let keep = flag(operands, "keep_up_to_date");
    let sources = trimmed_text(operands, "sources");
    let tag = trimmed_text(operands, "tag");
    Ok(Box::new(move |job: &mut OutputJob| {
        let profile = job
            .profile_mut(&name)
            .ok_or_else(|| format!("the job has no profile named {name:?}"))?;
        let triggers = &mut profile.triggers;
        if let Some(on) = on_save {
            triggers.on_save = on;
        }
        if let Some(on) = keep {
            triggers.keep_up_to_date = on;
        }
        if let Some(seconds) = wait {
            triggers.wait_seconds = seconds;
        }
        if let Some(when) = before_close {
            triggers.before_close = when;
        }
        if let Some(sources) = sources {
            triggers.sources = listed(&sources);
        }
        if let Some(tag) = tag {
            triggers.on_tag = Some(tag).filter(|t| !t.is_empty());
        }
        Ok(serde_json::to_value(&*triggers).unwrap_or(Value::Null))
    }))
}
