use iced::Task;
use signex_types::schematic::SheetSize;

use super::super::super::*;

impl Signex {
    /// Push the effective paper dimensions from PanelContext into the canvas so
    /// the background / grid track Page Options changes immediately. Also
    /// called from the document-load path so an opened sheet's stored paper
    /// size drives the drawn sheet, not the previous tab's leftovers.
    pub(crate) fn apply_page_dimensions_to_canvas(&mut self) {
        let ctx = &self.document_view.panel_ctx;
        let (w, h) = crate::panels::paper_dimensions(&ctx.paper_size);
        let sheet_frame = self.sheet_frame_for_active(w, h);
        let canvas = self.interaction_state.active_canvas_mut();
        canvas.paper_width_mm = w;
        canvas.paper_height_mm = h;
        canvas.sheet_frame = sheet_frame;
        canvas.clear_bg_cache();
    }

    /// Store `token` as the active sheet's `paper_size`. The write is an
    /// engine command, so it persists with the document and undoes like any
    /// other edit; an unchanged token records nothing. Undo and redo redraw
    /// the page through the mutation gateway. The Position rows show Y from
    /// the paper height under a Lower Left origin, so they are refreshed.
    fn set_sheet_paper_token(&mut self, token: String) {
        self.document_view.panel_ctx.paper_size = token.clone();
        self.apply_page_dimensions_to_canvas();
        self.apply_engine_command(
            signex_engine::Command::SetPaperSize { paper_size: token },
            false,
            true,
        );
    }

    /// Apply one Page Options frame change (border, title block, zone
    /// counts) to the engine's settings, not the panel's copy, so two edits
    /// in one frame both land. One undo step.
    fn apply_sheet_frame_edit(&mut self, edit: crate::panels::SheetFrameEdit) {
        if let Some(engine) = self.document_state.active_engine() {
            let settings = edit.apply(engine.document().frame);
            self.apply_engine_command(
                signex_engine::Command::SetSheetFrame { settings },
                false,
                false,
            );
        }
    }

    /// Write the active sheet's draft for `field` as one undoable edit
    /// (#1080). Other fields' drafts, and other sheets', stay as they are;
    /// surrounding whitespace is trimmed, and an empty value clears the field.
    pub(crate) fn commit_title_block_field(&mut self, field: crate::panels::TitleBlockField) {
        let Some(sheet) = self.document_state.active_path.clone() else {
            return;
        };
        let Some(draft) = self.document_view.drafts.take_title_block(&sheet, field) else {
            return;
        };
        self.apply_engine_command(
            signex_engine::Command::SetTitleBlockField {
                key: field.key().to_string(),
                value: draft.text.trim().to_string(),
            },
            false,
            false,
        );
    }

    /// Commit every pending title-block draft, so what the canvas shows is
    /// what a save, an export or a print writes (#2027). Drafts of the active
    /// sheet go through the usual undoable edit; another sheet's are written to
    /// its own engine and mark it modified.
    pub(crate) fn commit_pending_title_block_drafts(&mut self) {
        self.commit_title_block_drafts_where(|_| true);
    }

    /// [`Self::commit_pending_title_block_drafts`] for the drafts of the
    /// sheets `matches` picks only; the rest stay pending.
    pub(crate) fn commit_title_block_drafts_where(
        &mut self,
        matches: impl Fn(&std::path::Path) -> bool,
    ) {
        // A drawing value still being typed is written with the sheet (#2768).
        self.commit_live_drawing_edit_where(&matches);
        let picked = self.document_view.drafts.take_title_blocks_where(&matches);
        let active = self.document_state.active_path.clone();
        let (mine, others): (Vec<_>, Vec<_>) = picked
            .into_iter()
            .partition(|d| Some(&d.sheet) == active.as_ref());
        for draft in others {
            self.apply_command_to_sheet(
                &draft.sheet,
                signex_engine::Command::SetTitleBlockField {
                    key: draft.field.key().to_string(),
                    value: draft.text.trim().to_string(),
                },
            );
        }
        for draft in mine {
            self.apply_engine_command(
                signex_engine::Command::SetTitleBlockField {
                    key: draft.field.key().to_string(),
                    value: draft.text.trim().to_string(),
                },
                false,
                false,
            );
        }
        // Sheet-variable values typed but not entered commit with them (#1987).
        self.commit_sheet_variable_drafts_where(&matches);
        // So is text typed into a note's Text box.
        self.commit_note_drafts_where(&matches);
    }

