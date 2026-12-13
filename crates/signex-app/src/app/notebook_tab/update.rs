//! The notebook tab's router: one arm per message, no wildcard, so a new
//! message is a compile error until it is routed. The work sits in the
//! files named after what it acts on (`open`, `edit`, `compile`, `save`).

use std::path::PathBuf;

use iced::Task;
use signex_i18n::ids;
use signex_notebook::{NotebookFile, Template};

use super::{Load, NotebookMsg, NotebookText, SidePanel};
use crate::app::state::ProjectId;
use crate::app::{Message, Signex};

impl Signex {
    pub(crate) fn dispatch_notebook_message(&mut self, msg: NotebookMsg) -> Task<Message> {
        use NotebookMsg as M;
        // A message for a project that closed meanwhile does nothing; a
        // command's caller is still answered.
        if !matches!(msg, M::CommandCompiled { .. })
            && let Some(id) = msg.project_id()
            && self.document_state.project_by_id(id).is_none()
        {
            return Task::none();
        }
        match msg {
            M::OpenRequested { project } => self.with_notebook(project, Self::show_design_notebook),
            M::GenerateRequested { project } => {
                self.with_notebook(project, Self::generate_design_notebook)
            }
            M::ExportPdfRequested { project } => {
                self.with_notebook(project, Self::export_design_notebook_pdf)
            }
            M::BadgesToggled => self.toggle_notebook_badges(),
            M::Generate(msg) => self.dispatch_notebook_generate_message(msg),
            M::Read { project_id, result } => self.notebook_read(project_id, result),
            M::TextActed { project_id, action } => self.notebook_editor_acted(project_id, action),
            M::SelectionCopied { project_id } => self.notebook_selection_copied(project_id, false),
            M::SelectionCut { project_id } => self.notebook_selection_copied(project_id, true),
            M::ViewPicked { project_id, view } => {
                self.on_notebook(project_id, |tab| tab.view = view);
                Task::none()
            }
            M::ViewCycled { project_id } => {
                self.on_notebook(project_id, |tab| tab.view = tab.view.next());
                Task::none()
            }
            M::PanelPicked { project_id, panel } => self.notebook_panel_picked(project_id, panel),
            M::LinePicked { project_id, line } => {
                self.notebook_line_picked(project_id, line);
                self.notebook_follow_cursor(project_id)
            }
            M::SectionFoldToggled {
                project_id,
                heading,
            } => self.notebook_section_fold_toggled(project_id, heading),
            M::InsertPressed {
                project_id,
                insertion,
            } => self.notebook_insert(project_id, &insertion),
            M::BlockMenuToggled { project_id } => {
                self.on_notebook(project_id, |tab| {
                    tab.block_menu = !tab.block_menu;
                    tab.timing.cascade = false;
                    tab.picker = None;
                });
                Task::none()
            }
            M::PickerOpened { project_id } => self.open_notebook_picker(project_id),
            M::PickerQueryChanged { project_id, query } => {
                self.on_notebook(project_id, |tab| {
                    if let Some(picker) = &mut tab.picker {
                        picker.set_query(query);
                    }
                });
                Task::none()
            }
            M::PickerEntryPicked {
                project_id,
                reference,
            } => self.notebook_reference_picked(project_id, Some(reference)),
            M::ReferenceShown {
                project_id,
                reference,
            } => {
                self.notebook_reference_shown(project_id, reference.as_ref());
                Task::none()
            }
            M::TimelineOpened {
                project_id,
                reference,
            } => self.notebook_timeline_opened(project_id, reference),
            M::TimelineClosed { project_id } => {
                self.on_notebook(project_id, |tab| tab.timeline = None);
                Task::none()
            }
            M::TimelineQuantityPicked {
                project_id,
                quantity,
            } => self.notebook_timeline_quantity_picked(project_id, quantity),
            M::TimelineReadingClicked {
                project_id,
                file,
                line,
            } => {
                self.notebook_block_shown(project_id, &file, line);
                Task::none()
            }
            M::TimelineExportPressed { project_id } => self.pick_notebook_timeline_csv(project_id),
            M::TimelineExportChosen { project_id, path } => {
                self.write_notebook_timeline_csv(project_id, path)
            }
            M::AttachmentMarkedValid {
                project_id,
                file,
                source_file,
            } => self.mark_notebook_attachment_valid_in_tab(project_id, &file, &source_file),
            M::RemeasurePressed { project_id } => {
                let measurement =
                    signex_notebook::Insertion::Block(signex_notebook::AnnotationKind::Measurement);
                self.notebook_insert(project_id, &measurement)
            }
            M::ChangeShown { part, .. } => self.handle_notebook_reference_message(
                crate::app::notebook_references::NotebookReferenceMsg::CardActionPicked {
                    reference: signex_notebook::Reference::Component(part),
                    action: signex_notebook::CardAction::CrossProbe,
                },
            ),
            M::PickerMoved { project_id, down } => {
                self.on_notebook(project_id, |tab| {
                    if let Some(picker) = &mut tab.picker {
                        picker.step(down);
                    }
                });
                Task::none()
            }
            M::PickerChosen { project_id, row } => self.notebook_picker_chosen(project_id, row),
            M::PickerClosed { project_id } => {
                self.on_notebook(project_id, |tab| tab.picker = None);
                Task::none()
            }
            M::Compiled {
                project_id,
                outcome,
            } => {
                let landed = self.notebook_compiled(project_id, outcome);
                self.read_notebook_outline_pages(project_id);
                // A block landed on before the first compile: its page.
                Task::batch([landed, self.page_to_ring(project_id)])
            }
            M::OverdueCompileEnded { project_id } => {
                self.notebook_overdue_compile_ended(project_id)
            }
            M::PageStepped {
                project_id,
                forward,
            } => self.notebook_page_stepped(project_id, forward),
            M::PagePicked { project_id, page } => {
                self.on_notebook(project_id, |tab| tab.preview.held = true);
                self.draw_notebook_page(project_id, page)
            }
            M::PageDrawn {
                project_id,
                generation,
                page,
                image,
            } => {
                self.notebook_page_drawn(project_id, generation, page, &image);
                Task::none()
            }
            M::NextProblemRequested { project_id } => {
                let _moved = self.notebook_next_problem(project_id);
                Task::none()
            }
            M::SavePressed { project_id } => self.save_notebook(project_id),
            M::Saved {
                project_id,
                written,
                result,
                changed_on_disk,
            } => {
                self.notebook_saved(project_id, &written, result, changed_on_disk);
                Task::none()
            }
            M::DiskPolled {
                project_id,
                expected,
                changed,
            } => self.notebook_disk_polled(project_id, expected, changed),
            M::Reloaded {
                project_id,
                body,
                result,
            } => self.notebook_reloaded(project_id, body.as_deref(), result),
            M::TemplateSelected {
                project_id,
                template,
            } => {
                self.on_notebook(project_id, |tab| tab.template = template);
                Task::none()
            }
            M::TemplatePicked {
                project_id,
                template,
            } => self.notebook_template_picked(project_id, template),
            M::ImportPressed { project_id } => self.pick_notebook_import(project_id),
            M::ImportPicked { project_id, paths } => self.notebook_import_picked(project_id, paths),
            M::ImportRead { project_id, result } => self.notebook_import_read(project_id, result),
            M::CommandCompiled {
                project_id: _,
                waiting,
                path,
                answer,
            } => self.notebook_command_compiled(*waiting, &path, answer.as_ref()),
            M::Cells(msg) => self.dispatch_notebook_cells_message(msg),
            M::Timing(msg) => self.dispatch_notebook_timing_message(msg),
            M::EscapePressed { project_id } => {
                self.on_notebook(project_id, escape);
                Task::none()
            }
            M::ZoomPicked { project_id, zoom } => self.notebook_zoom_picked(project_id, zoom),
            M::PageHovered { project_id, at } => self.notebook_page_hovered(project_id, at),
            M::PageHoverSettled { project_id, serial } => {
                self.notebook_page_hover_settled(project_id, serial);
                Task::none()
            }
            M::PageClicked { project_id } => self.notebook_page_clicked(project_id),
            M::PageMenuRequested { project_id } => {
                self.notebook_page_menu_requested(project_id);
                Task::none()
            }
            M::PageMenuPicked { project_id, action } => {
                self.notebook_page_menu_picked(project_id, action)
            }
            M::ReferenceFocusStepped {
                project_id,
                forward,
            } => self.notebook_reference_focus_stepped(project_id, forward),
            M::FocusedReferenceActivated { project_id } => {
                self.notebook_focused_reference_activated(project_id)
            }
            M::FocusedReferenceMenuRequested { project_id } => {
                self.notebook_focused_reference_menu_opened(project_id);
                Task::none()
            }
            M::FindOpened { project_id } => self.open_notebook_find(project_id),
            M::FindQueryChanged { project_id, query } => {
                self.notebook_find_query_changed(project_id, query);
                Task::none()
            }
            M::FindStepped {
                project_id,
                forward,
            } => self.notebook_find_stepped(project_id, forward),
            M::FindSubmitted { project_id } => {
                let forward = !self.ui_state.notebook_tabs.shift_held;
                self.notebook_find_stepped(project_id, forward)
            }
            M::FindClosed { project_id } => {
                self.on_notebook(project_id, |tab| tab.find = None);
                Task::none()
            }
            M::LaneFoldToggled { project_id } => {
                self.notebook_lane_fold_toggled(project_id);
                Task::none()
            }
            M::SideStripPicked { project_id, panel } => {
                self.notebook_side_strip_picked(project_id, panel)
            }
            M::ShowInSourcePressed {
                project_id,
                reference,
            } => self.notebook_show_in_source(project_id, &reference),
            M::UpdateAllStalePressed { project_id } => self.notebook_update_all_stale(project_id),
            M::PreviewScrolled { project_id, x, y } => {
                self.on_notebook(project_id, |tab| {
                    tab.preview.scroll_x = x;
                    tab.preview.scroll_y = y;
                });
                Task::none()
            }
            M::RingTicked { project_id, at } => {
                self.notebook_ring_ticked(project_id, at);
                Task::none()
            }
            M::OriginNextPressed { project_id } => self.notebook_origin_next(project_id),
            M::OriginBackPressed { project_id } => self.notebook_origin_back(project_id),
        }
    }

