//! #2326: `set_net_tie` and `set_sheet_symbol_size` once the core plans them:
//! what refuses each first, which sheet changes, what Properties shows after,
//! and the step a command client's request makes. The text note ids share the
//! same plan (`plan_object_edit`), and `set_part_text` refuses in the same
//! order.

use serde_json::{Value, json};
use signex_engine::Engine;
use signex_i18n::RenderTranslatable;
use signex_types::schematic::{
    ChildSheet, FillType, Point, SchematicSheet, SelectedItem, SelectedKind, Symbol, TextNote,
};
use uuid::Uuid;

use crate::app::Signex;
use crate::app::command::queries::tests::{app_with, path};
use crate::app::command::{CommandArgs, CommandOutcome};
use crate::app::compiled_design::channel_view_tests::place_as_repeat;
use crate::app::document_lease::tests::{HELD_REASON, hold, holder_host};
use crate::app::handlers::editing_commands::net_color_driver::add_sheet_with;
use crate::app::handlers::menu::export::tests::app_workspace;
use crate::keymap::AppCommandId;

pub(super) const PART: Uuid = Uuid::from_u128(0x2326_0001);
pub(super) const SHEET: Uuid = Uuid::from_u128(0x2326_0002);
pub(super) const NOTE: Uuid = Uuid::from_u128(0x2326_0003);
pub(super) const FILE: &str = "edited.snxsch";

/// R1 and the sheet symbol Power, 20 x 20 mm.
pub(super) fn sheet(id: u128) -> SchematicSheet {
    SchematicSheet {
        uuid: Uuid::from_u128(id),
        paper_size: "A4".into(),
        symbols: vec![Symbol {
            uuid: PART,
            lib_id: "Device:R".into(),
            reference: "R1".into(),
            position: Point::new(10.0, 10.0),
            ..Default::default()
        }],
        child_sheets: vec![ChildSheet {
            uuid: SHEET,
            name: "Power".into(),
            filename: "power.snxsch".into(),
            position: Point::new(50.0, 50.0),
            size: (20.0, 20.0),
            stroke_width: 0.15,
            fill: FillType::None,
            stroke_color: None,
            fill_color: None,
            fields_autoplaced: false,
            pins: Vec::new(),
            instances: Vec::new(),
            library_sheet: None,
            name_font: Default::default(),
            filename_font: Default::default(),
        }],
        ..Default::default()
    }
}

/// What stands in the way of an edit of the sheet.
#[derive(Clone, Copy, Debug)]
pub(super) struct Bars {
    pub(super) read_only: bool,
    pub(super) leased: bool,
    pub(super) channel: bool,
    pub(super) locked: bool,
}

/// [`sheet`] open as [`FILE`] behind `bars`.
pub(super) fn barred(bars: Bars) -> Signex {
    let (host, book) = holder_host();
    let mut app = app_with(&[]).with_extensions(host);
    add_sheet_with(&mut app, &path(FILE), sheet(1));
    let mut barred = sheet(1);
    barred.symbols[0].locked = bars.locked;
    barred.text_notes = vec![TextNote {
        uuid: NOTE,
        text: "a note".into(),
        position: Point::new(30.0, 10.0),
        rotation: 0.0,
        font_size: 1.27,
        font_family: None,
        style: Default::default(),
        justify_h: Default::default(),
        justify_v: Default::default(),
        locked: bars.locked,
        format: Default::default(),
        rich: Default::default(),
        fill: None,
        border_color: None,
        text_color: None,
        author: None,
    }];
    if bars.read_only {
        barred.unknown.newer_minor_source = Some("snxsch/9.9".into());
    }
    let engine = Engine::new(barred).expect("engine");
    app.document_state.engines.insert(path(FILE), engine);
    if bars.channel {
        place_as_repeat(&mut app, &path(FILE));
        app.set_shown_channel(path(FILE), Some(1));
    }
    if bars.leased {
        hold(&book, &path(FILE));
    }
    app
}

pub(super) fn run(app: &mut Signex, command: &str, operands: &[&str]) -> CommandOutcome {
    let command = AppCommandId::new(command).expect("a catalog id");
    let args = CommandArgs::parse_operands(&command, operands).expect("operands parse");
    app.run_operands_settled(&command, &args).0
}

pub(super) fn answered(outcome: CommandOutcome) -> Value {
    match outcome {
        CommandOutcome::Answered(value) => value,
        other => panic!("not answered: {other:?}"),
    }
}

pub(super) fn refusal(outcome: CommandOutcome) -> String {
    match outcome {
        CommandOutcome::Disabled { reason } => reason.render_en_us(),
        other => panic!("not refused: {other:?}"),
    }
}

pub(super) fn named(file: &str) -> String {
    format!("document={}", path(file).display())
}

pub(super) fn engine<'a>(app: &'a mut Signex, file: &str) -> &'a mut Engine {
    (app.document_state.engines.get_mut(&path(file))).expect("an open sheet")
}

/// [`FILE`]'s sheet as its save would write it.
pub(super) fn written(app: &mut Signex) -> Value {
    serde_json::to_value(engine(app, FILE).document()).expect("a sheet serialises")
}

