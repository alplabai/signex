//! View state and messages of Document Options (#2531): the Parameters
//! list's filter, the typed zone counts, and the hover link between the
//! General tab's fields and its two illustrations.
//!
//! The state lives in `PanelContext::document_options`, kept across context
//! rebuilds like the open tab; it is view state only, never written to the
//! sheet. Edits of the sheet go through the existing Page Options messages,
//! and a zone count typed without Enter is written by a save, a close or an
//! export (`handlers/dock/zone_drafts.rs`, #2637).

use std::path::PathBuf;

use super::super::*;
use iced::Widget;
use signex_widgets::property_illustration::{
    FieldId, Illustration, IllustrationHover, IllustrationMsg, property_illustration,
};

use crate::styles::TypeScale;

const TS: TypeScale = TypeScale::DEFAULT;

/// Which rows the Parameters list shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ParametersFilter {
    /// Parameters and rules.
    #[default]
    All,
    Parameters,
    Rules,
}

/// A zone count of the sheet border.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ZoneAxis {
    /// Zones lettered A, B, C... down the sides.
    Vertical,
    /// Zones numbered 1, 2, 3... along the top and bottom.
    Horizontal,
}

impl ZoneAxis {
    /// The frame edit that sets this count to `n`.
    pub fn edit(self, n: u8) -> SheetFrameEdit {
        match self {
            Self::Vertical => SheetFrameEdit::VerticalZones(n),
            Self::Horizontal => SheetFrameEdit::HorizontalZones(n),
        }
    }
}

/// A half-typed zone count, tied to the sheet it was typed on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ZoneDraft {
    pub sheet: Option<PathBuf>,
    pub axis: ZoneAxis,
    pub text: String,
    /// Enter found no whole number: the draft stays, marked.
    pub invalid: bool,
}

/// A submitted zone count that was over the limit: the count used instead,
/// shown under the row until the next keystroke.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ZoneClamp {
    pub sheet: Option<PathBuf>,
    pub used: u8,
}

/// A typed zone count taken for a save to write: its sheet, its frame edit
/// and whether it was clamped; or text that is not a count, with its sheet.
pub type ZoneTake = Result<(PathBuf, SheetFrameEdit, bool), (PathBuf, String)>;

/// One event of Document Options that only changes how the panel shows.
#[derive(Debug, Clone, PartialEq)]
pub enum DocumentOptionsMsg {
    /// An All / Parameters / Rules chip was picked.
    ParametersFilterPicked(ParametersFilter),
    /// The Parameters list's filter text changed.
    ParametersQueryChanged(String),
    /// A keystroke in a zone count.
    ZoneCountTyped(ZoneAxis, String),
    /// Enter in a zone count: its draft is written to the sheet.
    ZoneCountSubmitted(ZoneAxis),
    /// The pointer moved over a field or an illustration part.
    Illustration(IllustrationMsg),
}

/// The view state of Document Options.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct DocumentOptionsUi {
    pub parameters_filter: ParametersFilter,
    pub parameters_query: String,
    pub zone_draft: Option<ZoneDraft>,
    pub zone_clamp: Option<ZoneClamp>,
    pub hover: IllustrationHover,
}

impl DocumentOptionsUi {
    /// Apply a view-only event. A submitted zone count is returned as the
    /// frame edit to run; text that is not a count keeps its draft, marked
    /// invalid, and runs nothing.
    pub fn apply(
        &mut self,
        msg: DocumentOptionsMsg,
        sheet: Option<PathBuf>,
    ) -> Option<SheetFrameEdit> {
        match msg {
            DocumentOptionsMsg::ParametersFilterPicked(filter) => self.parameters_filter = filter,
            DocumentOptionsMsg::ParametersQueryChanged(query) => self.parameters_query = query,
            DocumentOptionsMsg::ZoneCountTyped(axis, text) => {
                self.zone_clamp = None;
                self.zone_draft = Some(ZoneDraft {
                    sheet,
                    axis,
                    text,
                    invalid: false,
                });
            }
            DocumentOptionsMsg::ZoneCountSubmitted(axis) => {
                let draft =
                    (self.zone_draft.as_mut()).filter(|d| d.axis == axis && d.sheet == sheet)?;
                let Some((used, clamped)) = read_zone_count(&draft.text) else {
                    draft.invalid = true;
                    return None;
                };
                self.zone_draft = None;
                self.zone_clamp = clamped.then_some(ZoneClamp { sheet, used });
                return Some(axis.edit(used));
            }
            DocumentOptionsMsg::Illustration(hover) => self.hover.update(hover),
        }
        None
    }