    /// Something happened in the code editor: a key, a click, a paste.
    pub(super) fn notebook_editor_acted(
        &mut self,
        project_id: ProjectId,
        action: iced::widget::text_editor::Action,
    ) -> Task<Message> {
        // A scroll moves no cursor: the preview stays where it is.
        let moves = !matches!(action, iced::widget::text_editor::Action::Scroll { .. });
        let edits = action.is_edit();
        // The badge banner closes on the first edit (decision Q12).
        if edits {
            self.on_notebook(project_id, |tab| tab.from_schematic.origin = None);
        }
        // A click or an edit in the editor takes the keyboard
        // back from the page (#3212).
        if moves {
            self.on_notebook(project_id, super::NotebookTab::release_page_keys);
        }
        let acted = self.notebook_text_acted(project_id, action);
        if edits {
            self.refresh_notebook_find(project_id);
        }
        if moves {
            Task::batch([acted, self.notebook_follow_cursor(project_id)])
        } else {
            acted
        }
    }

    /// Run `change` on `id`'s notebook tab state, if it is held.
    fn on_notebook(&mut self, id: ProjectId, change: impl FnOnce(&mut super::NotebookTab)) {
        if let Some(tab) = self.ui_state.notebook_tabs.get_mut(&id) {
            change(tab);
        }
    }

