//! What a Reload, the folder probe, the History panel and a History restore
//! make of each kind of tab. A page shares the path of the document it
//! belongs to, and still answers for itself.

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use crate::app::handlers::document_files::restore_kind_of;
use crate::app::restore_job::RestoreKind;
use crate::app::state::document_kinds::{document_kinds, in_reverse_order};
use crate::app::state::{DiskReloadEnd, ProjectId};
use crate::app::{ComponentEditorTab, Signex, TabKind};

/// What becomes of the file behind one kind of tab.
struct Rule {
    /// A Reload that read the file lands in the tab.
    reloads: bool,
    /// The tab's folder is probed for its case rule.
    probes: bool,
    /// What a History restore reads the file back as.
    restored_as: Option<RestoreKind>,
    /// The file whose commits the History panel lists.
    history: HistoryOf,
}

/// Which path the History panel follows for a tab.
enum HistoryOf {
    Nothing,
    /// The path of the tab.
    Tab,
    /// The path its kind carries, whatever the tab's own is.
    Held,
}

const NOTHING: Rule = Rule {
    reloads: false,
    probes: false,
    restored_as: None,
    history: HistoryOf::Nothing,
};

const fn document(kind: RestoreKind) -> Rule {
    Rule {
        reloads: true,
        probes: true,
        restored_as: Some(kind),
        history: HistoryOf::Tab,
    }
}

/// One row per kind of tab: its pattern, a sample of it, its rule. A new
/// `TabKind` stops the build at `rule_of`, and the row that mends it adds the
/// sample too.
macro_rules! tab_rules {
    ($($pattern:pat => $sample:expr, $rule:expr;)+) => {
        pub(super) fn every_tab() -> Vec<TabKind> {
            vec![$($sample),+]
        }

        fn rule_of(tab: &TabKind) -> Rule {
            match tab {
                $($pattern => $rule,)+
            }
        }
    };
}

tab_rules! {
    TabKind::Schematic => TabKind::Schematic, document(RestoreKind::Schematic);
    TabKind::Pcb => TabKind::Pcb, document(RestoreKind::Pcb);
    TabKind::SymbolEditor(_) => TabKind::SymbolEditor(file("s.snxsym")),
        document(RestoreKind::Symbol);
    TabKind::FootprintEditor(_) => TabKind::FootprintEditor(file("f.snxfpt")),
        document(RestoreKind::Footprint);
    TabKind::BlockDiagram(_) => TabKind::BlockDiagram(file("d.snxblk")),
        Rule {
            probes: false,
            history: HistoryOf::Held,
            ..document(RestoreKind::BlockDiagram)
        };
    TabKind::LibraryBrowser(_) => TabKind::LibraryBrowser(file("l.snxlib")),
        Rule {
            restored_as: Some(RestoreKind::Library),
            history: HistoryOf::Held,
            ..NOTHING
        };
    TabKind::ComponentEditor(_) => TabKind::ComponentEditor(row()),
        Rule { restored_as: Some(RestoreKind::Library), ..NOTHING };
    TabKind::GerberViewer => TabKind::GerberViewer, NOTHING;
    TabKind::OutputJob => TabKind::OutputJob, NOTHING;
    TabKind::Notebook(_) => TabKind::Notebook(project()), NOTHING;
    TabKind::DesignReport(_) => TabKind::DesignReport(project()), NOTHING;
    TabKind::Project(_) => TabKind::Project(project()), NOTHING;
    TabKind::Rules(_) => TabKind::Rules(project()), NOTHING;
    TabKind::VariantManager(_) => TabKind::VariantManager(project()), NOTHING;
    TabKind::BomStudio(_) => TabKind::BomStudio(project()), NOTHING;
    TabKind::DesignChecklist(_) => TabKind::DesignChecklist(project()), NOTHING;
    TabKind::LayerStack => TabKind::LayerStack, NOTHING;
    TabKind::PolygonManager => TabKind::PolygonManager, NOTHING;
    TabKind::LengthMatching => TabKind::LengthMatching, NOTHING;
    TabKind::PinTable => TabKind::PinTable, NOTHING;
}

fn file(name: &str) -> PathBuf {
    Path::new("/w").join(name)
}

