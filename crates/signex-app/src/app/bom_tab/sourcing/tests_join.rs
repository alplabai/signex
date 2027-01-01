//! #2793, where the units meet: the one selection bar, the Sourcing
//! pane's "+ Add MPN", the Preferred radio (an MPN edit of the whole line and a swap
//! in its approved list) and a line's own overage.

use std::collections::{BTreeMap, HashMap};
use std::path::PathBuf;

use iced::Size;
use signex_library::ManufacturerPart;
use signex_output::bom::studio::{Overage, RowFacts, RowFactsBook, StudioSettings};
use signex_types::project::BomPickRule;
use signex_types::schematic::{SchematicSheet, Symbol};
use uuid::Uuid;

use super::SourcingEvent;
use super::tests::{LINE_1, app_with};
use crate::app::bom_tab::build::{BuildExtras, build_studio};
use crate::app::bom_tab::msg::{BomStudioMsg, TabEvent};
use crate::app::bom_tab::tests_data::{ctrl_z_on_sheet, send, tab};
use crate::app::handlers::menu::export::tests::{app_workspace, open_with};
use crate::app::state::ProjectId;
use crate::app::{Message, Signex};
use crate::layout_probe::{LaidOutText, lay_out_texts, messages_on_click};
use crate::library::state::{LibraryDisplaySettings, OpenLibrary};
use crate::test_scope::OwnLines;

const WINDOW: Size = Size::new(2000.0, 1000.0);

fn texts(app: &Signex, id: ProjectId) -> Vec<LaidOutText> {
    lay_out_texts(app.view_bom_studio_tab(id), WINDOW)
        .into_iter()
        .map(|t| LaidOutText {
            text: t.text.replace(['\u{2068}', '\u{2069}'], ""),
            bounds: t.bounds,
        })
        .collect()
}

fn click(app: &mut Signex, id: ProjectId, label: &str) {
    let sent = messages_on_click(app.view_bom_studio_tab(id), WINDOW, label);
    assert!(!sent.is_empty(), "{label} sends something");
    for message in sent {
        let _ = app.update(message);
    }
}

/// [`click`], with the tasks the click returns run to the end: the Add MPN
/// and Find alternates searches answer off the update thread (#3908).
fn click_settled(app: &mut Signex, id: ProjectId, label: &str) {
    let sent = messages_on_click(app.view_bom_studio_tab(id), WINDOW, label);
    assert!(!sent.is_empty(), "{label} sends something");
    let mut driver = crate::task_driver::TaskDriver::new();
    for message in sent {
        driver.send(app, message).expect("the click's tasks finish");
    }
}

// The one selection bar.

#[test]
fn one_selection_bar_holds_both_actions_in_the_mockups_order() {
    let (mut app, id) = app_with(&[]);
    send(&mut app, id, TabEvent::LineChecked(LINE_1.into()));
    send(&mut app, id, TabEvent::LineChecked("mpn:Q-1".into()));
    let t = texts(&app, id);
    let count: Vec<&LaidOutText> = t.iter().filter(|t| t.text == "2 lines selected").collect();
    assert_eq!(count.len(), 1, "one bar says how many lines are selected");
    let row = count[0].bounds.y;
    let on_the_bar = |label: &str| -> Vec<f32> {
        t.iter()
            .filter(|t| t.text == label && (t.bounds.y - row).abs() < 20.0)
            .map(|t| t.bounds.x)
            .collect()
    };
    let order = [
        "2 lines selected",
        "Find alternates",
        "Pick cheapest in stock",
        "Clear",
    ];
    let xs: Vec<f32> = order
        .iter()
        .map(|label| {
            let found = on_the_bar(label);
            assert_eq!(found.len(), 1, "{label} once on the bar");
            found[0]
        })
        .collect();
    assert!(xs.windows(2).all(|pair| pair[0] < pair[1]), "{xs:?}");
    assert_eq!(
        t.iter()
            .filter(|t| t.text == "Pick cheapest in stock")
            .count(),
        1
    );
    // Each button keeps its own unit's message.
    click(&mut app, id, "Pick cheapest in stock");
    assert_eq!(
        app.document_state.projects[0].data.bom_pick_of(LINE_1).0,
        BomPickRule::Fixed
    );
    click_settled(&mut app, id, "Find alternates");
    assert!(tab(&app, id).edit.review.is_some(), "the review opened");
    click(&mut app, id, "Clear");
    assert!(tab(&app, id).checked.is_empty());
    assert!(
        !texts(&app, id)
            .iter()
            .any(|t| t.text == "Pick cheapest in stock"),
        "no bar while nothing is ticked"
    );
}

