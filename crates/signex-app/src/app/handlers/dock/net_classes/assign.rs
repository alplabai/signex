//! The run of an `assign_net_class` the core planned (#661, #1934): the label
//! picker's `NetClassMsg::AssignNet`, so a pick has one behaviour on every
//! surface. It acts on the sheet the plan names and never touches the active
//! tab, focus or panels.

use crate::app::state::commands::ClassPickPlan;
use crate::extension::EditKind;
use crate::panels::NetClassMsg;

impl crate::app::Signex {
    /// Land `plan` on its sheet's timeline. `Err` with the reason when a lease
    /// holds the sheet or the project file, or the table stays as it was.
    pub(crate) fn run_class_pick(&mut self, plan: ClassPickPlan) -> Result<(), String> {
        run_class_pick(self, plan)
    }
}

fn run_class_pick(app: &mut crate::app::Signex, plan: ClassPickPlan) -> Result<(), String> {
    let ClassPickPlan {
        sheet,
        project,
        net,
        class,
        unchanged,
    } = plan;
    // The pick changes the project's table and lands on the sheet's
    // timeline: a lease on either holds it (#3076).
    if let Some(reason) = app.refuse_if_leased(&sheet, EditKind::Edit) {
        return Err(reason);
    }
    if let Some(reason) = app.refuse_if_project_leased(project, EditKind::Edit) {
        return Err(reason);
    }
    let table = |app: &crate::app::Signex| {
        (app.document_state.project_by_id(project)).map(|open| open.data.net_classes.clone())
    };
    let before = table(app);
    let pick = NetClassMsg::AssignNet {
        project,
        net,
        class,
    };
    app.handle_net_class_message_on(Some(&sheet), &pick);
    if table(app) == before {
        return Err(unchanged);
    }
    Ok(())
}