    /// The sheet a zone count was typed on and not entered yet.
    pub fn zone_draft_sheet(&self) -> Option<&std::path::Path> {
        self.zone_draft.as_ref()?.sheet.as_deref()
    }

    /// The sheet of a typed zone count a save could write: text that is not
    /// a count is left out, as a save never writes it.
    pub fn writable_zone_draft_sheet(&self) -> Option<&std::path::Path> {
        let draft = self.zone_draft.as_ref()?;
        read_zone_count(&draft.text)?;
        draft.sheet.as_deref()
    }

    /// The zone count typed on a sheet `matches` picks, for a save, a close
    /// or an export to write (#2637). `Ok` takes it out of the field as the
    /// frame edit that writes it on its sheet, and whether it was clamped,
    /// which the field then notes as Enter does. `Err` is text that is not
    /// a count: it stays in the field, marked, and its sheet and text are
    /// returned to be said.
    pub fn take_zone_edit(
        &mut self,
        matches: &dyn Fn(&std::path::Path) -> bool,
    ) -> Option<ZoneTake> {
        let draft = self.zone_draft.as_mut()?;
        let sheet = draft.sheet.clone().filter(|sheet| matches(sheet))?;
        let Some((used, clamped)) = read_zone_count(&draft.text) else {
            draft.invalid = true;
            return Some(Err((sheet, draft.text.clone())));
        };
        let edit = draft.axis.edit(used);
        self.zone_draft = None;
        self.zone_clamp = clamped.then(|| ZoneClamp {
            sheet: Some(sheet.clone()),
            used,
        });
        Some(Ok((sheet, edit, clamped)))
    }

    /// Drop the zone count typed on a sheet `matches` picks, unwritten, and
    /// its clamp note: a discard throws it away with the sheet's edits.
    pub fn drop_zone_draft(&mut self, matches: &dyn Fn(&std::path::Path) -> bool) {
        if self.zone_draft_sheet().is_some_and(matches) {
            self.zone_draft = None;
        }
        let clamped = self.zone_clamp.as_ref().and_then(|c| c.sheet.as_deref());
        if clamped.is_some_and(matches) {
            self.zone_clamp = None;
        }
    }

    /// A sheet was renamed or moved: its typed count and clamp note follow.
    pub fn rekey_zone_sheet(&mut self, old: &std::path::Path, new: &std::path::Path) {
        let draft = self.zone_draft.as_mut().map(|d| &mut d.sheet);
        let clamp = self.zone_clamp.as_mut().map(|c| &mut c.sheet);
        for sheet in draft.into_iter().chain(clamp).flatten() {
            if sheet.as_path() == old {
                *sheet = new.to_path_buf();
            }
        }
    }

    /// The text a zone field shows: its draft on `sheet`, else `stored`.
    pub fn zone_text(&self, sheet: Option<&std::path::Path>, axis: ZoneAxis, stored: u8) -> String {
        match &self.zone_draft {
            Some(d) if d.axis == axis && d.sheet.as_deref() == sheet => d.text.clone(),
            _ => stored.to_string(),
        }
    }

    /// Whether the zone field of `axis` on `sheet` holds text Enter could
    /// not read as a count.
    pub fn zone_invalid(&self, sheet: Option<&std::path::Path>, axis: ZoneAxis) -> bool {
        (self.zone_draft.as_ref())
            .is_some_and(|d| d.invalid && d.axis == axis && d.sheet.as_deref() == sheet)
    }