fn project() -> ProjectId {
    ProjectId::mint(&mut 1)
}

fn row() -> ComponentEditorTab {
    ComponentEditorTab {
        library_path: file("l.snxlib"),
        table: "parts".into(),
        row_id: signex_library::RowId::new(),
    }
}

/// Run `check` on every kind of tab, each the only tab of the app, with the
/// path of its file in a folder of its own.
pub(super) fn on_each_tab(mut check: impl FnMut(&mut Signex, &TabKind, &Path)) {
    let (mut app, _task) = Signex::new();
    for (index, kind) in every_tab().into_iter().enumerate() {
        let path = file(&format!("tab-{index}")).join("shown");
        app.document_state.tabs = vec![super::tab(&path, kind.clone())];
        check(&mut app, &kind, &path);
    }
}

#[test]
fn every_kind_of_tab_is_sampled_once() {
    let tabs = every_tab();
    let kinds: HashSet<_> = tabs.iter().map(std::mem::discriminant).collect();
    assert_eq!(kinds.len(), tabs.len());
}

#[test]
fn a_reload_lands_in_a_document_with_a_reader_and_in_no_page() {
    on_each_tab(|app, tab, path| {
        let docs = &mut app.document_state;
        let read_from = docs.begin_disk_reload(path);
        let ended = docs.disk_reload_ended(path, read_from, Ok(()));
        let want = if rule_of(tab).reloads {
            DiskReloadEnd::Land { index: 0, file: () }
        } else {
            DiskReloadEnd::NotOpen
        };
        assert_eq!(ended, want, "{tab:?}");
    });
}

#[test]
fn the_folder_of_a_sheet_a_board_and_a_library_draft_is_probed() {
    on_each_tab(|app, tab, path| {
        let _probe = app.warm_document_dir_probes();
        let folder = path.parent().expect("the file has a folder");
        let probing = app.document_state.dir_case.is_probing(folder);
        assert_eq!(probing, rule_of(tab).probes, "{tab:?}");
    });
}

#[test]
fn a_restore_reads_each_tab_as_what_it_shows() {
    for tab in every_tab() {
        assert_eq!(restore_kind_of(&tab), rule_of(&tab).restored_as, "{tab:?}");
    }
}

/// The path a tab's kind carries.
fn held_path(tab: &TabKind) -> Option<PathBuf> {
    match tab {
        TabKind::BlockDiagram(path) | TabKind::LibraryBrowser(path) => Some(path.clone()),
        _ => None,
    }
}

#[test]
fn history_lists_the_file_of_a_document_a_restore_brings_back_and_of_no_page() {
    on_each_tab(|app, tab, path| {
        app.document_state.active_tab = 0;
        let want = match rule_of(tab).history {
            HistoryOf::Nothing => None,
            HistoryOf::Tab => Some(path.to_path_buf()),
            HistoryOf::Held => Some(held_path(tab).expect("the kind carries a path")),
        };
        assert_eq!(app.history_target_path(), want, "{tab:?}");
    });
}

/// A library has no reader here: its tab reloads it from its adapter.
#[test]
fn every_tab_restored_as_a_file_has_the_one_reader_of_it() {
    for tab in every_tab() {
        let Some(kind) = rule_of(&tab).restored_as else {
            continue;
        };
        let readers = document_kinds()
            .into_iter()
            .filter_map(|document| document.file_reader())
            .filter(|reader| reader.reads() == kind)
            .count();
        let want = usize::from(kind != RestoreKind::Library);
        assert_eq!(readers, want, "{tab:?}");
    }
}

/// ADR-0006: "a test permutes the order of the kinds".
#[test]
fn every_tab_answers_the_same_with_the_kinds_in_reverse_order() {
    let checks: [fn(); 4] = [
        a_reload_lands_in_a_document_with_a_reader_and_in_no_page,
        the_folder_of_a_sheet_a_board_and_a_library_draft_is_probed,
        a_restore_reads_each_tab_as_what_it_shows,
        history_lists_the_file_of_a_document_a_restore_brings_back_and_of_no_page,
    ];
    for check in checks {
        in_reverse_order(check);
    }
}
