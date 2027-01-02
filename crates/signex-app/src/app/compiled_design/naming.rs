//! The Designators and Local nets format menus. A pick writes the project's
//! channel naming as one step of the project's General history, like the
//! annotation choices of the Project tab; Save writes the `.snxprj`.

use signex_types::project::ChannelNaming;
use signex_types::schematic::check_format;

use super::CompiledDesignMsg;
use super::state::NamingMenu;
use crate::app::{Message, Signex};
use crate::panels::PanelKind;
use crate::panels::compiled_design::NamingTarget;

/// The preset formats of each menu, in menu order.
pub(crate) const DESIGNATOR_PRESETS: [&str; 4] = [
    "${Designator}_${Channel}",
    "${Channel}_${Designator}",
    "${Designator}${ChannelAlpha}",
    "${Designator}_${Index}",
];
pub(crate) const NET_PRESETS: [&str; 4] = [
    "${Net}_${Channel}",
    "${Channel}_${Net}",
    "${Net}${ChannelAlpha}",
    "${Net}_${Index}",
];

impl Signex {
    /// The active project's channel naming (the default outside a project).
    pub(crate) fn channel_naming(&self) -> ChannelNaming {
        channel_naming(self)
    }

    /// The active project's `schematic_design` section cannot be read, so
    /// its channel naming cannot be edited.
    pub(super) fn channel_naming_is_locked(&self) -> bool {
        channel_naming_is_locked(self)
    }

    pub(super) fn toggle_naming_menu(&mut self, target: NamingTarget) {
        toggle_naming_menu(self, target)
    }

    /// Esc closes the naming menu with no change (#2674), while it shows:
    /// one sheet symbol selected, Properties in front.
    pub(crate) fn naming_menu_escape(&self) -> Option<Message> {
        naming_menu_escape(self)
    }

    /// A preset was picked: write it and close the menu.
    pub(super) fn pick_naming(&mut self, target: NamingTarget, format: String) {
        pick_naming(self, target, format)
    }

    /// Enter in the Custom format… field: a valid format is written and the
    /// menu closes; a refused one stays with its reason under the field.
    pub(super) fn submit_custom_naming(&mut self) {
        submit_custom_naming(self)
    }

    fn write_channel_naming(&mut self, target: NamingTarget, format: String) {
        write_channel_naming(self, target, format)
    }
}

fn channel_naming(app: &Signex) -> ChannelNaming {
    app.compile_target()
        .and_then(|id| app.document_state.project_by_id(id))
        .map(|project| project.data.schematic_design.channel_naming.clone())
        .unwrap_or_default()
}

fn channel_naming_is_locked(app: &Signex) -> bool {
    app.compile_target()
        .and_then(|id| app.document_state.project_by_id(id))
        .is_some_and(|project| project.data.has_unreadable_schematic_design())
}

fn toggle_naming_menu(app: &mut Signex, target: NamingTarget) {
    let store = &mut app.ui_state.compiled_design;
    let was_open = store
        .naming_menu
        .as_ref()
        .is_some_and(|m| m.target == target);
    store.naming_menu = (!was_open).then(|| NamingMenu {
        target,
        custom: String::new(),
    });
}

fn naming_menu_escape(app: &Signex) -> Option<Message> {
    let shows = app.ui_state.compiled_design.naming_menu.is_some()
        && app.document_view.dock.is_frontmost(PanelKind::Properties)
        && app.sheet_symbol_repeat_view(app.sheet_in_view()).is_some();
    shows.then(|| Message::from(CompiledDesignMsg::NamingMenuClosed))
}

fn pick_naming(app: &mut Signex, target: NamingTarget, format: String) {
    app.ui_state.compiled_design.naming_menu = None;
    app.write_channel_naming(target, format);
}

fn submit_custom_naming(app: &mut Signex) {
    let Some(menu) = app.ui_state.compiled_design.naming_menu.clone() else {
        return;
    };
    if check_format(&menu.custom).is_err() {
        return;
    }
    app.ui_state.compiled_design.naming_menu = None;
    app.write_channel_naming(menu.target, menu.custom);
}

fn write_channel_naming(app: &mut Signex, target: NamingTarget, format: String) {
    let Some(project) = app.compile_target() else {
        return;
    };
    if app.refuse_schematic_design_edit(project) {
        return;
    }
    let mut naming = app.channel_naming();
    match target {
        NamingTarget::Designators => naming.designator_format = format,
        NamingTarget::Nets => naming.net_format = format,
    }
    let command = signex_engine::ProjectSectionCommand::SetChannelNaming { naming };
    if let Err(problem) = app.apply_project_section(project, &command) {
        crate::diagnostics::log_warning(
            signex_i18n::t!(
                app.ui_state.i18n,
                signex_i18n::ids::PANELS_COMPILED_DESIGN_NAMING_REFUSED,
                "why" => problem.to_string()
            )
            .into_string(),
        );
    }
}
