//! The Properties snapshot of a selected Net Parameters directive or Net
//! Blanket (#1281, #1489), and its events: an edit keeps the typed text as a draft
//! while it is typed, a net row's hover lights that net on the sheet, and a
//! hover on the illustration or a linked row lights the other side.

use std::sync::Arc;

use signex_types::schematic::{SchDirective, SelectedKind};

use super::super::super::*;
use super::place_directive::{outline_value, pour_priority};
use crate::app::state::commands::directives::parse_value;
use crate::panels::{
    BlanketEdit, DirectivePanel, DirectivePanelMsg, DraftField, NetParametersEdit, NetRule,
    OutlineField,
};

/// The draft a typed edit leaves, `None` for a pick or a checkbox.
fn blanket_draft(edit: &BlanketEdit) -> Option<(DraftField, String)> {
    match edit {
        BlanketEdit::TrackWidth(text) => Some((DraftField::TrackWidth, text.clone())),
        BlanketEdit::Outline(field, text) => Some((DraftField::Outline(*field), text.clone())),
        BlanketEdit::PourPriority(text) => Some((DraftField::PourPriority, text.clone())),
        _ => None,
    }
}

/// Whether `field` refuses typed `text`: nothing was applied, and the box
/// keeps the text and shows it is invalid (#2767).
fn draft_refused(field: DraftField, text: &str) -> bool {
    match field {
        DraftField::Rule(_) | DraftField::TrackWidth => parse_value(text).is_err(),
        DraftField::Outline(side) => outline_value(side, text).is_none(),
        DraftField::PourPriority => pour_priority(text).is_none(),
    }
}

/// Whether the draft still stands: it is refused text, or it reads as what is
/// stored. A value changed by anything else (an undo, a command) drops it.
fn draft_still_true(
    directive: &SchDirective,
    page: (signex_types::schematic::PageOrigin, f64),
    draft: &(DraftField, String),
) -> bool {
    let (field, text) = draft;
    let stored = match (field, directive) {
        (DraftField::Rule(rule), SchDirective::NetParameters { rules, .. }) => match rule {
            NetRule::Width => rules.width_mm,
            NetRule::Clearance => rules.clearance_mm,
            NetRule::ViaDiameter => rules.via_diameter_mm,
            NetRule::ViaHole => rules.via_hole_mm,
            NetRule::Current => rules.current_a,
        },
        (DraftField::TrackWidth, SchDirective::Blanket { track_width, .. }) => *track_width,
        (DraftField::Outline(f), SchDirective::Blanket { start, end, .. }) => Some(match f {
            OutlineField::X => start.x,
            OutlineField::Y => page.0.map_y(start.y, page.1),
            OutlineField::Width => (end.x - start.x).abs(),
            OutlineField::Height => (end.y - start.y).abs(),
        }),
        (DraftField::PourPriority, SchDirective::Blanket { board_pour, .. }) => {
            board_pour.as_ref().map(|p| f64::from(p.priority))
        }
        _ => return false,
    };
    if draft_refused(*field, text) {
        return true;
    }
    let typed = match field {
        DraftField::Outline(_) => text.trim().parse::<f64>().ok(),
        DraftField::Rule(_) | DraftField::TrackWidth => parse_value(text).ok().flatten(),
        DraftField::PourPriority => pour_priority(text).map(f64::from),
    };
    typed == stored
}

impl Signex {
    /// Rebuild the directive Properties snapshot from the selection: the one
    /// selected Net Parameters directive or Net Blanket of the sheet in view,
    /// keeping its hover and a draft that still stands.
    pub(crate) fn refresh_directive_panel(&mut self) {
        refresh_directive_panel(self)
    }

    /// A Net Blanket edit from its Properties.
    pub(crate) fn blanket_panel_edited(&mut self, id: uuid::Uuid, edit: &BlanketEdit) {
        blanket_panel_edited(self, id, edit)
    }

