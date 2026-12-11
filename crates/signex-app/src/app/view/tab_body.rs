//! The body of a page tab: the dispatch from a tab's kind to its view, for
//! the unfocused tiled panes (#3739). A new page kind is added here.

use iced::Element;

use crate::app::{Message, Signex, TabInfo, TabKind};

impl Signex {
    /// The page `tab` shows, for the kinds that are a page of their own;
    /// `None` for a sheet, a board or a library tab, whose canvas the caller
    /// picks.
    pub(in crate::app::view) fn view_tab_body(
        &self,
        tab: &TabInfo,
    ) -> Option<Element<'_, Message>> {
        Some(match &tab.kind {
            TabKind::GerberViewer => self.view_gerber_viewer_tab(),
            TabKind::OutputJob => self.view_output_job_tab(tab.path.clone()),
            TabKind::BlockDiagram(path) => self.view_block_diagram_tab(path.clone()),
            TabKind::Project(id) => self.view_project_tab(*id),
            TabKind::Rules(id) => self.view_rules_tab(*id),
            TabKind::Notebook(id) => self.view_notebook_tab(*id),
            TabKind::DesignReport(id) => self.view_design_report_tab(*id),
            TabKind::VariantManager(id) => self.view_variant_manager_tab(*id),
            TabKind::BomStudio(id) => self.view_bom_studio_tab(*id),
            TabKind::DesignChecklist(id) => self.view_design_checklist_tab(*id),
            TabKind::LayerStack => self.view_layer_stack_tab(),
            TabKind::PolygonManager => self.view_polygon_manager_tab(),
            TabKind::LengthMatching => self.view_length_matching_tab(),
            TabKind::PinTable => self.view_pin_table_tab(&tab.path),
            _ => return None,
        })
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use crate::app::state::ProjectId;
    use crate::app::{Signex, TabInfo, TabKind};

    fn tab(kind: TabKind) -> TabInfo {
        TabInfo {
            title: "t".to_string(),
            path: PathBuf::from("t.snxnbk"),
            project_id: None,
            kind,
        }
    }

    /// An unfocused tiled pane drew a blank panel for these five kinds.
    #[test]
    fn every_page_kind_has_a_body() {
        let (app, _boot) = Signex::new();
        let id = ProjectId::test_id(1);
        for kind in [
            TabKind::Notebook(id),
            TabKind::DesignReport(id),
            TabKind::GerberViewer,
            TabKind::OutputJob,
            TabKind::BlockDiagram(PathBuf::from("b.snxblk")),
        ] {
            assert!(app.view_tab_body(&tab(kind.clone())).is_some(), "{kind:?}");
        }
        assert!(app.view_tab_body(&tab(TabKind::Schematic)).is_none());
    }
}
