//! Where-Used navigation: open the sheet that places a library component
//! and bring the placed symbol into view, selected.

use iced::Task;
use signex_types::schematic::{SelectedItem, SelectedKind};

use super::super::*;

impl Signex {
    /// Jump to `site`: open its sheet, select the symbol whose designator is
    /// the site's instance id and fit the view around it. A sheet that no
    /// longer opens, or a symbol that is no longer on it, is reported on the
    /// Messages panel instead of silently doing nothing.
    pub(super) fn handle_jump_to_use_site(
        &mut self,
        site: signex_library::UseSite,
    ) -> Task<Message> {
        handle_jump_to_use_site(self, site)
    }
}

fn handle_jump_to_use_site(app: &mut Signex, site: signex_library::UseSite) -> Task<Message> {
    app.ensure_sheet_open_and_active(&site.sheet_path);

    let on_target_sheet = app
        .active_tab_path()
        .is_some_and(|active| active == app.resolve_held_spelling(site.sheet_path.clone()));
    if !on_target_sheet {
        crate::diagnostics::log_warning(format!(
            "Where-Used: could not open sheet {} to show {}.",
            site.sheet_path.display(),
            site.instance_id
        ));
        return Task::none();
    }

    let found = app.active_render_snapshot().and_then(|snapshot| {
        snapshot
            .symbols
            .iter()
            .find(|symbol| app.shown_designator(symbol) == site.instance_id)
            .map(|symbol| (symbol.uuid, symbol.position))
    });
    let Some((uuid, position)) = found else {
        crate::diagnostics::log_warning(format!(
            "Where-Used: {} is no longer placed on {}.",
            site.instance_id,
            site.sheet_path.display()
        ));
        return Task::none();
    };
    app.handle_focus_at(
        position.x,
        position.y,
        Some(SelectedItem::new(uuid, SelectedKind::Symbol)),
    )
}

#[cfg(test)]
mod tests {
    use std::path::{Path, PathBuf};

    use signex_library::UseSite;
    use signex_types::schematic::{Point, SchematicSheet, SelectedKind, Symbol};

    use crate::app::Signex;
    use crate::app::handlers::menu::export::tests::{app_workspace, sheet_with_net};
    use crate::app::path_ops::settle_task;
    use crate::test_scope::OwnLines;

    fn site(sheet: &Path, instance: &str) -> UseSite {
        UseSite {
            project_path: PathBuf::from("/w/proj/p.snxprj"),
            sheet_path: sheet.to_path_buf(),
            instance_id: instance.to_string(),
        }
    }

    fn app_with_r1_at(x: f64, y: f64) -> (Signex, PathBuf, uuid::Uuid) {
        let mut app = app_workspace("/w/proj", &[]);
        let id = uuid::Uuid::now_v7();
        let path = PathBuf::from("/w/proj/a.snxsch");
        let sheet = SchematicSheet {
            uuid: uuid::Uuid::now_v7(),
            symbols: vec![Symbol {
                uuid: id,
                lib_id: "Device:R".into(),
                reference: "R1".into(),
                position: Point::new(x, y),
                ..Default::default()
            }],
            ..Default::default()
        };
        app.open_schematic_tab(path.clone(), "a".into(), sheet);
        (app, path, id)
    }

    /// Writes a sheet that places R2 at (`x`, `y`) and returns R2's id.
    fn write_sheet_with_r2_at(path: &Path, x: f64, y: f64) -> uuid::Uuid {
        let mut sheet = sheet_with_net("R2", "NET", &[]);
        sheet.symbols[0].position = Point::new(x, y);
        let part = sheet.symbols[0].uuid;
        let text = signex_types::format::SnxSchematic::new(sheet)
            .write_string()
            .expect("encode");
        std::fs::write(path, text).expect("write");
        part
    }

