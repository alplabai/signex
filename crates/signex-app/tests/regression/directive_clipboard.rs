//! #4359: sheet directives ride the clipboard. Copy and Paste carry them
//! under fresh ids as one undo step; Cut takes them off the sheet; Duplicate
//! copies them; the clipboard text pastes them into another sheet; a
//! read-only sheet refuses the paste. The directives are built from their
//! file form, so a field added later takes its default here.

use signex_app::app::{EditMsg, Message, PasteIntent, Signex};
use signex_types::schematic::{Point, SchDirective, SchematicSheet, SelectedItem, SelectedKind};
use uuid::Uuid;

use crate::paste_support::sheet::{app_with_sheet, click, empty_sheet};
use crate::paste_support::{paste, paste_with_clipboard, send_and_settle, written_text};

fn id(n: u128) -> Uuid {
    Uuid::from_u128(0x4359_1000 + n)
}

fn directive(value: serde_json::Value) -> SchDirective {
    serde_json::from_value(value).expect("a directive")
}

/// A Net Parameters directive, a Differential Pair, a Net Blanket with a
/// board pour and a Compile Mask.
fn sheet_with_directives() -> SchematicSheet {
    let mut sheet = empty_sheet();
    sheet.directives = vec![
        directive(serde_json::json!({
            "type": "net_parameters", "uuid": id(1),
            "position": Point::new(50.8, 25.4), "net_class": "POWER",
            "rules": { "width_mm": 0.8 }, "show_on_flag": true,
        })),
        directive(serde_json::json!({
            "type": "diff_pair", "uuid": id(2),
            "position": Point::new(30.48, 25.4), "class": "USB", "display": "tag",
        })),
        directive(serde_json::json!({
            "type": "blanket", "uuid": id(3),
            "start": Point::new(10.16, 40.64), "end": Point::new(40.64, 60.96),
            "net_class": "SW_NODE",
            "board_pour": { "net": "VIN", "layers": ["TopCopper"], "priority": 1 },
        })),
        directive(serde_json::json!({
            "type": "compile_mask", "uuid": id(4),
            "start": Point::new(60.96, 40.64), "end": Point::new(76.2, 50.8),
        })),
    ];
    sheet
}

fn select_all_directives(app: &mut Signex) {
    let items = (1..=4)
        .map(|n| SelectedItem::new(id(n), SelectedKind::Directive))
        .collect();
    app.interaction_state.active_canvas_mut().selected = items;
}

fn directives(app: &Signex) -> Vec<SchDirective> {
    let doc = app.document_state.active_engine().unwrap().document();
    doc.directives.clone()
}

fn kinds(list: &[SchDirective]) -> Vec<&'static str> {
    list.iter().map(|d| d.kind().as_str()).collect()
}

/// Every stored point of `d`, in order.
fn points_of(d: &SchDirective) -> Vec<Point> {
    let out = std::cell::RefCell::new(Vec::new());
    d.clone().map_points(|p| {
        out.borrow_mut().push(p);
        p
    });
    out.into_inner()
}

/// `now` is `want`: its points within 1e-9 mm (moving there and back adds
/// and takes the offset in floating point), every other field exactly.
#[track_caller]
fn assert_same(now: &SchDirective, want: &SchDirective) {
    let (got, expected) = (points_of(now), points_of(want));
    assert_eq!(got.len(), expected.len());
    for (g, e) in got.iter().zip(&expected) {
        let close = (g.x - e.x).abs() < 1e-9 && (g.y - e.y).abs() < 1e-9;
        assert!(close, "{g:?} vs {e:?}");
    }
    let next = std::cell::Cell::new(0);
    let mut aligned = now.clone();
    aligned.map_points(|_| {
        let i = next.get();
        next.set(i + 1);
        expected[i]
    });
    assert_eq!(&aligned, want, "every field kept, only moved");
}

fn undo_position(app: &Signex) -> usize {
    app.document_state.active_engine().unwrap().undo_position()
}

/// Copy the four directives; the text Copy wrote to the system clipboard.
fn copied() -> (Signex, String) {
    let mut app = app_with_sheet(sheet_with_directives());
    select_all_directives(&mut app);
    let task = app.update(Message::Edit(EditMsg::Copy));
    let text = written_text(task).expect("Copy writes to the system clipboard");
    (app, text)
}

/// What `message` says in Messages or the notice area about a copy, with a
/// bus entry selected and also a directive when `mixed`. The log is shared by
/// the process: run these with one test thread.
fn rev4381_said_about_a_copy(message: EditMsg, mixed: bool) -> (Signex, Vec<String>) {
    use signex_app::diagnostics::{init_logging, newest_entry_id, recent_entries};

    // An error only says that another test installed the logger already.
    let _ = init_logging();
    let entry = id(50);
    let mut sheet = sheet_with_directives();
    sheet.bus_entries.push(signex_types::schematic::BusEntry {
        uuid: entry,
        position: Point::new(20.32, 20.32),
        size: (2.54, 2.54),
    });
    let mut app = app_with_sheet(sheet);
    let mut selected = vec![SelectedItem::new(entry, SelectedKind::BusEntry)];
    if mixed {
        selected.push(SelectedItem::new(id(1), SelectedKind::Directive));
    }
    app.interaction_state.active_canvas_mut().selected = selected;
    let last = newest_entry_id();
    if matches!(message, EditMsg::Duplicate) {
        send_and_settle(&mut app, message, PasteIntent::Duplicate);
    } else {
        let _ = app.update(Message::Edit(message));
    }
    let notice = (app.document_view.error_notice.as_ref()).map(|n| format!("{n:?}"));
    let said = (recent_entries().into_iter())
        .filter(|e| Some(e.id) > last)
        .map(|e| e.message)
        .chain(notice)
        .collect();
    (app, said)
}

