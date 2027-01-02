//! A reference click going to its part or net.

use std::sync::Arc;

use iced::Task;
use signex_i18n::{ids, t};
use signex_net::NetMemberKind;
use signex_types::schematic::{SelectedItem, SelectedKind};

use crate::app::handlers::canvas::{AfterOpen, SheetOpen};
use crate::app::{Message, Signex};
use crate::panels::NetInspectorMsg;
use crate::panels::annotations::{PartPlace, Reference};

/// Open the sheet of the part at `place`, zoomed to and selecting the part;
/// `true` when the open was refused.
pub(crate) fn open_part_place(app: &mut Signex, place: &PartPlace) -> (Task<Message>, bool) {
    let open = match &place.placement {
        Some(placement) => SheetOpen::at(Some(placement.clone())),
        None => SheetOpen::plain(),
    };
    let item = SelectedItem::new(place.symbol, SelectedKind::Symbol);
    app.open_sheet_outcome(
        place.sheet.clone(),
        open.then(AfterOpen::Reveal { item: Some(item) }),
    )
}

impl Signex {
    /// Go to a reference: a part's sheet, zoomed to and selecting the part;
    /// a net through net navigation. What cannot be found is said in
    /// Messages.
    pub(crate) fn jump_to_reference(&mut self, reference: &Reference) -> Task<Message> {
        let i18n = Arc::clone(&self.ui_state.i18n);
        let name = reference.name();
        let Some(part) = reference.component() else {
            return self.jump_to_net(&name);
        };
        let Some(scan) = self.ui_state.annotations.scan.clone() else {
            return Task::none();
        };
        let Some(parts) = scan.parts.as_ref() else {
            let line = t!(i18n, ids::ANNOTATIONS_JUMP_DESIGN_UNREAD, "name" => part);
            crate::diagnostics::log_info(line.into_string());
            return Task::none();
        };
        let Some(place) = parts.get(part) else {
            crate::diagnostics::log_info(
                t!(i18n, ids::ANNOTATIONS_JUMP_GONE, "name" => part).into_string(),
            );
            return Task::none();
        };
        open_part_place(self, place).0
    }

    /// Highlight `name` on every sheet and go to its first member, as the
    /// Net Inspector does; the net index must be of the project in view.
    fn jump_to_net(&mut self, name: &str) -> Task<Message> {
        let i18n = Arc::clone(&self.ui_state.i18n);
        let ds = &self.document_state;
        let document_view = &self.document_view;
        let active = self
            .sheet_in_view()
            .and_then(|path| ds.document_project(path))
            .map(|p| p.id);
        let wanted = self.ui_state.annotations.target.as_ref().map(|t| t.0);
        let Some(project) = active.filter(|id| Some(*id) == wanted) else {
            let line = t!(i18n, ids::ANNOTATIONS_JUMP_NET_OPEN_SHEET, "name" => name);
            crate::diagnostics::log_info(line.into_string());
            return Task::none();
        };
        let planned = crate::app::runtime::net_class_styles::plan_projects(ds)
            .into_iter()
            .find(|p| p.project == project);
        let data = planned.and_then(|p| document_view.net_nav.index.fresh(project, &p.key));
        let Some(data) = data else {
            let line = t!(i18n, ids::ANNOTATIONS_JUMP_NET_READING, "name" => name);
            crate::diagnostics::log_info(line.into_string());
            return self.warm_net_index_for_pin_rows();
        };
        let index = &data.index;
        let first = (0..index.net_count())
            .find(|&i| index.net(i).is_some_and(|net| net.name == name))
            .and_then(|i| index.steps(i).first().copied().cloned());
        let Some(member) = first else {
            let line = t!(i18n, ids::ANNOTATIONS_JUMP_NET_UNKNOWN, "name" => name);
            crate::diagnostics::log_info(line.into_string());
            return Task::none();
        };
        let pin = match &member.kind {
            NetMemberKind::Pin { pin, .. } => Some(pin.clone()),
            _ => None,
        };
        let anchor = signex_net::NetAnchor {
            sheet: member.sheet.clone(),
            id: member.id,
            occurrence: member.occurrence.clone(),
            pin,
        };
        self.handle_net_inspector_message(NetInspectorMsg::MemberClicked {
            net: name.to_string(),
            anchor,
        })
    }
}