    /// A side panel was picked. Pages needs thumbnails, which a compile
    /// draws: compile once when they are missing.
    pub(super) fn notebook_panel_picked(
        &mut self,
        id: ProjectId,
        panel: SidePanel,
    ) -> Task<Message> {
        let Some(tab) = self.ui_state.notebook_tabs.get_mut(&id) else {
            return Task::none();
        };
        tab.panel = panel;
        if panel == SidePanel::Pages && tab.compile.thumbnails.is_empty() {
            return self.request_notebook_compile(id);
        }
        Task::none()
    }

    /// The page navigator's previous or next page.
    fn notebook_page_stepped(&mut self, id: ProjectId, forward: bool) -> Task<Message> {
        let Some(tab) = self.ui_state.notebook_tabs.get(&id) else {
            return Task::none();
        };
        let count = tab
            .compile
            .last_good
            .as_ref()
            .map_or(0, |good| good.status.pages.len());
        let page = if forward {
            (tab.page + 1).min(count.saturating_sub(1))
        } else {
            tab.page.saturating_sub(1)
        };
        if page == tab.page {
            return Task::none();
        }
        self.on_notebook(id, |tab| tab.preview.held = true);
        self.draw_notebook_page(id, page)
    }

    /// The empty state's template: a new notebook in the editor, unsaved;
    /// the file is written on Save.
    fn notebook_template_picked(&mut self, id: ProjectId, template: Template) -> Task<Message> {
        let name = self
            .document_state
            .project_by_id(id)
            .map(crate::app::page_tab::project_display_name)
            .unwrap_or_default();
        let Some(today) = super::compile::today() else {
            crate::diagnostics::log_warning("[notebook] the clock gives no date");
            return Task::none();
        };
        let Some((doc, tab)) = self.notebook_parts_mut(id) else {
            return Task::none();
        };
        if doc.load != Load::Missing {
            return Task::none();
        }
        start_new(doc, tab, template.file(&name, today));
        self.notebook_edited(id)
    }