    /// An event of a directive's Properties.
    pub(crate) fn directive_panel_event(&mut self, event: &DirectivePanelMsg) {
        directive_panel_event(self, event)
    }

    /// Light the net of a hovered Net Blanket row on the sheet in view, or
    /// put back the net highlight the Net Inspector owns when it is left.
    fn directive_net_row_hovered(&mut self, name: Option<String>) {
        directive_net_row_hovered(self, name)
    }
}

fn refresh_directive_panel(app: &mut Signex) {
    let previous = app.document_view.panel_ctx.directive_panel.take();
    let selected = &app.interaction_state.active_canvas().selected;
    let [item] = selected.as_slice() else {
        return;
    };
    if item.kind != SelectedKind::Directive {
        return;
    }
    let id = item.uuid;
    let Some(path) = app.document_state.active_path.clone() else {
        return;
    };
    let Some(engine) = app.document_state.engines.get(&path) else {
        return;
    };
    let (net_classes, diff_pair_classes) = app
        .document_state
        .document_project(&path)
        .map(|project| {
            (
                project
                    .data
                    .net_classes
                    .iter()
                    .map(|c| c.name.clone())
                    .collect(),
                project
                    .data
                    .schematic_design
                    .diff_pair_classes
                    .iter()
                    .map(|c| c.name.clone())
                    .collect(),
            )
        })
        .unwrap_or_default();
    let sheet_name = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let Some(mut panel) = DirectivePanel::build(
        engine.document(),
        id,
        &sheet_name,
        net_classes,
        diff_pair_classes,
    ) else {
        return;
    };
    if let Some(old) = previous.filter(|old| old.directive.uuid() == id) {
        panel.hover = old.hover;
        panel.hovered_net = old.hovered_net;
        panel.color_picker = old.color_picker;
        panel.fill_picker = old.fill_picker;
        panel.draft = old
            .draft
            .filter(|draft| draft_still_true(&panel.directive, panel.page, draft));
        panel.draft_refused = panel
            .draft
            .as_ref()
            .is_some_and(|(field, text)| draft_refused(*field, text));
    }
    app.document_view.panel_ctx.directive_panel = Some(Box::new(panel));
}

fn blanket_panel_edited(app: &mut Signex, id: uuid::Uuid, edit: &BlanketEdit) {
    if let Some(panel) = app.document_view.panel_ctx.directive_panel.as_mut() {
        panel.draft = blanket_draft(edit);
    }
    app.edit_blanket_field(id, edit);
    app.refresh_directive_panel();
}

fn directive_panel_event(app: &mut Signex, event: &DirectivePanelMsg) {
    match event {
        DirectivePanelMsg::NetParametersEdited(id, edit) => {
            if let Some(panel) = app.document_view.panel_ctx.directive_panel.as_mut() {
                panel.draft = match edit {
                    NetParametersEdit::Rule(rule, text) => {
                        Some((DraftField::Rule(*rule), text.clone()))
                    }
                    _ => None,
                };
            }
            app.edit_net_parameters_field(*id, edit);
            app.refresh_directive_panel();
        }
        DirectivePanelMsg::NetRowHovered(name) => app.directive_net_row_hovered(name.clone()),
        DirectivePanelMsg::Illustration(m) => {
            if let Some(panel) = app.document_view.panel_ctx.directive_panel.as_mut() {
                panel.hover.update(m.clone());
            }
        }
        DirectivePanelMsg::DisplayPicked(id, display) => {
            app.edit_directive_display(*id, *display);
            app.refresh_directive_panel();
        }
        DirectivePanelMsg::ColorPicked(id, rgba) => {
            set_color_picker(app, |_| None);
            let color = rgba.map(|[r, g, b, a]| signex_types::theme::Color::new(r, g, b, a));
            app.edit_directive_color(*id, color);
            app.refresh_directive_panel();
        }
        DirectivePanelMsg::ColorPaletteToggled => {
            set_color_picker(app, |open| open.is_none().then_some(false));
        }
        DirectivePanelMsg::ColorAdvancedOpened => set_color_picker(app, |_| Some(true)),
        DirectivePanelMsg::ColorPickerCancelled => set_color_picker(app, |_| None),
        DirectivePanelMsg::DirectionPicked(id, way) => {
            app.edit_directive_direction(*id, *way);
            app.refresh_directive_panel();
        }
        DirectivePanelMsg::FillPicked(id, rgba) => {
            set_fill_picker(app, |_| None);
            let fill = rgba.map(|[r, g, b, a]| signex_types::theme::Color::new(r, g, b, a));
            app.edit_blanket_fill(*id, fill);
            app.refresh_directive_panel();
        }
        DirectivePanelMsg::FillPaletteToggled => {
            set_fill_picker(app, |open| open.is_none().then_some(false));
        }
        DirectivePanelMsg::FillAdvancedOpened => set_fill_picker(app, |_| Some(true)),
        DirectivePanelMsg::LineStylePicked(id, style) => {
            app.edit_blanket_line_style(*id, *style);
            app.refresh_directive_panel();
        }
    }
}