// + Add MPN in the Sourcing pane.

#[test]
fn the_panes_add_mpn_opens_the_card_the_row_menu_opens() {
    let (mut app, id) = app_with(&[]);
    assert!(tab(&app, id).edit.add.is_none());
    click_settled(&mut app, id, "Add MPN");
    let add = tab(&app, id).edit.add.as_ref().expect("the card opened");
    assert_eq!(add.line, LINE_1);
    // The row menu's entry opens the same card for the same line.
    let from_pane = add.clone();
    send(
        &mut app,
        id,
        TabEvent::Edit(crate::app::bom_tab::edit::EditEvent::AddCancelled),
    );
    crate::task_driver::TaskDriver::new()
        .send(
            &mut app,
            Message::from(BomStudioMsg::Tab {
                project_id: id,
                event: TabEvent::Edit(crate::app::bom_tab::edit::EditEvent::AddRequested(
                    LINE_1.into(),
                )),
            }),
        )
        .expect("the search answers");
    assert_eq!(tab(&app, id).edit.add.as_ref(), Some(&from_pane));
}

// A line's own overage.

#[test]
fn a_lines_own_overage_is_set_cleared_and_kept_across_a_reopen() {
    let (mut app, id) = app_with(&[]);
    let project = app.document_state.projects[0].path.clone();
    let edit = |app: &mut Signex, text: &str| {
        send(
            app,
            id,
            TabEvent::Sourcing(SourcingEvent::LineOverageEdited {
                line: LINE_1.into(),
                text: text.into(),
            }),
        );
    };
    let generation = |app: &Signex| tab(app, id).build.generation;
    let before = generation(&app);
    edit(&mut app, "5");
    let five = BTreeMap::from([(LINE_1.to_string(), Overage::percent(5))]);
    assert_eq!(tab(&app, id).line_overage, five);
    assert_eq!(generation(&app), before + 1, "the lines need again");
    assert_eq!(tab(&app, id).overage, crate::bom_overage::DEFAULT);
    // The project keeps it (#3715).
    let data = |app: &Signex| app.document_state.projects[0].data.clone();
    assert_eq!(
        data(&app).bom_line_overages(),
        BTreeMap::from([(LINE_1.to_string(), 500)])
    );
    assert!(
        !data(&app).holds_bom_overage(),
        "the project's own overage is not touched"
    );
    // Text that is no number changes nothing but the box.
    edit(&mut app, "lots");
    assert_eq!(tab(&app, id).line_overage, five);
    assert_eq!(generation(&app), before + 1);
    assert_eq!(
        tab(&app, id).sourcing.overage_draft,
        Some((LINE_1.to_string(), "lots".to_string()))
    );
    // What the project file holds reads back, and a tab opened again starts
    // on it.
    edit(&mut app, "5");
    let bytes = signex_types::project::encode_project(&data(&app)).expect("encodes");
    let read = signex_types::project::parse_project_bytes(&project, &bytes, |_| false)
        .expect("reads back");
    assert_eq!(read.bom_line_overage(LINE_1), Some(500));
    app.document_view.bom_studio_tabs.remove(&id);
    let _ = app.open_bom_studio_tab(id);
    assert_eq!(tab(&app, id).line_overage, five);
    // An empty box gives the line the project's overage again.
    let before = generation(&app);
    edit(&mut app, " ");
    assert!(tab(&app, id).line_overage.is_empty());
    assert_eq!(generation(&app), before + 1);
    assert!(data(&app).bom_line_overages().is_empty());
    assert!(data(&app).bom_alternates.is_empty(), "nothing stored");
}

// The Preferred radio.

struct Swap {
    _dir: tempfile::TempDir,
    app: Signex,
    id: ProjectId,
    a: PathBuf,
    b: PathBuf,
    old_row: String,
    new_row: String,
}

fn part(n: u128, reference: &str, mpn: &str) -> Symbol {
    Symbol {
        uuid: Uuid::from_u128(n),
        lib_id: "Device:R".to_string(),
        reference: reference.to_string(),
        value: "10k".to_string(),
        footprint: "R_0603".to_string(),
        fields: HashMap::from([("MPN".to_string(), mpn.to_string())]),
        ..Default::default()
    }
}

fn library_row(n: u128, mpn: &str) -> signex_library::ComponentRow {
    let mut row = crate::library::component_preview::test_row();
    row.row_id = Uuid::from_u128(n);
    row.primary_mpn = ManufacturerPart::draft("Acme", mpn);
    row
}

