//! The "font is missing" notice (#510, #3401).
//!
//! A document keeps naming the family its author chose; this only *tells*
//! the user that the canvas and the exports are drawing something else. It
//! reports a family once per scope (a project, or a sheet in no project),
//! so reopening the Properties panel, editing a label or opening another
//! sheet of the project does not repeat it; the notice counts the family's
//! texts and sheets across the project (Caner, 2026-12-02, #3401 Q6).

use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::path::{Path, PathBuf};

use signex_engine::font_uses::{TextUse, text_uses, texts_asking_for};
use signex_types::font::BUNDLED_DEFAULT_FAMILY;
use signex_types::schematic::SchematicSheet;

use super::catalog::FontCatalog;
use super::project_fonts::ProjectFamilies;

/// Whether `family` is drawn in a stand-in: not the bundled default, not
/// installed, and not a project font (#3358). The one predicate the report
/// and the Properties font row share.
pub fn is_missing_family(family: &str, catalog: &FontCatalog, project: &ProjectFamilies) -> bool {
    !family.eq_ignore_ascii_case(BUNDLED_DEFAULT_FAMILY)
        && !catalog.has(family)
        && !project.has(family)
}

/// A family the documents name that this machine does not have, how many
/// text items asked for it (their own family or the document default) and
/// on how many sheets. The notice's text is the catalog's
/// (`project-fonts-missing-notice`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MissingFont {
    pub family: String,
    pub item_count: usize,
    pub sheet_count: usize,
}

/// Every missing family in `sheet`, most-used first, then by name. The open
/// projects' font families count as present.
pub fn missing_fonts(sheet: &SchematicSheet, catalog: &FontCatalog) -> Vec<MissingFont> {
    missing_fonts_in(sheet, catalog, &super::project_fonts::current())
}

/// The drawn texts of `sheet` that are drawn in a stand-in (#3401): the ones
/// the report counts and the canvas marks. The walk is the engine's
/// (`signex_engine::font_uses`), so Show texts and Replace find the same.
pub fn substituted_texts<'a>(
    sheet: &'a SchematicSheet,
    catalog: &FontCatalog,
    project: &ProjectFamilies,
) -> Vec<TextUse<'a>> {
    text_uses(sheet)
        .into_iter()
        .filter(|text| is_missing_family(text.family, catalog, project))
        .collect()
}

/// [`missing_fonts`] against an explicit set of project families.
pub fn missing_fonts_in(
    sheet: &SchematicSheet,
    catalog: &FontCatalog,
    project: &ProjectFamilies,
) -> Vec<MissingFont> {
    let mut counts: BTreeMap<String, usize> = BTreeMap::new();
    for text in substituted_texts(sheet, catalog, project) {
        *counts.entry(text.family.to_string()).or_default() += 1;
    }

    let mut missing: Vec<MissingFont> = counts
        .into_iter()
        .map(|(family, item_count)| MissingFont {
            family,
            item_count,
            sheet_count: 1,
        })
        .collect();
    missing.sort_by(|a, b| {
        b.item_count
            .cmp(&a.item_count)
            .then(a.family.cmp(&b.family))
    });
    missing
}

/// Each of `families` counted over `sheets` (#3401): the texts that ask for
/// it, whatever its case, and the sheets holding at least one. A family no
/// sheet asks for is left out; the order of `families` is kept.
pub fn project_totals<'a>(
    sheets: impl IntoIterator<Item = &'a SchematicSheet>,
    families: &[String],
) -> Vec<MissingFont> {
    let mut totals: Vec<MissingFont> = (families.iter())
        .map(|family| MissingFont {
            family: family.clone(),
            item_count: 0,
            sheet_count: 0,
        })
        .collect();
    for sheet in sheets {
        for total in &mut totals {
            let on_sheet = texts_asking_for(sheet, &total.family).len();
            if on_sheet > 0 {
                total.item_count += on_sheet;
                total.sheet_count += 1;
            }
        }
    }
    totals.retain(|total| total.item_count > 0);
    totals
}

/// A notice waiting for its project's sheets to be counted (#3401): the
/// sheet that raised it and its missing families as that sheet counts them,
/// which is what is said if the count cannot be made.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FontCountRequest {
    pub sheet: PathBuf,
    pub families: Vec<MissingFont>,
}

/// Remembers which `(scope, family)` pairs were already reported, and the
/// project notices waiting for their count. A scope is a project or a sheet
/// in no project, named by the caller.
#[derive(Debug, Default)]
pub struct MissingFontReporter {
    reported: HashSet<(String, String)>,
    pending: Vec<FontCountRequest>,
    /// `(scope, family)` pairs whose missing bold face was said (#4403).
    bold_reported: HashSet<(String, String)>,
    /// Projects whose every sheet was asked for its bold texts (#4435).
    bold_scanned: HashSet<String>,
    /// A sheet of each project waiting for that scan, oldest first.
    pending_bold: Vec<PathBuf>,
}