/// Open, switch or close the directive panel's colour picker; the fill
/// picker closes, so one popover is up at a time.
fn set_color_picker(app: &mut Signex, to: impl FnOnce(Option<bool>) -> Option<bool>) {
    if let Some(panel) = app.document_view.panel_ctx.directive_panel.as_mut() {
        panel.color_picker = to(panel.color_picker);
        panel.fill_picker = None;
    }
}

/// Open, switch or close a Net Blanket's fill picker (#4423); the colour
/// picker closes.
fn set_fill_picker(app: &mut Signex, to: impl FnOnce(Option<bool>) -> Option<bool>) {
    if let Some(panel) = app.document_view.panel_ctx.directive_panel.as_mut() {
        panel.fill_picker = to(panel.fill_picker);
        panel.color_picker = None;
    }
}

fn directive_net_row_hovered(app: &mut Signex, name: Option<String>) {
    let elements = app
        .document_view
        .panel_ctx
        .directive_panel
        .as_mut()
        .and_then(|panel| {
            panel.hovered_net = name.clone();
            let name = name.as_deref()?;
            panel.nets.iter().find(|n| n.name == name).map(|n| {
                n.elements
                    .iter()
                    .copied()
                    .collect::<std::collections::HashSet<_>>()
            })
        });
    match elements {
        Some(set) => app
            .interaction_state
            .canvas
            .set_net_highlight(Some(Arc::new(set))),
        None => app.sync_net_highlight_to_canvases(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use signex_types::schematic::{BlanketPour, PageOrigin, Point};

    fn blanket(track_width: Option<f64>) -> SchDirective {
        SchDirective::Blanket {
            uuid: uuid::Uuid::from_u128(1),
            start: Point::new(10.0, 20.0),
            end: Point::new(60.0, 50.0),
            net_class: None,
            erc_exclusions: Vec::new(),
            track_width,
            pour: BlanketPour::Normal,
            include_edge_nets: false,
            board_pour: None,
            display: Default::default(),
            color: None,
            fill: None,
            line_style: None,
        }
    }

    #[test]
    fn a_draft_stands_while_it_reads_as_the_stored_value() {
        let page = (PageOrigin::UpperLeft, 297.0);
        let typed = |text: &str| (DraftField::TrackWidth, text.to_string());
        assert!(draft_still_true(&blanket(Some(1.0)), page, &typed("1.")));
        assert!(draft_still_true(&blanket(None), page, &typed("")));
        assert!(!draft_still_true(&blanket(Some(2.0)), page, &typed("1.")));
        let width = (DraftField::Outline(OutlineField::Width), "50.0".to_string());
        assert!(draft_still_true(&blanket(None), page, &width));
        let half = (DraftField::Outline(OutlineField::X), "-".to_string());
        assert!(draft_still_true(&blanket(None), page, &half));
    }

    #[test]
    fn refused_text_stands_as_typed_and_a_stored_value_does_not_hold_it() {
        let page = (PageOrigin::UpperLeft, 297.0);
        for (field, text) in [
            (DraftField::TrackWidth, "-1"),
            (DraftField::TrackWidth, "wide"),
            (DraftField::Outline(OutlineField::Width), "0"),
            (DraftField::Outline(OutlineField::Height), "-4"),
            (DraftField::Outline(OutlineField::X), "inf"),
            (DraftField::Outline(OutlineField::Y), ""),
        ] {
            assert!(draft_refused(field, text), "{field:?} {text:?}");
            let draft = (field, text.to_string());
            assert!(draft_still_true(&blanket(Some(1.0)), page, &draft));
        }
    }

    #[test]
    fn a_value_the_field_can_store_is_not_refused() {
        for (field, text) in [
            (DraftField::TrackWidth, ""),
            (DraftField::TrackWidth, "0"),
            (DraftField::Rule(NetRule::Current), "3"),
            (DraftField::Outline(OutlineField::X), "-5"),
            (DraftField::Outline(OutlineField::Width), "0.1"),
        ] {
            assert!(!draft_refused(field, text), "{field:?} {text:?}");
        }
    }

    /// #2664: a board pour priority is a whole number from 0.
    #[test]
    fn a_pour_priority_takes_a_whole_number_and_refuses_the_rest() {
        let field = DraftField::PourPriority;
        for text in ["0", " 7 "] {
            assert!(!draft_refused(field, text), "{text:?}");
        }
        for text in ["", "-1", "1.5", "high"] {
            assert!(draft_refused(field, text), "{text:?}");
        }
        let page = (PageOrigin::UpperLeft, 297.0);
        let mut poured = blanket(None);
        if let SchDirective::Blanket { board_pour, .. } = &mut poured {
            *board_pour = Some(signex_types::schematic::BlanketBoardPour::of_net("GND"));
        }
        assert!(draft_still_true(&poured, page, &(field, "0".to_string())));
        assert!(!draft_still_true(&poured, page, &(field, "3".to_string())));
    }

    /// #2664: the Board pour edits set the net, the layers and the priority,
    /// and None takes the pour off.
    #[test]
    fn the_board_pour_edits_set_net_layers_and_priority_and_none_clears_them() {
        use super::super::place_directive::blanket_edited;
        use signex_types::schematic::BlanketBoardPour;
        let page = (PageOrigin::UpperLeft, 297.0);
        let edit = |d: &SchDirective, e: BlanketEdit| blanket_edited(d, &e, page);
        let priority = |text: &str| BlanketEdit::PourPriority(text.to_string());
        assert_eq!(edit(&blanket(None), priority("2")), None, "no pour yet");

        let on = edit(&blanket(None), BlanketEdit::PourNet(Some("GND".into()))).unwrap();
        assert_eq!(on.board_pour(), Some(&BlanketBoardPour::of_net("GND")));
        let bottom = BlanketEdit::PourLayer {
            layer: "BottomCopper".into(),
            on: true,
        };
        let both = edit(&edit(&on, bottom).unwrap(), priority("3")).unwrap();
        let pour = both.board_pour().unwrap();
        assert_eq!(pour.layers, ["TopCopper", "BottomCopper"]);
        assert_eq!(pour.priority, 3);

        let renamed = edit(&both, BlanketEdit::PourNet(Some("AGND".into()))).unwrap();
        let renamed = renamed.board_pour().unwrap();
        assert_eq!((renamed.net.as_str(), renamed.layers.len()), ("AGND", 2));
        assert_eq!(edit(&both, priority("x")), None, "refused");
        let off = edit(&both, BlanketEdit::PourNet(None)).unwrap();
        assert_eq!(off.board_pour(), None);
    }
}
