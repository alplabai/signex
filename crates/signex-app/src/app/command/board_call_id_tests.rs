//! What a board command creates takes its id from the call.

use signex_types::object_id::{IdSource, SequentialIds};
use signex_types::pcb::PcbBoard;
use uuid::Uuid;

use super::CommandArgs;
use super::document_operands::named;
use crate::app::core::call_context::CallIds;
use crate::app::handlers::menu::export::tests::app_workspace;
use crate::app::state::commands::{CORE_COMMANDS, CommandPlan};
use crate::keymap::AppCommandId;

#[test]
fn a_new_object_and_a_new_length_group_take_their_id_from_the_call() {
    let dir = tempfile::tempdir().expect("tempdir");
    let mut app = app_workspace(&dir.path().to_string_lossy(), &[]);
    app.document_state.projects[0].data.pcb_file = Some("board.snxpcb".into());
    let path = dir.path().join("board.snxpcb");
    let board: PcbBoard = serde_json::from_value(serde_json::json!({
        "uuid": Uuid::from_u128(0xb0a2d),
        "nets": [{"number": 3, "name": "GND"}, {"number": 4, "name": "VCC"}],
        "zones": [{"uuid": Uuid::from_u128(0x301), "net": 3, "net_name": "GND",
                   "layer": "TopCopper", "fill_type": "pour", "thermal_relief": false,
                   "outline": [{"x": 50.0, "y": 50.0}, {"x": 60.0, "y": 50.0},
                               {"x": 60.0, "y": 60.0}, {"x": 50.0, "y": 60.0}]}],
    }))
    .expect("a board");
    app.open_pcb_tab(path.clone(), "board".into(), board);
    let document = format!("document={}", path.display());
    let square = ["layer=TopCopper", "corners=1,-4;9,-4;9,4;1,4"];
    let rectangle = ["layer=TopCopper", "start=1,-4", "end=9,4"];
    let group = ["name=DDR", "target=10", "tolerance=1", "members=GND,VCC"];
    let slice = ["layer=TopCopper", "start=55,-45", "end=55,-65"];
    let dimension = [
        "kind=aligned",
        "layer=TopCopper",
        "start=1,1",
        "end=6,1",
        "at=6,3",
    ];
    let expected = SequentialIds::default().next_id().to_string();

    for (name, operands) in [
        ("place_board_fill", rectangle.as_slice()),
        ("place_board_region", square.as_slice()),
        ("place_board_keepout", square.as_slice()),
        ("place_board_polygon_pour", square.as_slice()),
        ("place_board_pour_cutout", square.as_slice()),
        ("set_length_group", group.as_slice()),
        ("add_board_pad", ["at=1,1", "layer=TopCopper"].as_slice()),
        (
            "add_board_string",
            ["at=1,1", "layer=TopCopper", "text=A"].as_slice(),
        ),
        (
            "add_board_arc",
            ["layer=TopCopper", "start=0,0", "through=3,2", "end=6,0"].as_slice(),
        ),
        ("slice_board_pours", slice.as_slice()),
        ("add_board_dimension", dimension.as_slice()),
    ] {
        let command = AppCommandId::new(name).expect("a catalog id");
        let operands: Vec<&str> = [document.as_str()]
            .into_iter()
            .chain(operands.iter().copied())
            .collect();
        let args = CommandArgs::parse_operands(&command, &operands).expect("operands parse");
        let mut call = app.call_context(named(&app, &args));
        call.ids = CallIds::new(SequentialIds::default());
        let (_, handler) = (CORE_COMMANDS.iter())
            .find(|(id, _)| *id == name)
            .expect("a command of the core");

        let plan = handler(&app.document_state, &call, &args.operands.values);

        let Ok(CommandPlan::Board(plan)) = plan else {
            panic!("{name} is not planned: {plan:?}");
        };
        let commands = format!("{:?}", plan.commands);
        assert!(commands.contains(&expected), "{name}: {commands}");
    }
}
