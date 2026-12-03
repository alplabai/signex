//! What a Messages row shows in its Source and Time cells: a short source
//! name for the log target a diagnostic came from, and the wall-clock time
//! it was logged; and the sheet a row names in its Document cell.

use std::path::{Path, PathBuf};

use chrono::{DateTime, TimeZone, Utc};
use signex_i18n::{MessageId, command_ids, ids};

use crate::diagnostics::{DiagnosticEntry, MessageLink};
use crate::panels::PanelMsg;

/// The short Source name of a Messages row.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum MessageSource {
    App,
    Tasks,
    Erc,
    Drc,
    Library,
    Preferences,
    Sketch,
    Project,
    /// The Gerber Viewer's reads (#2612).
    GerberViewer,
    Graphics,
    Interface,
    System,
}

impl MessageSource {
    /// The source of a diagnostic, from its code
    /// (`crate::diagnostics::diagnostic_code_from_target`, e.g.
    /// `SIGNEX-LIBRARY` or `SIGNEX_APP-DIAGNOSTICS`).
    pub(crate) fn of_code(code: &str) -> Self {
        if code.starts_with("GPU-") {
            return Self::Graphics;
        }
        let mut segments = code.split('-');
        let first = segments.next().unwrap_or_default();
        let crate_word = match first {
            "SIGNEX" | "APP" => None,
            _ => match first.strip_prefix("SIGNEX_") {
                Some(word) => Some(word),
                None => return Self::of_foreign_crate(first),
            },
        };
        crate_word
            .into_iter()
            .chain(segments)
            .find_map(Self::of_word)
            .unwrap_or(Self::App)
    }

    /// A target outside the Signex crates (a dependency's own log line).
    fn of_foreign_crate(first: &str) -> Self {
        // Graphics is read first: `ICED_WGPU` is the renderer, not `ICED`.
        const GRAPHICS: [&str; 5] = ["ICED_WGPU", "WGPU", "NAGA", "COSMIC_TEXT", "GLYPHON"];
        const INTERFACE: [&str; 2] = ["ICED", "WINIT"];
        if GRAPHICS.iter().any(|p| first.starts_with(p)) {
            Self::Graphics
        } else if INTERFACE.iter().any(|p| first.starts_with(p)) {
            Self::Interface
        } else {
            Self::System
        }
    }

    /// One crate or module word of a Signex target; `None` reads on.
    fn of_word(word: &str) -> Option<Self> {
        Some(match word {
            "TASK_DRIVER" => Self::Tasks,
            "ERC" | "ERC_DSL" => Self::Erc,
            "DRC" => Self::Drc,
            "LIBRARY" | "LIBRARY_SERVER" | "DISTRIBUTOR" | "SEARCH" | "DATABASE" => Self::Library,
            "PREFS" | "PREFERENCES" | "KEYMAP" | "FONTS" => Self::Preferences,
            "FOOTPRINT_PAD" | "BAKE" => Self::Sketch,
            w if w.starts_with("SKETCH") => Self::Sketch,
            "PROJECT" | "FORMAT" | "FS" | "HISTORY" | "NET" | "ENGINE" | "OUTPUT" => Self::Project,
            // The viewer tab's target and the reader crate's own lines.
            "GERBER_VIEWER" | "GERBER" => Self::GerberViewer,
            "GFX" | "RENDERER" => Self::Graphics,
            "WINDOW" | "UI" | "TABS" | "WIDGETS" => Self::Interface,
            _ => return None,
        })
    }

    /// The catalog message of the name.
    pub(crate) fn id(self) -> MessageId {
        match self {
            Self::App => ids::PANELS_MESSAGES_SOURCE_APP,
            Self::Tasks => ids::PANELS_MESSAGES_SOURCE_TASKS,
            Self::Erc => ids::PANELS_MESSAGES_SOURCE_ERC,
            Self::Drc => ids::PANELS_MESSAGES_SOURCE_DRC,
            Self::Library => ids::PANELS_MESSAGES_SOURCE_LIBRARY,
            Self::Preferences => ids::PANELS_MESSAGES_SOURCE_PREFERENCES,
            Self::Sketch => ids::PANELS_MESSAGES_SOURCE_SKETCH,
            Self::Project => ids::PANELS_MESSAGES_SOURCE_PROJECT,
            Self::GerberViewer => ids::PANELS_MESSAGES_SOURCE_GERBER_VIEWER,
            Self::Graphics => ids::PANELS_MESSAGES_SOURCE_GRAPHICS,
            Self::Interface => ids::PANELS_MESSAGES_SOURCE_INTERFACE,
            Self::System => ids::PANELS_MESSAGES_SOURCE_SYSTEM,
        }
    }
}

/// The log target of the line that reports bare pin touches on open.
pub(crate) const PIN_JUNCTIONS_TARGET: &str = "signex::pin_junctions";

