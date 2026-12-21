use super::super::super::*;

impl Signex {
    /// The symbol `uuid` in the active schematic, if any.
    fn active_symbol(&self, uuid: uuid::Uuid) -> Option<&signex_types::schematic::Symbol> {
        active_symbol(self, uuid)
    }

    /// Set a label's text from its Properties field as `mark` says: a typed
    /// keystroke, or the commit of the rename.
    fn label_text_edit(&mut self, mark: signex_engine::TextMark, text: String) {
        label_text_edit(self, mark, text)
    }

    /// Commit each label rename typed in Properties whose label no
    /// Properties panel shows any more (another pick, another sheet in
    /// view): iced sends the field no blur for a click on the canvas or a
    /// tab switch (#3529, Caner 2026-12-04). Run by the update loop after
    /// every message, each on its own sheet.
    pub(crate) fn settle_typed_label_renames(&mut self) {
        settle_typed_label_renames(self)
    }

    /// Whether the Properties of the main window, or of an undocked window,
    /// shows label `id` of the sheet at `sheet`, its name field with it.
    fn is_label_shown(&self, sheet: &std::path::Path, id: uuid::Uuid) -> bool {
        is_label_shown(self, sheet, id)
    }

    /// Commit the typed rename of `label` on the sheet at `sheet`, in view or
    /// not, then close it there, whatever the commit did (a locked label, a
    /// read-only sheet), so it is not tried again.
    fn commit_label_rename_on(&mut self, sheet: &std::path::Path, label: uuid::Uuid) {
        commit_label_rename_on(self, sheet, label)
    }

    pub(super) fn handle_dock_property_editor_message(
        &mut self,
        panel_msg: &crate::panels::PanelMsg,
    ) -> bool {
        handle_dock_property_editor_message(self, panel_msg)
    }

    /// Refused Line Width text belongs to the selection it was typed under:
    /// a panel whose selection changed drops it. Run after every message.
    pub(crate) fn drop_line_width_text_of_another_symbol(&mut self) {
        drop_line_width_text_of_another_symbol(self)
    }
}

fn active_symbol(app: &Signex, uuid: uuid::Uuid) -> Option<&signex_types::schematic::Symbol> {
    app.document_state
        .active_engine()?
        .document()
        .symbols
        .iter()
        .find(|s| s.uuid == uuid)
}

fn label_text_edit(app: &mut Signex, mark: signex_engine::TextMark, text: String) {
    app.document_state.mark_text_edit(Some(mark));
    app.apply_engine_command(
        signex_engine::Command::UpdateText {
            target: mark.target(),
            value: text,
        },
        true,
        true,
    );
    app.document_state.mark_text_edit(None);
}

fn settle_typed_label_renames(app: &mut Signex) {
    let owed = app.document_state.typed_labels();
    for (sheet, label) in owed {
        if !app.is_label_shown(&sheet, label) {
            app.commit_label_rename_on(&sheet, label);
        }
    }
}

fn is_label_shown(app: &Signex, sheet: &std::path::Path, id: uuid::Uuid) -> bool {
    let shows = |ctx: &crate::panels::PanelContext| {
        ctx.placed.item.is_some_and(|item| {
            item.uuid == id && item.kind == signex_types::schematic::SelectedKind::Label
        })
    };
    let docs = &app.document_view;
    let main = app.document_state.active_path.as_deref() == Some(sheet);
    (main && shows(&docs.panel_ctx))
        || docs.window_panel_ctx.iter().any(|(window, ctx)| {
            let on_sheet = matches!(
                app.ui_state.windows.get(window),
                Some(crate::app::state::WindowKind::UndockedTab { path, .. }) if path == sheet
            );
            on_sheet && shows(ctx)
        })
}

fn commit_label_rename_on(app: &mut Signex, sheet: &std::path::Path, label: uuid::Uuid) {
    if let Some(text) = app.document_state.label_text_on(sheet, label) {
        let mark = signex_engine::TextMark::Committed(signex_engine::TextTarget::Label(label));
        if app.document_state.edit_path() == Some(sheet) {
            app.label_text_edit(mark, text);
        } else {
            let command = signex_engine::Command::UpdateText {
                target: mark.target(),
                value: text,
            };
            app.document_state.mark_text_edit_on(sheet, Some(mark));
            app.apply_command_to_sheet(sheet, command);
            app.document_state.mark_text_edit_on(sheet, None);
        }
    }
    app.document_state.forget_typed_label_on(sheet);
}

