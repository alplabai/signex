//! The Net Class picker of the selected net label.
//!
//! A class is keyed by the net's name in the project netlist, which is not the
//! label's own text on a child sheet (`LOCAL` there is the net `/LOCAL`) and
//! can be another label's or a power port's name. So the picker offers the
//! chosen name of the label's net in the project netlist, as the
//! `assign_net_class` command takes it (#2888): a label on no wire gets the
//! picker too. The name comes from the net-class style job's stitch, never a
//! stitch here, since this runs on every update. Only the chosen name counts;
//! a label that lost the naming offers the name that won. The picker targets
//! the project the label's own sheet belongs to, never whichever project
//! happens to be active.

use signex_types::schematic::SelectedKind;

use crate::panels::LabelClassPick;

use super::Signex;

impl Signex {
    /// Keep the panel context's picker in step with the selection. A
    /// selection change does not always rebuild the whole panel context, so
    /// every update ends here; it clones nothing unless a label is selected.
    pub(crate) fn sync_label_class_pick(&mut self) {
        sync_label_class_pick(self)
    }

    /// The picker for the single selected label, or `None` when no label is
    /// selected, its sheet belongs to no project, the project has no class
    /// table to pick from, or the style job has not resolved the label's net
    /// yet (the picker then appears once it has).
    pub(crate) fn selected_label_class_pick(&self) -> Option<LabelClassPick> {
        selected_label_class_pick(self)
    }
}

fn sync_label_class_pick(app: &mut Signex) {
    let pick = app.selected_label_class_pick();
    if app.document_view.panel_ctx.net_classes.label != pick {
        app.document_view.panel_ctx.net_classes.label = pick;
    }
}

fn selected_label_class_pick(app: &Signex) -> Option<LabelClassPick> {
    let document = &app.document_state;
    let ctx = &app.document_view.panel_ctx;
    if ctx.selected_kind != Some(SelectedKind::Label) {
        return None;
    }
    let label_id = ctx.selected_uuid?;
    let path = document.active_path.as_deref()?;
    let project = document.document_project(path)?;
    if project.data.net_classes.is_empty() {
        return None;
    }
    let sheet = document.engines.get(path)?.document();
    if !sheet.labels.iter().any(|l| l.uuid == label_id) {
        return None;
    }
    let placement = app.shown_placement(path);
    let net =
        app.ui_state
            .net_class_styles
            .label_net_in(project.id, label_id, placement.as_ref())?;
    Some(LabelClassPick {
        project: project.id,
        net: net.to_string(),
        classes: project.data.net_classes.clone(),
    })
}