/// What a missing-font notice's action does (#3401), on the sheet the notice
/// names and for the family it is about.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MissingFontAction {
    /// Locate font files...: the Add font file... picker of the sheet's
    /// project; the file picked is copied in and listed.
    Locate,
    /// Replace with another font...: every text of the sheet that asks for
    /// the family asks for `with` instead, as one undo step.
    Replace { with: String },
    /// Show texts: the sheet's texts that ask for the family are selected.
    ShowTexts,
}

/// One action a Messages row offers, in the order it shows them.
#[derive(Debug, Clone)]
pub(crate) enum RowAction {
    /// A link button: what it sends and its catalog label.
    Button(PanelMsg, MessageId),
    /// Replace with another font...: a list of fonts; picking one replaces
    /// `family` on `document`.
    ReplaceFont { document: PathBuf, family: String },
}

/// The actions a Messages row offers, from the row's own [`MessageLink`],
/// which names the document they act on: Repair Pin Junctions, or a missing
/// font's Locate font files..., Replace with another font... and Show texts
/// (mockup row 205).
pub(crate) fn row_actions(entry: &DiagnosticEntry) -> Vec<RowAction> {
    match entry.link.clone() {
        None => Vec::new(),
        Some(link @ MessageLink::RepairPinJunctions(_)) => vec![RowAction::Button(
            PanelMsg::MessageLinkPressed(link),
            command_ids::CMD_MENU_REPAIR_PIN_JUNCTIONS,
        )],
        Some(MessageLink::MissingFont { document, family }) => {
            let acted = |action| PanelMsg::MissingFontActed {
                document: document.clone(),
                family: family.clone(),
                action,
            };
            vec![
                RowAction::Button(acted(MissingFontAction::Locate), ids::PROJECT_FONTS_LOCATE),
                RowAction::ReplaceFont {
                    document: document.clone(),
                    family: family.clone(),
                },
                RowAction::Button(
                    acted(MissingFontAction::ShowTexts),
                    ids::PROJECT_FONTS_SHOW_TEXTS,
                ),
            ]
        }
    }
}

/// What a row's Document cell shows: the file name of the sheet it names.
pub(crate) fn document_name(document: &Path) -> String {
    document.file_name().map_or_else(
        || document.display().to_string(),
        |name| name.to_string_lossy().into_owned(),
    )
}

/// The documents `rows` name, each once, by shown name: the Document
/// dropdown's entries.
pub(crate) fn named_documents(rows: &[&DiagnosticEntry]) -> Vec<PathBuf> {
    let mut documents: Vec<PathBuf> = rows.iter().filter_map(|e| e.document.clone()).collect();
    documents.sort_by_cached_key(|d| (document_name(d), d.clone()));
    documents.dedup();
    documents
}

/// `at` on the operating system's local clock as `HH:MM:SS`. Display only.
pub(crate) fn clock_time(at: DateTime<Utc>) -> String {
    clock_time_in(at, &chrono::Local)
}

/// `at` on the operating system's local clock as `HH:MM`. Display only.
pub(crate) fn clock_minutes(at: DateTime<Utc>) -> String {
    at.with_timezone(&chrono::Local).format("%H:%M").to_string()
}

