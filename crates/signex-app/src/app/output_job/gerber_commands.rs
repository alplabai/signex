//! The Gerber settings commands of an Export Job (#1299, mockup row 114):
//! `set_job_gerber_units`, `set_job_gerber_format`, `set_job_gerber_zeros`,
//! `set_job_gerber_layers`, `set_job_gerber_apertures` and
//! `set_job_gerber_legend_clip` (#4426), each naming the
//! job by `path` and the Gerber output by `name`, as the tab's Gerber
//! fields set them. A job open in a tab is edited as its draft, any other
//! job file is read and written back, as every job command does. Rules:
//! docs/OUTPUT_JOBS.md, "Gerber settings".

use iced::Task;

use super::commands::edit_job_by_command;
use crate::app::command::{CommandArgs, CommandOutcome};
use crate::app::state::commands::job_gerber;
use crate::app::{Message, Signex};

type Ran = (CommandOutcome, Task<Message>);

/// `set_job_gerber_units path= name= units=mm|inch`.
pub(crate) fn set_job_gerber_units(app: &mut Signex, args: &CommandArgs) -> Ran {
    edit_job_by_command(app, "set_job_gerber_units", args, job_gerber::change_units)
}

/// `set_job_gerber_format path= name= format=<integer>:<decimal>`.
pub(crate) fn set_job_gerber_format(app: &mut Signex, args: &CommandArgs) -> Ran {
    edit_job_by_command(
        app,
        "set_job_gerber_format",
        args,
        job_gerber::change_format,
    )
}

/// `set_job_gerber_zeros path= name= zeros=leading|trailing|none`.
pub(crate) fn set_job_gerber_zeros(app: &mut Signex, args: &CommandArgs) -> Ran {
    edit_job_by_command(app, "set_job_gerber_zeros", args, job_gerber::change_zeros)
}

/// `set_job_gerber_layers path= name= layers=all|<id>,<id>,...`.
pub(crate) fn set_job_gerber_layers(app: &mut Signex, args: &CommandArgs) -> Ran {
    edit_job_by_command(
        app,
        "set_job_gerber_layers",
        args,
        job_gerber::change_layers,
    )
}

/// `set_job_gerber_apertures path= name= apertures=standard|macros`.
pub(crate) fn set_job_gerber_apertures(app: &mut Signex, args: &CommandArgs) -> Ran {
    edit_job_by_command(
        app,
        "set_job_gerber_apertures",
        args,
        job_gerber::change_apertures,
    )
}

/// `set_job_gerber_legend_clip path= name= clip=true|false` (#4426).
pub(crate) fn set_job_gerber_legend_clip(app: &mut Signex, args: &CommandArgs) -> Ran {
    edit_job_by_command(
        app,
        "set_job_gerber_legend_clip",
        args,
        job_gerber::change_legend_clip,
    )
}
