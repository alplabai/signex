//! The in-place edits of the BOM Studio table (#2793, items 1 and 8): a cell
//! edit across two sheets as one undo step, Esc, a held sheet, the approved
//! list, the review and the row menu.

use std::collections::{BTreeSet, HashMap};
use std::path::PathBuf;

use iced::keyboard::{Key, key::Named};
use signex_i18n::{ids, t};
use signex_output::bom::studio::{StudioLine, StudioSettings};
use signex_types::schematic::{SchematicSheet, Symbol};
use uuid::Uuid;

use super::apply::{field_key, id_after_mpn, is_keyed};
use super::keys::edit_key;
use super::msg::EditEvent;
use super::state::{AddMode, AddMpn, EditField, Proposal, Suggestion, Verdict};
use super::suggest::{package_candidates, rating_text};
use super::view::menu_live;
use crate::app::bom_tab::build::{BuildExtras, build_studio};
use crate::app::bom_tab::msg::{BomStudioMsg, TabEvent};
use crate::app::bom_tab::tests_data::{built, ctrl_z_on_sheet, send, tab};
use crate::app::bom_tab::tests_refresh::open_library;
use crate::app::bom_tab::tests_refresh_data::row as library_row;
use crate::app::handlers::menu::export::tests::{app_workspace, open_with};
use crate::app::state::ProjectId;
use crate::app::{Message, Signex};
use crate::task_driver::TaskDriver;

struct Fixture {
    _dir: tempfile::TempDir,
    app: Signex,
    id: ProjectId,
    a: PathBuf,
    b: PathBuf,
}

fn part(n: u128, reference: &str, value: &str, mpn: &str) -> Symbol {
    Symbol {
        uuid: Uuid::from_u128(n),
        lib_id: "Device:R".to_string(),
        reference: reference.to_string(),
        value: value.to_string(),
        footprint: "R_0603".to_string(),
        fields: HashMap::from([("MPN".to_string(), mpn.to_string())]),
        ..Default::default()
    }
}

/// Sheet a holds R1, sheet b holds R2 (the same 10k line, MPN OLD) and C1
/// (a 1uF line, MPN CAP); the tab shows what the build read.
fn fixture() -> Fixture {
    fixture_of(None)
}

/// [`fixture`] with R1 and R2 placed from the library row `linked`, if any.
fn fixture_of(linked: Option<(Uuid, Uuid)>) -> Fixture {
    let placed = |mut symbol: Symbol| {
        symbol.library_id = linked.map(|(library, _)| library);
        symbol.row_id = linked.map(|(_, row)| row);
        symbol
    };
    let dir = tempfile::tempdir().expect("a folder");
    let mut app = app_workspace(&dir.path().to_string_lossy(), &["a.snxsch", "b.snxsch"]);
    let (a, b) = (dir.path().join("a.snxsch"), dir.path().join("b.snxsch"));
    let sheet = |symbols| SchematicSheet {
        symbols,
        ..Default::default()
    };
    open_with(
        &mut app.document_state,
        &a,
        sheet(vec![placed(part(1, "R1", "10k", "OLD"))]),
    );
    open_with(
        &mut app.document_state,
        &b,
        sheet(vec![
            placed(part(2, "R2", "10k", "OLD")),
            part(3, "C1", "1uF", "CAP"),
        ]),
    );
    let id = app.document_state.projects[0].id;
    app.document_state.active_project = Some(id);
    let _ = app.open_bom_studio_tab(id);
    let mut fixture = Fixture {
        _dir: dir,
        app,
        id,
        a,
        b,
    };
    fixture.rebuild();
    fixture
}

impl Fixture {
    /// The build the update thread asks for, run here and handed back.
    fn rebuild(&mut self) {
        let (ctx, opts) = self
            .app
            .gather_bom_inputs(self.id, None, 1)
            .expect("the sheets are open");
        let settings = StudioSettings {
            build_quantity: 1,
            ..Default::default()
        };
        let answer = build_studio(ctx, opts, settings, BuildExtras::default());
        let tab = self
            .app
            .document_view
            .bom_studio_tabs
            .get_mut(&self.id)
            .expect("the tab");
        tab.build.generation += 1;
        let generation = tab.build.generation;
        let _ = self.app.update(Message::from(BomStudioMsg::Built {
            project_id: self.id,
            generation,
            result: Box::new(Ok(answer)),
        }));
    }