    /// The count a zone field on `sheet` was clamped to by its last Enter.
    pub fn zone_clamped_to(&self, sheet: Option<&std::path::Path>) -> Option<u8> {
        (self.zone_clamp.as_ref())
            .filter(|c| c.sheet.as_deref() == sheet)
            .map(|c| c.used)
    }
}

/// A typed zone count, capped at the most zones a border has; `None` for
/// text that is not a whole number.
#[cfg(test)]
fn typed_zone_count(text: &str) -> Option<u8> {
    read_zone_count(text).map(|(used, _)| used)
}

/// A typed zone count and whether it was clamped to the border limit.
fn read_zone_count(text: &str) -> Option<(u8, bool)> {
    let n: u64 = text.trim().parse().ok()?;
    let max = signex_types::schematic::MAX_ZONES;
    let used = u8::try_from(n.min(u64::from(max))).ok()?;
    Some((used, n > u64::from(max)))
}

pub(super) fn msg(m: DocumentOptionsMsg) -> PanelMsg {
    PanelMsg::DocumentOptions(m)
}

/// An illustration under a section header, its hover routed to the panel.
pub(super) fn illustration_view<'a>(
    illustration: Illustration,
    hover: &IllustrationHover,
    tokens: &ThemeTokens,
) -> Element<'a, PanelMsg> {
    let drawing = property_illustration(illustration, hover, tokens, TS.caption)
        .map(|m| msg(DocumentOptionsMsg::Illustration(m)));
    container(drawing)
        .padding([0.0, f32::from(PROPERTY_ROW_PAD_X)])
        .width(Length::Fill)
        .boxed()
}

