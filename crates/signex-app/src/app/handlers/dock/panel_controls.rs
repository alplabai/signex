use iced::Task;
use signex_types::schematic::SheetSize;

use super::super::super::*;
use super::row_edit::row_edit;
use crate::app::command::RunShown;
use crate::app::sheet_in_view::engine_in_view;

impl Signex {
    /// Push the effective paper dimensions from PanelContext into the canvas so
    /// the background / grid track Page Options changes immediately. Also
    /// called from the document-load path so an opened sheet's stored paper
    /// size drives the drawn sheet, not the previous tab's leftovers.
    pub(crate) fn apply_page_dimensions_to_canvas(&mut self) {
        apply_page_dimensions_to_canvas(self)
    }

    /// Store `token` as the active sheet's `paper_size`. The write is an
    /// engine command, so it persists with the document and undoes like any
    /// other edit; an unchanged token records nothing. Undo and redo redraw
    /// the page through the mutation gateway. The Position rows show Y from
    /// the paper height under a Lower Left origin, so they are refreshed.
    fn set_sheet_paper_token(&mut self, token: String) {
        set_sheet_paper_token(self, token)
    }

    /// Apply one Page Options frame change (border, title block, zone
    /// counts) to the engine's settings, not the panel's copy, so two edits
    /// in one frame both land. One undo step.
    pub(super) fn apply_sheet_frame_edit(&mut self, edit: crate::panels::SheetFrameEdit) {
        apply_sheet_frame_edit(self, edit)
    }

    /// Write the active sheet's draft for `field` as one undoable edit
    /// (#1080). Other fields' drafts, and other sheets', stay as they are;
    /// surrounding whitespace is trimmed, and an empty value clears the field.
    pub(crate) fn commit_title_block_field(&mut self, field: crate::panels::TitleBlockField) {
        commit_title_block_field(self, field)
    }

    /// Commit every pending title-block draft, so what the canvas shows is
    /// what a save, an export or a print writes (#2027). Drafts of the active
    /// sheet go through the usual undoable edit; another sheet's are written to
    /// its own engine and mark it modified.
    pub(crate) fn commit_pending_title_block_drafts(&mut self) {
        commit_pending_title_block_drafts(self)
    }

    /// [`Self::commit_pending_title_block_drafts`] for the drafts of the
    /// sheets `matches` picks only; the rest stay pending.
    pub(crate) fn commit_title_block_drafts_where(
        &mut self,
        matches: impl Fn(&std::path::Path) -> bool,
    ) {
        commit_title_block_drafts_where(self, matches)
    }

    /// Every sheet a draft is pending on: a title-block field, a sheet
    /// variable, typed note text, a zone value or a drawing value still being
    /// typed.
    pub(crate) fn sheets_with_pending_drafts(&self) -> Vec<std::path::PathBuf> {
        sheets_with_pending_drafts(self)
    }

    /// Every sheet a typed draft waits on: a title-block field, a sheet
    /// variable, note text, a zone value or a timing diagram's source typed
    /// without Enter. `refused_too` counts a timing source its sheet refused.
    fn sheets_with_typed_drafts(&self, refused_too: bool) -> Vec<std::path::PathBuf> {
        sheets_with_typed_drafts(self, refused_too)
    }

    /// Whether a typed draft waits on an open sheet: unsaved work that
    /// File ▸ Save All commits and writes (#3222). A timing source its sheet
    /// refused is left out: Save All cannot write it, and the quit asks
    /// about it instead (#3579).
    pub(crate) fn has_typed_sheet_draft(&self) -> bool {
        has_typed_sheet_draft(self)
    }

    /// Commit the pending drafts (title-block fields, sheet variables, typed
    /// note text, a drawing value being typed) of the document `anchor` and
    /// of the other sheets of its project: the scope of an export or a
    /// project close. Another project's drafts stay pending.
    pub(crate) fn commit_drafts_in_scope_of(&mut self, anchor: Option<&std::path::Path>) {
        commit_drafts_in_scope_of(self, anchor)
    }

    /// One pending sheet edit (a title-block field, a sheet variable) on an
    /// open sheet that is not the active one, through the same guards as an
    /// edit of the active one: a read-only sheet refuses it (and says so in
    /// Messages), engine warnings are reported, and the sheet is marked
    /// modified with its parked view dropped.
    pub(super) fn apply_command_to_sheet(
        &mut self,
        sheet: &std::path::Path,
        command: signex_engine::Command,
    ) {
        apply_command_to_sheet(self, sheet, command)
    }