    fn edit(&mut self, event: EditEvent) {
        send(&mut self.app, self.id, TabEvent::Edit(event));
    }

    fn line_of(&self, value: &str) -> StudioLine {
        tab(&self.app, self.id)
            .model()
            .expect("a model")
            .lines
            .iter()
            .find(|line| line.value == value)
            .cloned()
            .expect("the line")
    }

    fn mpn_on(&self, sheet: &PathBuf, uuid: u128) -> String {
        self.app.document_state.engines[sheet]
            .document()
            .symbols
            .iter()
            .find(|s| s.uuid == Uuid::from_u128(uuid))
            .expect("the part")
            .fields["MPN"]
            .clone()
    }

    fn type_mpn(&mut self, line: &str, text: &str) {
        self.edit(EditEvent::Started {
            line: line.to_string(),
            field: EditField::Mpn,
        });
        self.edit(EditEvent::Typed(text.to_string()));
        self.edit(EditEvent::Committed);
    }

    fn approved(&self, line: &str) -> Vec<String> {
        self.app
            .document_state
            .project_by_id(self.id)
            .expect("the project")
            .data
            .bom_alternates_of(line)
            .to_vec()
    }
}

fn row(n: u128) -> String {
    format!("{}/{}", Uuid::from_u128(1000), Uuid::from_u128(n))
}

fn suggestion(n: u128, mpn: &str) -> Suggestion {
    Suggestion {
        row: row(n),
        mpn: mpn.to_string(),
        manufacturer: "Acme".to_string(),
        lifecycle: "Active".to_string(),
    }
}

#[test]
fn an_mpn_edit_changes_every_part_of_the_line_on_two_sheets_as_one_undo_step() {
    let mut f = fixture();
    let line = f.line_of("10k");
    assert_eq!(line.designators.len(), 2, "R1 and R2 are one line");
    f.type_mpn(&line.id, "NEW-1");
    assert_eq!(f.mpn_on(&f.a, 1), "NEW-1");
    assert_eq!(f.mpn_on(&f.b, 2), "NEW-1");
    // The other line on sheet b is not the edit's.
    assert_eq!(f.mpn_on(&f.b, 3), "CAP");
    assert!(tab(&f.app, f.id).edit.cell.is_none(), "the cell closed");
    // Nothing is on disk yet: both sheets wait for Save.
    assert!(f.app.document_state.is_document_dirty(&f.a));
    assert!(f.app.document_state.is_document_dirty(&f.b));
    // One Undo on either sheet takes the whole line back.
    let a = f.a.clone();
    assert!(ctrl_z_on_sheet(&mut f.app, &a));
    assert_eq!(f.mpn_on(&f.a, 1), "OLD");
    assert_eq!(f.mpn_on(&f.b, 2), "OLD");
}

#[test]
fn a_reopened_tab_shows_the_new_mpn() {
    let mut f = fixture();
    let line = f.line_of("10k");
    f.type_mpn(&line.id, "NEW-1");
    f.app.document_view.bom_studio_tabs.remove(&f.id);
    let _ = f.app.open_bom_studio_tab(f.id);
    f.rebuild();
    assert_eq!(f.line_of("10k").mpn.as_deref(), Some("NEW-1"));
    let _ = f.app.view_bom_studio_tab(f.id);
}

#[test]
fn esc_cancels_the_edit_and_changes_nothing() {
    let mut f = fixture();
    let line = f.line_of("10k");
    let before = f.app.document_state.engines[&f.a].revision();
    f.edit(EditEvent::Started {
        line: line.id.clone(),
        field: EditField::Mpn,
    });
    f.edit(EditEvent::Typed("NEW-1".into()));
    let esc = edit_key(f.id, tab(&f.app, f.id), Key::Named(Named::Escape)).expect("Esc is taken");
    let _ = f.app.update(esc);
    assert!(tab(&f.app, f.id).edit.cell.is_none());
    assert_eq!(f.mpn_on(&f.a, 1), "OLD");
    assert_eq!(f.app.document_state.engines[&f.a].revision(), before);
}

#[test]
fn enter_commits_and_a_key_with_no_edit_open_is_not_taken() {
    let mut f = fixture();
    assert!(edit_key(f.id, tab(&f.app, f.id), Key::Named(Named::Enter)).is_none());
    let line = f.line_of("10k");
    f.edit(EditEvent::Started {
        line: line.id.clone(),
        field: EditField::Mpn,
    });
    f.edit(EditEvent::Typed("NEW-2".into()));
    let enter = edit_key(f.id, tab(&f.app, f.id), Key::Named(Named::Enter)).expect("Enter");
    let _ = f.app.update(enter);
    assert_eq!(f.mpn_on(&f.b, 2), "NEW-2");
}

