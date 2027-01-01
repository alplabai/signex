//! What the `set_job_gerber_*` commands change in an Export Job (#1299,
//! the legend clip #4426),
//! read from their operands into a [`JobEdit`]: each names the Gerber output
//! by `name`. Rules: docs/OUTPUT_JOBS.md, "Gerber settings".

use serde_json::Value;
use signex_commands::reply::JobGerberSettings;
use signex_types::output_job::{
    GerberApertures, GerberFormat, GerberUnits, GerberZeros, JobOutput, OutputJob, OutputKind,
    gerber_layers_text, parse_gerber_layers,
};
use signex_types::pcb_legend_clip::{MAX_LEGEND_CLEARANCE_MM, is_legend_clearance};

use super::job_edits::{JobEdit, flag, given_text, trimmed_text};
use crate::app::core::operand_value::OperandValues;

/// One Gerber setting as a command reads it from its operand.
type SetGerber = fn(&mut JobOutput, &str) -> Result<(), String>;

/// The Gerber settings of `output`, as every Gerber command answers them.
fn gerber_answer(output: &JobOutput) -> Result<Value, String> {
    let settings = output.gerber_settings();
    let answer = JobGerberSettings {
        output: output.name.clone(),
        units: settings.units.id().to_string(),
        format: settings.format.to_string(),
        zeros: settings.zeros.id().to_string(),
        layers: gerber_layers_text(settings.layers.as_deref()),
        apertures: settings.apertures.id().to_string(),
        legend_clip: settings.clip_legend,
        legend_clearance_mm: settings.legend_clearance_nm.map(|nm| nm as f64 / 1e6),
    };
    serde_json::to_value(answer)
        .map_err(|error| format!("the answer could not be written: {error}"))
}

fn set_units(output: &mut JobOutput, text: &str) -> Result<(), String> {
    let units = GerberUnits::from_id(text)
        .ok_or_else(|| format!("`units` is mm or inch, not `{}`", text.trim()))?;
    output.gerber_units = Some(units);
    Ok(())
}

fn set_format(output: &mut JobOutput, text: &str) -> Result<(), String> {
    let format = GerberFormat::parse(text).ok_or_else(|| {
        format!(
            "`format` is integer:decimal digits such as 4:6 (1 to 6, then 4 to 6), not `{}`",
            text.trim()
        )
    })?;
    output.gerber_format = Some(format);
    Ok(())
}

fn set_zeros(output: &mut JobOutput, text: &str) -> Result<(), String> {
    let zeros = GerberZeros::from_id(text).ok_or_else(|| {
        format!(
            "`zeros` is leading, trailing or none, not `{}`",
            text.trim()
        )
    })?;
    output.gerber_zeros = Some(zeros);
    Ok(())
}

/// `all` writes every layer.
fn set_layers(output: &mut JobOutput, text: &str) -> Result<(), String> {
    let layers = parse_gerber_layers(text).map_err(|bad| {
        format!("`{bad}` is not a Gerber layer id; see docs/OUTPUT_JOBS.md, \"Gerber settings\"")
    })?;
    output.gerber_layers = layers;
    Ok(())
}

fn set_apertures(output: &mut JobOutput, text: &str) -> Result<(), String> {
    let apertures = GerberApertures::from_id(text)
        .ok_or_else(|| format!("`apertures` is standard or macros, not `{}`", text.trim()))?;
    output.gerber_apertures = Some(apertures);
    Ok(())
}

/// Set the Gerber setting `operand` of the output `name` with `set`.
fn gerber_edit(operands: &OperandValues, operand: &str, set: SetGerber) -> Result<JobEdit, String> {
    let name = gerber_name(operands)?;
    let value = given_text(operands, operand)
        .ok_or_else(|| format!("needs the operand `{operand}`"))?
        .to_string();
    Ok(on_gerber_output(name, move |output| set(output, &value)))
}

/// The operand `name`: the Gerber output a command changes.
fn gerber_name(operands: &OperandValues) -> Result<String, String> {
    trimmed_text(operands, "name")
        .ok_or_else(|| "needs the operand `name`: the Gerber output".into())
}

/// The edit that applies `set` to the Gerber output `name` and answers its
/// settings.
fn on_gerber_output(
    name: String,
    set: impl FnOnce(&mut JobOutput) -> Result<(), String> + Send + 'static,
) -> JobEdit {
    Box::new(move |job: &mut OutputJob| {
        let output = job
            .output_mut(&name)
            .ok_or_else(|| format!("the job has no output named {name:?}"))?;
        if output.known_kind() != Some(OutputKind::Gerber) {
            return Err(format!("output {name:?} is not a Gerber output"));
        }
        set(output)?;
        gerber_answer(output)
    })
}

/// `name= units=mm|inch`.
pub(crate) fn change_units(operands: &OperandValues) -> Result<JobEdit, String> {
    gerber_edit(operands, "units", set_units)
}

/// `name= format=<integer>:<decimal>`.
pub(crate) fn change_format(operands: &OperandValues) -> Result<JobEdit, String> {
    gerber_edit(operands, "format", set_format)
}

/// `name= zeros=leading|trailing|none`.
pub(crate) fn change_zeros(operands: &OperandValues) -> Result<JobEdit, String> {
    gerber_edit(operands, "zeros", set_zeros)
}

/// `name= layers=all|<id>,<id>,...`.
pub(crate) fn change_layers(operands: &OperandValues) -> Result<JobEdit, String> {
    gerber_edit(operands, "layers", set_layers)
}

/// `name= apertures=standard|macros`.
pub(crate) fn change_apertures(operands: &OperandValues) -> Result<JobEdit, String> {
    gerber_edit(operands, "apertures", set_apertures)
}

/// `name= clip=true|false [clearance=<mm>|board]`: the legend cut at the
/// mask openings (#4426), and how far past them. Either one set is the
/// output's own; until then it is the board's, and `clearance=board` makes
/// the clearance the board's again.
pub(crate) fn change_legend_clip(operands: &OperandValues) -> Result<JobEdit, String> {
    let name = gerber_name(operands)?;
    let clip = flag(operands, "clip").ok_or("needs the operand `clip`: true or false")?;
    let clearance = given_text(operands, "clearance")
        .map(legend_clearance_nm)
        .transpose()?;
    Ok(on_gerber_output(name, move |output| {
        output.gerber_clip_legend = Some(clip);
        if let Some(clearance) = clearance {
            output.gerber_legend_clearance = clearance;
        }
        Ok(())
    }))
}

/// A typed clearance in mm as the job file stores it, in whole nm; `None`
/// for `board`, the board's own.
fn legend_clearance_nm(text: &str) -> Result<Option<i64>, String> {
    if text.trim() == "board" {
        return Ok(None);
    }
    let refused = || {
        format!(
            "`clearance` is a length in mm from 0 to {MAX_LEGEND_CLEARANCE_MM}, or board, not `{}`",
            text.trim()
        )
    };
    let mm: f64 = text.trim().parse().map_err(|_| refused())?;
    if !is_legend_clearance(mm) {
        return Err(refused());
    }
    Ok(Some((mm * 1e6).round() as i64))
}
