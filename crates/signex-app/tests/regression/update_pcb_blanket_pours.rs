//! #2664: a Net Blanket that asks for a board pour gets a pour of its net
//! over the board outline on Update PCB, in the update's one undo step; the
//! next Update PCB follows the blanket's edits made in Properties, and a
//! blanket set to no pour has its pour removed. Fixture and helpers:
//! `update_pcb.rs`.

use signex_app::dock::DockMessage;
use signex_app::panels::{BlanketEdit, PanelMsg};
use signex_types::pcb::Zone;
use signex_types::schematic::{BlanketBoardPour, BlanketPour, Label, LabelType, SchDirective};

use super::*;

const BLANKET: Uuid = Uuid::from_u128(0x2664_0001);

fn blanket() -> SchDirective {
    SchDirective::Blanket {
        uuid: BLANKET,
        start: Point::new(-5.0, -5.0),
        end: Point::new(25.0, 5.0),
        net_class: None,
        erc_exclusions: Vec::new(),
        track_width: None,
        pour: BlanketPour::Normal,
        include_edge_nets: false,
        board_pour: Some(BlanketBoardPour {
            net: "SIG".to_string(),
            layers: vec!["BottomCopper".to_string()],
            priority: 1,
        }),
        display: Default::default(),
        color: None,
        fill: None,
        line_style: None,
    }
}

fn blanket_pours(f: &Fixture) -> Vec<Zone> {
    engine(f)
        .board()
        .zones
        .iter()
        .filter(|z| z.is_blanket_pour())
        .cloned()
        .collect()
}

fn edit_blanket(f: &mut Fixture, edit: BlanketEdit) {
    let sheet = f.sheet.clone();
    show(f, &sheet);
    send(
        &mut f.app,
        Message::Dock(DockMessage::Panel(PanelMsg::EditBlanket(BLANKET, edit))),
    );
}

fn update_and_execute(f: &mut Fixture) {
    let sheet = f.sheet.clone();
    show(f, &sheet);
    send(&mut f.app, menu_row("update_pcb_from_schematic"));
    up(&mut f.app, UpdatePcbMsg::ExecuteRequested);
    assert!(f.app.ui_state.update_pcb.is_none(), "Execute ran");
}

#[test]
fn a_net_blanket_board_pour_is_placed_followed_and_removed_by_update_pcb() {
    let mut board = board_of(Vec::new());
    board.outline = vec![
        signex_types::pcb::Point::new(0.0, 0.0),
        signex_types::pcb::Point::new(40.0, 0.0),
        signex_types::pcb::Point::new(40.0, 30.0),
        signex_types::pcb::Point::new(0.0, 30.0),
    ];
    let mut f = fixture_editing(
        |_, sheet| {
            let on_wire = Point::new(15.0, 0.0);
            sheet
                .labels
                .push(Label::new("SIG", on_wire, LabelType::Net));
            sheet.directives.push(blanket());
        },
        Some((board, false)),
        ProjectDefaults::default(),
    );
    send(
        &mut f.app,
        Message::File(FileMsg::Opened(Some(f.board.clone()))),
    );
    let sheet = f.sheet.clone();
    show(&mut f, &sheet);
    send(&mut f.app, menu_row("update_pcb_from_schematic"));
    let add = list(&f)
        .rows
        .iter()
        .find(|r| matches!(r.change, EcoChange::AddPour { .. }))
        .expect("the blanket's pour is listed");
    assert!(add.on && add.blocked.is_none(), "{add:?}");

    up(&mut f.app, UpdatePcbMsg::ExecuteRequested);
    let pours = blanket_pours(&f);
    assert_eq!(pours.len(), 1, "one pour, on its one layer");
    assert_eq!(pours[0].net_name, "SIG");
    assert_eq!(pours[0].layer, "BottomCopper");
    assert_eq!(pours[0].priority, 1);
    assert_eq!(pours[0].outline, engine(&f).board().outline);
    assert_eq!(engine(&f).undo_len(), 1, "the pour is in the update's step");

    // The blanket's priority changes in Properties: the next run follows.
    edit_blanket(&mut f, BlanketEdit::PourPriority("4".to_string()));
    update_and_execute(&mut f);
    let pours = blanket_pours(&f);
    assert_eq!(pours.len(), 1);
    assert_eq!(pours[0].priority, 4);

    // No pour on the blanket: the next run removes it.
    edit_blanket(&mut f, BlanketEdit::PourNet(None));
    update_and_execute(&mut f);
    assert!(blanket_pours(&f).is_empty());
}