#[test]
fn a_sheet_that_is_not_open_refuses_the_whole_line() {
    let mut f = fixture();
    let line = f.line_of("10k");
    f.app.document_state.engines.remove(&f.b);
    f.type_mpn(&line.id, "NEW-1");
    assert_eq!(f.mpn_on(&f.a, 1), "OLD", "all or nothing");
    assert!(
        tab(&f.app, f.id).edit.cell.is_some(),
        "what was typed stays"
    );
}

#[cfg(unix)]
#[test]
fn a_held_sheet_refuses_the_whole_line() {
    let mut f = fixture();
    let (host, book) = crate::app::test_lease_holder_host();
    f.app = f.app.with_extensions(host);
    let line = f.line_of("10k");
    crate::app::test_hold_lease(&book, &f.b);
    let before = (
        f.app.document_state.engines[&f.a].revision(),
        f.app.document_state.engines[&f.b].revision(),
    );
    f.type_mpn(&line.id, "NEW-1");
    assert_eq!(f.mpn_on(&f.a, 1), "OLD");
    assert_eq!(f.mpn_on(&f.b, 2), "OLD");
    let after = (
        f.app.document_state.engines[&f.a].revision(),
        f.app.document_state.engines[&f.b].revision(),
    );
    assert_eq!(before, after, "no sheet moved");
    assert!(tab(&f.app, f.id).edit.cell.is_some());
}

#[test]
fn add_mpn_appends_the_ticked_parts_in_order_as_one_general_step() {
    let mut f = fixture();
    let line = f.line_of("10k");
    // The line already lists one approved part.
    f.app.document_state.projects[0]
        .data
        .add_bom_alternate(&line.id, &row(10))
        .expect("listed");
    let found = vec![
        suggestion(11, "AAA"),
        suggestion(12, "BBB"),
        suggestion(13, "CCC"),
    ];
    let add = AddMpn {
        line: line.id.clone(),
        mode: AddMode::Parametric,
        query: String::new(),
        found,
        ticked: BTreeSet::new(),
    };
    f.app
        .document_view
        .bom_studio_tabs
        .get_mut(&f.id)
        .expect("the tab")
        .edit
        .add = Some(add);
    // Ticked out of order: the list's order decides.
    f.edit(EditEvent::AddTicked(row(13)));
    f.edit(EditEvent::AddTicked(row(11)));
    f.edit(EditEvent::AddConfirmed);
    assert_eq!(f.approved(&line.id), vec![row(10), row(11), row(13)]);
    assert!(tab(&f.app, f.id).edit.add.is_none(), "the card closed");
    assert!(f.app.step_project_tab_history(f.id, true));
    assert_eq!(f.approved(&line.id), vec![row(10)], "one Undo took both");
}

#[test]
fn a_line_with_no_key_keeps_no_approved_list() {
    assert!(is_keyed("mpn:OLD"));
    assert!(is_keyed(&row(1)));
    assert!(!is_keyed("refs:TP1,TP2"));
    let mut f = fixture();
    assert!(!f.bom_add(vec![("refs:TP1".into(), row(1))]));
}

impl Fixture {
    fn bom_add(&mut self, adds: Vec<(String, String)>) -> bool {
        self.app.bom_add_approved(self.id, adds)
    }
}

#[test]
fn accept_all_appends_to_every_line_as_one_step() {
    let mut f = fixture();
    let (ten_k, cap) = (f.line_of("10k"), f.line_of("1uF"));
    let review = vec![
        Proposal {
            line: ten_k.id.clone(),
            found: Some(suggestion(21, "AAA")),
            verdict: Verdict::Pending,
        },
        Proposal {
            line: cap.id.clone(),
            found: Some(suggestion(22, "BBB")),
            verdict: Verdict::Pending,
        },
    ];
    f.app
        .document_view
        .bom_studio_tabs
        .get_mut(&f.id)
        .expect("the tab")
        .edit
        .review = Some(review);
    f.edit(EditEvent::AcceptAll);
    assert_eq!(f.approved(&ten_k.id), vec![row(21)]);
    assert_eq!(f.approved(&cap.id), vec![row(22)]);
    let verdicts: Vec<Verdict> = tab(&f.app, f.id)
        .edit
        .review
        .as_ref()
        .expect("the review stays")
        .iter()
        .map(|p| p.verdict)
        .collect();
    assert_eq!(verdicts, vec![Verdict::Accepted, Verdict::Accepted]);
    assert!(f.app.step_project_tab_history(f.id, true));
    assert!(f.approved(&ten_k.id).is_empty() && f.approved(&cap.id).is_empty());
}