    /// Every sheet a draft is pending on: a title-block field, a sheet
    /// variable, typed note text or a drawing value still being typed.
    pub(crate) fn sheets_with_pending_drafts(&self) -> Vec<std::path::PathBuf> {
        (self.sheets_with_typed_drafts().into_iter())
            .chain((self.document_view.live_drawing_edit.iter()).map(|live| live.path.clone()))
            .collect()
    }

    /// Every sheet a typed draft waits on: a title-block field, a sheet
    /// variable or note text typed without Enter.
    fn sheets_with_typed_drafts(&self) -> Vec<std::path::PathBuf> {
        let drafts = &self.document_view.drafts;
        (drafts.title_block_sheets().into_iter())
            .chain(drafts.sheet_variable_sheets())
            .chain(self.typed_note_sheets())
            .collect()
    }

    /// Whether a typed draft waits on an open sheet: unsaved work that
    /// File ▸ Save All commits and writes (#3222).
    pub(crate) fn has_typed_sheet_draft(&self) -> bool {
        (self.sheets_with_typed_drafts().iter())
            .any(|sheet| self.document_state.engines.contains_key(sheet))
    }

    /// Commit the pending drafts (title-block fields, sheet variables, typed
    /// note text, a drawing value being typed) of the document `anchor` and
    /// of the other sheets of its project: the scope of an export or a
    /// project close. Another project's drafts stay pending.
    pub(crate) fn commit_drafts_in_scope_of(&mut self, anchor: Option<&std::path::Path>) {
        let Some(anchor) = anchor else {
            return;
        };
        let project = self.document_state.document_project(anchor).map(|p| p.id);
        let owned: Vec<std::path::PathBuf> = self
            .sheets_with_pending_drafts()
            .into_iter()
            .filter(|sheet| {
                sheet == anchor
                    || project.is_some_and(|id| {
                        self.document_state
                            .document_project(sheet)
                            .is_some_and(|p| p.id == id)
                    })
            })
            .collect();
        self.commit_title_block_drafts_where(|sheet| owned.iter().any(|p| p == sheet));
    }

    /// One pending sheet edit (a title-block field, a sheet variable) on an
    /// open sheet that is not the active one, through the same guards as the
    /// mutation gateway: a read-only sheet refuses it (and says so in
    /// Messages), engine warnings are reported, and the sheet is marked
    /// modified with its parked view dropped.
    pub(super) fn apply_command_to_sheet(
        &mut self,
        sheet: &std::path::Path,
        command: signex_engine::Command,
    ) {
        if self.refuse_if_read_only_at(sheet).is_some() {
            return;
        }
        let Some(engine) = self.document_state.engines.get_mut(sheet) else {
            crate::diagnostics::log_warning(format!(
                "A pending edit of {} was dropped: the sheet is no longer open.",
                sheet.display()
            ));
            return;
        };
        let result = engine.execute(command);
        Self::report_engine_warnings(engine);
        match result {
            Ok(result) if result.changed => {
                // Recorded in the sheet's history: undo back to the save
                // point clears the mark.
                self.document_state.mark_history_edit_dirty(sheet);
                let docs = &mut self.document_state;
                if let Some(idx) = docs.tabs.iter().position(|t| t.path == sheet) {
                    docs.take_tab_board_engine(idx);
                }
            }
            Ok(_) => {}
            Err(error) => crate::diagnostics::log_warning(format!(
                "A pending edit on {} could not be applied: {error}",
                sheet.display()
            )),
        }
    }

