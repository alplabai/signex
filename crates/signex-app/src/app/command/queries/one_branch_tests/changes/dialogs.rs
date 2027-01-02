//! The dialogs of the three changes. Each reads for its list as an export
//! reads; the person then chooses from that list, so when the project goes to
//! another state the list is refused and not made again behind them.

use iced::Task;

use super::super::{AFTER, BEFORE, OPEN, PROJECT, Scene, brought_by};
use super::{
    ON_BOARD, assert_untouched, land_closed_switch, leave_open_sheet_behind, on_board, on_sheets,
    switch, synced_scene,
};
use crate::app::{BackAnnotateMsg, CompareBoardMsg, Message, UpdatePcbMsg};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Dialog {
    Update,
    Compare,
    Back,
}

const DIALOGS: [Dialog; 3] = [Dialog::Update, Dialog::Compare, Dialog::Back];

impl Dialog {
    fn name(self) -> String {
        format!("{self:?}")
    }

    /// Open it from the project in view. Its read is in the task.
    fn open(self, scene: &mut Scene) -> Task<Message> {
        let project = scene.app.document_state.projects[0].id;
        scene.app.update(match self {
            Self::Update => UpdatePcbMsg::RequestedForProject(project).into(),
            Self::Compare => CompareBoardMsg::Requested.into(),
            Self::Back => BackAnnotateMsg::Requested.into(),
        })
    }

    /// Press Refresh, or Compare Again. Its read is in the task.
    fn refresh(self, scene: &mut Scene) -> Task<Message> {
        scene.app.update(match self {
            Self::Update => UpdatePcbMsg::RefreshRequested.into(),
            Self::Compare => CompareBoardMsg::CompareAgainRequested.into(),
            Self::Back => BackAnnotateMsg::RefreshRequested.into(),
        })
    }

    /// Press the button that makes the change.
    fn press(self, scene: &mut Scene) {
        let task = scene.app.update(match self {
            Self::Update => UpdatePcbMsg::ExecuteRequested.into(),
            Self::Compare => CompareBoardMsg::ApplyRequested.into(),
            Self::Back => BackAnnotateMsg::ExecuteRequested.into(),
        });
        scene.settle(task);
    }

    fn is_open(self, scene: &Scene) -> bool {
        let ui = &scene.app.ui_state;
        match self {
            Self::Update => ui.update_pcb.is_some(),
            Self::Compare => ui.compare_board.is_some(),
            Self::Back => ui.back_annotate.is_some(),
        }
    }

    /// Whether its list is shown and can be used.
    fn is_ready(self, scene: &Scene) -> bool {
        let ui = &scene.app.ui_state;
        match self {
            Self::Update => ui.update_pcb.as_ref().is_some_and(|d| d.is_ready()),
            Self::Compare => ui.compare_board.as_ref().is_some_and(|d| d.is_ready()),
            Self::Back => ui.back_annotate.as_ref().is_some_and(|d| d.is_ready()),
        }
    }

    /// Why it has no list.
    fn failure(self, scene: &Scene) -> String {
        let ui = &scene.app.ui_state;
        let why = match self {
            Self::Update => ui.update_pcb.as_ref().and_then(|d| d.failure()),
            Self::Compare => ui.compare_board.as_ref().and_then(|d| d.failure()),
            Self::Back => ui.back_annotate.as_ref().and_then(|d| d.failure()),
        };
        why.unwrap_or_else(|| panic!("`{self:?}` has a list"))
            .to_string()
    }

    /// What it says about the change that was not made.
    fn refusal(self, scene: &Scene) -> String {
        let ui = &scene.app.ui_state;
        let refused = |verdict: Option<&Result<(), String>>| verdict?.as_ref().err().cloned();
        let why = match self {
            Self::Update => refused(ui.update_pcb.as_ref().and_then(|d| d.validation())),
            Self::Compare => (ui.compare_board.as_ref())
                .and_then(|d| d.error())
                .map(str::to_string),
            Self::Back => refused(ui.back_annotate.as_ref().and_then(|d| d.validation())),
        };
        why.unwrap_or_else(|| panic!("`{self:?}` refused nothing"))
    }