#[test]
fn accept_and_reject_judge_one_line_each() {
    let mut f = fixture();
    let (ten_k, cap) = (f.line_of("10k"), f.line_of("1uF"));
    let proposal = |line: &StudioLine, n| Proposal {
        line: line.id.clone(),
        found: Some(suggestion(n, "X")),
        verdict: Verdict::Pending,
    };
    f.app
        .document_view
        .bom_studio_tabs
        .get_mut(&f.id)
        .expect("the tab")
        .edit
        .review = Some(vec![proposal(&ten_k, 31), proposal(&cap, 32)]);
    f.edit(EditEvent::ProposalAccepted(ten_k.id.clone()));
    f.edit(EditEvent::ProposalRejected(cap.id.clone()));
    assert_eq!(f.approved(&ten_k.id), vec![row(31)]);
    assert!(
        f.approved(&cap.id).is_empty(),
        "a rejected part is not added"
    );
    // Accept all after that finds nothing pending.
    f.edit(EditEvent::AcceptAll);
    assert_eq!(f.approved(&ten_k.id), vec![row(31)]);
}

#[test]
fn the_row_menu_items_are_live_or_greyed_by_what_the_line_has() {
    let built = built();
    let by_value = |value: &str| {
        built
            .model
            .lines
            .iter()
            .find(|line| line.value == value)
            .expect("the line")
    };
    // A line named by its MPN, with a place: everything but the approved
    // list, which it has none of yet.
    let live = menu_live(by_value("B340A"), true);
    assert!(live.add_mpn && live.find_alternates && live.cross_probe && live.copy_mpn);
    assert!(!live.show_approved, "no approved parts to show");
    // Approved parts to show.
    assert!(menu_live(by_value("10uF"), true).show_approved);
    // No MPN: Copy MPN is greyed. A line named by its parts has no key to
    // keep an approved list under, and with no place nothing to probe.
    let live = menu_live(by_value("TestPoint"), false);
    assert!(!live.add_mpn && !live.find_alternates && !live.copy_mpn);
    assert!(!live.cross_probe && !live.show_approved);
}

#[test]
fn a_right_press_opens_the_menu_on_the_line_and_selects_it() {
    let mut f = fixture();
    let line = f.line_of("1uF");
    f.edit(EditEvent::MenuOpened(line.id.clone()));
    let menu = tab(&f.app, f.id).edit.menu.clone().expect("open");
    assert_eq!(menu.line, line.id);
    assert_eq!(
        tab(&f.app, f.id).selected.as_deref(),
        Some(line.id.as_str())
    );
    let _ = f.app.view_bom_studio_tab(f.id);
    let esc = edit_key(f.id, tab(&f.app, f.id), Key::Named(Named::Escape)).expect("Esc");
    let _ = f.app.update(esc);
    assert!(tab(&f.app, f.id).edit.menu.is_none());
}

#[test]
fn the_cells_say_what_to_type_and_what_is_missing() {
    let f = fixture();
    let i18n = &f.app.ui_state.i18n;
    assert_eq!(
        t!(i18n, ids::BOM_STUDIO_TYPE_MPN).into_string(),
        "Type an MPN"
    );
    assert_eq!(
        t!(i18n, ids::BOM_STUDIO_ADD_MPN_CELL).into_string(),
        "Add MPN"
    );
    assert_eq!(
        t!(i18n, ids::BOM_STUDIO_ISSUE_NO_FOOTPRINT).into_string(),
        "No footprint"
    );
    assert_eq!(
        t!(i18n, ids::BOM_STUDIO_ADD_NOTE).into_string(),
        "Tick one or more. They join the end of the approved list."
    );
}

