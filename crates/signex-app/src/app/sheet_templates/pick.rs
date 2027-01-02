//! A pick from Page Options ▸ Template (#3510): one undo step that names the
//! template on the sheet, sets Format to Template and seeds the paper size
//! and orientation, the border and the zones from the template
//! (`Command::ApplyPageTemplate`). "Built-in default" only clears the id; a
//! missing id picked again changes nothing, so it is never cleared on its
//! own.

use iced::Task;
use signex_engine::Command;
use signex_output::template::Template;
use signex_types::schematic::{PageFormatMode, SchematicSheet, SheetFrameSettings, SheetSize};

use super::ResolvedTemplate;
use crate::app::command::RunShown;
use crate::app::handlers::dock::row_edit::row_edit;
use crate::app::sheet_in_view::engine_in_view;
use crate::app::{Message, Signex};
use crate::panels::PageTemplateMsg;

/// The sheet's `paper_size` token for `template`'s page: a named size with
/// the template's orientation (`"A3 portrait"`), or a custom page at its
/// millimetres as drawn (`"Custom 300x200"`), which no orientation turns.
pub fn paper_token(template: &Template) -> String {
    match template.page_size.sheet_size() {
        SheetSize::Custom {
            width_mm,
            height_mm,
        } => SheetSize::custom(width_mm, height_mm).token(template.orientation),
        named => named.token(template.orientation),
    }
}

/// The frame settings `template` seeds on a sheet now at `current`: its
/// border and zone counts, none when it shows no zone markers. Whether the
/// title block is drawn stays the sheet's: a template has no such switch.
pub fn seeded_frame(template: &Template, current: SheetFrameSettings) -> SheetFrameSettings {
    let frame = &template.frame;
    let zones = |count: u8| if frame.show_zone_markers { count } else { 0 };
    SheetFrameSettings {
        show_border: frame.show_border,
        show_title_block: current.show_title_block,
        horizontal_zones: zones(frame.horizontal_zones),
        vertical_zones: zones(frame.vertical_zones),
    }
}

/// The command a pick runs on `sheet`: `template` is what `id` resolved
/// to; with no id the sheet keeps its paper and frame.
pub(crate) fn pick_command(
    id: Option<String>,
    template: Option<&Template>,
    sheet: &SchematicSheet,
) -> Command {
    let (paper_size, frame) = match template {
        Some(template) => (paper_token(template), seeded_frame(template, sheet.frame)),
        None => (sheet.paper_size.clone(), sheet.frame),
    };
    Command::ApplyPageTemplate {
        template: id,
        format: PageFormatMode::Template,
        paper_size,
        frame,
    }
}

impl Signex {
    /// An event of the Template row: the menu opens (reading the folders
    /// again) or closes, or a row was picked.
    pub(crate) fn handle_page_template(&mut self, event: PageTemplateMsg) -> Task<Message> {
        let ui = &mut self.document_view.panel_ctx.document_options;
        match event {
            PageTemplateMsg::MenuToggled => {
                ui.template_menu_open = !ui.template_menu_open;
                if ui.template_menu_open {
                    return self.relist_sheet_templates();
                }
            }
            PageTemplateMsg::MenuClosed => ui.template_menu_open = false,
            PageTemplateMsg::Picked(id) => {
                ui.template_menu_open = false;
                self.apply_page_template(id);
            }
        }
        Task::none()
    }

    /// Esc closes the open Template ▾ menu of Page Options while Properties
    /// shows it, before Esc reaches the canvas (#3575 item 8).
    pub(crate) fn page_template_escape(&self) -> Option<Message> {
        let docs = &self.document_view;
        let ctx = &docs.panel_ctx;
        let shows = ctx.document_options.template_menu_open
            && docs.dock.is_frontmost(crate::panels::PanelKind::Properties)
            && ctx.has_schematic
            && ctx.selection_count == 0
            && ctx.properties_tab == 0
            && ctx.page_format_mode == PageFormatMode::Template;
        shows.then(|| {
            Message::Dock(crate::dock::DockMessage::Panel(
                crate::panels::PanelMsg::PageTemplate(PageTemplateMsg::MenuClosed),
            ))
        })
    }

    /// Apply the pick of `id` to the active sheet through the engine, one
    /// undo step. A missing id changes nothing.
    fn apply_page_template(&mut self, id: Option<String>) {
        let Some(engine) = engine_in_view(self) else {
            return;
        };
        let sheet = engine.document();
        let resolved = id
            .as_deref()
            .map(|id| self.ui_state.sheet_templates.resolve(id));
        let template = match resolved {
            None => None,
            Some(ResolvedTemplate::Builtin(template)) => Some(*template),
            Some(ResolvedTemplate::User(template)) => Some(template.clone()),
            Some(ResolvedTemplate::Missing) => return,
        };
        let command = pick_command(id.clone(), template.as_ref(), sheet);
        // The Position rows read the paper height under a Lower Left origin.
        if row_edit(self, RunShown::ONE_EDIT_OVERLAY_KEPT, vec![command]) {
            let ctx = &mut self.document_view.panel_ctx;
            ctx.page_format_mode = PageFormatMode::Template;
            ctx.page_templates.current = id;
        }
    }
}