impl MissingFontReporter {
    /// The missing families of `sheet` not yet reported in `scope`, most-used
    /// first; each is marked reported, so it is reported once per scope.
    pub fn claim(
        &mut self,
        scope: &str,
        sheet: &SchematicSheet,
        catalog: &FontCatalog,
    ) -> Vec<MissingFont> {
        missing_fonts(sheet, catalog)
            .into_iter()
            .filter(|missing| {
                self.reported
                    .insert((scope.to_string(), missing.family.to_lowercase()))
            })
            .collect()
    }

    /// Queue a project notice for its count.
    pub fn queue(&mut self, request: FontCountRequest) {
        self.pending.push(request);
    }

    /// The project notices waiting for their count, oldest first.
    pub fn take_pending(&mut self) -> Vec<FontCountRequest> {
        std::mem::take(&mut self.pending)
    }

    /// The families of `sheet` with no bold face that a bold text asks for,
    /// not yet said in `scope`; each is marked said (#4403 review).
    pub fn claim_unheld_bold(
        &mut self,
        scope: &str,
        sheet: &SchematicSheet,
        held: impl Fn(&str, bool) -> Option<u16>,
    ) -> Vec<super::unheld_bold::UnheldBold> {
        self.claim_unheld_bold_of(scope, &super::unheld_bold::bold_asks(sheet), held)
    }

    /// [`Self::claim_unheld_bold`] for what bold texts ask, gathered from
    /// every sheet of a project (#4435).
    pub fn claim_unheld_bold_of(
        &mut self,
        scope: &str,
        asks: &BTreeSet<super::unheld_bold::BoldAsk>,
        held: impl Fn(&str, bool) -> Option<u16>,
    ) -> Vec<super::unheld_bold::UnheldBold> {
        super::unheld_bold::unheld_bold_of(asks, held)
            .into_iter()
            .filter(|unheld| {
                self.bold_reported
                    .insert((scope.to_string(), unheld.family.to_lowercase()))
            })
            .collect()
    }

    /// Queue the scan of every sheet of the project `scope` for bold texts,
    /// from its sheet at `sheet`; once per project (#4435).
    pub fn queue_bold_scan(&mut self, scope: &str, sheet: &Path) {
        if self.bold_scanned.insert(scope.to_string()) {
            self.pending_bold.push(sheet.to_path_buf());
        }
    }

    /// Let the project `scope` be scanned for bold texts again: its fonts
    /// changed, or its last scan did not read every sheet (#4475 review).
    /// What was said stays said.
    pub fn rescan_bold(&mut self, scope: &str) {
        self.bold_scanned.remove(scope);
    }

    /// The sheets whose projects wait for their bold scan, oldest first.
    pub fn take_pending_bold(&mut self) -> Vec<PathBuf> {
        std::mem::take(&mut self.pending_bold)
    }