#[test]
fn the_field_an_edit_writes_is_the_one_the_part_carries() {
    let mut symbol = part(1, "R1", "10k", "");
    symbol.fields.clear();
    assert_eq!(field_key(Some(&symbol), EditField::Mpn), "MPN");
    assert_eq!(field_key(None, EditField::Supplier), "Supplier");
    symbol.fields.insert("part number".into(), "X".into());
    assert_eq!(field_key(Some(&symbol), EditField::Mpn), "part number");
    symbol.fields.insert("MPN".into(), String::new());
    assert_eq!(
        field_key(Some(&symbol), EditField::Mpn),
        "part number",
        "a filled field wins over an empty one"
    );
}

#[test]
fn a_line_named_by_its_mpn_follows_the_edit() {
    assert_eq!(
        id_after_mpn("mpn:OLD", "new-1").as_deref(),
        Some("mpn:NEW-1")
    );
    assert_eq!(id_after_mpn("mpn:OLD", "  "), None);
    assert_eq!(id_after_mpn(&row(1), "NEW"), None);
}

#[test]
fn suggestions_match_the_lines_package_and_rating() {
    assert_eq!(package_candidates("C_0805"), vec!["C_0805", "0805"]);
    assert!(package_candidates("  ").is_empty());
    assert_eq!(
        rating_text("Capacitor MLCC 25V X7R").as_deref(),
        Some("25V")
    );
    assert_eq!(rating_text("Resistor thick film"), None);
}

/// #3748 (app-tabs-1-8): an approved row names its MPN and maker by the
/// stored key alone; any other key reads as itself.
#[test]
fn an_approved_row_reads_as_its_mpn_and_maker_and_another_key_as_itself() {
    let (mut app, _) = crate::app::bom_tab::tests_data::shown();
    let library = Uuid::now_v7();
    let part = crate::app::bom_tab::tests_refresh_data::row("RC0603", library, "M-1");
    let key = format!("{library}/{}", part.row_id);
    let other_row = format!("{library}/{}", Uuid::now_v7());
    app.library = crate::app::bom_tab::tests_refresh::open_library(library, vec![part]);
    assert_eq!(app.bom_row_label(&key), "RC0603 · Acme");
    let upper = key.to_uppercase();
    assert_eq!(app.bom_row_label(&upper), upper, "only the stored form");
    assert_eq!(app.bom_row_label(&other_row), other_row);
    let other_library = format!("{}/{}", Uuid::now_v7(), key.split_once('/').unwrap().1);
    assert_eq!(app.bom_row_label(&other_library), other_library);
    assert_eq!(app.bom_row_label("no-slash"), "no-slash");
}

impl Fixture {
    fn stranded(&self) -> Vec<String> {
        self.app.bom_stranded(self.id)
    }

    /// `row(n)` listed under `key`, straight into the project.
    fn list(&mut self, key: &str, rows: &[u128]) {
        for n in rows {
            self.app.document_state.projects[0]
                .data
                .add_bom_alternate(key, &row(*n))
                .expect("listed");
        }
    }
}

#[test]
fn an_mpn_edit_moves_the_approved_list_as_a_step_of_its_own() {
    let mut f = fixture();
    let line = f.line_of("10k");
    f.list(&line.id, &[10, 11]);
    let said = |needle: &str| crate::diagnostics::logged_count(needle);
    let before = said("NEW-MV");
    f.type_mpn(&line.id, "NEW-MV");
    assert!(f.approved("mpn:OLD").is_empty());
    assert_eq!(f.approved("mpn:NEW-MV"), vec![row(10), row(11)]);
    assert_eq!(said("NEW-MV"), before + 1, "Messages says so");
    // Two undo steps: the project's, then the sheets'.
    assert!(f.app.step_project_tab_history(f.id, true));
    assert_eq!(f.approved("mpn:OLD"), vec![row(10), row(11)]);
    assert_eq!(f.mpn_on(&f.a, 1), "NEW-MV", "the sheets are still edited");
    let a = f.a.clone();
    assert!(ctrl_z_on_sheet(&mut f.app, &a));
    assert_eq!(f.mpn_on(&f.a, 1), "OLD");
}

#[test]
fn undoing_only_the_sheet_strands_the_list_and_the_tab_says_so() {
    let mut f = fixture();
    let line = f.line_of("10k");
    f.list(&line.id, &[10]);
    f.type_mpn(&line.id, "NEW-S");
    f.rebuild();
    assert!(f.stranded().is_empty());
    let a = f.a.clone();
    assert!(ctrl_z_on_sheet(&mut f.app, &a));
    let said = crate::diagnostics::logged_count("NEW-S");
    f.rebuild();
    assert_eq!(f.stranded(), vec!["mpn:NEW-S".to_string()]);
    assert_eq!(
        crate::diagnostics::logged_count("NEW-S"),
        said + 1,
        "one Messages line per build"
    );
    let _ = f.app.view_bom_studio_tab(f.id);
}