    /// Import .typ… from outside the tab (the Annotations panel's empty
    /// card, #3187), after the tab was asked to open. During a read it is
    /// answered once the read lands. The picker opens on the empty state;
    /// a notebook the tab already holds (one read, or a template not saved
    /// yet) takes no import, nor does a file that could not be read, and
    /// the Messages panel says why. The reason comes before the path: the
    /// panel cuts a line at 160 bytes.
    pub(crate) fn import_into_notebook(&mut self, id: ProjectId) -> Task<Message> {
        let Some((doc, tab)) = self.notebook_parts_mut(id) else {
            return Task::none();
        };
        let refused = match doc.load {
            Load::Missing => None,
            Load::Reading => {
                tab.import_pending = true;
                return Task::none();
            }
            Load::Open => Some((ids::NOTEBOOK_TAB_IMPORT_HAS_NOTEBOOK, false)),
            Load::Failed(_) => Some((ids::NOTEBOOK_TAB_IMPORT_UNREADABLE, true)),
        };
        let Some((why, is_warning)) = refused else {
            return self.pick_notebook_import(id);
        };
        let file = doc.path.display().to_string();
        let line = signex_i18n::t!(self.ui_state.i18n, why, "file" => file).into_string();
        if is_warning {
            crate::diagnostics::log_warning(line);
        } else {
            crate::diagnostics::log_info(line);
        }
        Task::none()
    }

    /// The empty state's Import .typ files…: pick one or more `.typ` files.
    pub(super) fn pick_notebook_import(&mut self, id: ProjectId) -> Task<Message> {
        let i18n = &self.ui_state.i18n;
        let dialog = self
            .ui_state
            .io
            .picker
            .dialog()
            .title_in(i18n, ids::NOTEBOOK_TAB_IMPORT_TITLE)
            .filter_in(i18n, ids::NOTEBOOK_TAB_IMPORT_FILTER, &["typ"]);
        Task::perform(dialog.pick_files(), move |paths| {
            Message::from(NotebookMsg::ImportPicked {
                project_id: id,
                paths,
            })
        })
    }

    /// The import picker closed: read the files, in the order picked.
    fn notebook_import_picked(
        &mut self,
        id: ProjectId,
        paths: Option<Vec<PathBuf>>,
    ) -> Task<Message> {
        let Some(paths) = paths.filter(|paths| !paths.is_empty()) else {
            return Task::none();
        };
        Task::perform(
            async move {
                // ast-grep-ignore: no-raw-blocking-spawn (read_typ_files does file IO itself; census edit rule)
                tokio::task::spawn_blocking(move || read_typ_files(&paths))
                    .await
                    .map_err(|error| format!("the import did not finish: {error}"))
                    .and_then(|read| read)
            },
            move |result| {
                Message::from(NotebookMsg::ImportRead {
                    project_id: id,
                    result,
                })
            },
        )
    }

    /// The imported Typst becomes a new notebook's body, unsaved.
    fn notebook_import_read(
        &mut self,
        id: ProjectId,
        result: Result<String, String>,
    ) -> Task<Message> {
        let body = match result {
            Ok(body) => body,
            Err(why) => {
                crate::diagnostics::log_warning(format!("[notebook] Import failed: {why}"));
                return Task::none();
            }
        };
        let Some((doc, tab)) = self.notebook_parts_mut(id) else {
            return Task::none();
        };
        if doc.load != Load::Missing {
            return Task::none();
        }
        start_new(doc, tab, NotebookFile::new(body));
        self.notebook_edited(id)
    }
}

/// Esc on the tab: the first of these that is open closes: the picker, the
/// `#wav…` completion, the page's reference or timing figure menu, the find
/// bar, the side panel over the editor, the Block menu (its cascade first),
/// and last the badge banner (decision Q12).
fn escape(tab: &mut super::NotebookTab) {
    if tab.picker.is_some() {
        tab.picker = None;
    } else if tab.timing.completion.is_some() {
        tab.timing.completion = None;
    } else if tab.preview.menu.is_some() || tab.timing.figure_menu.is_some() {
        tab.preview.menu = None;
        tab.timing.figure_menu = None;
    } else if tab.find.is_some() {
        tab.find = None;
    } else if tab.panes.side_open {
        tab.panes.side_open = false;
    } else if tab.timing.cascade {
        tab.timing.cascade = false;
    } else if tab.block_menu {
        tab.block_menu = false;
    } else {
        tab.from_schematic.origin = None;
    }
}

/// `doc`, empty until now, holds the new notebook `file`, not saved; its
/// tab's editor shows the body.
pub(super) fn start_new(
    doc: &mut signex_notebook::NotebookDocument,
    tab: &mut super::NotebookTab,
    file: NotebookFile,
) {
    doc.start_new(file);
    tab.text = doc.body.as_deref().map(NotebookText::new);
}

/// Blocking: the text of the `.typ` files at `paths`, one after the other.
fn read_typ_files(paths: &[PathBuf]) -> Result<String, String> {
    let mut body = String::new();
    for path in paths {
        let text = std::fs::read_to_string(path)
            .map_err(|error| format!("{}: {error}", path.display()))?;
        if !body.is_empty() && !body.ends_with('\n') {
            body.push('\n');
        }
        body.push_str(&text);
    }
    Ok(body)
}