fn clock_time_in<Z: TimeZone>(at: DateTime<Utc>, zone: &Z) -> String
where
    Z::Offset: std::fmt::Display,
{
    at.with_timezone(zone).format("%H:%M:%S").to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::diagnostics::diagnostic_code_from_target;

    fn source(target: &str) -> MessageSource {
        MessageSource::of_code(&diagnostic_code_from_target(target))
    }

    #[test]
    fn known_targets_get_their_short_source_name() {
        assert_eq!(source("signex::task_driver"), MessageSource::Tasks);
        assert_eq!(source("signex_app::diagnostics"), MessageSource::App);
        assert_eq!(source("signex::library"), MessageSource::Library);
        assert_eq!(source("signex_library::database"), MessageSource::Library);
        assert_eq!(source("signex::distributor"), MessageSource::Library);
        assert_eq!(source("signex_erc::rules"), MessageSource::Erc);
        assert_eq!(
            source("signex_app::app::handlers::erc::erc_run"),
            MessageSource::Erc
        );
        assert_eq!(source("signex::keymap"), MessageSource::Preferences);
        assert_eq!(source("signex::sketch_constraints"), MessageSource::Sketch);
        assert_eq!(source("signex::project"), MessageSource::Project);
        assert_eq!(source("signex_net::netlist"), MessageSource::Project);
        assert_eq!(source("signex_engine::history"), MessageSource::Project);
        assert_eq!(source("signex_output::pdf"), MessageSource::Project);
        assert_eq!(source("signex::window"), MessageSource::Interface);
        assert_eq!(source("signex"), MessageSource::App);
    }

    /// #2612: the Gerber Viewer's rows have a Source of their own, from
    /// the viewer's target and from the reader crate; the exporter's Gerber
    /// writer stays under Project.
    #[test]
    fn the_gerber_viewer_has_its_own_source() {
        let viewer = source(crate::app::gerber_read::TARGET);
        assert_eq!(viewer, MessageSource::GerberViewer);
        assert_eq!(viewer.id(), ids::PANELS_MESSAGES_SOURCE_GERBER_VIEWER);
        assert_eq!(
            source("signex_gerber::package"),
            MessageSource::GerberViewer
        );
        assert_eq!(
            source("signex_app::app::gerber_viewer::update"),
            MessageSource::GerberViewer
        );
        assert_eq!(source("signex_output::gerber"), MessageSource::Project);
    }

    #[test]
    fn graphics_records_and_foreign_crates_are_named_too() {
        assert_eq!(
            MessageSource::of_code("GPU-ADAPTER-SELECTED"),
            MessageSource::Graphics
        );
        assert_eq!(source("wgpu_core::device"), MessageSource::Graphics);
        assert_eq!(source("iced_winit::program"), MessageSource::Interface);
        assert_eq!(source("iced_wgpu::window"), MessageSource::Graphics);
        assert_eq!(source("reqwest::connect"), MessageSource::System);
        assert_eq!(MessageSource::of_code("APP-EVENT"), MessageSource::App);
    }

    /// The bare-touch report links to Repair Pin Junctions on its own sheet
    /// (2026-11-19); a row without a link offers none, whatever its target.
    #[test]
    fn the_bare_touch_line_links_to_the_repair() {
        let path = std::path::PathBuf::from("/w/a.snxsch");
        let entry = |link| DiagnosticEntry {
            id: 1,
            level: crate::diagnostics::DiagnosticLevel::Warning,
            code: diagnostic_code_from_target(PIN_JUNCTIONS_TARGET),
            message: "a.snxsch: 1 pin touches a wire without a junction".to_string(),
            at: Utc::now(),
            link,
            document: None,
            object: None,
        };
        let linked = entry(Some(MessageLink::RepairPinJunctions(path.clone())));
        let actions = row_actions(&linked);
        let [RowAction::Button(PanelMsg::MessageLinkPressed(link), label)] = actions.as_slice()
        else {
            panic!("one link button: {actions:?}");
        };
        assert_eq!(*link, MessageLink::RepairPinJunctions(path));
        assert_eq!(*label, command_ids::CMD_MENU_REPAIR_PIN_JUNCTIONS);
        let id = crate::keymap::AppCommandId::new("repair_pin_junctions").expect("a catalog id");
        assert!(crate::app::command::bridge::is_dispatchable(&id));
        assert!(row_actions(&entry(None)).is_empty());
    }

    /// #3401 (mockup row 205): a missing font's notice offers Locate font
    /// files..., Replace with another font... and Show texts, in that order,
    /// each on the sheet and family it names.
    #[test]
    fn a_missing_font_notice_offers_locate_replace_and_show_texts() {
        let path = std::path::PathBuf::from("/w/power.snxsch");
        let entry = DiagnosticEntry {
            id: 1,
            level: crate::diagnostics::DiagnosticLevel::Warning,
            code: diagnostic_code_from_target("signex::fonts"),
            message: "Font 'Carrier Sans' is not installed".to_string(),
            at: Utc::now(),
            link: Some(MessageLink::MissingFont {
                document: path.clone(),
                family: "Carrier Sans".into(),
            }),
            document: None,
            object: None,
        };
        let actions = row_actions(&entry);
        let [
            RowAction::Button(locate, locate_label),
            RowAction::ReplaceFont { document, family },
            RowAction::Button(show, show_label),
        ] = actions.as_slice()
        else {
            panic!("Locate, Replace and Show texts: {actions:?}");
        };
        assert_eq!(*locate_label, ids::PROJECT_FONTS_LOCATE);
        assert_eq!(*show_label, ids::PROJECT_FONTS_SHOW_TEXTS);
        assert_eq!((document, family.as_str()), (&path, "Carrier Sans"));
        let acted = |msg: &PanelMsg| match msg {
            PanelMsg::MissingFontActed {
                document,
                family,
                action,
            } if *document == path && family == "Carrier Sans" => Some(action.clone()),
            _ => None,
        };
        assert_eq!(acted(locate), Some(MissingFontAction::Locate));
        assert_eq!(acted(show), Some(MissingFontAction::ShowTexts));
    }

    #[test]
    fn the_time_cell_is_the_wall_clock_to_the_second() {
        let at = DateTime::parse_from_rfc3339("2026-11-11T14:32:08.750Z")
            .expect("valid instant")
            .with_timezone(&Utc);
        assert_eq!(clock_time_in(at, &Utc), "14:32:08");
        let plus3 = chrono::FixedOffset::east_opt(3 * 3600).expect("valid offset");
        assert_eq!(clock_time_in(at, &plus3), "17:32:08");
    }
}
