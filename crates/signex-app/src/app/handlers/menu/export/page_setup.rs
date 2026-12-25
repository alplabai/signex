//! Page-setup handlers for the PDF export modal: size, orientation, margins
//! and scale. Validation lives in `PreviewState::apply_*`; each handler here
//! only forwards the edit and re-rasterises when it changed the options.

use iced::Task;
use signex_output::{MarginEdge, PageSize, PdfScaleMode};
use signex_types::schematic::SheetOrientation;

use super::super::super::super::*;

impl Signex {
    /// Run `edit` on the open preview; re-rasterise when it changed the options.
    fn edit_print_preview_page_setup(
        &mut self,
        edit: impl FnOnce(&mut crate::app::state::PreviewState) -> bool,
    ) -> Task<Message> {
        edit_print_preview_page_setup(self, edit)
    }

    pub(crate) fn handle_print_preview_set_page_size(&mut self, size: PageSize) -> Task<Message> {
        handle_print_preview_set_page_size(self, size)
    }

    pub(crate) fn handle_print_preview_set_orientation(
        &mut self,
        orientation: SheetOrientation,
    ) -> Task<Message> {
        handle_print_preview_set_orientation(self, orientation)
    }

    pub(crate) fn handle_print_preview_set_custom_dimension(
        &mut self,
        is_width: bool,
        text: String,
    ) -> Task<Message> {
        handle_print_preview_set_custom_dimension(self, is_width, text)
    }

    pub(crate) fn handle_print_preview_set_margin(
        &mut self,
        edge: MarginEdge,
        text: String,
    ) -> Task<Message> {
        handle_print_preview_set_margin(self, edge, text)
    }

    pub(crate) fn handle_print_preview_set_scale_mode(
        &mut self,
        mode: PdfScaleMode,
    ) -> Task<Message> {
        handle_print_preview_set_scale_mode(self, mode)
    }

    pub(crate) fn handle_print_preview_set_scale_percent(&mut self, text: String) -> Task<Message> {
        handle_print_preview_set_scale_percent(self, text)
    }
}

fn edit_print_preview_page_setup(
    app: &mut Signex,
    edit: impl FnOnce(&mut crate::app::state::PreviewState) -> bool,
) -> Task<Message> {
    let changed = app.document_view.preview.as_mut().is_some_and(edit);
    if changed {
        app.rerasterize_print_preview()
    } else {
        Task::none()
    }
}

fn handle_print_preview_set_page_size(app: &mut Signex, size: PageSize) -> Task<Message> {
    app.edit_print_preview_page_setup(|p| p.apply_page_size(size))
}

fn handle_print_preview_set_orientation(
    app: &mut Signex,
    orientation: SheetOrientation,
) -> Task<Message> {
    app.edit_print_preview_page_setup(|p| p.apply_orientation(orientation))
}

fn handle_print_preview_set_custom_dimension(
    app: &mut Signex,
    is_width: bool,
    text: String,
) -> Task<Message> {
    app.edit_print_preview_page_setup(|p| p.apply_custom_dimension(is_width, text))
}

fn handle_print_preview_set_margin(
    app: &mut Signex,
    edge: MarginEdge,
    text: String,
) -> Task<Message> {
    app.edit_print_preview_page_setup(|p| p.apply_margin(edge, text))
}

fn handle_print_preview_set_scale_mode(app: &mut Signex, mode: PdfScaleMode) -> Task<Message> {
    app.edit_print_preview_page_setup(|p| p.apply_scale_mode(mode))
}

fn handle_print_preview_set_scale_percent(app: &mut Signex, text: String) -> Task<Message> {
    app.edit_print_preview_page_setup(|p| p.apply_scale_percent(text))
}
