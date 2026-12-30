//! What the `set_job_gerber_*` commands change in an Export Job (#1299),
//! read from their operands into a [`JobEdit`]: each names the Gerber output
//! by `name`. Rules: docs/OUTPUT_JOBS.md, "Gerber settings".

use serde_json::{Value, json};
use signex_types::output_job::{
    GerberApertures, GerberFormat, GerberUnits, GerberZeros, JobOutput, OutputJob, OutputKind,
    gerber_layers_text, parse_gerber_layers,
};

use super::job_edits::{JobEdit, given_text, trimmed_text};
use crate::app::core::operand_value::OperandValues;

/// One Gerber setting as a command reads it from its operand.
type SetGerber = fn(&mut JobOutput, &str) -> Result<(), String>;

/// The Gerber settings of `output`, as every Gerber command answers them.
fn gerber_answer(output: &JobOutput) -> Value {
    let settings = output.gerber_settings();
    json!({
        "output": output.name,
        "units": settings.units.id(),
        "format": settings.format.to_string(),
        "zeros": settings.zeros.id(),
        "layers": gerber_layers_text(settings.layers.as_deref()),
        "apertures": settings.apertures.id(),
    })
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
    let name =
        trimmed_text(operands, "name").ok_or("needs the operand `name`: the Gerber output")?;
    let value = given_text(operands, operand)
        .ok_or_else(|| format!("needs the operand `{operand}`"))?
        .to_string();
    Ok(Box::new(move |job: &mut OutputJob| {
        let output = job
            .output_mut(&name)
            .ok_or_else(|| format!("the job has no output named {name:?}"))?;
        if output.known_kind() != Some(OutputKind::Gerber) {
            return Err(format!("output {name:?} is not a Gerber output"));
        }
        set(output, &value)?;
        Ok(gerber_answer(output))
    }))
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
