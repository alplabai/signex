//! A timing figure on the preview page (#3522, mockup row 230 state 8): a
//! click moves the cursor to its block; a right-click opens its menu, Copy
//! as SVG, Save SVG… and Show in source. The SVG is drawn from the text as
//! typed, in the print theme on a transparent background (Q-N8); a block
//! whose source does not read has none and Messages says why.

use iced::Task;
use signex_i18n::{RenderTranslatable as _, Translatable, ids, t};
use signex_notebook::PagePoint;
use signex_notebook::timing::timing_blocks;

use super::command::svg_of;
use super::{FigureMenu, TimingMsg};
use crate::app::state::ProjectId;
use crate::app::{Message, Signex};

fn out(msg: TimingMsg) -> Message {
    Message::from(crate::app::notebook_tab::NotebookMsg::Timing(msg))
}

impl Signex {
    /// A right-click on the timing figure `label`: its menu opens at `at`.
    pub(in crate::app::notebook_tab) fn open_timing_figure_menu(
        &mut self,
        id: ProjectId,
        label: String,
        at: PagePoint,
    ) {
        open_timing_figure_menu(self, id, label, at)
    }

    /// The label of the open figure menu, which closes.
    fn take_figure_label(&mut self, id: ProjectId) -> Option<String> {
        take_figure_label(self, id)
    }

    /// Copy as SVG: drawn off the update thread, then put on the clipboard.
    pub(super) fn timing_svg_copied(&mut self, id: ProjectId) -> Task<Message> {
        timing_svg_copied(self, id)
    }

    /// The SVG for Copy as SVG was drawn: onto the clipboard, or Messages
    /// says why there is none.
    pub(super) fn timing_svg_drawn(
        &mut self,
        label: &str,
        svg: &Result<String, Translatable>,
    ) -> Task<Message> {
        timing_svg_drawn(self, label, svg)
    }

    /// Save SVG…: the save dialog, in the project folder, named after the
    /// block.
    pub(super) fn timing_svg_save_picked(&mut self, id: ProjectId) -> Task<Message> {
        timing_svg_save_picked(self, id)
    }

    /// The save dialog closed: draw the block and write it there, off the
    /// update thread, under the picked file's grant; Messages says how it
    /// went.
    /// The person picked the file, so it may replace one; never a Signex
    /// document or a reserved place.
    pub(super) fn timing_svg_path_picked(
        &mut self,
        id: ProjectId,
        label: String,
        path: Option<crate::io_ports::SavePick>,
    ) -> Task<Message> {
        timing_svg_path_picked(self, id, label, path)
    }

    /// Show in source, or a click on the figure: the cursor moves to the
    /// `#wavedrom` line of the block `label` in the notebook file.
    pub(in crate::app::notebook_tab) fn timing_block_shown(
        &mut self,
        id: ProjectId,
        label: &str,
    ) -> Task<Message> {
        timing_block_shown(self, id, label)
    }
}

fn open_timing_figure_menu(app: &mut Signex, id: ProjectId, label: String, at: PagePoint) {
    if let Some(tab) = app.ui_state.notebook_tabs.get_mut(&id) {
        tab.preview.menu = None;
        tab.timing.figure_menu = Some(FigureMenu { label, at });
    }
}

fn take_figure_label(app: &mut Signex, id: ProjectId) -> Option<String> {
    let tab = app.ui_state.notebook_tabs.get_mut(&id)?;
    tab.timing.figure_menu.take().map(|menu| menu.label)
}

fn timing_svg_copied(app: &mut Signex, id: ProjectId) -> Task<Message> {
    let Some(label) = app.take_figure_label(id) else {
        return Task::none();
    };
    let Some((doc, _)) = app.notebook_parts(id) else {
        return Task::none();
    };
    let sources = doc.compile_sources();
    Task::perform(
        async move {
            let svg = svg_of(&sources, &label);
            (label, svg)
        },
        move |(label, svg)| {
            out(TimingMsg::SvgDrawn {
                project_id: id,
                label,
                svg: std::sync::Arc::new(svg),
            })
        },
    )
}