    /// Write the active sheet's custom width/height draft as one undoable
    /// `SetPaperSize`. Refused text changes nothing and stays in the box
    /// (#2792); an empty box or a lone `-` shows the stored edge again.
    pub(crate) fn commit_custom_paper_edge(&mut self, edge: crate::panels::PaperEdge) {
        let Some(sheet) = self.document_state.active_path.clone() else {
            return;
        };
        let Some(text) = self.document_view.drafts.paper_edge_text(&sheet, edge) else {
            return;
        };
        // `parse_field_f64` reports a `nan` / `inf` to Messages.
        let typed =
            crate::numeric_field::parse_field_f64(&text).and(crate::panels::typed_mm(&text));
        if crate::numeric_field::text_refused(&text, typed.is_some()) {
            return;
        }
        let _ = self.document_view.drafts.take_paper_edge(&sheet, edge);
        let Some(mm) = typed else {
            return;
        };
        let (width, height) = match edge {
            crate::panels::PaperEdge::Width => (Some(mm), None),
            crate::panels::PaperEdge::Height => (None, Some(mm)),
        };
        let token =
            SheetSize::resized_token(&self.document_view.panel_ctx.paper_size, width, height);
        self.set_sheet_paper_token(token);
    }

    /// Returns `None` when the message isn't a panel-control message
    /// (so the caller can fall through to the next dock handler), or
    /// `Some(task)` when handled — the task carries any follow-up work
    /// from a re-entrant `self.update(...)` so it isn't dropped.
    pub(super) fn handle_dock_panel_control_message(
        &mut self,
        panel_msg: &crate::panels::PanelMsg,
    ) -> Option<Task<Message>> {
        let mut follow = Task::none();
        match panel_msg {
            crate::panels::PanelMsg::SetUnit(unit) => {
                self.ui_state.unit = *unit;
                // Typed pitches and lengths were read in the old unit.
                self.document_view.panel_ctx.visible_grid_draft = None;
                self.document_view.panel_ctx.snap_grid_draft = None;
                self.interaction_state.pcb_primitive.drop_drafts();
            }
            crate::panels::PanelMsg::RunErc => {
                follow = self.handle_run_erc();
                self.refresh_panel_ctx();
            }
            crate::panels::PanelMsg::ClearErc => {
                // Drop any in-flight run's result too.
                self.ui_state.erc_run_generation += 1;
                self.ui_state.erc_running = false;
                self.ui_state.erc_violations.clear();
                self.ui_state.erc_epoch = self.document_state.sheet_edit_epoch;
                self.ui_state.erc_violations_by_path.clear();
                self.ui_state.erc_focus_global_index = None;
                self.interaction_state
                    .active_canvas_mut()
                    .erc_markers
                    .clear();
                self.interaction_state
                    .active_canvas_mut()
                    .clear_overlay_cache();
                self.refresh_panel_ctx();
            }
            crate::panels::PanelMsg::RunDrc => {
                follow = self.update(Message::Pcb(PcbMsg::DrcRequested));
            }
            // A Messages link acts on the document its row names.
            crate::panels::PanelMsg::MessageLinkPressed(link) => match link {
                crate::diagnostics::MessageLink::RepairPinJunctions(path) => {
                    self.repair_pin_junctions_at(path);
                }
            },
            // A Properties action button runs its catalog command.
            crate::panels::PanelMsg::CommandButtonPressed(command) => {
                if let Ok(id) = crate::keymap::AppCommandId::new(*command) {
                    let run = crate::menu_bar::MenuMessage::Command(id);
                    follow = self.update(Message::Menu(run));
                }
            }
            crate::panels::PanelMsg::OpenRules => {
                follow = self.update(Message::Project(ProjectMsg::Rules(
                    crate::app::RulesTabMsg::OpenRequested { project: None },
                )));
            }
            crate::panels::PanelMsg::DrcViolationPicked(index) => {
                follow = self.update(Message::Pcb(PcbMsg::DrcViolationPicked(*index)));
            }
            crate::panels::PanelMsg::FocusErcViolation(idx) => {
                follow = self.handle_focus_erc_diagnostic_index(*idx);
            }
            crate::panels::PanelMsg::ErcQuickFix(idx) => {
                follow = self.handle_erc_quick_fix(*idx);
            }
            crate::panels::PanelMsg::ErcNetWaiverSet {
                rule_id,
                net,
                waive,
            } => {
                follow = self.handle_erc_net_waiver_set(rule_id, net, *waive);
            }
            crate::panels::PanelMsg::ErcWaiver(msg) => {
                follow = self.handle_erc_waiver(msg);
            }
            crate::panels::PanelMsg::ErcView(msg) => {
                self.handle_erc_panel_view(msg.clone());
            }
            crate::panels::PanelMsg::MessagesView(msg) => {
                follow = self.handle_messages_panel(msg.clone());
            }
            crate::panels::PanelMsg::WaiverIdentityResolved(name) => {
                self.handle_waiver_identity_resolved(name.clone());
            }
            crate::panels::PanelMsg::ToggleGrid => {
                self.ui_state.grid_visible = !self.ui_state.grid_visible;
                self.interaction_state.active_canvas_mut().clear_bg_cache();
                self.interaction_state.pcb_canvas.clear_bg_cache();
            }
            crate::panels::PanelMsg::ToggleSnap => {
                self.ui_state.snap_enabled = !self.ui_state.snap_enabled;
            }
            crate::panels::PanelMsg::PcbLayers(msg) => {
                // A picked colour closes the chip's colours.
                if matches!(msg, crate::app::PcbViewMsg::LayerColourSet { .. }) {
                    self.document_view.panel_ctx.pcb_layers_ui.picker = None;
                }
                self.apply_pcb_view_event(None, *msg);
            }
            crate::panels::PanelMsg::LayersPanel(msg) => {
                follow = self.handle_layers_panel(msg);
            }
            crate::panels::PanelMsg::NetClass(msg) => {
                self.handle_net_class_message(msg);
            }
            crate::panels::PanelMsg::Projects(msg) => {
                use crate::menu_bar::MenuMessage;
                use crate::panels::ProjectsMsg;
                follow = match msg {
                    // The card's gear runs the tree menu's Project Options
                    // row for that project: the same command, same context.
                    ProjectsMsg::OptionsPressed(id) => {
                        match crate::keymap::AppCommandId::new("open_project_options") {
                            Ok(command) => {
                                let context = crate::app::command::InvocationContext {
                                    origin: None,
                                    project: Some(id.to_string()),
                                };
                                let args = crate::app::command::CommandArgs::in_context(context);
                                self.dispatch_command(&command, args, None)
                            }
                            Err(_) => Task::none(),
                        }
                    }
                    ProjectsMsg::AssetPressed(file) => self.pick_project_asset(file),
                    ProjectsMsg::AddNewPressed => self.open_project_add_new_menu(),
                    ProjectsMsg::NewProjectPressed => {
                        self.update(Message::Menu(MenuMessage::NewProject))
                    }
                    ProjectsMsg::OpenPressed => {
                        self.update(Message::Menu(MenuMessage::OpenProject))
                    }
                    ProjectsMsg::RecentProjectPressed(path) => {
                        self.update(crate::start_screen::recent_message(path))
                    }
                    ProjectsMsg::FilterChanged(_)
                    | ProjectsMsg::FilterCleared
                    | ProjectsMsg::GroupToggled(_)
                    | ProjectsMsg::RecentToggled => {
                        self.document_view.panel_ctx.projects_view.apply(msg);
                        Task::none()
                    }
                };
            }
            crate::panels::PanelMsg::PropertiesTab(index) => {
                self.document_view.panel_ctx.properties_tab = *index;
            }
            crate::panels::PanelMsg::ToggleSection(key) => {
                let key = key.clone();
                if !self.document_view.panel_ctx.collapsed_sections.remove(&key) {
                    self.document_view.panel_ctx.collapsed_sections.insert(key);
                }
            }
            crate::panels::PanelMsg::SetPrePlacementText(text) => {
                if let Some(pre_placement) = &mut self.document_view.panel_ctx.pre_placement {
                    pre_placement.label_text = text.clone();
                }
                // Mirror the edit to whichever ghost is armed so the live
                // preview reflects the user's typed net/port/text name.
                if let Some(g) = &mut self.interaction_state.active_canvas_mut().ghost_label {
                    g.text = text.clone();
                }
                if let Some(g) = &mut self.interaction_state.active_canvas_mut().ghost_symbol {
                    g.value = text.clone();
                }
                if let Some(g) = &mut self.interaction_state.active_canvas_mut().ghost_text {
                    g.text = text.clone();
                }
                self.set_placement_value(text);
            }
            crate::panels::PanelMsg::SetPrePlacementDesignator(text) => {
                if let Some(pre_placement) = &mut self.document_view.panel_ctx.pre_placement {
                    pre_placement.designator = text.clone();
                }
                self.set_placement_designator(text);
            }
            crate::panels::PanelMsg::SetPrePlacementRotation(rotation) => {
                if let Some(pre_placement) = &mut self.document_view.panel_ctx.pre_placement {
                    pre_placement.rotation = *rotation;
                }
                if let Some(g) = &mut self.interaction_state.active_canvas_mut().ghost_label {
                    g.rotation = *rotation;
                }
                if let Some(g) = &mut self.interaction_state.active_canvas_mut().ghost_symbol {
                    g.rotation = *rotation;
                }
                if let Some(g) = &mut self.interaction_state.active_canvas_mut().ghost_text {
                    g.rotation = *rotation;
                }
                self.set_placement_rotation(*rotation);
            }
            crate::panels::PanelMsg::SetPrePlacementFont(font) => {
                if let Some(pp) = &mut self.document_view.panel_ctx.pre_placement {
                    pp.font = font.clone();
                }
            }
            crate::panels::PanelMsg::SetPrePlacementFontSize(pt) => {
                if let Some(pp) = &mut self.document_view.panel_ctx.pre_placement {
                    pp.font_size_pt = *pt;
                }
                let fs_mm = *pt as f64 * signex_types::schematic::SCHEMATIC_PT_TO_MM;
                if let Some(g) = &mut self.interaction_state.active_canvas_mut().ghost_label {
                    g.font_size = fs_mm;
                }
                if let Some(g) = &mut self.interaction_state.active_canvas_mut().ghost_text {
                    g.font_size = fs_mm;
                }
            }
            crate::panels::PanelMsg::TogglePrePlacementBold => {
                if let Some(pp) = &mut self.document_view.panel_ctx.pre_placement {
                    pp.bold = !pp.bold;
                }
            }
            crate::panels::PanelMsg::TogglePrePlacementItalic => {
                if let Some(pp) = &mut self.document_view.panel_ctx.pre_placement {
                    pp.italic = !pp.italic;
                }
            }
            crate::panels::PanelMsg::TogglePrePlacementUnderline => {
                if let Some(pp) = &mut self.document_view.panel_ctx.pre_placement {
                    pp.underline = !pp.underline;
                }
            }
            crate::panels::PanelMsg::SetPrePlacementShapeWidth(w) => {
                if crate::panels::NumericFieldKey::ShapeWidth.accepts(*w)
                    && let Some(pp) = &mut self.document_view.panel_ctx.pre_placement
                {
                    pp.shape_width_mm = *w;
                }
            }
            crate::panels::PanelMsg::SetPrePlacementWireWidth(preset) => {
                if let Some(pp) = &mut self.document_view.panel_ctx.pre_placement {
                    pp.wire_width = *preset;
                }
            }
            crate::panels::PanelMsg::SetPrePlacementWireColor(color) => {
                if let Some(pp) = &mut self.document_view.panel_ctx.pre_placement {
                    pp.wire_color = *color;
                }
                self.document_view.panel_ctx.wire_color_picker =
                    crate::panels::WireColorPicker::Closed;
            }
            crate::panels::PanelMsg::EditWireWidth(wire_id, preset) => {
                self.apply_engine_command(
                    signex_engine::Command::SetWireWidth {
                        wire_id: *wire_id,
                        width_mm: preset.stroke_mm(),
                    },
                    true,
                    true,
                );
            }
            crate::panels::PanelMsg::EditWireColor(wire_id, color) => {
                self.document_view.panel_ctx.wire_color_picker =
                    crate::panels::WireColorPicker::Closed;
                self.apply_engine_command(
                    signex_engine::Command::SetWireColor {
                        wire_id: *wire_id,
                        color: *color,
                    },
                    true,
                    true,
                );
            }
            crate::panels::PanelMsg::EditBusWidth(bus_id, preset) => {
                self.apply_engine_command(
                    signex_engine::Command::SetBusWidth {
                        bus_id: *bus_id,
                        width_mm: preset.stroke_mm(),
                    },
                    true,
                    true,
                );
            }
            crate::panels::PanelMsg::EditBusColor(bus_id, color) => {
                self.document_view.panel_ctx.wire_color_picker =
                    crate::panels::WireColorPicker::Closed;
                self.apply_engine_command(
                    signex_engine::Command::SetBusColor {
                        bus_id: *bus_id,
                        color: *color,
                    },
                    true,
                    true,
                );
            }
            crate::panels::PanelMsg::ToggleWireColorPicker => {
                use crate::panels::WireColorPicker as Picker;
                let ctx = &mut self.document_view.panel_ctx;
                ctx.wire_color_picker = match ctx.wire_color_picker {
                    Picker::Closed => Picker::Palette,
                    Picker::Palette | Picker::Advanced => Picker::Closed,
                };
            }
            crate::panels::PanelMsg::OpenWireColorAdvancedPicker => {
                self.document_view.panel_ctx.wire_color_picker =
                    crate::panels::WireColorPicker::Advanced;
            }
            crate::panels::PanelMsg::Illustration(msg) => {
                let subject = crate::panels::HoverSubject::of(&self.document_view.panel_ctx);
                let hover = &mut self.document_view.panel_ctx.illustration_hover;
                hover.update(subject, msg.clone());
            }
            crate::panels::PanelMsg::CancelWireColorPicker => {
                self.document_view.panel_ctx.wire_color_picker =
                    crate::panels::WireColorPicker::Closed;
            }
            crate::panels::PanelMsg::NumericFieldTyped(key, text) => {
                // Text that is mid-edit (`-`, `1.`, empty) or that the field
                // refuses leaves the stored value alone; the draft keeps
                // what was typed.
                if let Some(value) =
                    crate::numeric_field::parse_field_f64(text).filter(|v| key.accepts(*v))
                {
                    follow = self.update(Message::Dock(crate::dock::DockMessage::Panel(
                        key.committing(value),
                    )));
                }
                // The draft is bound after the commit, to the value the
                // model holds now: a setter's arc angle wrap must not read
                // as an outside change.
                self.document_view.panel_ctx.numeric_draft =
                    self.numeric_field_state(*key).map(|(owner, applied)| {
                        crate::panels::NumericDraft {
                            key: *key,
                            owner,
                            text: text.clone(),
                            applied,
                        }
                    });
            }
            crate::panels::PanelMsg::NumericFieldSubmitted(key) => {
                // Refused text stays in the box, marked, to be fixed.
                let ends_draft = self
                    .document_view
                    .panel_ctx
                    .numeric_draft
                    .as_ref()
                    .is_some_and(|d| d.key == *key && !key.refuses(&d.text));
                if ends_draft {
                    self.document_view.panel_ctx.numeric_draft = None;
                }
            }
            crate::panels::PanelMsg::SetPrePlacementShapeFill(f) => {
                if let Some(pp) = &mut self.document_view.panel_ctx.pre_placement {
                    pp.shape_fill = *f;
                }
            }
            crate::panels::PanelMsg::DrawingFieldTyping(field_id, text) => {
                self.type_drawing_field(*field_id, text);
            }
            crate::panels::PanelMsg::DrawingFieldLeft(field_id) => {
                self.leave_drawing_field(*field_id);
            }
            crate::panels::PanelMsg::UpdateDrawingEdit(edit) => {
                // A colour pick closes the popover it came from.
                if matches!(
                    edit,
                    crate::app::contracts::DrawingFieldEdit::StrokeColor(_)
                ) {
                    self.document_view.panel_ctx.wire_color_picker =
                        crate::panels::WireColorPicker::Closed;
                }
                // Fire the engine-side update only if exactly one
                // drawing is selected — the panel shows post-placement
                // fields only in that case.
                if let Some(uuid) = self.document_view.panel_ctx.selected_uuid.filter(|_| {
                    matches!(
                        self.document_view.panel_ctx.selected_kind,
                        Some(signex_types::schematic::SelectedKind::Drawing)
                    )
                }) {
                    follow = self.update(crate::app::Message::Edit(EditMsg::UpdateDrawingField(
                        uuid, *edit,
                    )));
                }
            }
            crate::panels::PanelMsg::ConfirmPrePlacement => {
                // OK / Enter: resume placement and keep pre_placement so the
                // next click uses the values the user just edited; a typed
                // position places the next object there at once (#2532). A
                // Location field that does not read refuses OK: the form
                // stays up with the field marked, and the pause (what Esc
                // restores) stays too.
                let refused = (self.document_view.panel_ctx.pre_placement.as_ref())
                    .is_some_and(|pp| pp.position.has_invalid());
                if !refused {
                    self.interaction_state.active_canvas_mut().placement_paused = false;
                    self.interaction_state.end_sheet_placement_pause();
                }
                follow = self.place_at_typed_position();
            }
            crate::panels::PanelMsg::PrePlacementPosition(msg) => {
                self.handle_pre_placement_position(msg);
            }
            crate::panels::PanelMsg::SetGridSize(size) => {
                self.ui_state.grid_size_mm = *size;
                self.document_view.panel_ctx.grid_size_mm = *size;
                self.document_view.panel_ctx.snap_grid_draft = None;
                self.interaction_state.active_canvas_mut().clear_bg_cache();
                self.interaction_state.pcb_canvas.clear_bg_cache();
                let size = *size;
                follow = crate::fonts::background_pref_write("grid_size_mm", move || {
                    crate::fonts::write_grid_size_mm_pref(size)
                });
            }
            crate::panels::PanelMsg::SetVisibleGridSize(size) => {
                self.ui_state.visible_grid_mm = *size;
                self.document_view.panel_ctx.visible_grid_mm = *size;
                self.document_view.panel_ctx.visible_grid_draft = None;
                self.interaction_state.active_canvas_mut().clear_bg_cache();
                self.interaction_state.pcb_canvas.clear_bg_cache();
            }
            crate::panels::PanelMsg::ToggleSnapHotspots => {
                self.ui_state.snap_hotspots = !self.ui_state.snap_hotspots;
                self.document_view.panel_ctx.snap_hotspots = self.ui_state.snap_hotspots;
            }
            crate::panels::PanelMsg::SetUiFont(name) => {
                self.ui_state.ui_font_name = name.clone();
                self.document_view.panel_ctx.ui_font_name = name.clone();
                let name = name.clone();
                follow = crate::fonts::background_pref_write("ui_font", move || {
                    crate::fonts::write_ui_font_pref(&name)
                });
            }
            crate::panels::PanelMsg::SetCanvasFont(name) => {
                self.ui_state.canvas_font_name = name.clone();
                self.document_view.panel_ctx.canvas_font_name = name.clone();
                self.interaction_state
                    .active_canvas_mut()
                    .clear_content_cache();
                self.interaction_state
                    .active_canvas_mut()
                    .clear_overlay_cache();
            }
            crate::panels::PanelMsg::SetCanvasFontSize(size) => {
                self.ui_state.canvas_font_size = *size;
                self.document_view.panel_ctx.canvas_font_size = *size;
                self.interaction_state
                    .active_canvas_mut()
                    .clear_content_cache();
                self.interaction_state
                    .active_canvas_mut()
                    .clear_overlay_cache();
            }
            crate::panels::PanelMsg::SetCanvasFontBold(is_bold) => {
                self.ui_state.canvas_font_bold = *is_bold;
                self.document_view.panel_ctx.canvas_font_bold = *is_bold;
                self.interaction_state
                    .active_canvas_mut()
                    .clear_content_cache();
                self.interaction_state
                    .active_canvas_mut()
                    .clear_overlay_cache();
            }
            crate::panels::PanelMsg::SetCanvasFontItalic(is_italic) => {
                self.ui_state.canvas_font_italic = *is_italic;
                self.document_view.panel_ctx.canvas_font_italic = *is_italic;
                self.interaction_state
                    .active_canvas_mut()
                    .clear_content_cache();
                self.interaction_state
                    .active_canvas_mut()
                    .clear_overlay_cache();
            }
            crate::panels::PanelMsg::OpenCanvasFontPopup => {
                self.document_view.panel_ctx.canvas_font_popup_open = true;
            }
            crate::panels::PanelMsg::CloseCanvasFontPopup => {
                self.document_view.panel_ctx.canvas_font_popup_open = false;
            }
            crate::panels::PanelMsg::EditSheetFrame(edit) => {
                self.apply_sheet_frame_edit(*edit);
            }
            crate::panels::PanelMsg::DocumentOptions(msg) => {
                // View state only; a submitted zone count is a frame edit.
                let sheet = self.document_state.active_path.clone();
                let ui = &mut self.document_view.panel_ctx.document_options;
                if let Some(edit) = ui.apply(msg.clone(), sheet) {
                    self.apply_sheet_frame_edit(edit);
                }
            }
            crate::panels::PanelMsg::SetPageFormatMode(mode) => {
                self.document_view.panel_ctx.page_format_mode = *mode;
                self.apply_page_dimensions_to_canvas();
            }
            crate::panels::PanelMsg::SetPaperSize(size) => {
                let token = SheetSize::picked_token(&self.document_view.panel_ctx.paper_size, size);
                self.set_sheet_paper_token(token);
            }
            crate::panels::PanelMsg::SetSheetOrientation(orientation) => {
                let token = SheetSize::reoriented_token(
                    &self.document_view.panel_ctx.paper_size,
                    *orientation,
                );
                self.set_sheet_paper_token(token);
            }
            crate::panels::PanelMsg::TitleBlockTyping(field, text) => {
                if let Some(sheet) = self.document_state.active_path.clone() {
                    self.document_view
                        .drafts
                        .set_title_block(&sheet, *field, text);
                }
                self.refresh_canvas_sheet_frame();
            }
            crate::panels::PanelMsg::CommitTitleBlockField(field) => {
                self.commit_title_block_field(*field);
            }
            crate::panels::PanelMsg::SheetVariables(edit) => {
                self.edit_sheet_variables(edit.clone());
            }
            crate::panels::PanelMsg::SetPageOrigin(origin) => {
                // The Position rows read from the origin: refresh them.
                self.apply_engine_command(
                    signex_engine::Command::SetPageOrigin { origin: *origin },
                    false,
                    true,
                );
            }
            crate::panels::PanelMsg::CustomPaperEdgeTyping(edge, text) => {
                if let Some(sheet) = self.document_state.active_path.clone() {
                    self.document_view
                        .drafts
                        .set_paper_edge(&sheet, *edge, text);
                }
            }
            crate::panels::PanelMsg::CommitCustomPaperEdge(edge) => {
                self.commit_custom_paper_edge(*edge);
            }
            crate::panels::PanelMsg::SetSheetColor(color) => {
                self.apply_engine_command(
                    signex_engine::Command::SetSheetColor {
                        color: color.stored(),
                    },
                    false,
                    false,
                );
            }
            crate::panels::PanelMsg::ToggleSelectionFilter(filter) => {
                follow = self.handle_active_bar_filter_toggle(*filter);
            }
            crate::panels::PanelMsg::ToggleAllSelectionFilters => {
                follow = self.handle_active_bar_all_filters_toggle();
            }
            crate::panels::PanelMsg::AddCustomFilterPreset => {
                follow = self.handle_add_custom_filter_preset();
            }
            crate::panels::PanelMsg::RemoveCustomFilterPreset(idx) => {
                follow = self.handle_remove_custom_filter_preset(*idx);
            }
            crate::panels::PanelMsg::RenameCustomFilterPreset(idx, name) => {
                follow = self.handle_rename_custom_filter_preset(*idx, name.clone());
            }
            crate::panels::PanelMsg::ToggleCustomFilterPresetMember(idx, filter) => {
                follow = self.handle_toggle_custom_filter_preset_member(*idx, *filter);
            }
            crate::panels::PanelMsg::CaptureCustomFilterPreset(idx) => {
                follow = self.handle_capture_custom_filter_preset(*idx);
            }
            crate::panels::PanelMsg::SelectCustomFilterTab(idx) => {
                follow = self.handle_select_custom_filter_tab(*idx);
            }
            crate::panels::PanelMsg::Annotation(msg) => {
                follow = self.handle_annotation_panel(msg.clone());
            }
            crate::panels::PanelMsg::SchFilter(msg) => {
                follow = self.handle_sch_filter(msg.clone());
            }
            _ => return None,
        }

        Some(follow)
    }
}
