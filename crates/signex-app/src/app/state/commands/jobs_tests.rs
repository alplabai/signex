//! What the Export Job commands refuse, asked of the core alone.

use super::super::CORE_COMMANDS;
use super::*;
use crate::app::Signex;

/// Each command of this file with the reader of its edit.
const READERS: [(&str, ReadEdit); 10] = [
    ("add_job_output", job_edits::add_output),
    ("set_job_output", job_edits::change_output),
    ("set_job_profile", job_profiles::change_profile),
    ("set_job_triggers", job_profiles::change_triggers),
    ("set_job_gerber_units", job_gerber::change_units),
    ("set_job_gerber_format", job_gerber::change_format),
    ("set_job_gerber_zeros", job_gerber::change_zeros),
    ("set_job_gerber_layers", job_gerber::change_layers),
    ("set_job_gerber_apertures", job_gerber::change_apertures),
    ("set_job_gerber_legend_clip", job_gerber::change_legend_clip),
];

/// Why `id` plans nothing from `operands`.
fn refused(app: &Signex, id: &str, operands: &OperandValues) -> Translatable {
    let call = app.call_context(Err("no document is named".to_string()));
    let (_, plan) = (CORE_COMMANDS.iter())
        .find(|(command, _)| *command == id)
        .expect("a command of the core");
    match plan(&app.document_state, &call, operands) {
        Err(PlanRefusal::Named(reason)) => reason,
        other => panic!("{id}: {other:?}"),
    }
}

/// Operands each of the ten reads an edit from.
fn edit_operands() -> OperandValues {
    let texts = [
        ("kind", "bom"),
        ("name", "BOM"),
        ("profile", "Release"),
        ("units", "mm"),
        ("format", "4:6"),
        ("zeros", "none"),
        ("layers", "all"),
        ("apertures", "macros"),
    ];
    (texts.into_iter())
        .map(|(name, text)| (name.to_string(), OperandValue::Text(text.to_string())))
        .chain([("clip".to_string(), OperandValue::Bool(true))])
        .collect()
}

/// The edit is read first and its refusal names no job; then the job is
/// judged: not named, no job file, in no open project.
#[test]
fn each_command_reads_its_edit_then_judges_the_job() {
    let (app, _task) = Signex::new();
    let sheet = "/p/main.snxsch";
    let job = "/p/fab.SNXOUT";
    for (id, read) in READERS {
        let mut operands =
            OperandValues::from([("path".to_string(), OperandValue::Path(sheet.into()))]);
        let why = read(&operands).err().expect("no edit is given");
        assert_eq!(
            refused(&app, id, &operands),
            job_refused(Path::new(""), why),
            "{id}"
        );

        operands.extend(edit_operands());
        let why = format!("{sheet} is not an Export Job (.snxout) file");
        assert_eq!(
            refused(&app, id, &operands),
            job_refused(Path::new(sheet), why),
            "{id}"
        );

        operands.insert("path".into(), OperandValue::Path(job.into()));
        let why = format!("{job} is not in the folder of an open project");
        assert_eq!(
            refused(&app, id, &operands),
            job_refused(Path::new(job), why),
            "{id}"
        );

        operands.remove("path");
        assert_eq!(
            refused(&app, id, &operands),
            job_refused(Path::new(""), "needs the operand `path`"),
            "{id}"
        );
    }
}
