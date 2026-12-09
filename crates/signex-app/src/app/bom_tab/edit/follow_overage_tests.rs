//! #3715 review: a line's own overage follows an MPN edit of the line, as
//! one General step right after the sheet edit, whichever way the line's id
//! changes: `refs:` to `mpn:` (an MPN typed), `mpn:` to `refs:` (the MPN
//! cleared; an approved list stays where it was) and `mpn:` to `mpn:`.

use std::collections::HashMap;

use signex_output::bom::studio::StudioSettings;
use signex_types::schematic::{SchematicSheet, Symbol};
use uuid::Uuid;

use super::msg::EditEvent;
use super::state::EditField;
use crate::app::bom_tab::build::{BuildExtras, build_studio};
use crate::app::bom_tab::msg::{BomStudioMsg, TabEvent};
use crate::app::bom_tab::tests_data::{send, tab};
use crate::app::handlers::menu::export::tests::{app_workspace, open_with};
use crate::app::state::ProjectId;
use crate::app::{Message, Signex};

const ALT: &str = "019df45d-af5e-7a00-8c3b-dd3bf89b40ae/019df45d-af5e-7a00-8c3b-00000000000a";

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

struct Fixture {
    _dir: tempfile::TempDir,
    app: Signex,
    id: ProjectId,
}

/// One sheet with R1 and R2, one 10k line, its MPN `mpn` (none for "").
fn fixture(mpn: &str) -> Fixture {
    let dir = tempfile::tempdir().expect("a folder");
    let mut app = app_workspace(&dir.path().to_string_lossy(), &["a.snxsch"]);
    open_with(
        &mut app.document_state,
        &dir.path().join("a.snxsch"),
        SchematicSheet {
            symbols: vec![part(1, "R1", mpn), part(2, "R2", mpn)],
            ..Default::default()
        },
    );
    let id = app.document_state.projects[0].id;
    app.document_state.active_project = Some(id);
    let _ = app.open_bom_studio_tab(id);
    let mut fixture = Fixture { _dir: dir, app, id };
    fixture.rebuild();
    fixture
}

impl Fixture {
    fn rebuild(&mut self) {
        let (ctx, opts) = self
            .app
            .gather_bom_inputs(self.id, None, 1)
            .expect("the sheet is open");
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

    fn line_id(&self) -> String {
        let model = tab(&self.app, self.id).model().expect("a model");
        assert_eq!(model.lines.len(), 1, "one line");
        model.lines[0].id.clone()
    }

    fn type_mpn(&mut self, line: &str, text: &str) {
        for event in [
            EditEvent::Started {
                line: line.to_string(),
                field: EditField::Mpn,
            },
            EditEvent::Typed(text.to_string()),
            EditEvent::Committed,
        ] {
            send(&mut self.app, self.id, TabEvent::Edit(event));
        }
    }

    fn data(&mut self) -> &mut signex_types::project::ProjectData {
        &mut self.app.document_state.projects[0].data
    }

    fn overage(&mut self, line: &str) -> Option<u32> {
        self.data().bom_line_overage(line)
    }

    fn undo_project(&mut self) -> bool {
        self.app.step_project_tab_history(self.id, true)
    }
}

#[test]
fn an_overage_follows_a_line_given_an_mpn() {
    let mut f = fixture("");
    let refs = f.line_id();
    assert_eq!(refs, "refs:R1,R2");
    f.data().set_bom_line_overage(&refs, Some(1000)).unwrap();
    f.type_mpn(&refs, "abc");
    assert_eq!(f.overage("mpn:ABC"), Some(1000));
    assert_eq!(f.overage(&refs), None);
    assert!(
        f.data()
            .bom_alternates
            .iter()
            .all(|entry| entry.line != refs),
        "no entry left under the old id"
    );
    assert!(f.undo_project(), "the overage's step");
    assert_eq!(f.overage(&refs), Some(1000));
    assert_eq!(f.overage("mpn:ABC"), None);
}

#[test]
fn an_overage_follows_a_line_whose_mpn_is_cleared_and_the_list_stays() {
    let mut f = fixture("X");
    let mpn = f.line_id();
    assert_eq!(mpn, "mpn:X");
    f.data().add_bom_alternate(&mpn, ALT).unwrap();
    f.data().set_bom_line_overage(&mpn, Some(700)).unwrap();
    f.type_mpn(&mpn, "");
    assert_eq!(f.overage("refs:R1,R2"), Some(700));
    assert_eq!(f.overage(&mpn), None);
    assert_eq!(
        f.data().bom_alternates_of(&mpn),
        [ALT],
        "the approved list stays where it was"
    );
}

#[test]
fn an_overage_only_entry_follows_an_mpn_edit() {
    let mut f = fixture("X");
    let mpn = f.line_id();
    f.data().set_bom_line_overage(&mpn, Some(400)).unwrap();
    f.type_mpn(&mpn, "Y");
    assert_eq!(f.overage("mpn:Y"), Some(400));
    assert_eq!(f.overage(&mpn), None);
}