    /// Write the active sheet's custom width/height draft as one undoable
    /// `SetPaperSize`. Refused text changes nothing and stays in the box
    /// (#2792); an empty box or a lone `-` shows the stored edge again.
    pub(crate) fn commit_custom_paper_edge(&mut self, edge: crate::panels::PaperEdge) {
        commit_custom_paper_edge(self, edge)
    }

    /// Returns `None` when the message isn't a panel-control message
    /// (so the caller can fall through to the next dock handler), or
    /// `Some(task)` when handled — the task carries any follow-up work
    /// from a re-entrant `self.update(...)` so it isn't dropped.
    pub(super) fn handle_dock_panel_control_message(
        &mut self,
        panel_msg: &crate::panels::PanelMsg,
    ) -> Option<Task<Message>> {
        handle_dock_panel_control_message(self, panel_msg)
    }
}

fn apply_page_dimensions_to_canvas(app: &mut Signex) {
    let ctx = &app.document_view.panel_ctx;
    let (w, h) = crate::panels::paper_dimensions(&ctx.paper_size);
    let sheet_frame = app.sheet_frame_for_active(w, h);
    let canvas = app.interaction_state.active_canvas_mut();
    canvas.paper_width_mm = w;
    canvas.paper_height_mm = h;
    canvas.sheet_frame = sheet_frame;
    canvas.clear_bg_cache();
}

fn set_sheet_paper_token(app: &mut Signex, token: String) {
    app.document_view.panel_ctx.paper_size = token.clone();
    app.apply_page_dimensions_to_canvas();
    row_edit(
        app,
        RunShown::ONE_EDIT_OVERLAY_KEPT,
        vec![signex_engine::Command::SetPaperSize { paper_size: token }],
    );
}

fn apply_sheet_frame_edit(app: &mut Signex, edit: crate::panels::SheetFrameEdit) {
    if let Some(engine) = engine_in_view(app) {
        let settings = edit.apply(engine.document().frame);
        row_edit(
            app,
            RunShown::PLACED,
            vec![signex_engine::Command::SetSheetFrame { settings }],
        );
    }
}

fn commit_title_block_field(app: &mut Signex, field: crate::panels::TitleBlockField) {
    let Some(sheet) = app.sheet_in_view().map(std::path::Path::to_path_buf) else {
        return;
    };
    let Some(draft) = app.document_view.drafts.take_title_block(&sheet, field) else {
        return;
    };
    row_edit(
        app,
        RunShown::PLACED,
        vec![signex_engine::Command::SetTitleBlockField {
            key: field.key().to_string(),
            value: draft.text.trim().to_string(),
        }],
    );
}

fn commit_pending_title_block_drafts(app: &mut Signex) {
    app.commit_title_block_drafts_where(|_| true);
}

fn commit_title_block_drafts_where(app: &mut Signex, matches: impl Fn(&std::path::Path) -> bool) {
    // A drawing value still being typed is written with the sheet (#2768).
    app.commit_live_drawing_edit_where(&matches);
    let picked = app.document_view.drafts.take_title_blocks_where(&matches);
    let active = app.sheet_in_view().map(std::path::Path::to_path_buf);
    let (mine, others): (Vec<_>, Vec<_>) = picked
        .into_iter()
        .partition(|d| Some(&d.sheet) == active.as_ref());
    for draft in others {
        app.apply_command_to_sheet(
            &draft.sheet,
            signex_engine::Command::SetTitleBlockField {
                key: draft.field.key().to_string(),
                value: draft.text.trim().to_string(),
            },
        );
    }
    for draft in mine {
        row_edit(
            app,
            RunShown::PLACED,
            vec![signex_engine::Command::SetTitleBlockField {
                key: draft.field.key().to_string(),
                value: draft.text.trim().to_string(),
            }],
        );
    }
    // Sheet-variable values typed but not entered commit with them (#1987).
    app.commit_sheet_variable_drafts_where(&matches);
    // So is text typed into a note's Text box.
    app.commit_note_drafts_where(&matches);
    app.commit_zone_drafts_where(&matches);
    // And a timing diagram's Source draft, one undo step (#3522 W5).
    app.commit_timing_drafts_where(&matches);
}

