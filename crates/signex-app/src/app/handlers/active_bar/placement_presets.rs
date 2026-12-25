use iced::Task;

use super::super::super::*;

impl Signex {
    pub(super) fn handle_active_bar_placement_preset(
        &mut self,
        action: crate::active_bar::ActiveBarAction,
    ) -> Task<Message> {
        handle_active_bar_placement_preset(self, action)
    }

    fn set_pending_power_port(&mut self, net_name: &str, lib_id: &str) -> Task<Message> {
        set_pending_power_port(self, net_name, lib_id)
    }
}

fn handle_active_bar_placement_preset(
    app: &mut Signex,
    action: crate::active_bar::ActiveBarAction,
) -> Task<Message> {
    use crate::active_bar::ActiveBarAction;

    // Follow-up task from any re-entrant tool-select / power-port arm
    // (each `self.update(...)` returns a `finish_update` task that must
    // be propagated, not dropped). Only one match arm runs, so a single
    // slot suffices.
    let mut follow = Task::none();
    match action {
        ActiveBarAction::PlacePowerGND => {
            follow = app.set_pending_power_port("GND", "power:GND");
        }
        ActiveBarAction::PlacePowerVCC => {
            follow = app.set_pending_power_port("VCC", "power:VCC");
        }
        ActiveBarAction::PlacePowerPlus12 => {
            follow = app.set_pending_power_port("+12V", "power:+12V");
        }
        ActiveBarAction::PlacePowerPlus5 => {
            follow = app.set_pending_power_port("+5V", "power:+5V");
        }
        ActiveBarAction::PlacePowerMinus5 => {
            follow = app.set_pending_power_port("-5V", "power:-5V");
        }
        // Styled ports carry the style keyword the built-in power renderer
        // recognizes. They must never use `power:PWR_FLAG`: a flag does not
        // name a net, so a styled port with that lib_id would stop merging
        // by value in the netlist and ERC.
        ActiveBarAction::PlacePowerArrow => {
            follow = app.set_pending_power_port("PWR", "power:arrow");
        }
        ActiveBarAction::PlacePowerWave => {
            follow = app.set_pending_power_port("PWR", "power:wave");
        }
        ActiveBarAction::PlacePowerBar => {
            follow = app.set_pending_power_port("PWR", "power:bar");
        }
        ActiveBarAction::PlacePowerCircle => {
            follow = app.set_pending_power_port("PWR", "power:circle");
        }
        ActiveBarAction::PlacePowerSignalGND => {
            follow = app.set_pending_power_port("GNDREF", "power:GNDREF");
        }
        ActiveBarAction::PlacePowerEarth => {
            follow = app.set_pending_power_port("Earth", "power:Earth");
        }
        ActiveBarAction::PlacePowerChassis => {
            follow = app.set_pending_power_port("Chassis", "power:Chassis");
        }
        ActiveBarAction::PlacePort => {
            follow = app.update(Message::Tool(ToolMessage::SelectTool(Tool::Label)));
            app.interaction_state.pending_port = Some((
                signex_types::schematic::LabelType::Global,
                crate::app::handlers::canvas::GLOBAL_PORT_SHAPE.to_string(),
            ));
            app.interaction_state.active_canvas_mut().ghost_label =
                Some(signex_types::schematic::Label {
                    shape: crate::app::handlers::canvas::GLOBAL_PORT_SHAPE.to_string(),
                    justify: signex_types::schematic::HAlign::Left,
                    justify_v: signex_types::schematic::VAlign::Bottom,
                    ..signex_types::schematic::Label::new(
                        "PORT",
                        signex_types::schematic::Point::new(0.0, 0.0),
                        signex_types::schematic::LabelType::Global,
                    )
                });
        }
        ActiveBarAction::PlaceOffSheetConnector => {
            follow = app.update(Message::Tool(ToolMessage::SelectTool(Tool::Label)));
            app.interaction_state.pending_port = Some((
                signex_types::schematic::LabelType::Hierarchical,
                String::new(),
            ));
            app.interaction_state.active_canvas_mut().ghost_label =
                Some(signex_types::schematic::Label {
                    justify: signex_types::schematic::HAlign::Left,
                    justify_v: signex_types::schematic::VAlign::Bottom,
                    ..signex_types::schematic::Label::new(
                        "SHEET",
                        signex_types::schematic::Point::new(0.0, 0.0),
                        signex_types::schematic::LabelType::Hierarchical,
                    )
                });
        }
        ActiveBarAction::PlaceBusEntry => {
            follow = app.update(Message::Tool(ToolMessage::SelectTool(Tool::BusEntry)));
            app.interaction_state.pending_power = None;
        }
        ActiveBarAction::PlaceJunction => {
            follow = app.update(Message::Tool(ToolMessage::SelectTool(Tool::Junction)));
        }
        ActiveBarAction::PlaceNoERC => {
            follow = app.update(Message::Tool(ToolMessage::SelectTool(Tool::NoErcDirective)));
        }
        // #2420: the directive tools, each its own tool.
        ActiveBarAction::PlaceBlanket => {
            follow = app.update(Message::Tool(ToolMessage::SelectTool(Tool::Blanket)));
        }
        ActiveBarAction::PlaceCompileMask => {
            follow = app.update(Message::Tool(ToolMessage::SelectTool(Tool::CompileMask)));
        }
        ActiveBarAction::PlaceDiffPair => {
            follow = app.update(Message::Tool(ToolMessage::SelectTool(Tool::DiffPair)));
        }
        // #1280: the harness tools, each its own tool.
        ActiveBarAction::PlaceSignalHarness => {
            follow = app.update(Message::Tool(ToolMessage::SelectTool(Tool::HarnessWire)));
        }
        ActiveBarAction::PlaceHarnessConnector => {
            follow = app.update(Message::Tool(ToolMessage::SelectTool(
                Tool::HarnessConnector,
            )));
        }
        ActiveBarAction::PlaceHarnessEntry => {
            follow = app.update(Message::Tool(ToolMessage::SelectTool(Tool::HarnessEntry)));
        }
        // #1489: one click on a wire places the Net Parameters flag.
        ActiveBarAction::PlaceParameterSet => {
            follow = app.update(Message::Tool(ToolMessage::SelectTool(Tool::NetParameters)));
        }
        // Sheet symbol has its own tool: a hierarchical sheet, not a
        // plain rectangle.
        ActiveBarAction::PlaceSheetSymbol => {
            follow = app.update(Message::Tool(ToolMessage::SelectTool(Tool::Sheet)));
        }
        // #3511: pick a device sheet of an open library; Place arms
        // `Tool::DeviceSheet` with it on the cursor.
        ActiveBarAction::PlaceDeviceSheetSymbol => {
            follow = app.update(crate::app::DeviceSheetMsg::Requested.into());
        }
        // Sheet entry has its own tool: one click on a sheet symbol's
        // border places an entry.
        ActiveBarAction::PlaceSheetEntry => {
            follow = app.update(Message::Tool(ToolMessage::SelectTool(Tool::SheetEntry)));
        }
        // #3512: a reuse block is a snippet. The picker opens; the picked
        // snippet follows the cursor and a click places it.
        ActiveBarAction::PlaceReuseBlock => {
            follow = app.open_reuse_block_picker();
        }
        // Arc — dedicated 3-click tool.
        ActiveBarAction::DrawArc => {
            follow = app.update(Message::Tool(ToolMessage::SelectTool(Tool::Arc)));
        }
        // Polygon — click-by-click freeform.
        ActiveBarAction::DrawPolygon => {
            follow = app.update(Message::Tool(ToolMessage::SelectTool(Tool::Polyline)));
        }
        // #1267, #1300: their own tools.
        ActiveBarAction::DrawBezier => {
            follow = app.update(Message::Tool(ToolMessage::SelectTool(Tool::Bezier)));
        }
        ActiveBarAction::DrawEllipse => {
            follow = app.update(Message::Tool(ToolMessage::SelectTool(Tool::Ellipse)));
        }
        ActiveBarAction::DrawEllipticalArc => {
            follow = app.update(Message::Tool(ToolMessage::SelectTool(Tool::EllipticalArc)));
        }
        ActiveBarAction::DrawRoundRectangle => {
            follow = app.update(Message::Tool(ToolMessage::SelectTool(Tool::RoundRectangle)));
        }
        ActiveBarAction::DrawTable => {
            follow = app.update(Message::Tool(ToolMessage::SelectTool(Tool::Table)));
        }
        // #1116: ask for the image file; the image lands on the cursor.
        ActiveBarAction::PlaceGraphic => {
            follow = app.update(crate::app::ImagesMsg::PlaceRequested.into());
        }
        ActiveBarAction::PlaceLinearDimension => {
            follow = app.update(Message::Tool(ToolMessage::SelectTool(
                Tool::LinearDimension,
            )));
        }
        ActiveBarAction::PlaceAlignedDimension => {
            follow = app.update(Message::Tool(ToolMessage::SelectTool(
                Tool::AlignedDimension,
            )));
        }
        // Net-color palette — arms pending_net_color so the next
        // canvas click on a wire floods its whole net with the
        // selected colour. Colours stay in app state only; nothing
        // is written back to the .standard_sch so Standard round-trips
        // unchanged.
        ActiveBarAction::NetColorBlue
        | ActiveBarAction::NetColorLightGreen
        | ActiveBarAction::NetColorLightBlue
        | ActiveBarAction::NetColorRed
        | ActiveBarAction::NetColorFuchsia
        | ActiveBarAction::NetColorYellow
        | ActiveBarAction::NetColorDarkGreen => {
            // Exactly the swatch the menu row shows.
            let c = crate::active_bar::net_color_rgb(&action).unwrap_or((0xFF, 0xFF, 0xFF));
            app.cancel_placement_session();
            app.ui_state.pending_net_color = Some(signex_types::theme::Color {
                r: c.0,
                g: c.1,
                b: c.2,
                a: 255,
            });
            // Sync to canvas so mouse_interaction can show a pen
            // cursor while armed.
            app.interaction_state.active_canvas_mut().pending_net_color =
                app.ui_state.pending_net_color;
            crate::diagnostics::log_info("Net-color armed — click a wire to flood its net");
        }
        ActiveBarAction::NetColorCustom => {
            // Open the custom colour picker modal. Pre-seed the
            // draft from whatever is currently armed so reopening
            // the picker after a custom pick doesn't reset it.
            let seed = app
                .ui_state
                .pending_net_color
                .filter(|c| c.a != 0)
                .map(|c| iced::Color::from_rgb8(c.r, c.g, c.b))
                .unwrap_or(crate::app::state::NET_COLOR_SEED);
            app.ui_state.net_color_custom.draft = seed;
            // The pen, not a palette row's net.
            app.ui_state.net_color_custom.net = None;
            app.ui_state.net_color_custom.sheet = None;
            app.ui_state.net_color_custom.hex = None;
            app.ui_state.net_color_custom.show = true;
        }
        ActiveBarAction::ClearNetColor => {
            // Arm "clear one" — next click removes the override on
            // the wires of the clicked net.
            app.ui_state.pending_net_color = None;
            app.interaction_state.active_canvas_mut().pending_net_color = None;
            // A distinct armed state: use a sentinel color (alpha 0)
            // to mean "clear mode". Simpler than a second enum — we
            // still read pending_net_color at click time.
            app.cancel_placement_session();
            app.ui_state.pending_net_color = Some(signex_types::theme::Color {
                r: 0,
                g: 0,
                b: 0,
                a: 0,
            });
            app.interaction_state.active_canvas_mut().pending_net_color =
                app.ui_state.pending_net_color;
            crate::diagnostics::log_info("Click a wire to clear its net-color override");
        }
        ActiveBarAction::ClearAllNetColors => {
            app.run_clear_all_net_colors(None);
        }
        _ => {}
    }

    follow
}