fn rev4381_assert_the_left_out_entry_is_said(message: EditMsg) {
    let names_the_loss = |said: &[String]| {
        said.iter().any(|line| {
            let line = line.to_lowercase();
            ["bus entr", "copied", "carried", "left out"]
                .iter()
                .any(|word| line.contains(word))
        })
    };
    let (_, said) = rev4381_said_about_a_copy(message.clone(), false);
    assert!(
        names_the_loss(&said),
        "control: a bus entry alone is reported: {said:?}"
    );

    let (app, said) = rev4381_said_about_a_copy(message, true);
    let copied = app.interaction_state.clipboard.as_ref();
    assert!(copied.is_some(), "control: the directive is carried");
    assert!(
        names_the_loss(&said),
        "the bus entry left out is never said; all that was said: {said:?}"
    );
}

#[test]
fn rev4381_a_copy_that_leaves_a_bus_entry_out_says_so() {
    rev4381_assert_the_left_out_entry_is_said(EditMsg::Copy);
}

#[test]
fn rev4381_a_duplicate_that_leaves_a_bus_entry_out_says_so() {
    rev4381_assert_the_left_out_entry_is_said(EditMsg::Duplicate);
}

#[test]
fn copy_and_paste_carry_every_directive_under_fresh_ids_as_one_step() {
    let (mut app, text) = copied();
    assert!(text.contains("[[extras.sheet.directives]]"), "{text}");
    let before = undo_position(&app);
    paste(&mut app);
    click(&mut app, (120.0, 120.0));

    let all = directives(&app);
    assert_eq!(all.len(), 8, "the four and their copies");
    let (originals, copies) = all.split_at(4);
    assert_eq!(kinds(copies), kinds(originals));
    for (was, now) in originals.iter().zip(copies) {
        assert_ne!(now.uuid(), was.uuid(), "a fresh id");
        let mut back = now.clone();
        let (dx, dy) = (
            was.anchor().x - now.anchor().x,
            was.anchor().y - now.anchor().y,
        );
        back.map_points(|p| Point::new(p.x + dx, p.y + dy));
        back.set_uuid(was.uuid());
        assert_same(&back, was);
    }
    assert_eq!(undo_position(&app), before + 1, "one undo step");
}

#[test]
fn cut_takes_the_directives_off_the_sheet_and_paste_brings_them_back() {
    let mut app = app_with_sheet(sheet_with_directives());
    select_all_directives(&mut app);
    let task = app.update(Message::Edit(EditMsg::Cut));
    let text = written_text(task).expect("Cut writes to the system clipboard");
    assert!(text.contains("[[extras.sheet.directives]]"), "{text}");
    assert!(directives(&app).is_empty(), "Cut removed them");

    paste(&mut app);
    click(&mut app, (50.8, 50.8));
    let back = directives(&app);
    assert_eq!(kinds(&back), kinds(&sheet_with_directives().directives));
}

#[test]
fn one_undo_after_a_cut_brings_every_directive_back_with_its_id() {
    let mut app = app_with_sheet(sheet_with_directives());
    select_all_directives(&mut app);
    let _ = app.update(Message::Edit(EditMsg::Cut));
    assert!(directives(&app).is_empty(), "Cut removed them");
    let _ = app.update(Message::Edit(EditMsg::Undo));
    assert_eq!(directives(&app), sheet_with_directives().directives);
}

#[test]
fn duplicate_copies_the_directives_under_fresh_ids_as_one_step() {
    let mut app = app_with_sheet(sheet_with_directives());
    select_all_directives(&mut app);
    let before = undo_position(&app);
    send_and_settle(&mut app, EditMsg::Duplicate, PasteIntent::Duplicate);
    let all = directives(&app);
    assert_eq!(all.len(), 8);
    let originals: Vec<Uuid> = (1..=4).map(id).collect();
    assert!(all[4..].iter().all(|d| !originals.contains(&d.uuid())));
    assert_eq!(kinds(&all[4..]), kinds(&all[..4]));
    assert_eq!(undo_position(&app), before + 1, "one undo step");
}

#[test]
fn the_clipboard_text_pastes_the_directives_into_another_sheet() {
    let (_first, text) = copied();
    let mut second = app_with_sheet(empty_sheet());
    paste_with_clipboard(&mut second, Some(&text));
    click(&mut second, (80.0, 80.0));
    let pasted = directives(&second);
    assert_eq!(kinds(&pasted), kinds(&sheet_with_directives().directives));
    let SchDirective::Blanket {
        board_pour: Some(pour),
        ..
    } = &pasted[2]
    else {
        panic!("the blanket keeps its pour");
    };
    assert_eq!(pour.net, "VIN");
}

#[test]
fn a_read_only_sheet_refuses_the_paste() {
    let (_first, text) = copied();
    let mut newer = empty_sheet();
    newer.unknown.newer_minor_source = Some("snxsch/1.99".into());
    let mut second = app_with_sheet(newer);
    paste_with_clipboard(&mut second, Some(&text));
    click(&mut second, (80.0, 80.0));
    assert!(directives(&second).is_empty());
}
