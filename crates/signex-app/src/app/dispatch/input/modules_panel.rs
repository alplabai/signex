//! The Modules panel's key (#3666, mockup row m234): while the pointer is
//! over the panel, F2 opens the title of the picked module for typing, as
//! a double-click on the title or Rename… does.

use iced::keyboard;

use super::{Claim, InputTarget};
use crate::app::schematic_layout::ModulesMsg;
use crate::app::{EditMsg, Message, Signex};
use crate::panels::PanelKind;

impl Signex {
    /// Claim F2 over the Modules panel with a module picked and no title
    /// being typed.
    pub(super) fn claim_modules_panel(
        &self,
        target: InputTarget,
        event: &keyboard::Event,
    ) -> Claim {
        claim_modules_panel(self, target, event)
    }
}

fn claim_modules_panel(app: &Signex, target: InputTarget, event: &keyboard::Event) -> Claim {
    let state = &app.ui_state.schematic_layout.modules;
    let shown = app.document_view.dock.is_frontmost(PanelKind::Modules);
    if !matches!(target, InputTarget::Main)
        || !shown
        || !state.pointer_inside
        || state.rename.is_some()
    {
        return Claim::Pass;
    }
    let keyboard::Event::KeyPressed { key, modifiers, .. } = event else {
        return Claim::Pass;
    };
    let f2 = keyboard::Key::Named(keyboard::key::Named::F2);
    if !modifiers.is_empty() || *key != f2 {
        return Claim::Pass;
    }
    match state.picked.clone() {
        Some(id) => Claim::consume(Message::Edit(EditMsg::Modules(ModulesMsg::RenameStarted(
            id,
        )))),
        None => Claim::Pass,
    }
}