fn sheets_with_pending_drafts(app: &Signex) -> Vec<std::path::PathBuf> {
    (app.sheets_with_typed_drafts(true).into_iter())
        .chain((app.document_view.live_drawing_edit.iter()).map(|live| live.path.clone()))
        .collect()
}

fn sheets_with_typed_drafts(app: &Signex, refused_too: bool) -> Vec<std::path::PathBuf> {
    let drafts = &app.document_view.drafts;
    let timing = if refused_too {
        app.timing_draft_sheets()
    } else {
        app.writable_timing_draft_sheets()
    };
    (drafts.title_block_sheets().into_iter())
        .chain(drafts.sheet_variable_sheets())
        .chain(app.typed_note_sheets())
        .chain(app.zone_draft_sheets())
        .chain(timing)
        .collect()
}

fn has_typed_sheet_draft(app: &Signex) -> bool {
    (app.sheets_with_typed_drafts(false).iter())
        .any(|sheet| app.document_state.engines.contains_key(sheet))
}

fn commit_drafts_in_scope_of(app: &mut Signex, anchor: Option<&std::path::Path>) {
    let Some(anchor) = anchor else {
        return;
    };
    let project = app.document_state.document_project(anchor).map(|p| p.id);
    let owned: Vec<std::path::PathBuf> = app
        .sheets_with_pending_drafts()
        .into_iter()
        .filter(|sheet| {
            sheet == anchor
                || project.is_some_and(|id| {
                    app.document_state
                        .document_project(sheet)
                        .is_some_and(|p| p.id == id)
                })
        })
        .collect();
    app.commit_title_block_drafts_where(|sheet| owned.iter().any(|p| p == sheet));
}

fn apply_command_to_sheet(
    app: &mut Signex,
    sheet: &std::path::Path,
    command: signex_engine::Command,
) {
    if app.refuse_if_read_only_at(sheet).is_some() {
        return;
    }
    let Some(engine) = app.document_state.engines.get_mut(sheet) else {
        crate::diagnostics::log_warning(format!(
            "A pending edit of {} was dropped: the sheet is no longer open.",
            sheet.display()
        ));
        return;
    };
    let result = engine.execute(command);
    Signex::report_engine_warnings(engine, &app.ui_state.i18n);
    match result {
        Ok(result) if result.changed => {
            // Recorded in the sheet's history: undo back to the save
            // point clears the mark.
            app.document_state.mark_history_edit_dirty(sheet);
        }
        Ok(_) => {}
        Err(error) => crate::diagnostics::log_warning(format!(
            "A pending edit on {} could not be applied: {error}",
            sheet.display()
        )),
    }
}

fn commit_custom_paper_edge(app: &mut Signex, edge: crate::panels::PaperEdge) {
    let Some(sheet) = app.sheet_in_view().map(std::path::Path::to_path_buf) else {
        return;
    };
    let Some(text) = app.document_view.drafts.paper_edge_text(&sheet, edge) else {
        return;
    };
    // `parse_field_f64` reports a `nan` / `inf` to Messages.
    let typed = crate::numeric_field::parse_field_f64(&text).and(crate::panels::typed_mm(&text));
    if crate::numeric_field::text_refused(&text, typed.is_some()) {
        return;
    }
    let _ = app.document_view.drafts.take_paper_edge(&sheet, edge);
    let Some(mm) = typed else {
        return;
    };
    let (width, height) = match edge {
        crate::panels::PaperEdge::Width => (Some(mm), None),
        crate::panels::PaperEdge::Height => (None, Some(mm)),
    };
    let token = SheetSize::resized_token(&app.document_view.panel_ctx.paper_size, width, height);
    app.set_sheet_paper_token(token);
}