/// Two sheets with R1 and R2, one 10k line named by its MPN `old`, an open
/// library with a row for `old` and one for `new`, and the project listing
/// the row of `new` as the line's approved alternate.
fn swap_fixture(old: &str, new: &str) -> Swap {
    let dir = tempfile::tempdir().expect("a folder");
    let mut app = app_workspace(&dir.path().to_string_lossy(), &["a.snxsch", "b.snxsch"]);
    let (a, b) = (dir.path().join("a.snxsch"), dir.path().join("b.snxsch"));
    let sheet = |symbols| SchematicSheet {
        symbols,
        ..Default::default()
    };
    open_with(&mut app.document_state, &a, sheet(vec![part(1, "R1", old)]));
    open_with(&mut app.document_state, &b, sheet(vec![part(2, "R2", old)]));
    let id = app.document_state.projects[0].id;
    app.document_state.active_project = Some(id);
    let library_id = Uuid::from_u128(77);
    let key = |n: u128| format!("{library_id}/{}", Uuid::from_u128(n));
    let (old_row, new_row) = (key(1), key(2));
    app.library.open_libraries.push(OpenLibrary {
        root: PathBuf::from("/tmp/prefer/P.snxlib"),
        display_name: "P".into(),
        library_id,
        tables: HashMap::from([(
            "Parts".to_string(),
            vec![library_row(1, old), library_row(2, new)],
        )]),
        cached_components: Vec::new(),
        cached_symbols: Vec::new(),
        cached_footprints: Vec::new(),
        cached_sims: Vec::new(),
        cached_classes: Vec::new(),
        observed_stamp: None,
        dangling: Default::default(),
        pricing: Default::default(),
        alternate_supply: Default::default(),
        own_edit_stamp: None,
        display: LibraryDisplaySettings::default(),
        provenance: Default::default(),
    });
    app.document_state.projects[0]
        .data
        .add_bom_alternate(&format!("mpn:{old}"), &new_row)
        .expect("listed");
    let _ = app.open_bom_studio_tab(id);
    let mut swap = Swap {
        _dir: dir,
        app,
        id,
        a,
        b,
        old_row,
        new_row,
    };
    swap.rebuild(new);
    swap
}