fn timing_svg_drawn(
    app: &mut Signex,
    label: &str,
    svg: &Result<String, Translatable>,
) -> Task<Message> {
    match svg {
        Ok(svg) => crate::io_ports::copy_text(svg.clone()),
        Err(why) => {
            let why = why.localized(&app.ui_state.i18n).into_string();
            crate::diagnostics::log_info(
                t!(
                    app.ui_state.i18n, ids::NOTEBOOK_TAB_TIMING_SVG_NONE,
                    "label" => label, "why" => why
                )
                .into_string(),
            );
            Task::none()
        }
    }
}

fn timing_svg_save_picked(app: &mut Signex, id: ProjectId) -> Task<Message> {
    let Some(label) = app.take_figure_label(id) else {
        return Task::none();
    };
    let folder = app
        .document_state
        .project_by_id(id)
        .map(|project| project.dir().to_path_buf())
        .unwrap_or_default();
    let i18n = &app.ui_state.i18n;
    let dialog = app
        .ui_state
        .io
        .picker
        .dialog()
        .title_in(i18n, ids::NOTEBOOK_TAB_TIMING_SAVE_TITLE)
        .filter_in(i18n, ids::NOTEBOOK_TAB_TIMING_SVG_FILTER, &["svg"])
        .set_directory(folder)
        .set_file_name(format!("{label}.svg"));
    Task::perform(dialog.save_file(), move |path| {
        out(TimingMsg::SvgPathPicked {
            project_id: id,
            label: label.clone(),
            path,
        })
    })
}

fn timing_svg_path_picked(
    app: &mut Signex,
    id: ProjectId,
    label: String,
    path: Option<crate::io_ports::SavePick>,
) -> Task<Message> {
    let Some(path) = path else {
        return Task::none();
    };
    let Some(project) = app.document_state.project_by_id(id) else {
        return Task::none();
    };
    let folder = project.dir().to_path_buf();
    let i18n = app.ui_state.i18n.clone();
    // A dialog answers with a whole path, so the checked file is the pick.
    if let Err(why) = crate::app::notebook_project::export_path(&folder, &path, "svg") {
        crate::diagnostics::log_info(why.localized(&i18n).into_string());
        return Task::none();
    }
    let Some((doc, _)) = app.notebook_parts(id) else {
        return Task::none();
    };
    let sources = doc.compile_sources();
    let file = app.admit_picked_file(&path);
    Task::perform(
        async move {
            let shown = path.display().to_string();
            let (block, words) = (label.clone(), i18n.clone());
            let written = crate::io_ports::worker::run_job(move || {
                svg_of(&sources, &block)
                    .map_err(|why| why.localized(&words).into_string())
                    .and_then(|svg| file.write(svg.as_bytes()))
            })
            .await
            .unwrap_or_else(|error| Err(error.to_string()));
            match written {
                Ok(()) => t!(
                    i18n, ids::NOTEBOOK_TAB_TIMING_SVG_SAVED,
                    "label" => label, "path" => shown
                ),
                Err(why) => t!(
                    i18n, ids::NOTEBOOK_TAB_TIMING_SVG_FAILED,
                    "label" => label, "path" => shown, "why" => why
                ),
            }
            .into_string()
        },
        |line| {
            crate::diagnostics::log_info(line);
            Message::noop()
        },
    )
}

fn timing_block_shown(app: &mut Signex, id: ProjectId, label: &str) -> Task<Message> {
    if let Some(tab) = app.ui_state.notebook_tabs.get_mut(&id) {
        tab.timing.figure_menu = None;
    }
    let Some((doc, _)) = app.notebook_parts(id) else {
        return Task::none();
    };
    let (blocks, _) = timing_blocks(&doc.compile_sources());
    let main = crate::app::notebook_tab::open::MAIN_FILE;
    let Some(line) = blocks
        .iter()
        .find(|block| block.label == label && block.file == main)
        .map(|block| block.line)
    else {
        return Task::none();
    };
    app.notebook_line_picked(id, line);
    app.notebook_follow_cursor(id)
}
