//! `query_cross_references` answers from the net index Signex keeps for the
//! open project. Its key covers the open sheets only, so a switch that
//! changed closed sheets has to drop the index, and a build that ran over the
//! switch, itself. The open sheet places two closed ones; `VCC` is a Global
//! label on all three until the switch, and on the open one only after it.

use iced::Task;
use serde_json::Value;

use super::{OPEN, Scene, answered, brought_by, write_sheet};
use crate::app::command::CommandOutcome;
use crate::app::handlers::menu::export::tests::sheet_with_net;

const QUERY: &str = "query_cross_references";
/// Pages 2 and 3.
const CLOSED: [&str; 2] = ["second.snxsch", "third.snxsch"];

fn scene() -> Scene {
    let dir = tempfile::tempdir().expect("a folder");
    let open = sheet_with_net("R1", "VCC", &CLOSED);
    write_sheet(dir.path(), OPEN, open.clone());
    write_sheet(dir.path(), CLOSED[0], sheet_with_net("R2", "VCC", &[]));
    write_sheet(dir.path(), CLOSED[1], sheet_with_net("R3", "VCC", &[]));
    Scene::of(dir, &[OPEN, CLOSED[0], CLOSED[1]], open)
}

impl Scene {
    /// The checkout writes page `page` as the other branch has it.
    fn check_out_page(&self, page: usize) {
        self.write_page(page, "GND");
    }

    /// The checkout failed and puts page `page` back.
    fn put_page_back(&self, page: usize) {
        self.write_page(page, "VCC");
    }

    fn write_page(&self, page: usize, net: &str) {
        let reference = ["R2", "R3"][page - 2];
        let sheet = sheet_with_net(reference, net, &[]);
        write_sheet(&self.folder, CLOSED[page - 2], sheet);
    }

    fn ask_references(&mut self) -> (CommandOutcome, Task<crate::app::Message>) {
        self.ask(QUERY, &self.folder.join(OPEN))
    }

    fn references(&mut self) -> Vec<u64> {
        let asked = self.ask_references();
        pages(&answered(QUERY, self.outcome(asked, Task::none())))
    }
}

/// The pages the open sheet's label goes on.
fn pages(answer: &Value) -> Vec<u64> {
    let placements = answer["labels"][0]["placements"].as_array();
    (placements.expect("placements").iter())
        .flat_map(|placement| placement["targets"].as_array().expect("targets"))
        .map(|target| target["page"].as_u64().expect("a page"))
        .collect()
}

#[test]
fn an_index_kept_from_before_a_switch_is_not_answered() {
    let mut scene = scene();
    assert_eq!(scene.references(), [2, 3]);

    scene.begin_switch();
    scene.check_out_page(2);
    scene.check_out_page(3);
    let landed = scene.land_switch(&CLOSED);
    let asked = scene.ask_references();
    let outcome = scene.outcome(asked, landed);

    assert_eq!(pages(&answered(QUERY, outcome)), Vec::<u64>::new());
}

/// The build read page 2 before the checkout wrote it and page 3 after: of
/// no branch, though no open sheet changed.
#[test]
fn an_index_built_over_a_switch_is_not_answered() {
    let mut scene = scene();
    let (asked, build) = scene.ask_references();
    let CommandOutcome::Deferred { mut ticket } = asked else {
        panic!("the build has not run: {asked:?}");
    };
    scene.begin_switch();
    scene.check_out_page(3);
    let left = scene.step(build);
    scene.check_out_page(2);
    let landed = scene.land_switch(&CLOSED);
    scene.settle(landed);
    scene.settle(left);

    let outcome = scene.finished(&mut ticket).expect("an outcome");
    assert_eq!(pages(&answered(QUERY, outcome)), Vec::<u64>::new());
    assert_eq!(scene.references(), Vec::<u64>::new(), "nor kept");
}

/// The switch fails and puts page 3 back, but the build read it while it was
/// of the other branch.
#[test]
fn an_index_built_over_a_refused_switch_is_not_answered() {
    let mut scene = scene();
    let (asked, build) = scene.ask_references();
    let CommandOutcome::Deferred { mut ticket } = asked else {
        panic!("the build has not run: {asked:?}");
    };
    scene.begin_switch();
    scene.check_out_page(3);
    let left = scene.step(build);
    scene.put_page_back(3);
    let refused = scene.refuse_switch();
    scene.settle(refused);
    scene.settle(left);

    let outcome = scene.finished(&mut ticket).expect("an outcome");
    assert_eq!(pages(&answered(QUERY, outcome)), [2, 3]);
    assert_eq!(scene.references(), [2, 3], "nor kept");
}

/// It lands only after the switch, when a build of the files as they are now
/// may have landed already.
#[test]
fn an_index_built_over_a_switch_does_not_replace_a_newer_one() {
    let mut scene = scene();
    let (_, build) = scene.ask_references();
    scene.begin_switch();
    scene.check_out_page(3);
    let late = brought_by(build);
    scene.check_out_page(2);
    let landed = scene.land_switch(&CLOSED);
    scene.settle(landed);
    assert_eq!(scene.references(), Vec::<u64>::new());

    let left = scene.report(late);
    scene.settle(left);

    assert_eq!(scene.references(), Vec::<u64>::new());
}

/// A build that never lands holds back neither its query nor the next one.
#[test]
fn a_build_lost_in_a_switch_keeps_no_slot() {
    let mut scene = scene();
    let (asked, build) = scene.ask_references();
    let CommandOutcome::Deferred { mut ticket } = asked else {
        panic!("the build has not run: {asked:?}");
    };
    scene.begin_switch();
    drop(build);
    scene.check_out_page(2);
    let landed = scene.land_switch(&CLOSED[..1]);
    scene.settle(landed);

    let outcome = scene.finished(&mut ticket).expect("an outcome");
    assert_eq!(pages(&answered(QUERY, outcome)), [3]);
    assert_eq!(scene.references(), [3]);
}

/// A document opened while the index was built: the build is of the state
/// before, and the query reads again.
#[test]
fn an_index_built_while_a_document_opens_is_not_answered() {
    let mut scene = scene();
    let (asked, build) = scene.ask_references();
    let read = brought_by(build);
    scene.check_out_page(2);
    let opened = (scene.app).open_or_focus_sheet_path(scene.folder.join(CLOSED[0]));
    assert!(opened, "the closed sheet opens");

    let left = scene.report(read);
    let outcome = scene.outcome((asked, left), Task::none());

    assert_eq!(pages(&answered(QUERY, outcome)), [3]);
}

/// The window reads the kept index too: it shows the old one until the new
/// one lands, which it asks for by itself.
#[test]
fn the_window_builds_the_index_again_after_a_switch() {
    let mut scene = scene();
    scene.app.document_state.active_path = Some(scene.folder.join(OPEN));
    assert_eq!(scene.references(), [2, 3]);
    let project = scene.app.document_state.projects[0].id;
    let open = scene.folder.join(OPEN);
    let shown = |scene: &Scene| -> usize {
        let index = &scene.app.document_view.net_nav.index;
        let data = index.latest(project).expect("an index to show");
        let page = data.cross_refs.for_page(&open, None);
        page.map_or(0, |page| page.labels.iter().map(|(_, on)| on.len()).sum())
    };
    assert_eq!(shown(&scene), 2, "the label goes on");

    scene.begin_switch();
    scene.check_out_page(2);
    scene.check_out_page(3);
    let landed = scene.land_switch(&CLOSED);
    assert_eq!(shown(&scene), 2, "the old one until then");
    scene.settle(landed);

    assert_eq!(shown(&scene), 0);
}