/// A field row that reports its field to the illustrations on hover and is
/// highlighted while a linked part is hovered.
pub(super) fn hover_row<'a>(
    field: FieldId,
    hover: &IllustrationHover,
    tokens: &ThemeTokens,
    content: Element<'a, PanelMsg>,
) -> Element<'a, PanelMsg> {
    let lit = hover.is_field_highlighted(&field);
    let wash = crate::styles::tokens::resolve(tokens).selected_hover;
    let body = container(content)
        .width(Length::Fill)
        .style(move |_: &Theme| container::Style {
            background: lit.then_some(Background::Color(wash)),
            ..container::Style::default()
        });
    iced::widget::mouse_area(body)
        .on_enter(msg(DocumentOptionsMsg::Illustration(
            IllustrationMsg::FieldHovered(field.clone()),
        )))
        .on_exit(msg(DocumentOptionsMsg::Illustration(
            IllustrationMsg::FieldLeft(field),
        )))
        .boxed()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_zone_count_reads_whole_numbers_capped_at_the_border_limit() {
        assert_eq!(typed_zone_count(" 6 "), Some(6));
        assert_eq!(typed_zone_count("0"), Some(0));
        assert_eq!(typed_zone_count("x"), None);
        assert_eq!(typed_zone_count("-1"), None);
        let max = signex_types::schematic::MAX_ZONES;
        assert_eq!(typed_zone_count("9999"), Some(max));
    }

    #[test]
    fn a_submitted_zone_count_becomes_one_frame_edit_on_its_own_sheet() {
        let sheet = Some(PathBuf::from("a.snxsch"));
        let mut ui = DocumentOptionsUi::default();
        let typed = DocumentOptionsMsg::ZoneCountTyped(ZoneAxis::Horizontal, "5".into());
        assert_eq!(ui.apply(typed, sheet.clone()), None);
        assert_eq!(ui.zone_text(sheet.as_deref(), ZoneAxis::Horizontal, 6), "5");
        assert_eq!(ui.zone_text(sheet.as_deref(), ZoneAxis::Vertical, 4), "4");
        let other = Some(PathBuf::from("b.snxsch"));
        assert_eq!(ui.zone_text(other.as_deref(), ZoneAxis::Horizontal, 6), "6");
        let submitted = DocumentOptionsMsg::ZoneCountSubmitted(ZoneAxis::Horizontal);
        assert_eq!(
            ui.apply(submitted.clone(), sheet.clone()),
            Some(SheetFrameEdit::HorizontalZones(5))
        );
        assert_eq!(ui.zone_draft, None);
        assert_eq!(ui.apply(submitted, sheet), None, "nothing left to apply");
    }

    /// Enter on text that is not a count keeps the draft, marked invalid,
    /// and edits nothing; the next keystroke clears the mark.
    #[test]
    fn a_zone_count_that_is_not_a_number_keeps_its_draft_marked() {
        let sheet = Some(PathBuf::from("a.snxsch"));
        let mut ui = DocumentOptionsUi::default();
        let typed =
            |text: &str| DocumentOptionsMsg::ZoneCountTyped(ZoneAxis::Vertical, text.into());
        let _ = ui.apply(typed("4x"), sheet.clone());
        let submitted = DocumentOptionsMsg::ZoneCountSubmitted(ZoneAxis::Vertical);
        assert_eq!(ui.apply(submitted, sheet.clone()), None);
        assert_eq!(ui.zone_text(sheet.as_deref(), ZoneAxis::Vertical, 4), "4x");
        assert!(ui.zone_invalid(sheet.as_deref(), ZoneAxis::Vertical));
        assert!(!ui.zone_invalid(sheet.as_deref(), ZoneAxis::Horizontal));
        let _ = ui.apply(typed("4"), sheet.clone());
        assert!(!ui.zone_invalid(sheet.as_deref(), ZoneAxis::Vertical));
    }

    /// A typed count is taken as its frame edit for a save to write, on a
    /// sheet the caller picks only; text that is not a count stays, marked.
    #[test]
    fn a_typed_zone_count_is_taken_as_its_edit_and_bad_text_stays() {
        let sheet = PathBuf::from("a.snxsch");
        let mut ui = DocumentOptionsUi::default();
        let typed =
            |text: &str| DocumentOptionsMsg::ZoneCountTyped(ZoneAxis::Vertical, text.into());
        let _ = ui.apply(typed("7"), Some(sheet.clone()));
        assert_eq!(ui.zone_draft_sheet(), Some(sheet.as_path()));
        assert_eq!(ui.take_zone_edit(&|p| p != sheet.as_path()), None);
        assert!(ui.zone_draft.is_some(), "another sheet's save leaves it");
        assert_eq!(
            ui.take_zone_edit(&|_| true),
            Some(Ok((sheet.clone(), SheetFrameEdit::VerticalZones(7), false)))
        );
        assert_eq!(ui.zone_draft, None);
        assert_eq!(ui.zone_clamped_to(Some(sheet.as_path())), None);
        let _ = ui.apply(typed("7x"), Some(sheet.clone()));
        assert_eq!(ui.zone_draft_sheet(), Some(sheet.as_path()));
        assert_eq!(
            ui.writable_zone_draft_sheet(),
            None,
            "a save cannot write it"
        );
        assert_eq!(
            ui.take_zone_edit(&|_| true),
            Some(Err((sheet.clone(), "7x".to_string())))
        );
        assert_eq!(
            ui.zone_text(Some(sheet.as_path()), ZoneAxis::Vertical, 4),
            "7x"
        );
        assert!(ui.zone_invalid(Some(sheet.as_path()), ZoneAxis::Vertical));
    }

    /// A count over the limit taken for a save is clamped and the field
    /// notes it, as Enter does.
    #[test]
    fn a_zone_count_over_the_limit_taken_for_a_save_notes_the_clamp() {
        let sheet = PathBuf::from("a.snxsch");
        let max = signex_types::schematic::MAX_ZONES;
        let mut ui = DocumentOptionsUi::default();
        let typed = DocumentOptionsMsg::ZoneCountTyped(ZoneAxis::Horizontal, "300".into());
        let _ = ui.apply(typed, Some(sheet.clone()));
        assert_eq!(ui.writable_zone_draft_sheet(), Some(sheet.as_path()));
        assert_eq!(
            ui.take_zone_edit(&|_| true),
            Some(Ok((
                sheet.clone(),
                SheetFrameEdit::HorizontalZones(max),
                true
            )))
        );
        assert_eq!(ui.zone_clamped_to(Some(sheet.as_path())), Some(max));
    }

    /// A discard drops the count typed on its sheet only, with the clamp
    /// note; another sheet's stays (#3301).
    #[test]
    fn a_discard_drops_the_zone_count_typed_on_its_sheet_only() {
        let a = PathBuf::from("a.snxsch");
        let b = PathBuf::from("b.snxsch");
        let mut ui = DocumentOptionsUi::default();
        let typed = DocumentOptionsMsg::ZoneCountTyped(ZoneAxis::Vertical, "7".into());
        let _ = ui.apply(typed, Some(a.clone()));
        ui.zone_clamp = Some(ZoneClamp {
            sheet: Some(a.clone()),
            used: 3,
        });
        ui.drop_zone_draft(&|sheet| sheet == b.as_path());
        assert_eq!(ui.zone_draft_sheet(), Some(a.as_path()), "b's discard");
        assert_eq!(ui.zone_clamped_to(Some(a.as_path())), Some(3));
        ui.drop_zone_draft(&|sheet| sheet == a.as_path());
        assert_eq!(ui.zone_draft, None);
        assert_eq!(ui.zone_clamp, None);
    }

    /// A renamed sheet keeps its typed count and clamp note (#3301).
    #[test]
    fn a_typed_zone_count_follows_its_sheet_to_a_new_name() {
        let old = PathBuf::from("a.snxsch");
        let new = PathBuf::from("renamed.snxsch");
        let mut ui = DocumentOptionsUi::default();
        let typed = DocumentOptionsMsg::ZoneCountTyped(ZoneAxis::Vertical, "7".into());
        let _ = ui.apply(typed, Some(old.clone()));
        ui.zone_clamp = Some(ZoneClamp {
            sheet: Some(old.clone()),
            used: 3,
        });
        ui.rekey_zone_sheet(std::path::Path::new("other.snxsch"), &new);
        assert_eq!(ui.zone_draft_sheet(), Some(old.as_path()), "not its sheet");
        ui.rekey_zone_sheet(&old, &new);
        assert_eq!(ui.zone_draft_sheet(), Some(new.as_path()));
        assert_eq!(
            ui.zone_text(Some(new.as_path()), ZoneAxis::Vertical, 4),
            "7"
        );
        assert_eq!(ui.zone_clamped_to(Some(new.as_path())), Some(3));
        assert_eq!(ui.zone_clamped_to(Some(old.as_path())), None);
    }

    /// A count over the limit is clamped and says so, on its own sheet only.
    #[test]
    fn a_zone_count_over_the_limit_says_it_was_clamped() {
        let sheet = Some(PathBuf::from("a.snxsch"));
        let max = signex_types::schematic::MAX_ZONES;
        let mut ui = DocumentOptionsUi::default();
        let typed = DocumentOptionsMsg::ZoneCountTyped(ZoneAxis::Horizontal, "999".into());
        let _ = ui.apply(typed, sheet.clone());
        let submitted = DocumentOptionsMsg::ZoneCountSubmitted(ZoneAxis::Horizontal);
        assert_eq!(
            ui.apply(submitted, sheet.clone()),
            Some(SheetFrameEdit::HorizontalZones(max))
        );
        assert_eq!(ui.zone_clamped_to(sheet.as_deref()), Some(max));
        let other = PathBuf::from("b.snxsch");
        assert_eq!(ui.zone_clamped_to(Some(other.as_path())), None);
        let in_range = DocumentOptionsMsg::ZoneCountTyped(ZoneAxis::Horizontal, "5".into());
        let _ = ui.apply(in_range, sheet.clone());
        assert_eq!(ui.zone_clamped_to(sheet.as_deref()), None);
    }
}