/// The read-only sheet, the lease, the id, the object, the operand's own
/// rules, the lock, then the channel view; the same with and without
/// `document`.
#[test]
fn an_edit_names_what_bars_the_sheet_then_the_operands_then_the_lock_then_the_channel() {
    let all = Bars {
        read_only: true,
        leased: true,
        channel: true,
        locked: true,
    };
    let leased = Bars {
        read_only: false,
        ..all
    };
    let locked = Bars {
        leased: false,
        ..leased
    };
    let channel = Bars {
        locked: false,
        ..locked
    };
    let (part, sheet) = (format!("id={PART}"), format!("id={SHEET}"));
    let note = format!("id={NOTE}");
    let missing = format!("id={}", Uuid::from_u128(9));
    let cases: [(Bars, &str, [&str; 2], &str); 7] = [
        (all, "set_net_tie", ["id=x", "on=true"], "is read-only"),
        (leased, "set_net_tie", ["id=x", "on=true"], HELD_REASON),
        (
            locked,
            "set_net_tie",
            ["id=x", "on=true"],
            "`id` must be an object id (a uuid), got `x`",
        ),
        (
            locked,
            "set_part_text",
            [&missing, "text=nothing"],
            "no placed object",
        ),
        (
            locked,
            "set_part_text",
            [&sheet, "text=nothing"],
            "only a placed part has these texts",
        ),
        // The lock leaves a net tie open, so a locked note stands for it.
        (
            locked,
            "set_text_note_format",
            [&note, "format=typst"],
            "is locked",
        ),
        (
            channel,
            "set_net_tie",
            [&part, "on=true"],
            "is a compiled view",
        ),
    ];
    for (bars, command, operands, expected) in cases {
        for document in [Some(named(FILE)), None] {
            let mut app = barred(bars);
            let before = written(&mut app);
            let mut operands = operands.to_vec();
            operands.extend(document.as_deref());

            let reason = refusal(run(&mut app, command, &operands));

            assert!(reason.contains(expected), "{operands:?}: {reason}");
            assert_eq!(written(&mut app), before, "{operands:?}");
            assert!(!engine(&mut app, FILE).can_undo(), "{operands:?}");
            assert!(app.document_state.agent_edits.target.is_none());
        }
    }
}

/// `document` names a sheet behind the one in view: the edit, its answer and
/// its undo step are that sheet's.
#[test]
fn a_named_sheet_behind_the_view_takes_the_edit_in_one_step() {
    let seen = "seen.snxsch";
    let mut app = app_with(&[]);
    add_sheet_with(&mut app, &path(FILE), sheet(1));
    add_sheet_with(&mut app, &path(seen), sheet(2));
    let id = format!("id={SHEET}");

    let answer = answered(run(
        &mut app,
        "set_sheet_symbol_size",
        &[&id, "size=30,25", &named(FILE)],
    ));

    assert_eq!(
        answer,
        json!({
            "id": SHEET.to_string(),
            "kind": "sheet_entry",
            "position": [50.0, 50.0],
            "size": [30.0, 25.0],
        })
    );
    assert_eq!(
        engine(&mut app, seen).document().child_sheets[0].size,
        (20.0, 20.0)
    );
    assert_eq!(app.document_state.active_path, Some(path(seen)));
    let edited = engine(&mut app, FILE);
    assert_eq!(edited.document().child_sheets[0].size, (30.0, 25.0));
    assert!(edited.undo().expect("it undoes").is_some());
    assert_eq!(edited.document().child_sheets[0].size, (20.0, 20.0));
    assert!(!edited.can_undo(), "one step");
}

/// Without `document` the edit is one of the sheet in view, so Properties
/// takes the selected object anew.
#[test]
fn without_a_document_properties_shows_the_new_size() {
    let mut app = app_with(&[]);
    add_sheet_with(&mut app, &path(FILE), sheet(1));
    app.interaction_state.active_canvas_mut().selected =
        vec![SelectedItem::new(SHEET, SelectedKind::ChildSheet)];
    app.update_selection_info();
    let shown = |app: &Signex| {
        let geometry = app.document_view.panel_ctx.placed.geometry;
        geometry.and_then(|geometry| geometry.size)
    };
    assert_eq!(shown(&app), Some((20.0, 20.0)));

    let id = format!("id={SHEET}");
    answered(run(&mut app, "set_sheet_symbol_size", &[&id, "size=30,25"]));

    assert_eq!(shown(&app), Some((30.0, 25.0)));
}

/// An edit that changes nothing answers the object as it is and leaves no
/// undo step.
#[test]
fn an_edit_that_changes_nothing_leaves_no_step() {
    let mut app = app_with(&[]);
    add_sheet_with(&mut app, &path(FILE), sheet(1));
    let id = format!("id={PART}");

    let answer = answered(run(&mut app, "set_net_tie", &[&id, "on=false"]));

    assert_eq!(answer["net_tie"], false);
    assert!(!engine(&mut app, FILE).can_undo());
}

/// On the command client's socket the edit is one grouped step.
#[test]
fn a_command_clients_edit_is_one_grouped_step() {
    let mut app = app_with(&[]);
    add_sheet_with(&mut app, &path(FILE), sheet(1));
    // The socket reaches only the sheets of an open project.
    let folder = path(FILE).with_file_name("");
    let listing = app_workspace(&folder.to_string_lossy(), &[FILE]);
    app.document_state.projects = listing.document_state.projects;
    let id = format!("id={PART}");

    app.agent.serving = true;
    let outcome = run(&mut app, "set_net_tie", &[&id, "on=true", &named(FILE)]);
    app.agent.serving = false;

    assert_eq!(answered(outcome)["net_tie"], true);
    let sheet = engine(&mut app, FILE);
    assert!(sheet.document().symbols[0].net_tie);
    assert!(sheet.next_undo_group().is_some());
    assert!(sheet.undo().expect("it undoes").is_some());
    assert!(!sheet.document().symbols[0].net_tie);
    assert!(!sheet.can_undo(), "one step");
}