#[test]
fn move_to_line_fixes_it_as_one_step_and_undo_strands_it_again() {
    let mut f = fixture();
    let line = f.line_of("10k");
    f.list(&line.id, &[10]);
    f.type_mpn(&line.id, "NEW-T");
    let a = f.a.clone();
    assert!(ctrl_z_on_sheet(&mut f.app, &a));
    f.rebuild();
    assert_eq!(f.stranded(), vec!["mpn:NEW-T".to_string()]);
    f.edit(EditEvent::MoveListRequested("mpn:NEW-T".into()));
    f.edit(EditEvent::ListMoved {
        from: "mpn:NEW-T".into(),
        to: "mpn:OLD".into(),
    });
    f.rebuild();
    assert_eq!(f.approved("mpn:OLD"), vec![row(10)]);
    assert!(f.stranded().is_empty());
    assert!(tab(&f.app, f.id).edit.moving.is_none());
    assert!(f.app.step_project_tab_history(f.id, true));
    f.rebuild();
    assert_eq!(f.stranded(), vec!["mpn:NEW-T".to_string()], "one undo");
}

/// Add MPN and Move to line on a held project store nothing, keep the card
/// and the move open, and leave one line in Messages: the hold's own.
#[test]
fn a_held_project_keeps_the_add_card_and_the_move_and_says_why_once() {
    use crate::app::document_lease::tests::{HELD_REASON, hold, holder_host, release};
    let mut f = fixture();
    let (host, book) = holder_host();
    f.app = f.app.with_extensions(host);
    f.list("mpn:GONE", &[10]);
    let add = AddMpn {
        line: "mpn:OLD".into(),
        mode: AddMode::Parametric,
        query: "typed".into(),
        found: vec![suggestion(11, "AAA")],
        ticked: BTreeSet::from([row(11)]),
    };
    let tabs = &mut f.app.document_view.bom_studio_tabs;
    tabs.get_mut(&f.id).expect("the tab").edit.add = Some(add);
    f.edit(EditEvent::MoveListRequested("mpn:GONE".into()));
    let moved = EditEvent::ListMoved {
        from: "mpn:GONE".into(),
        to: "mpn:OLD".into(),
    };
    // A name no other test logs, so the lines can be counted.
    let project = f._dir.path().join("HeldBomEdit.snxprj");
    f.app.document_state.projects[0].path = project.clone();
    let held = format!("Not changed: HeldBomEdit.snxprj cannot be edited now. {HELD_REASON}");
    let before = crate::diagnostics::logged_count(&held);
    hold(&book, &project);

    f.edit(EditEvent::AddConfirmed);
    f.edit(moved.clone());
    assert!(f.approved("mpn:OLD").is_empty(), "nothing is stored");
    assert_eq!(f.approved("mpn:GONE"), vec![row(10)]);
    let edit = &tab(&f.app, f.id).edit;
    let card = edit.add.as_ref().expect("the card stays open");
    assert_eq!(card.query, "typed");
    assert!(card.ticked.contains(&row(11)), "what was ticked stays");
    assert!(edit.moving.is_some(), "the move stays open");
    // A line that wraps the hold's own would count too.
    let said = crate::diagnostics::logged_count(&held);
    assert_eq!(said, before + 1, "the hold is said once");

    release(&book);
    f.edit(EditEvent::AddConfirmed);
    f.edit(moved);
    assert_eq!(f.approved("mpn:OLD"), vec![row(11), row(10)]);
    assert!(tab(&f.app, f.id).edit.add.is_none());
}

#[test]
fn an_mpn_edit_of_a_line_named_by_its_library_row_is_refused_and_changes_nothing() {
    let mut f = fixture_of(Some((Uuid::from_u128(77), Uuid::from_u128(5))));
    let line = f.line_of("10k");
    assert!(
        !line.id.starts_with("mpn:"),
        "named by its row: {}",
        line.id
    );
    let before = crate::diagnostics::logged_count("comes from the library part");
    f.type_mpn(&line.id, "NEW-LIB");
    assert_eq!(f.mpn_on(&f.a, 1), "OLD");
    assert_eq!(f.mpn_on(&f.b, 2), "OLD");
    assert_eq!(
        crate::diagnostics::logged_count("comes from the library part"),
        before + 1,
        "Messages says why"
    );
    assert!(
        tab(&f.app, f.id).edit.cell.is_some(),
        "the cell stays open with what was typed"
    );
}