    #[test]
    fn jump_selects_the_placed_symbol_and_fits_the_view() {
        let (mut app, path, id) = app_with_r1_at(50.0, 40.0);
        app.interaction_state.canvas.pending_fit.set(None);
        app.interaction_state.active_canvas_mut().selected.clear();

        let _ = app.handle_jump_to_use_site(site(&path, "R1"));

        let selected = &app.interaction_state.active_canvas().selected;
        assert_eq!(selected.len(), 1);
        assert_eq!(selected[0].uuid, id);
        assert_eq!(selected[0].kind, SelectedKind::Symbol);
        let fit = app.interaction_state.canvas.pending_fit.get().expect("fit");
        assert!(fit.x < 50.0 && 50.0 < fit.x + fit.width);
        assert!(fit.y < 40.0 && 40.0 < fit.y + fit.height);
    }

    /// The part's sheet is only on disk and another one is in view: the jump
    /// opens it and shows the part there.
    #[test]
    fn jump_opens_a_closed_sheet_and_selects_the_part_on_it() {
        let dir = tempfile::tempdir().expect("tempdir");
        let closed = dir.path().join("closed.snxsch");
        let part = write_sheet_with_r2_at(&closed, 50.0, 40.0);
        let (mut app, in_view, _) = app_with_r1_at(0.0, 0.0);
        app.interaction_state.canvas.pending_fit.set(None);

        let jump = app.handle_jump_to_use_site(site(&closed, "R2"));
        settle_task(&mut app, jump);

        assert_eq!(app.document_state.active_path.as_ref(), Some(&closed));
        let tabs = &app.document_state.tabs;
        let paths: Vec<&PathBuf> = tabs.iter().map(|tab| &tab.path).collect();
        assert_eq!(paths, [&in_view, &closed]);
        let selected = &app.interaction_state.active_canvas().selected;
        assert_eq!(selected.len(), 1);
        assert_eq!(selected[0].uuid, part);
        let fit = app.interaction_state.canvas.pending_fit.get().expect("fit");
        assert!(fit.contains(iced::Point::new(50.0, 40.0)), "{fit:?}");
    }

    #[test]
    fn jump_to_a_sheet_that_is_gone_says_so_and_keeps_the_view() {
        let dir = tempfile::tempdir().expect("tempdir");
        let gone = dir.path().join("gone.snxsch");
        let (mut app, in_view, _) = app_with_r1_at(0.0, 0.0);
        app.interaction_state.canvas.pending_fit.set(None);
        let caught = OwnLines::begin();

        let jump = app.handle_jump_to_use_site(site(&gone, "R2"));
        settle_task(&mut app, jump);

        assert_eq!(app.document_state.active_path.as_ref(), Some(&in_view));
        assert_eq!(app.document_state.tabs.len(), 1);
        assert!(app.interaction_state.canvas.pending_fit.get().is_none());
        assert!(caught.said_whole(&gone, "Where-Used: could not open sheet "));
    }

    /// A Save As still writes the closed sheet: its old content is not opened
    /// (#4564).
    #[test]
    fn jump_to_a_sheet_being_saved_opens_nothing_and_keeps_the_view() {
        let dir = tempfile::tempdir().expect("tempdir");
        let closed = dir.path().join("closed.snxsch");
        write_sheet_with_r2_at(&closed, 50.0, 40.0);
        let (mut app, in_view, _) = app_with_r1_at(0.0, 0.0);
        app.interaction_state.canvas.pending_fit.set(None);
        let _job = (app.document_state.document_saves).begin(closed.clone(), Vec::new());
        let caught = OwnLines::begin();

        let jump = app.handle_jump_to_use_site(site(&closed, "R2"));
        settle_task(&mut app, jump);

        assert_eq!(app.document_state.active_path.as_ref(), Some(&in_view));
        assert_eq!(app.document_state.tabs.len(), 1);
        assert!(app.interaction_state.canvas.pending_fit.get().is_none());
        assert!(caught.said_whole(&closed, "Where-Used: could not open sheet "));
    }

    #[test]
    fn jump_to_a_missing_instance_selects_nothing() {
        let (mut app, path, _) = app_with_r1_at(50.0, 40.0);
        app.interaction_state.canvas.pending_fit.set(None);
        app.interaction_state.active_canvas_mut().selected.clear();

        let _ = app.handle_jump_to_use_site(site(&path, "R99"));

        assert!(app.interaction_state.active_canvas().selected.is_empty());
        assert!(app.interaction_state.canvas.pending_fit.get().is_none());
    }
}
