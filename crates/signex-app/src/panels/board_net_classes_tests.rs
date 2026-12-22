//! #2400: the board Net Classes panel's table, chips and buttons.

use signex_types::net_class::NetClass;

use super::*;
use crate::layout_probe::{lay_out_texts, messages_on_click};

fn context(view: Option<BoardNetClassView>) -> PanelContext {
    let (app, _boot) = crate::app::Signex::new();
    let mut ctx = app.document_view.panel_ctx.clone();
    ctx.net_classes.board = view;
    ctx
}

fn power() -> NetClass {
    NetClass {
        nets: vec!["VCC".into()],
        trace_width: 0.5,
        clearance: 0.3,
        ..NetClass::named("Power")
    }
}

fn table() -> BoardNetClassView {
    BoardNetClassView {
        in_project: true,
        classes: vec![power()],
        nets: vec!["GND".into(), "VCC".into()],
        ..BoardNetClassView::default()
    }
}

const WINDOW: iced::Size = iced::Size::new(2000.0, 800.0);

fn texts(ctx: &PanelContext) -> Vec<String> {
    lay_out_texts(view(ctx), WINDOW)
        .into_iter()
        .map(|t| t.text.replace(['\u{2068}', '\u{2069}'], ""))
        .collect()
}

#[test]
fn a_cell_shows_the_stored_value_and_an_unset_rule_empty() {
    let class = power();
    assert_eq!(BoardNetClassField::Width.shown(&class), "0.5");
    assert_eq!(BoardNetClassField::Clearance.shown(&class), "0.3");
    assert_eq!(BoardNetClassField::ViaDrill.shown(&class), "");
    assert_eq!(BoardNetClassField::Name.shown(&class), "Power");
}

#[test]
fn the_table_has_its_headings_and_the_members_as_chips() {
    let shown = texts(&context(Some(table())));
    for heading in ["Name", "Width", "Clearance", "Via", "Drill", "Nets"] {
        assert!(shown.iter().any(|t| t == heading), "{heading}: {shown:?}");
    }
    assert!(shown.iter().any(|t| t == "VCC"), "{shown:?}");
}

#[test]
fn a_chip_takes_its_net_out_and_add_class_adds() {
    let ctx = context(Some(table()));
    let pressed = messages_on_click(view(&ctx), WINDOW, "VCC");
    assert!(
        matches!(
            pressed.as_slice(),
            [PanelMsg::BoardNetClass(BoardNetClassMsg::NetRemoved { class, net })]
                if class == "Power" && net == "VCC"
        ),
        "{pressed:?}"
    );
    let pressed = messages_on_click(view(&ctx), WINDOW, "Add Class");
    assert!(
        matches!(
            pressed.as_slice(),
            [PanelMsg::BoardNetClass(BoardNetClassMsg::AddRequested)]
        ),
        "{pressed:?}"
    );
}

#[test]
fn without_a_board_or_a_project_the_panel_says_why() {
    let shown = texts(&context(None));
    assert!(
        shown.iter().any(|t| t.starts_with("Open a board")),
        "{shown:?}"
    );
    let loose = BoardNetClassView {
        in_project: false,
        ..BoardNetClassView::default()
    };
    let shown = texts(&context(Some(loose)));
    assert!(
        shown.iter().any(|t| t.contains("in no open project")),
        "{shown:?}"
    );
}

fn net_row(name: &str) -> crate::panels::pcb_nets::PcbNetRow {
    crate::panels::pcb_nets::PcbNetRow {
        number: 1,
        name: name.into(),
        nodes: 3,
        length_mm: 0.0,
        unrouted: 0,
        pads: Vec::new(),
        layers: Vec::new(),
        vias: 0,
    }
}

/// #3682: a member saved as " VCC " is the board net VCC: the add-net
/// picker does not offer VCC again, and the member row finds VCC's facts.
/// Inner spaces still tell names apart.
#[test]
fn a_padded_member_is_its_board_net_by_join_key() {
    let mut class = power();
    class.nets = vec![" VCC ".into()];
    let board = vec!["GND".to_string(), "VCC".into(), "V CC".into()];
    assert_eq!(nets_outside(&board, &class), ["GND", "V CC"]);
    let rows = [net_row("GND"), net_row("VCC")];
    assert_eq!(
        member_facts(&rows, " VCC ").map(|r| r.name.as_str()),
        Some("VCC")
    );
    assert_eq!(member_facts(&rows, "V CC"), None);
}

/// `table()` with "77" typed into `field` of Power.
fn typing(field: BoardNetClassField) -> BoardNetClassView {
    BoardNetClassView {
        draft: Some(BoardNetClassDraft {
            class: "Power".into(),
            field,
            text: "77".into(),
        }),
        ..table()
    }
}

/// The text the keypad's decimal key types into `field` among `messages`.
fn typed_into(messages: Vec<PanelMsg>, field: BoardNetClassField) -> String {
    crate::keypad_probe::last_typed(messages, |m| match m {
        PanelMsg::BoardNetClass(BoardNetClassMsg::CellEdited { field: f, text, .. })
            if f == field =>
        {
            Some(text)
        }
        _ => None,
    })
}

/// #2182: on a comma layout the keypad's decimal key types `.` in each
/// rule cell of the table.
#[test]
fn the_keypad_decimal_key_types_a_point_in_each_rule_cell() {
    use crate::keypad_probe::keypad_decimal_in;
    for field in BoardNetClassField::RULES {
        let ctx = context(Some(typing(field)));
        let typed = typed_into(keypad_decimal_in(|| view(&ctx), WINDOW, "77"), field);
        assert!(
            typed.contains('.') && !typed.contains(','),
            "{field:?}: {typed:?}"
        );
    }
}

/// #2182: on a comma layout the keypad's decimal key types `.` in each
/// rule field of the PCB panel's class detail.
#[test]
fn the_keypad_decimal_key_types_a_point_in_each_rule_of_the_class_detail() {
    use crate::keypad_probe::keypad_decimal_in;
    for field in BoardNetClassField::RULES {
        let ctx = context(Some(typing(field)));
        let board = ctx.net_classes.board.as_ref().unwrap();
        let messages = keypad_decimal_in(
            || class_detail(&ctx, board, &board.classes[0], &[]),
            WINDOW,
            "77",
        );
        let typed = typed_into(messages, field);
        assert!(
            typed.contains('.') && !typed.contains(','),
            "{field:?}: {typed:?}"
        );
    }
}