#[test]
fn a_rule_and_a_fixed_cell_follow_the_mpn_with_no_alternates_and_strand_visibly() {
    let mut f = fixture();
    let line = f.line_of("10k");
    let cell = signex_types::project::BomFixedCell {
        mpn: "OLD".into(),
        distributor: "LCSC".into(),
        unknown: Default::default(),
    };
    f.app.document_state.projects[0]
        .data
        .fix_bom_cell(&line.id, cell.clone())
        .expect("fixed");
    f.type_mpn(&line.id, "NEW-F");
    let data = &f.app.document_state.projects[0].data;
    assert!(data.bom_alternates.iter().all(|e| e.line != "mpn:OLD"));
    assert_eq!(data.bom_pick_in(None, "mpn:NEW-F").1, Some(&cell));
    f.rebuild();
    assert!(f.stranded().is_empty());
    // Only the sheet undone: the entry has no rows, and is still listed.
    let a = f.a.clone();
    assert!(ctrl_z_on_sheet(&mut f.app, &a));
    f.rebuild();
    assert_eq!(f.stranded(), vec!["mpn:NEW-F".to_string()]);
}

#[test]
fn moving_into_a_key_with_a_list_keeps_its_order_and_adds_no_duplicate() {
    let mut f = fixture();
    let line = f.line_of("10k");
    f.list(&line.id, &[10, 11]);
    f.list("mpn:NEW-M", &[11, 12]);
    f.type_mpn(&line.id, "NEW-M");
    assert_eq!(
        f.approved("mpn:NEW-M"),
        vec![row(11), row(12), row(10)],
        "its own rows first, then the ones it lacked"
    );
    assert!(f.approved("mpn:OLD").is_empty());
}

// The Add MPN and Find alternates searches run off the update thread (#3908).

impl Fixture {
    /// An open library holding one part per MPN.
    fn with_parts(&mut self, mpns: &[&str]) {
        let lib = Uuid::from_u128(1000);
        let rows = mpns
            .iter()
            .map(|mpn| library_row(mpn, lib, "M-1"))
            .collect();
        let library = open_library(lib, rows);
        self.app
            .library
            .open_libraries
            .extend(library.open_libraries);
        self.app.library.data_version += 1;
    }

    /// The messages the task of `event` sends, not fed back yet.
    fn answers_of(&mut self, driver: &mut TaskDriver, event: EditEvent) -> Vec<Message> {
        let task = self.app.update(Message::from(BomStudioMsg::Tab {
            project_id: self.id,
            event: TabEvent::Edit(event),
        }));
        driver.outputs(task).expect("the search answers")
    }

    fn land(&mut self, answers: Vec<Message>) {
        for message in answers {
            let _ = self.app.update(message);
        }
    }

    fn found(&self) -> Vec<String> {
        let add = tab(&self.app, self.id).edit.add.as_ref().expect("the card");
        add.found.iter().map(|s| s.mpn.clone()).collect()
    }

    fn review_lines(&self) -> Option<Vec<String>> {
        let review = tab(&self.app, self.id).edit.review.as_ref()?;
        Some(review.iter().map(|p| p.line.clone()).collect())
    }
}