fn handle_dock_property_editor_message(
    app: &mut Signex,
    panel_msg: &crate::panels::PanelMsg,
) -> bool {
    match panel_msg {
        crate::panels::PanelMsg::EditSymbolDesignator(uuid, new_value) => {
            // On a tab opened through a placement, this edits that
            // placement's designator (#1151).
            // A refusal is already in Messages; nothing to apply.
            let commands = app
                .designator_edit_commands(*uuid, new_value.clone())
                .unwrap_or_default();
            app.apply_engine_commands(commands, true, true);
        }
        crate::panels::PanelMsg::EditSymbolValue(uuid, new_value) => {
            app.apply_engine_command(
                signex_engine::Command::UpdateText {
                    target: signex_engine::TextTarget::SymbolValue(*uuid),
                    value: new_value.clone(),
                },
                true,
                true,
            );
        }
        crate::panels::PanelMsg::EditSymbolFootprint(uuid, new_value) => {
            app.apply_engine_command(
                signex_engine::Command::UpdateSymbolFootprint {
                    symbol_id: *uuid,
                    footprint: new_value.clone(),
                },
                true,
                true,
            );
        }
        crate::panels::PanelMsg::ToggleSymbolMirrorX(uuid) => {
            app.apply_engine_command(
                signex_engine::Command::MirrorSelection {
                    items: vec![signex_types::schematic::SelectedItem::new(
                        *uuid,
                        signex_types::schematic::SelectedKind::Symbol,
                    )],
                    axis: signex_engine::MirrorAxis::Vertical,
                    keep_wires: app.ui_state.move_keeps_wires,
                },
                true,
                true,
            );
        }
        crate::panels::PanelMsg::ToggleSymbolMirrorY(uuid) => {
            app.apply_engine_command(
                signex_engine::Command::MirrorSelection {
                    items: vec![signex_types::schematic::SelectedItem::new(
                        *uuid,
                        signex_types::schematic::SelectedKind::Symbol,
                    )],
                    axis: signex_engine::MirrorAxis::Horizontal,
                    keep_wires: app.ui_state.move_keeps_wires,
                },
                true,
                true,
            );
        }
        crate::panels::PanelMsg::ToggleSymbolLocked(uuid) => {
            if let Some(locked) = app.active_symbol(*uuid).map(|s| s.locked) {
                app.apply_engine_command(
                    signex_engine::Command::SetSymbolLocked {
                        symbol_id: *uuid,
                        locked: !locked,
                    },
                    true,
                    true,
                );
            }
        }
        crate::panels::PanelMsg::ToggleItemLocked(item) => {
            // The typed timing source lands first, as its own step, so
            // the lock never strands it as a refused draft (#3579).
            app.commit_active_timing_drafts();
            let locked = app
                .document_state
                .active_engine()
                .and_then(|engine| engine.item_locked(item));
            if let Some(locked) = locked {
                app.apply_engine_command(
                    signex_engine::Command::SetItemLocked {
                        item: *item,
                        locked: !locked,
                    },
                    true,
                    true,
                );
            }
        }
        crate::panels::PanelMsg::ToggleSymbolDnp(uuid) => {
            if let Some(dnp) = app.active_symbol(*uuid).map(|s| s.dnp) {
                app.apply_engine_command(
                    signex_engine::Command::SetSymbolDnp {
                        symbol_id: *uuid,
                        dnp: !dnp,
                    },
                    true,
                    true,
                );
            }
        }
        crate::panels::PanelMsg::SymbolBodyStylePicked(uuid, body_style) => {
            // A refusal (a wired pin would move) is logged by the
            // gateway, so it reaches the Messages panel.
            app.apply_engine_command(
                signex_engine::Command::SetSymbolBodyStyle {
                    symbol_id: *uuid,
                    body_style: *body_style,
                },
                true,
                true,
            );
        }
        crate::panels::PanelMsg::EditPowerPortStyle {
            symbol_id,
            new_lib_id,
            rotation_degrees,
        } => {
            app.apply_engine_commands(
                signex_engine::restyle_power_port(*symbol_id, new_lib_id, *rotation_degrees),
                true,
                true,
            );
        }
        crate::panels::PanelMsg::EditSymbolValueFontSizePt(uuid, pt) => {
            app.apply_engine_command(
                signex_engine::Command::UpdateSymbolTextSize {
                    symbol_id: *uuid,
                    field: signex_engine::SymbolTextField::Value,
                    font_size_mm: (*pt as f64) * signex_types::schematic::SCHEMATIC_PT_TO_MM,
                },
                true,
                true,
            );
        }
        crate::panels::PanelMsg::EditLabelText(uuid, new_text) => {
            // One message per key: the keystrokes are one typing run and
            // move no net parameter; Enter or leaving the field commits
            // the rename (#3529, Caner 2026-12-04).
            let target = signex_engine::TextTarget::Label(*uuid);
            app.label_text_edit(signex_engine::TextMark::Typed(target), new_text.clone());
        }
        crate::panels::PanelMsg::LabelTextLeft(uuid) => {
            // The commit moves the net parameters once, from the name
            // before the typing to this one.
            if let Some(text) = app.document_state.edit_label_text(*uuid) {
                let target = signex_engine::TextTarget::Label(*uuid);
                app.label_text_edit(signex_engine::TextMark::Committed(target), text);
            }
        }
        crate::panels::PanelMsg::EditBlanket(uuid, edit) => {
            app.blanket_panel_edited(*uuid, edit);
        }
        crate::panels::PanelMsg::Directive(event) => {
            app.directive_panel_event(event);
        }
        crate::panels::PanelMsg::PortNetParams(event) => {
            app.port_net_params_event(event);
        }
        crate::panels::PanelMsg::EditNoErcRules(uuid, edit) => {
            app.edit_no_erc_rules(*uuid, edit);
        }
        crate::panels::PanelMsg::EditTextFontFamily(target, family) => {
            app.apply_engine_command(
                signex_engine::Command::SetTextFontFamily {
                    target: *target,
                    font_family: family.clone(),
                },
                true,
                true,
            );
            app.report_missing_fonts_for_active_document();
        }
        crate::panels::PanelMsg::SetDocumentFontFamily(family) => {
            app.apply_engine_command(
                signex_engine::Command::SetDocumentFontFamily {
                    font_family: family.clone(),
                },
                true,
                true,
            );
            app.report_missing_fonts_for_active_document();
        }
        crate::panels::PanelMsg::EditLabelJustifyH(uuid, h) => {
            app.apply_engine_command(
                signex_engine::Command::UpdateLabelProps {
                    label_id: *uuid,
                    font_size_mm: None,
                    justify: Some(*h),
                    rotation_degrees: None,
                },
                true,
                true,
            );
        }
        crate::panels::PanelMsg::EditLabelDirection(uuid, deg, h) => {
            app.apply_engine_command(
                signex_engine::Command::UpdateLabelProps {
                    label_id: *uuid,
                    font_size_mm: None,
                    justify: Some(*h),
                    rotation_degrees: Some(*deg),
                },
                true,
                true,
            );
        }
        crate::panels::PanelMsg::EditLabelFontSizePt(uuid, pt) => {
            let mm = (*pt as f64) * signex_types::schematic::SCHEMATIC_PT_TO_MM;
            app.apply_engine_command(
                signex_engine::Command::UpdateLabelProps {
                    label_id: *uuid,
                    font_size_mm: Some(mm),
                    justify: None,
                    rotation_degrees: None,
                },
                true,
                true,
            );
        }
        crate::panels::PanelMsg::ToggleChildSheetBorderPicker(_) => {
            let was_open = app.document_view.panel_ctx.child_sheet_border_picker_open;
            app.document_view.panel_ctx.child_sheet_border_picker_open = !was_open;
            app.document_view.panel_ctx.child_sheet_fill_picker_open = false;
            app.document_view.panel_ctx.child_sheet_border_advanced_open = false;
            app.document_view.panel_ctx.child_sheet_fill_advanced_open = false;
        }
        crate::panels::PanelMsg::ToggleChildSheetFillPicker(_) => {
            let was_open = app.document_view.panel_ctx.child_sheet_fill_picker_open;
            app.document_view.panel_ctx.child_sheet_fill_picker_open = !was_open;
            app.document_view.panel_ctx.child_sheet_border_picker_open = false;
            app.document_view.panel_ctx.child_sheet_border_advanced_open = false;
            app.document_view.panel_ctx.child_sheet_fill_advanced_open = false;
        }
        crate::panels::PanelMsg::OpenChildSheetAdvancedPicker(_uuid, is_border) => {
            if *is_border {
                app.document_view.panel_ctx.child_sheet_border_advanced_open = true;
                app.document_view.panel_ctx.child_sheet_fill_advanced_open = false;
            } else {
                app.document_view.panel_ctx.child_sheet_fill_advanced_open = true;
                app.document_view.panel_ctx.child_sheet_border_advanced_open = false;
            }
        }
        crate::panels::PanelMsg::CancelChildSheetColorPicker => {
            app.document_view.panel_ctx.child_sheet_border_picker_open = false;
            app.document_view.panel_ctx.child_sheet_fill_picker_open = false;
            app.document_view.panel_ctx.child_sheet_border_advanced_open = false;
            app.document_view.panel_ctx.child_sheet_fill_advanced_open = false;
        }
        crate::panels::PanelMsg::EditChildSheetBorderColor(uuid, color) => {
            let stroke = iced_color_to_stroke(*color);
            app.document_view.panel_ctx.child_sheet_border_picker_open = false;
            app.document_view.panel_ctx.child_sheet_border_advanced_open = false;
            app.apply_engine_command(
                signex_engine::Command::UpdateChildSheetStyle {
                    sheet_id: *uuid,
                    stroke_width: None,
                    stroke_color: Some(Some(stroke)),
                    fill_color: None,
                },
                true,
                true,
            );
        }
        crate::panels::PanelMsg::EditChildSheetFillColor(uuid, color) => {
            let stroke = iced_color_to_stroke(*color);
            app.document_view.panel_ctx.child_sheet_fill_picker_open = false;
            app.document_view.panel_ctx.child_sheet_fill_advanced_open = false;
            app.apply_engine_command(
                signex_engine::Command::UpdateChildSheetStyle {
                    sheet_id: *uuid,
                    stroke_width: None,
                    stroke_color: None,
                    fill_color: Some(Some(stroke)),
                },
                true,
                true,
            );
        }
        crate::panels::PanelMsg::ChildSheetStrokeWidthTyping(_uuid, value) => {
            app.document_view.panel_ctx.child_sheet_stroke_width_buf = Some(value.clone());
            app.document_view.line_width_draft_selection =
                app.document_view.panel_ctx.selected_uuid;
        }
        crate::panels::PanelMsg::CommitChildSheetStrokeWidth(uuid) => {
            // Refused text stays in the box to be fixed (#2767).
            let typed = app
                .document_view
                .panel_ctx
                .child_sheet_stroke_width_buf
                .as_deref()
                .and_then(crate::numeric_field::typed_line_width);
            if let Some(width) = typed {
                app.document_view.panel_ctx.child_sheet_stroke_width_buf = None;
                app.apply_engine_command(
                    signex_engine::Command::UpdateChildSheetStyle {
                        sheet_id: *uuid,
                        stroke_width: Some(width),
                        stroke_color: None,
                        fill_color: None,
                    },
                    true,
                    true,
                );
            }
        }
        crate::panels::PanelMsg::ChildSheetNameTyping(uuid, text) => {
            app.type_child_sheet_name(*uuid, text);
        }
        crate::panels::PanelMsg::ChildSheetFileTyping(uuid, text) => {
            app.type_child_sheet_file(*uuid, text);
        }
        crate::panels::PanelMsg::CommitChildSheetName(uuid) => {
            app.commit_child_sheet_name(*uuid);
        }
        crate::panels::PanelMsg::CommitChildSheetFile(uuid) => {
            app.commit_child_sheet_file(*uuid);
        }
        crate::panels::PanelMsg::ResetChildSheetStyle(uuid) => {
            app.document_view.panel_ctx.child_sheet_border_picker_open = false;
            app.document_view.panel_ctx.child_sheet_fill_picker_open = false;
            app.document_view.panel_ctx.child_sheet_border_advanced_open = false;
            app.document_view.panel_ctx.child_sheet_fill_advanced_open = false;
            app.document_view.panel_ctx.child_sheet_stroke_width_buf = None;
            app.apply_engine_command(
                signex_engine::Command::UpdateChildSheetStyle {
                    sheet_id: *uuid,
                    stroke_width: Some(0.0),
                    stroke_color: Some(None),
                    fill_color: Some(None),
                },
                true,
                true,
            );
        }
        _ => return false,
    }

    true
}

fn drop_line_width_text_of_another_symbol(app: &mut Signex) {
    let docs = &mut app.document_view;
    let typed_under = docs.line_width_draft_selection;
    let panels = std::iter::once(&mut docs.panel_ctx).chain(docs.window_panel_ctx.values_mut());
    for ctx in panels {
        if ctx.child_sheet_stroke_width_buf.is_some() && ctx.selected_uuid != typed_under {
            ctx.child_sheet_stroke_width_buf = None;
        }
    }
}

fn iced_color_to_stroke(c: iced::Color) -> signex_types::schematic::StrokeColor {
    signex_types::schematic::StrokeColor {
        r: (c.r.clamp(0.0, 1.0) * 255.0).round() as u8,
        g: (c.g.clamp(0.0, 1.0) * 255.0).round() as u8,
        b: (c.b.clamp(0.0, 1.0) * 255.0).round() as u8,
        a: (c.a.clamp(0.0, 1.0) * 255.0).round() as u8,
    }
}
