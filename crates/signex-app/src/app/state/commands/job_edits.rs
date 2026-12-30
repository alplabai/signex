//! What the edit commands of an Export Job change (#1299): the operands are
//! read here into one edit of the job's content. The shell applies it to the
//! open draft, or to the file off the UI thread (`app/output_job/commands.rs`).
//! Rules: docs/OUTPUT_JOBS.md, "Commands".

use serde_json::{Value, json};
use signex_types::output_job::{
    DEFAULT_PNG_DPI, JobOutput, MAX_PNG_DPI, MIN_PNG_DPI, OutputJob, OutputKind,
};

use crate::app::core::operand_value::{OperandValue, OperandValues};

/// An edit of a job's content; `Ok` carries what the answer adds.
pub(crate) type JobEdit = Box<dyn FnOnce(&mut OutputJob) -> Result<Value, String> + Send>;

pub(super) fn flag(operands: &OperandValues, name: &str) -> Option<bool> {
    match operands.get(name) {
        Some(OperandValue::Bool(on)) => Some(*on),
        _ => None,
    }
}

/// The text operand `name` as given.
pub(super) fn given_text<'a>(operands: &'a OperandValues, name: &str) -> Option<&'a str> {
    match operands.get(name) {
        Some(OperandValue::Text(text)) => Some(text),
        _ => None,
    }
}

pub(super) fn trimmed_text(operands: &OperandValues, name: &str) -> Option<String> {
    given_text(operands, name).map(|text| text.trim().to_string())
}

/// `dpi` as written: whole dots per inch within the range a PNG takes.
pub(crate) fn parse_dpi(text: Option<&str>) -> Result<u32, String> {
    let Some(text) = text else {
        return Ok(DEFAULT_PNG_DPI);
    };
    text.trim()
        .parse::<u32>()
        .ok()
        .filter(|dpi| (MIN_PNG_DPI..=MAX_PNG_DPI).contains(dpi))
        .ok_or_else(|| {
            format!("`dpi` is a whole number from {MIN_PNG_DPI} to {MAX_PNG_DPI}, not `{text}`")
        })
}

/// A new output's name: the kind's catalog name, numbered when taken.
pub(crate) fn fresh_output_name(job: &OutputJob, base: &str) -> String {
    let mut name = base.to_string();
    let mut n = 2;
    while job.output(&name).is_some() {
        name = format!("{base} {n}");
        n += 1;
    }
    name
}

/// The English name a new output of `kind` takes in the file; the tab
/// shows the kind's catalog name beside it.
pub(crate) fn kind_base_name(kind: OutputKind) -> &'static str {
    match kind {
        OutputKind::SchematicPdf => "Schematic PDF",
        OutputKind::SchematicPng => "Schematic PNG",
        OutputKind::Bom => "BOM",
        OutputKind::Netlist => "Netlist",
        OutputKind::Gerber => "Gerber",
        OutputKind::NcDrill => "NC Drill",
        OutputKind::PickAndPlace => "Pick and Place",
        OutputKind::TestPoints => "Test points",
        OutputKind::Ipc2581 => "IPC-2581",
        OutputKind::Odb => "ODB++",
        OutputKind::Step => "3D STEP",
        OutputKind::AssemblyPdf => "Assembly drawings",
    }
}

/// `kind= [name=] [profile=]`: a new output of `kind` (`gerber`,
/// `schematic_pdf`, ...), ticked in `profile` when one is named.
pub(crate) fn add_output(operands: &OperandValues) -> Result<JobEdit, String> {
    let kind_id = trimmed_text(operands, "kind").ok_or("needs the operand `kind`")?;
    let kind = OutputKind::from_id(&kind_id).ok_or_else(|| {
        let ids: Vec<&str> = OutputKind::ALL.iter().map(|k| k.id()).collect();
        format!("`kind` is one of {}, not `{kind_id}`", ids.join(", "))
    })?;
    let name = trimmed_text(operands, "name");
    let profile = trimmed_text(operands, "profile");
    Ok(Box::new(move |job: &mut OutputJob| {
        let name = match name {
            Some(name) if job.output(&name).is_some() => {
                return Err(format!("the job has an output named {name:?} already"));
            }
            Some(name) => name,
            None => fresh_output_name(job, kind_base_name(kind)),
        };
        if let Some(profile) = &profile {
            job.profile_mut(profile)
                .ok_or_else(|| format!("the job has no profile named {profile:?}"))?
                .outputs
                .push(name.clone());
        }
        job.outputs.push(JobOutput::new(&name, kind));
        Ok(json!({"output": name, "kind": kind.id()}))
    }))
}

/// `name= [enabled=] [file=] [dpi=] [odb_folder=] [remove=]`: change or
/// remove one output.
pub(crate) fn change_output(operands: &OperandValues) -> Result<JobEdit, String> {
    let name = trimmed_text(operands, "name").ok_or("needs the operand `name`")?;
    let enabled = flag(operands, "enabled");
    let file = trimmed_text(operands, "file");
    let odb_folder = flag(operands, "odb_folder");
    let remove = flag(operands, "remove").unwrap_or(false);
    let dpi = trimmed_text(operands, "dpi")
        .map(|text| parse_dpi(Some(&text)))
        .transpose()?;
    Ok(Box::new(move |job: &mut OutputJob| {
        if job.output(&name).is_none() {
            return Err(format!("the job has no output named {name:?}"));
        }
        if remove {
            job.outputs.retain(|o| o.name.trim() != name.trim());
            for profile in &mut job.profiles {
                profile.outputs.retain(|n| n.trim() != name.trim());
            }
            return Ok(json!({"output": name, "removed": true}));
        }
        let output = job.output_mut(&name).ok_or("no such output")?;
        if let Some(enabled) = enabled {
            output.enabled = enabled;
        }
        if let Some(file) = file {
            output.file = Some(file).filter(|f| !f.is_empty());
        }
        if dpi.is_some() {
            output.dpi = dpi;
        }
        if odb_folder.is_some() {
            output.odb_folder = odb_folder;
        }
        Ok(serde_json::to_value(&*output).unwrap_or(Value::Null))
    }))
}

#[cfg(test)]
#[path = "job_edits_tests.rs"]
mod tests;
