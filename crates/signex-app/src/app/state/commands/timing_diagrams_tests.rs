//! What `place_timing_diagram` plans.

use std::collections::HashMap;
use std::path::Path;
use std::sync::Arc;

use signex_types::object_id::SequentialIds;
use signex_types::schematic::SchematicSheet;

use super::*;
use crate::app::Signex;
use crate::app::core::call_context::CallIds;
use crate::app::handlers::editing_commands::net_color_driver::add_sheet_with;

/// The new diagram's id is the call's next one, in the command and in the
/// answer.
#[test]
fn a_new_diagram_takes_its_id_from_the_call() {
    let (mut app, _task) = Signex::new();
    let sheet = Path::new("timing-ids.snxsch");
    add_sheet_with(&mut app, sheet, SchematicSheet::default());
    let call = CommandCall {
        target: Err("no document named".to_string()),
        implied_sheet: Some(sheet.to_path_buf()),
        project_documents_only: false,
        in_own_window: Vec::new(),
        person_busy: None,
        ids: CallIds::new(SequentialIds::default()),
        catalog: Arc::clone(app.commands.catalog()),
        library_refusals: HashMap::new(),
    };
    let at = ("at".to_string(), OperandValue::Point(50.8, 50.8));
    let operands = OperandValues::from([at]);

    let plan = (app.document_state).plan_place_timing_diagram(&call, &operands);

    let Ok(CommandPlan::Sheet(plan)) = plan else {
        panic!("not planned: {plan:?}");
    };
    let expected = SequentialIds::default().next_id();
    let [Command::PlaceSchDrawing { drawing }] = plan.commands.as_slice() else {
        panic!("not one placement: {:?}", plan.commands);
    };
    assert_eq!(drawing.uuid(), expected);
    let SheetAnswer::Planned(answer) = plan.answer else {
        panic!("not answered from the plan");
    };
    assert_eq!(answer["id"], expected.to_string());
}