fn set_pending_power_port(app: &mut Signex, net_name: &str, lib_id: &str) -> Task<Message> {
    // Go through the normal tool-switch path first so previous ghosts
    // and tool_preview get cleaned up; then override tool_preview to
    // the specific power-port name and arm the ghost_symbol.
    let task = app.update(Message::Tool(ToolMessage::SelectTool(Tool::Component)));
    app.interaction_state.pending_power = Some((net_name.to_string(), lib_id.to_string()));
    app.interaction_state.active_canvas_mut().tool_preview = Some(net_name.to_string());
    // Live preview: build a ghost power-port symbol that follows the
    // cursor so the user sees the actual shape (bars / bar / triangle)
    // before committing to a click.
    app.interaction_state.active_canvas_mut().ghost_symbol =
        Some(signex_types::schematic::Symbol {
            unknown_columns: Default::default(),
            unknown: Default::default(),
            uuid: uuid::Uuid::now_v7(),
            lib_id: lib_id.to_string(),
            body_ref: String::new(),
            reference: String::new(),
            value: net_name.to_string(),
            footprint: String::new(),
            datasheet: String::new(),
            position: signex_types::schematic::Point::new(0.0, 0.0),
            rotation: 0.0,
            mirror_x: false,
            mirror_y: false,
            unit: 1,
            body_style: Default::default(),
            is_power: true,
            ref_text: None,
            val_text: None,
            field_texts: Vec::new(),
            fields_autoplaced: false,
            fields_user_placed: false,
            dnp: false,
            in_bom: true,
            on_board: true,
            exclude_from_sim: false,
            locked: false,
            net_tie: false,
            fields: std::collections::HashMap::new(),
            custom_properties: Vec::new(),
            pin_uuids: std::collections::HashMap::new(),
            instances: Vec::new(),
            library_id: None,
            row_id: None,
            library_version: String::new(),
            library_stamp: None,
        });
    task
}