#[test]
fn add_mpn_searches_off_the_update_thread_and_drops_a_superseded_answer() {
    let mut f = fixture();
    f.with_parts(&["ALPHA-1", "BRAVO-2"]);
    let line = f.line_of("10k");
    let mut driver = TaskDriver::new();
    let opened = f.answers_of(&mut driver, EditEvent::AddRequested(line.id.clone()));
    assert!(
        tab(&f.app, f.id).edit.add.is_none(),
        "update ran no search: the card waits for the answer"
    );
    f.land(opened);
    let card = tab(&f.app, f.id)
        .edit
        .add
        .as_ref()
        .expect("the card opened");
    assert_eq!(card.line, line.id);
    let mode = f.answers_of(&mut driver, EditEvent::AddModeChanged(AddMode::Mpn));
    f.land(mode);
    let bravo = f.answers_of(&mut driver, EditEvent::AddQueryEdited("BRAVO".into()));
    f.land(bravo);
    assert_eq!(f.found(), vec!["BRAVO-2".to_string()]);
    // A search superseded before it answers: the words show at once, the
    // suggestions shown stay until the newer answer lands.
    let stale = f.answers_of(&mut driver, EditEvent::AddQueryEdited("ALPHA".into()));
    assert_eq!(
        f.found(),
        vec!["BRAVO-2".to_string()],
        "kept until an answer"
    );
    let fresh = f.answers_of(&mut driver, EditEvent::AddQueryEdited("BRAVO-2".into()));
    assert_eq!(
        tab(&f.app, f.id)
            .edit
            .add
            .as_ref()
            .map(|a| a.query.as_str()),
        Some("BRAVO-2")
    );
    f.land(fresh);
    f.land(stale);
    assert_eq!(
        f.found(),
        vec!["BRAVO-2".to_string()],
        "the superseded answer is dropped"
    );
    // Cancel drops a search still running: the card stays closed.
    let late = f.answers_of(&mut driver, EditEvent::AddQueryEdited("ALPHA".into()));
    f.edit(EditEvent::AddCancelled);
    f.land(late);
    assert!(
        tab(&f.app, f.id).edit.add.is_none(),
        "a late answer reopens nothing"
    );
}

#[test]
fn find_alternates_searches_off_the_update_thread_and_drops_a_superseded_answer() {
    let mut f = fixture();
    let (ten_k, cap) = (f.line_of("10k"), f.line_of("1uF"));
    let mut driver = TaskDriver::new();
    let stale = f.answers_of(
        &mut driver,
        EditEvent::FindRequested(Some(ten_k.id.clone())),
    );
    assert_eq!(
        f.review_lines(),
        None,
        "update ran no search: the review waits for the answer"
    );
    let fresh = f.answers_of(&mut driver, EditEvent::FindRequested(Some(cap.id.clone())));
    f.land(fresh);
    assert_eq!(f.review_lines(), Some(vec![cap.id.clone()]));
    f.land(stale);
    assert_eq!(
        f.review_lines(),
        Some(vec![cap.id.clone()]),
        "the superseded answer is dropped"
    );
    // Close drops a search still running.
    let late = f.answers_of(
        &mut driver,
        EditEvent::FindRequested(Some(ten_k.id.clone())),
    );
    f.edit(EditEvent::ReviewClosed);
    f.land(late);
    assert_eq!(f.review_lines(), None, "a late answer reopens nothing");
}

#[test]
fn a_failed_search_logs_why_and_keeps_what_is_shown() {
    let mut f = fixture();
    let (ten_k, cap) = (f.line_of("10k"), f.line_of("1uF"));
    let mut driver = TaskDriver::new();
    let opened = f.answers_of(&mut driver, EditEvent::AddRequested(ten_k.id.clone()));
    f.land(opened);
    let shown = tab(&f.app, f.id).edit.add.clone();
    let _running = f.answers_of(&mut driver, EditEvent::AddQueryEdited("ALPHA".into()));
    let generation = tab(&f.app, f.id).edit.search.add.expect("a search awaited");
    let why = "bom-3908-add-search-failed";
    let before = crate::diagnostics::logged_count(why);
    f.edit(EditEvent::AddAnswered {
        generation,
        card: Err(why.to_string()),
    });
    assert_eq!(crate::diagnostics::logged_count(why), before + 1, "logged");
    assert_eq!(tab(&f.app, f.id).edit.search.add, None, "no longer awaited");
    let card = tab(&f.app, f.id).edit.add.clone().expect("the card stays");
    assert_eq!(card.found, shown.expect("the card opened").found);
    assert_eq!(card.query, "ALPHA");

    let _running = f.answers_of(&mut driver, EditEvent::FindRequested(Some(cap.id.clone())));
    let generation = tab(&f.app, f.id)
        .edit
        .search
        .review
        .expect("a search awaited");
    let why = "bom-3908-review-search-failed";
    let before = crate::diagnostics::logged_count(why);
    f.edit(EditEvent::ReviewAnswered {
        generation,
        review: Err(why.to_string()),
    });
    assert_eq!(crate::diagnostics::logged_count(why), before + 1, "logged");
    assert_eq!(tab(&f.app, f.id).edit.search.review, None);
    assert_eq!(f.review_lines(), None, "no review opens on a failure");
}