impl Swap {
    /// The build the update thread asks for, run here and handed back; the
    /// library names the listed row as `new`.
    fn rebuild(&mut self, new: &str) {
        let (ctx, opts) = self
            .app
            .gather_bom_inputs(self.id, None, 1)
            .expect("the sheets are open");
        let facts: RowFactsBook = HashMap::from([(
            self.new_row.clone(),
            RowFacts {
                mpn: new.to_string(),
                manufacturer: Some("Acme".to_string()),
                lifecycle: Some("Active".to_string()),
            },
        )]);
        let extras = BuildExtras {
            newest: None,
            facts,
        };
        let settings = StudioSettings {
            build_quantity: 1,
            ..Default::default()
        };
        let answer = build_studio(ctx, opts, settings, extras);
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

    fn prefer(&mut self, line: &str, part: usize) {
        send(
            &mut self.app,
            self.id,
            TabEvent::Sourcing(SourcingEvent::PreferredPicked {
                line: line.to_string(),
                part,
            }),
        );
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

#[test]
fn the_radio_makes_an_alternate_the_preferred_part_and_the_old_one_takes_its_place() {
    let mut f = swap_fixture("OLD-SWAP", "NEW-SWAP");
    assert_eq!(f.approved("mpn:OLD-SWAP"), vec![f.new_row.clone()]);
    // The two lines name the new MPN, only the second names the old one.
    // The pick is handled in `update`, on this thread.
    let caught = OwnLines::begin();
    f.prefer("mpn:OLD-SWAP", 1);
    // Every part of the line, on both sheets.
    assert_eq!(f.mpn_on(&f.a, 1), "NEW-SWAP");
    assert_eq!(f.mpn_on(&f.b, 2), "NEW-SWAP");
    // The list followed the MPN and the old part sits where the new one was.
    assert!(f.approved("mpn:OLD-SWAP").is_empty());
    assert_eq!(f.approved("mpn:NEW-SWAP"), vec![f.old_row.clone()]);
    assert_eq!(caught.count("NEW-SWAP"), 2, "Messages says so");
    assert_eq!(caught.count("OLD-SWAP"), 1);
    // The tab follows the new line.
    assert_eq!(tab(&f.app, f.id).selected.as_deref(), Some("mpn:NEW-SWAP"));
    // Two undo steps, as for any MPN edit that moves a list: the project's,
    // then the sheets'.
    assert!(f.app.step_project_tab_history(f.id, true));
    assert_eq!(f.approved("mpn:OLD-SWAP"), vec![f.new_row.clone()]);
    assert!(f.approved("mpn:NEW-SWAP").is_empty());
    assert_eq!(f.mpn_on(&f.a, 1), "NEW-SWAP", "the sheets are still edited");
    let a = f.a.clone();
    assert!(ctrl_z_on_sheet(&mut f.app, &a));
    assert_eq!(f.mpn_on(&f.a, 1), "OLD-SWAP");
    assert_eq!(f.mpn_on(&f.b, 2), "OLD-SWAP");
}

#[test]
fn the_new_part_takes_the_place_the_old_one_leaves_among_other_alternates() {
    let mut f = swap_fixture("OLD-PLACE", "NEW-PLACE");
    let other = format!("{}/{}", Uuid::from_u128(77), Uuid::from_u128(3));
    f.app.document_state.projects[0]
        .data
        .add_bom_alternate("mpn:OLD-PLACE", &other)
        .expect("listed");
    f.rebuild("NEW-PLACE");
    f.prefer("mpn:OLD-PLACE", 1);
    assert_eq!(
        f.approved("mpn:NEW-PLACE"),
        vec![f.old_row.clone(), other],
        "the old part is first, where the new one was"
    );
}

#[test]
fn a_sheet_that_is_not_open_refuses_the_swap_and_changes_nothing() {
    let mut f = swap_fixture("OLD-CLOSED", "NEW-CLOSED");
    f.app.document_state.engines.remove(&f.b);
    f.prefer("mpn:OLD-CLOSED", 1);
    assert_eq!(f.mpn_on(&f.a, 1), "OLD-CLOSED", "all or nothing");
    assert_eq!(f.approved("mpn:OLD-CLOSED"), vec![f.new_row.clone()]);
    assert!(f.approved("mpn:NEW-CLOSED").is_empty());
}

#[test]
fn an_old_part_no_library_row_names_refuses_the_swap_and_changes_nothing() {
    let mut f = swap_fixture("OLD-LOST", "NEW-LOST");
    // The library no longer has a row for the part that is preferred now.
    f.app.library.open_libraries[0]
        .tables
        .get_mut("Parts")
        .expect("the table")
        .retain(|row| row.row_id != Uuid::from_u128(1));
    // The pick is handled in `update`, on this thread.
    let caught = OwnLines::begin();
    f.prefer("mpn:OLD-LOST", 1);
    assert_eq!(f.mpn_on(&f.a, 1), "OLD-LOST");
    assert_eq!(f.approved("mpn:OLD-LOST"), vec![f.new_row.clone()]);
    assert_eq!(caught.count("OLD-LOST"), 1, "Messages says why");
}

#[cfg(unix)]
#[test]
fn a_held_sheet_refuses_the_swap_and_changes_nothing() {
    let mut f = swap_fixture("OLD-HELD", "NEW-HELD");
    let (host, book) = crate::app::test_lease_holder_host();
    f.app = f.app.with_extensions(host);
    crate::app::test_hold_lease(&book, &f.b);
    f.prefer("mpn:OLD-HELD", 1);
    assert_eq!(f.mpn_on(&f.a, 1), "OLD-HELD");
    assert_eq!(f.mpn_on(&f.b, 2), "OLD-HELD");
    assert_eq!(f.approved("mpn:OLD-HELD"), vec![f.new_row.clone()]);
}

#[test]
fn the_preferred_parts_own_radio_changes_nothing() {
    let mut f = swap_fixture("OLD-OWN", "NEW-OWN");
    f.prefer("mpn:OLD-OWN", 0);
    assert_eq!(f.mpn_on(&f.a, 1), "OLD-OWN");
    assert_eq!(f.approved("mpn:OLD-OWN"), vec![f.new_row.clone()]);
}

#[test]
fn a_variant_view_refuses_the_swap_and_changes_nothing() {
    let mut f = swap_fixture("OLD-VAR", "NEW-VAR");
    f.app
        .document_view
        .bom_studio_tabs
        .get_mut(&f.id)
        .expect("the tab")
        .variant = Some("Lite".to_string());
    // The pick is handled in `update`, on this thread.
    let caught = OwnLines::begin();
    f.prefer("mpn:OLD-VAR", 1);
    assert_eq!(f.mpn_on(&f.a, 1), "OLD-VAR");
    assert_eq!(f.mpn_on(&f.b, 2), "OLD-VAR");
    assert_eq!(f.approved("mpn:OLD-VAR"), vec![f.new_row.clone()]);
    assert!(f.approved("mpn:NEW-VAR").is_empty());
    let data = &f.app.document_state.projects[0].data;
    assert!(!data.holds_bom_picks(), "no override was written");
    assert_eq!(caught.count("Switch to Base"), 1, "Messages says why");
}