fn handle_dock_panel_control_message(
    app: &mut Signex,
    panel_msg: &crate::panels::PanelMsg,
) -> Option<Task<Message>> {
    let mut follow = Task::none();
    match panel_msg {
        crate::panels::PanelMsg::SetUnit(unit) => {
            follow = app.set_unit(*unit);
            // Typed pitches and lengths were read in the old unit.
            app.document_view.panel_ctx.visible_grid_draft = None;
            app.document_view.panel_ctx.snap_grid_draft = None;
            app.interaction_state.pcb_primitive.drop_drafts();
        }
        crate::panels::PanelMsg::RunErc => {
            follow = app.handle_run_erc();
            app.refresh_panel_ctx();
        }
        crate::panels::PanelMsg::ClearErc => {
            // Drop any in-flight run's result, and live ERC's owed wait and
            // check out too.
            app.document_state.clear_erc_results();
            app.ui_state.live_erc.clear();
            app.ui_state.erc_focus_global_index = None;
            // Every canvas and the Harness panel in view, then the panels.
            app.refresh_erc_views();
            app.refresh_panel_ctx();
        }
        crate::panels::PanelMsg::RunDrc => {
            follow = app.update(Message::Pcb(PcbMsg::DrcRequested));
        }
        // A Messages link acts on the document its row names.
        crate::panels::PanelMsg::MessageLinkPressed(link) => match link {
            crate::diagnostics::MessageLink::RepairPinJunctions(path) => {
                app.repair_pin_junctions_at(path);
            }
            // The row sends its actions (`MissingFontActed`); the bare
            // link reads as Show texts.
            crate::diagnostics::MessageLink::MissingFont { document, family } => {
                app.show_font_texts(document, family);
            }
        },
        crate::panels::PanelMsg::MissingFontActed {
            document,
            family,
            action,
        } => follow = app.act_on_missing_font(document, family, action),
        crate::panels::PanelMsg::ProjectFontAddRequested => {
            let document = app.sheet_in_view().map(std::path::Path::to_path_buf);
            follow = app.pick_project_font_for(document.as_deref());
        }
        crate::panels::PanelMsg::ProjectFontAddInstalledRequested { family } => {
            let document = app.sheet_in_view().map(std::path::Path::to_path_buf);
            follow = app.add_installed_font_for(document.as_deref(), family);
        }
        crate::panels::PanelMsg::InstalledFontPickerRequested => {
            let document = app.sheet_in_view().map(std::path::Path::to_path_buf);
            follow = app.pick_installed_font_for(document.as_deref());
        }
        crate::panels::PanelMsg::ProjectFontsManageRequested => {
            let document = app.sheet_in_view().map(std::path::Path::to_path_buf);
            follow = app.open_project_fonts_for(document.as_deref());
        }
        // A Properties action button runs its catalog command.
        crate::panels::PanelMsg::CommandButtonPressed(command) => {
            if let Ok(id) = crate::keymap::AppCommandId::new(*command) {
                let run = crate::menu_bar::MenuMessage::Command(id);
                follow = app.update(Message::Menu(run));
            }
        }
        crate::panels::PanelMsg::OpenRules => {
            follow = app.update(Message::Project(ProjectMsg::Rules(
                crate::app::RulesTabMsg::OpenRequested { project: None },
            )));
        }
        crate::panels::PanelMsg::DrcViolationPicked(index) => {
            follow = app.update(Message::Pcb(PcbMsg::DrcViolationPicked(*index)));
        }
        crate::panels::PanelMsg::FocusErcViolation(idx) => {
            follow = app.handle_focus_erc_diagnostic_index(*idx);
        }
        crate::panels::PanelMsg::ErcQuickFix(idx) => {
            follow = app.handle_erc_quick_fix(*idx);
        }
        crate::panels::PanelMsg::ErcNetWaiverSet {
            rule_id,
            net,
            waive,
        } => {
            follow = app.handle_erc_net_waiver_set(rule_id, net, *waive);
        }
        crate::panels::PanelMsg::ErcWaiver(msg) => {
            follow = app.handle_erc_waiver(msg);
        }
        crate::panels::PanelMsg::ErcView(msg) => {
            app.handle_erc_panel_view(msg.clone());
        }
        crate::panels::PanelMsg::MessagesView(msg) => {
            follow = app.handle_messages_panel(msg.clone());
        }
        crate::panels::PanelMsg::WaiverIdentityResolved(name) => {
            app.handle_waiver_identity_resolved(name.clone());
        }
        crate::panels::PanelMsg::ToggleGrid => {
            app.ui_state.grid_visible = !app.ui_state.grid_visible;
            app.interaction_state.active_canvas_mut().clear_bg_cache();
            app.interaction_state.pcb_canvas.clear_bg_cache();
            app.repaint_footprint_backdrops();
        }
        crate::panels::PanelMsg::ToggleSnap => {
            app.ui_state.snap_enabled = !app.ui_state.snap_enabled;
        }
        crate::panels::PanelMsg::PcbLayers(msg) => {
            // A picked colour closes the chip's colours.
            if matches!(msg, crate::app::PcbViewMsg::LayerColourSet { .. }) {
                app.document_view.panel_ctx.pcb_layers_ui.picker = None;
            }
            app.apply_pcb_view_event(None, *msg);
        }
        crate::panels::PanelMsg::LayersPanel(msg) => {
            follow = app.handle_layers_panel(msg);
        }
        crate::panels::PanelMsg::NetClass(msg) => {
            app.handle_net_class_message(msg);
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
                                from_view: false,
                            };
                            let args = crate::app::command::CommandArgs::in_context(context);
                            app.dispatch_command(&command, args, None)
                        }
                        Err(_) => Task::none(),
                    }
                }
                ProjectsMsg::AssetPressed(file) => app.pick_project_asset(file),
                ProjectsMsg::AddNewPressed => app.open_project_add_new_menu(),
                ProjectsMsg::NewProjectPressed => {
                    app.update(Message::Menu(MenuMessage::NewProject))
                }
                ProjectsMsg::OpenPressed => app.update(Message::Menu(MenuMessage::OpenProject)),
                ProjectsMsg::RecentProjectPressed(path) => {
                    app.update(crate::start_screen::recent_message(path))
                }
                ProjectsMsg::FilterChanged(_)
                | ProjectsMsg::FilterCleared
                | ProjectsMsg::GroupToggled(_)
                | ProjectsMsg::RecentToggled => {
                    app.document_view.panel_ctx.projects_view.apply(msg);
                    Task::none()
                }
            };
        }
        crate::panels::PanelMsg::PropertiesTab(index) => {
            app.document_view.panel_ctx.properties_tab = *index;
        }
        crate::panels::PanelMsg::ToggleSection(key) => {
            let key = key.clone();
            if !app.document_view.panel_ctx.collapsed_sections.remove(&key) {
                app.document_view.panel_ctx.collapsed_sections.insert(key);
            }
        }
        crate::panels::PanelMsg::SetPrePlacementText(text) => {
            if let Some(pre_placement) = &mut app.document_view.panel_ctx.pre_placement {
                pre_placement.label_text = text.clone();
            }
            // Mirror the edit to whichever ghost is armed so the live
            // preview reflects the user's typed net/port/text name.
            if let Some(g) = &mut app.interaction_state.active_canvas_mut().ghost_label {
                g.text = text.clone();
            }
            if let Some(g) = &mut app.interaction_state.active_canvas_mut().ghost_symbol {
                g.value = text.clone();
            }
            if let Some(g) = &mut app.interaction_state.active_canvas_mut().ghost_text {
                g.text = text.clone();
            }
            app.set_placement_value(text);
        }
        crate::panels::PanelMsg::SetPrePlacementDesignator(text) => {
            if let Some(pre_placement) = &mut app.document_view.panel_ctx.pre_placement {
                pre_placement.designator = text.clone();
            }
            app.set_placement_designator(text);
        }
        crate::panels::PanelMsg::SetPrePlacementRotation(rotation) => {
            if let Some(pre_placement) = &mut app.document_view.panel_ctx.pre_placement {
                pre_placement.rotation = *rotation;
            }
            if let Some(g) = &mut app.interaction_state.active_canvas_mut().ghost_label {
                g.rotation = *rotation;
            }
            if let Some(g) = &mut app.interaction_state.active_canvas_mut().ghost_symbol {
                g.rotation = *rotation;
            }
            if let Some(g) = &mut app.interaction_state.active_canvas_mut().ghost_text {
                g.rotation = *rotation;
            }
            app.set_placement_rotation(*rotation);
        }
        crate::panels::PanelMsg::SetPrePlacementFont(font) => {
            if let Some(pp) = &mut app.document_view.panel_ctx.pre_placement {
                pp.font = font.clone();
            }
            // The ghost shows the family the click will store (#3482).
            let family = app.document_state.placed_font_family_from_form(font);
            let canvas = app.interaction_state.active_canvas_mut();
            if let Some(g) = &mut canvas.ghost_label {
                g.font_family = family.clone();
            }
            if let Some(g) = &mut canvas.ghost_text {
                g.font_family = family;
            }
        }
        crate::panels::PanelMsg::SetPrePlacementFontSize(pt) => {
            if let Some(pp) = &mut app.document_view.panel_ctx.pre_placement {
                pp.font_size_pt = *pt;
            }
            let fs_mm = *pt as f64 * signex_types::schematic::SCHEMATIC_PT_TO_MM;
            if let Some(g) = &mut app.interaction_state.active_canvas_mut().ghost_label {
                g.font_size = fs_mm;
            }
            if let Some(g) = &mut app.interaction_state.active_canvas_mut().ghost_text {
                g.font_size = fs_mm;
            }
        }
        crate::panels::PanelMsg::TogglePrePlacementBold => {
            if let Some(pp) = &mut app.document_view.panel_ctx.pre_placement {
                pp.bold = !pp.bold;
            }
        }
        crate::panels::PanelMsg::TogglePrePlacementItalic => {
            if let Some(pp) = &mut app.document_view.panel_ctx.pre_placement {
                pp.italic = !pp.italic;
            }
        }
        crate::panels::PanelMsg::TogglePrePlacementUnderline => {
            if let Some(pp) = &mut app.document_view.panel_ctx.pre_placement {
                pp.underline = !pp.underline;
            }
        }
        crate::panels::PanelMsg::SetPrePlacementShapeWidth(w) => {
            if crate::panels::NumericFieldKey::ShapeWidth.accepts(*w)
                && let Some(pp) = &mut app.document_view.panel_ctx.pre_placement
            {
                pp.shape_width_mm = *w;
            }
        }
        crate::panels::PanelMsg::SetPrePlacementWireWidth(preset) => {
            if let Some(pp) = &mut app.document_view.panel_ctx.pre_placement {
                pp.wire_width = *preset;
            }
        }
        crate::panels::PanelMsg::SetPrePlacementWireColor(color) => {
            if let Some(pp) = &mut app.document_view.panel_ctx.pre_placement {
                pp.wire_color = *color;
            }
            app.document_view.panel_ctx.wire_color_picker = crate::panels::WireColorPicker::Closed;
        }
        crate::panels::PanelMsg::EditWireWidth(wire_id, preset) => {
            row_edit(
                app,
                RunShown::ONE_EDIT,
                vec![signex_engine::Command::SetWireWidth {
                    wire_id: *wire_id,
                    width_mm: preset.stroke_mm(),
                }],
            );
        }
        crate::panels::PanelMsg::EditWireColor(wire_id, color) => {
            app.document_view.panel_ctx.wire_color_picker = crate::panels::WireColorPicker::Closed;
            row_edit(
                app,
                RunShown::ONE_EDIT,
                vec![signex_engine::Command::SetWireColor {
                    wire_id: *wire_id,
                    color: *color,
                }],
            );
        }
        crate::panels::PanelMsg::EditBusWidth(bus_id, preset) => {
            row_edit(
                app,
                RunShown::ONE_EDIT,
                vec![signex_engine::Command::SetBusWidth {
                    bus_id: *bus_id,
                    width_mm: preset.stroke_mm(),
                }],
            );
        }
        crate::panels::PanelMsg::EditBusColor(bus_id, color) => {
            app.document_view.panel_ctx.wire_color_picker = crate::panels::WireColorPicker::Closed;
            row_edit(
                app,
                RunShown::ONE_EDIT,
                vec![signex_engine::Command::SetBusColor {
                    bus_id: *bus_id,
                    color: *color,
                }],
            );
        }
        crate::panels::PanelMsg::ToggleWireColorPicker => {
            use crate::panels::WireColorPicker as Picker;
            let ctx = &mut app.document_view.panel_ctx;
            ctx.wire_color_picker = match ctx.wire_color_picker {
                Picker::Closed => Picker::Palette,
                Picker::Palette | Picker::Advanced => Picker::Closed,
            };
        }
        crate::panels::PanelMsg::OpenWireColorAdvancedPicker => {
            app.document_view.panel_ctx.wire_color_picker =
                crate::panels::WireColorPicker::Advanced;
        }
        crate::panels::PanelMsg::Illustration(msg) => {
            let subject = crate::panels::HoverSubject::of(&app.document_view.panel_ctx);
            let hover = &mut app.document_view.panel_ctx.illustration_hover;
            hover.update(subject, msg.clone());
        }
        crate::panels::PanelMsg::CancelWireColorPicker => {
            app.document_view.panel_ctx.wire_color_picker = crate::panels::WireColorPicker::Closed;
        }
        crate::panels::PanelMsg::NumericFieldTyped(key, text) => {
            // Text that is mid-edit (`-`, `1.`, empty) or that the field
            // refuses leaves the stored value alone; the draft keeps
            // what was typed.
            if let Some(value) =
                crate::numeric_field::parse_field_f64(text).filter(|v| key.accepts(*v))
            {
                follow = app.update(Message::Dock(crate::dock::DockMessage::Panel(
                    key.committing(value),
                )));
            }
            // The draft is bound after the commit, to the value the
            // model holds now: a setter's arc angle wrap must not read
            // as an outside change.
            app.document_view.panel_ctx.numeric_draft =
                app.numeric_field_state(*key)
                    .map(|(owner, applied)| crate::panels::NumericDraft {
                        key: *key,
                        owner,
                        text: text.clone(),
                        applied,
                    });
        }
        crate::panels::PanelMsg::NumericFieldSubmitted(key) => {
            // Refused text stays in the box, marked, to be fixed.
            let ends_draft = app
                .document_view
                .panel_ctx
                .numeric_draft
                .as_ref()
                .is_some_and(|d| d.key == *key && !key.refuses(&d.text));
            if ends_draft {
                app.document_view.panel_ctx.numeric_draft = None;
            }
        }
        crate::panels::PanelMsg::SetPrePlacementShapeFill(f) => {
            if let Some(pp) = &mut app.document_view.panel_ctx.pre_placement {
                pp.shape_fill = *f;
            }
        }
        crate::panels::PanelMsg::DrawingFieldTyping(field_id, text) => {
            app.type_drawing_field(*field_id, text);
        }
        crate::panels::PanelMsg::DrawingFieldLeft(field_id) => {
            app.leave_drawing_field(*field_id);
        }
        crate::panels::PanelMsg::UpdateDrawingEdit(edit) => {
            // A colour pick closes the popover it came from.
            if matches!(
                edit,
                crate::app::contracts::DrawingFieldEdit::StrokeColor(_)
            ) {
                app.document_view.panel_ctx.wire_color_picker =
                    crate::panels::WireColorPicker::Closed;
            }
            // Fire the engine-side update only if exactly one
            // drawing is selected — the panel shows post-placement
            // fields only in that case.
            if let Some(uuid) = app.document_view.panel_ctx.selected_uuid.filter(|_| {
                matches!(
                    app.document_view.panel_ctx.selected_kind,
                    Some(signex_types::schematic::SelectedKind::Drawing)
                )
            }) {
                follow = app.update(crate::app::Message::Edit(EditMsg::UpdateDrawingField(
                    uuid, *edit,
                )));
            }
        }
        crate::panels::PanelMsg::ConfirmPrePlacement => {
            // OK / Enter (#2532, #2640): see `confirm_pre_placement`.
            follow = app.confirm_pre_placement();
        }
        crate::panels::PanelMsg::PrePlacementPosition(msg) => {
            app.handle_pre_placement_position(msg);
        }
        crate::panels::PanelMsg::SetGridSize(size) => {
            app.ui_state.grid_size_mm = *size;
            app.document_view.panel_ctx.grid_size_mm = *size;
            app.document_view.panel_ctx.snap_grid_draft = None;
            app.interaction_state.active_canvas_mut().clear_bg_cache();
            app.interaction_state.pcb_canvas.clear_bg_cache();
            let size = *size;
            follow = crate::fonts::background_pref_write("grid_size_mm", move || {
                crate::fonts::write_grid_size_mm_pref(size)
            });
        }
        crate::panels::PanelMsg::SetVisibleGridSize(size) => {
            app.ui_state.visible_grid_mm = *size;
            app.document_view.panel_ctx.visible_grid_mm = *size;
            app.document_view.panel_ctx.visible_grid_draft = None;
            app.interaction_state.active_canvas_mut().clear_bg_cache();
            app.interaction_state.pcb_canvas.clear_bg_cache();
        }
        crate::panels::PanelMsg::ToggleSnapHotspots => {
            app.ui_state.snap_hotspots = !app.ui_state.snap_hotspots;
            app.document_view.panel_ctx.snap_hotspots = app.ui_state.snap_hotspots;
        }
        crate::panels::PanelMsg::SetUiFont(name) => {
            app.ui_state.ui_font_name = name.clone();
            app.document_view.panel_ctx.ui_font_name = name.clone();
            let name = name.clone();
            follow = crate::fonts::background_pref_write("ui_font", move || {
                crate::fonts::write_ui_font_pref(&name)
            });
        }
        crate::panels::PanelMsg::EditSheetFrame(edit) => {
            app.apply_sheet_frame_edit(*edit);
        }
        crate::panels::PanelMsg::DocumentOptions(msg) => {
            // View state only; a submitted zone count is a frame edit.
            let sheet = app.sheet_in_view().map(std::path::Path::to_path_buf);
            let ui = &mut app.document_view.panel_ctx.document_options;
            if let Some(edit) = ui.apply(msg.clone(), sheet) {
                app.apply_sheet_frame_edit(edit);
            }
        }
        crate::panels::PanelMsg::PageTemplate(msg) => {
            // A pick is one engine edit: `app/sheet_templates/pick.rs`.
            follow = app.handle_page_template(msg.clone());
        }
        crate::panels::PanelMsg::SetPageFormatMode(mode) => {
            // Stored in the sheet, so it is saved and undoes (#3482).
            app.document_view.panel_ctx.page_format_mode = *mode;
            row_edit(
                app,
                RunShown::PLACED,
                vec![signex_engine::Command::SetPageFormat { format: *mode }],
            );
            app.apply_page_dimensions_to_canvas();
        }
        crate::panels::PanelMsg::SetPaperSize(size) => {
            let token = SheetSize::picked_token(&app.document_view.panel_ctx.paper_size, size);
            app.set_sheet_paper_token(token);
        }
        crate::panels::PanelMsg::SetSheetOrientation(orientation) => {
            let token =
                SheetSize::reoriented_token(&app.document_view.panel_ctx.paper_size, *orientation);
            app.set_sheet_paper_token(token);
        }
        crate::panels::PanelMsg::TitleBlockTyping(field, text) => {
            if let Some(sheet) = app.sheet_in_view().map(std::path::Path::to_path_buf) {
                app.document_view
                    .drafts
                    .set_title_block(&sheet, *field, text);
            }
            app.refresh_canvas_sheet_frame();
        }
        crate::panels::PanelMsg::CommitTitleBlockField(field) => {
            app.commit_title_block_field(*field);
        }
        crate::panels::PanelMsg::SheetVariables(edit) => {
            app.edit_sheet_variables(edit.clone());
        }
        crate::panels::PanelMsg::SetPageOrigin(origin) => {
            // The Position rows read from the origin: refresh them.
            row_edit(
                app,
                RunShown::ONE_EDIT_OVERLAY_KEPT,
                vec![signex_engine::Command::SetPageOrigin { origin: *origin }],
            );
        }
        crate::panels::PanelMsg::CustomPaperEdgeTyping(edge, text) => {
            if let Some(sheet) = app.sheet_in_view().map(std::path::Path::to_path_buf) {
                app.document_view.drafts.set_paper_edge(&sheet, *edge, text);
            }
        }
        crate::panels::PanelMsg::CommitCustomPaperEdge(edge) => {
            app.commit_custom_paper_edge(*edge);
        }
        crate::panels::PanelMsg::SetSheetColor(color) => {
            row_edit(
                app,
                RunShown::PLACED,
                vec![signex_engine::Command::SetSheetColor {
                    color: color.stored(),
                }],
            );
        }
        crate::panels::PanelMsg::ToggleSelectionFilter(filter) => {
            follow = app.handle_active_bar_filter_toggle(*filter);
        }
        crate::panels::PanelMsg::ToggleAllSelectionFilters => {
            follow = app.handle_active_bar_all_filters_toggle();
        }
        crate::panels::PanelMsg::AddCustomFilterPreset => {
            follow = app.handle_add_custom_filter_preset();
        }
        crate::panels::PanelMsg::RemoveCustomFilterPreset(idx) => {
            follow = app.handle_remove_custom_filter_preset(*idx);
        }
        crate::panels::PanelMsg::RenameCustomFilterPreset(idx, name) => {
            follow = app.handle_rename_custom_filter_preset(*idx, name.clone());
        }
        crate::panels::PanelMsg::ToggleCustomFilterPresetMember(idx, filter) => {
            follow = app.handle_toggle_custom_filter_preset_member(*idx, *filter);
        }
        crate::panels::PanelMsg::CaptureCustomFilterPreset(idx) => {
            follow = app.handle_capture_custom_filter_preset(*idx);
        }
        crate::panels::PanelMsg::SelectCustomFilterTab(idx) => {
            follow = app.handle_select_custom_filter_tab(*idx);
        }
        crate::panels::PanelMsg::Annotation(msg) => {
            follow = app.handle_annotation_panel(msg.clone());
        }
        crate::panels::PanelMsg::SchFilter(msg) => {
            follow = app.handle_sch_filter(msg.clone());
        }
        _ => return None,
    }

    Some(follow)
}