    /// Forget `scope`, so it reports its families again.
    pub fn forget(&mut self, scope: &str) {
        self.reported.retain(|(reported, _)| reported != scope);
        self.bold_reported.retain(|(reported, _)| reported != scope);
        self.bold_scanned.remove(scope);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use signex_types::schematic::{
        HAlign, Label, LabelType, Point, SchematicSheet, TextNote, VAlign,
    };

    fn label(family: Option<&str>) -> Label {
        Label {
            font_family: family.map(str::to_string),
            style: Default::default(),
            ..Label::new("N", Point { x: 0.0, y: 0.0 }, LabelType::Net)
        }
    }

    fn note(family: Option<&str>) -> TextNote {
        TextNote {
            uuid: uuid::Uuid::now_v7(),
            text: "n".into(),
            position: Point { x: 0.0, y: 0.0 },
            rotation: 0.0,
            font_size: 1.27,
            font_family: family.map(str::to_string),
            style: Default::default(),
            justify_h: HAlign::Left,
            justify_v: VAlign::Bottom,
            locked: false,
            format: Default::default(),
            rich: Default::default(),
            fill: None,
            border_color: None,
            text_color: None,
            author: None,
        }
    }

    fn catalog() -> FontCatalog {
        FontCatalog::from_families(["Fira Mono"])
    }

    #[test]
    fn counts_items_that_ask_for_a_missing_family_directly_or_by_inheritance() {
        let sheet = SchematicSheet {
            font_family: Some("Ghost Sans".into()),
            labels: vec![
                label(None),
                label(Some("Ghost Sans")),
                label(Some("Fira Mono")),
            ],
            text_notes: vec![note(Some("Other Ghost"))],
            ..Default::default()
        };
        assert_eq!(
            missing_fonts(&sheet, &catalog()),
            vec![
                MissingFont {
                    family: "Ghost Sans".into(),
                    item_count: 2,
                    sheet_count: 1,
                },
                MissingFont {
                    family: "Other Ghost".into(),
                    item_count: 1,
                    sheet_count: 1,
                },
            ]
        );
    }

    #[test]
    fn a_project_font_is_not_missing_but_a_ghost_still_is() {
        let sheet = SchematicSheet {
            labels: vec![label(Some("project slab")), label(Some("Ghost Sans"))],
            ..Default::default()
        };
        let project = ProjectFamilies::from_families(["Project Slab"]);
        let missing = missing_fonts_in(&sheet, &catalog(), &project);
        assert_eq!(
            missing,
            vec![MissingFont {
                family: "Ghost Sans".into(),
                item_count: 1,
                sheet_count: 1,
            }]
        );
        assert!(!is_missing_family("Project Slab", &catalog(), &project));
        assert!(is_missing_family(
            "Project Slab",
            &catalog(),
            &Default::default()
        ));
        assert!(!is_missing_family(
            "Iosevka",
            &catalog(),
            &Default::default()
        ));
    }

    #[test]
    fn nothing_is_missing_when_no_family_is_named_or_all_are_installed() {
        let sheet = SchematicSheet {
            labels: vec![
                label(None),
                label(Some("fira mono")),
                label(Some("Iosevka")),
            ],
            ..Default::default()
        };
        assert!(missing_fonts(&sheet, &catalog()).is_empty());
    }

    /// Caner (2026-12-02), #3401 Q6: a family is counted across the
    /// project's sheets, its texts and the sheets that hold them, whatever
    /// the case it is written in.
    #[test]
    fn project_totals_count_each_familys_texts_and_sheets() {
        let a = SchematicSheet {
            font_family: Some("Ghost Sans".into()),
            labels: vec![label(None), label(Some("Fira Mono"))],
            text_notes: vec![note(Some("Other Ghost"))],
            ..Default::default()
        };
        let b = SchematicSheet {
            labels: vec![label(Some("ghost sans")), label(Some("GHOST SANS"))],
            ..Default::default()
        };
        let c = SchematicSheet::default();
        let families = ["Ghost Sans".to_string(), "Nowhere Mono".to_string()];
        assert_eq!(
            project_totals([&a, &b, &c], &families),
            vec![MissingFont {
                family: "Ghost Sans".into(),
                item_count: 3,
                sheet_count: 2,
            }],
            "a family no sheet asks for is left out"
        );
    }

    #[test]
    fn a_family_is_reported_once_per_scope_and_again_after_it_is_forgotten() {
        let sheet = SchematicSheet {
            labels: vec![label(Some("Ghost Sans"))],
            ..Default::default()
        };
        let mut reporter = MissingFontReporter::default();
        let (a, b) = ("proj:1", "sheet:/p/b.snxsch");

        assert_eq!(reporter.claim(a, &sheet, &catalog()).len(), 1);
        assert!(
            reporter.claim(a, &sheet, &catalog()).is_empty(),
            "another sheet of the same project does not repeat it"
        );
        assert_eq!(
            reporter.claim(b, &sheet, &catalog()).len(),
            1,
            "another scope is reported on its own"
        );

        reporter.forget(a);
        assert_eq!(reporter.claim(a, &sheet, &catalog()).len(), 1);
    }

    #[test]
    fn a_second_family_added_later_is_reported_without_repeating_the_first() {
        let mut sheet = SchematicSheet {
            labels: vec![label(Some("Ghost Sans"))],
            ..Default::default()
        };
        let mut reporter = MissingFontReporter::default();
        let scope = "proj:1";
        assert_eq!(reporter.claim(scope, &sheet, &catalog()).len(), 1);

        sheet.labels.push(label(Some("Other Ghost")));
        let again = reporter.claim(scope, &sheet, &catalog());
        assert_eq!(again.len(), 1);
        assert_eq!(again[0].family, "Other Ghost");
    }

    #[test]
    fn a_queued_count_is_taken_once() {
        let mut reporter = MissingFontReporter::default();
        let request = FontCountRequest {
            sheet: PathBuf::from("/p/a.snxsch"),
            families: Vec::new(),
        };
        reporter.queue(request.clone());
        assert_eq!(reporter.take_pending(), vec![request]);
        assert!(reporter.take_pending().is_empty());
    }
}