    /// The change was made from the design of `parts`, and the dialog closed.
    fn assert_made(self, scene: &Scene, parts: [&'static str; 2]) {
        assert!(!self.is_open(scene), "`{self:?}` is still open");
        if self == Self::Back {
            assert_eq!(on_sheets(scene), ON_BOARD);
        } else {
            assert_eq!(on_board(scene), parts, "{self:?}");
        }
    }
}

#[test]
fn a_dialog_opened_before_the_reload_shows_the_new_branch() {
    for dialog in DIALOGS {
        let mut scene = synced_scene();
        let reloads = switch(&mut scene);

        let opened = dialog.open(&mut scene);
        assert!(scene.is_waiting(), "`{dialog:?}` did not wait");
        assert!(!dialog.is_ready(&scene), "{dialog:?}");
        scene.settle(reloads);
        scene.settle(opened);
        assert!(dialog.is_ready(&scene), "`{dialog:?}` has no list");
        dialog.press(&mut scene);

        dialog.assert_made(&scene, AFTER);
    }
}

#[test]
fn a_dialog_whose_project_changed_while_it_read_reads_again() {
    for dialog in DIALOGS {
        let mut scene = synced_scene();
        let opened = dialog.open(&mut scene);
        let read = brought_by(opened);
        let reloads = switch(&mut scene);

        let left = scene.report(read);

        assert!(!dialog.is_ready(&scene), "`{dialog:?}` shows what it read");
        scene.settle(reloads);
        scene.settle(left);
        assert!(dialog.is_ready(&scene), "`{dialog:?}` has no list");
        dialog.press(&mut scene);
        dialog.assert_made(&scene, AFTER);
    }
}

/// The switch changes the closed sheet only, so no open document tells that
/// the list is out of date.
#[test]
fn a_list_made_before_a_switch_changes_nothing_and_says_why() {
    for dialog in DIALOGS {
        let mut scene = synced_scene();
        let opened = dialog.open(&mut scene);
        scene.settle(opened);
        assert!(dialog.is_ready(&scene), "`{dialog:?}` has no list");
        scene.begin_switch();
        let landed = land_closed_switch(&mut scene);
        scene.settle(landed);

        dialog.press(&mut scene);

        assert_untouched(&scene, &dialog.name());
        assert!(dialog.is_open(&scene), "{dialog:?}");
        let why = dialog.refusal(&scene);
        assert!(why.contains("Nothing was changed"), "{dialog:?}: {why}");
        assert!(why.contains(PROJECT), "{dialog:?}: {why}");
    }
}

#[test]
fn a_dialog_with_a_sheet_left_behind_has_no_list_and_names_the_sheet() {
    for dialog in DIALOGS {
        let mut scene = synced_scene();
        let reloads = switch(&mut scene);
        leave_open_sheet_behind(&mut scene, reloads);

        let opened = dialog.open(&mut scene);
        scene.settle(opened);

        let why = dialog.failure(&scene);
        assert!(why.contains("Nothing was changed"), "{dialog:?}: {why}");
        assert!(why.contains(OPEN), "{dialog:?}: {why}");
        assert_untouched(&scene, &dialog.name());
    }
}

/// The project was closed and opened again, so the dialog's project is gone
/// and another one has its file.
fn reopen_project(scene: &mut Scene) {
    let docs = &mut scene.app.document_state;
    docs.projects[0].id = docs.mint_project_id();
    docs.active_project = Some(docs.projects[0].id);
}

#[test]
fn a_dialog_whose_project_was_opened_again_while_it_waited_ends_its_read() {
    for dialog in DIALOGS {
        let mut scene = synced_scene();
        let reloads = switch(&mut scene);
        let opened = dialog.open(&mut scene);
        assert!(scene.is_waiting(), "`{dialog:?}` did not wait");
        reopen_project(&mut scene);

        scene.settle(reloads);
        scene.settle(opened);

        let why = dialog.failure(&scene);
        assert!(why.contains("no longer open"), "{dialog:?}: {why}");
        assert_untouched(&scene, &dialog.name());
    }
}

#[test]
fn a_refresh_after_the_project_was_opened_again_ends_its_read() {
    for dialog in DIALOGS {
        let mut scene = synced_scene();
        let opened = dialog.open(&mut scene);
        scene.settle(opened);
        assert!(dialog.is_ready(&scene), "`{dialog:?}` has no list");
        reopen_project(&mut scene);

        let refreshed = dialog.refresh(&mut scene);
        scene.settle(refreshed);

        let why = dialog.failure(&scene);
        assert!(why.contains("no longer open"), "{dialog:?}: {why}");
    }
}

#[test]
fn with_no_switch_no_dialog_waits() {
    for dialog in DIALOGS {
        let mut scene = synced_scene();
        scene.app.agent.read_wait = std::time::Duration::ZERO;

        let opened = dialog.open(&mut scene);
        scene.settle(opened);
        dialog.press(&mut scene);

        dialog.assert_made(&scene, BEFORE);
    }
}
