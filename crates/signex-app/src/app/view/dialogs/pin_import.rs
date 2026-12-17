//! The Import Pin Assignments window (#1303): the part's reference, what the
//! file does to its pins as counts and a row table with a tick per row, then
//! Cancel and the counted Apply. It only ever opens as its own window; state
//! and rules are `app/pin_import/`.

use iced::widget::{Column, Space, column, scrollable};
use iced::{Element, Length, Widget as _};
use signex_i18n::{UserText, ids, t};
use signex_output::pin_assign::{PinPlan, PinPlanRow, PinRowState};
use signex_widgets::text;

use crate::app::pin_import::{
    PartPlan, PinCounts, PinImportMsg, PinImportPlan, PinImportState, PinRowKey,
};
use crate::app::{Message, Signex};
use crate::kit::check_pip::{SIDE, disabled_pip};
use crate::kit::entry_field::{EntryField, entry_field};
use crate::kit::modal::{ModalSize, ModalSpec};
use crate::kit::{FooterKind, PipMark, TableCell, TableColumn, TableRow, check_pip, field_row};
use crate::styles::{Spacing, TypeScale, dialog_body, tokens};

const TS: TypeScale = TypeScale::DEFAULT;
const SP: Spacing = Spacing::DEFAULT;

fn pi(msg: PinImportMsg) -> Message {
    msg.into()
}

/// The file name of `path`, as the window names files.
fn shown_name(path: &std::path::Path) -> String {
    path.file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default()
}

impl Signex {
    pub(in crate::app::view) fn view_pin_import_body(&self) -> Element<'_, Message> {
        let Some(state) = self.ui_state.pin_import.as_deref() else {
            return Space::new().boxed();
        };
        let i18n = self.ui_state.i18n.as_ref();
        let tokens = &self.document_view.panel_ctx.tokens;
        let plan = self.pin_import_plan();
        let ticked = match plan.as_ref().map(|plan| &plan.part) {
            Some(PartPlan::Planned(planned)) => state.ticked_rows(planned).len(),
            _ => 0,
        };
        let body = self.pin_import_content(state, plan.as_ref());
        let cancel = pi(PinImportMsg::PreviewCancelled);
        let spec = ModalSpec::new(
            "pin-import",
            t!(i18n, ids::PIN_IMPORT_TITLE).into(),
            ModalSize::Medium,
            cancel.clone(),
        )
        .windowed(true)
        .own_scroll()
        .action(
            FooterKind::Cancel,
            t!(i18n, ids::DIALOG_BUTTON_CANCEL).into(),
            Some(cancel),
        )
        .action(
            FooterKind::Primary,
            t!(i18n, ids::PIN_IMPORT_APPLY, "count" => ticked).into(),
            (ticked > 0).then(|| pi(PinImportMsg::PreviewAccepted)),
        );
        crate::kit::modal::modal_card(tokens, spec, dialog_body(body), None)
    }

    /// The part field, what the reference gives, and the table.
    fn pin_import_content<'a>(
        &'a self,
        state: &'a PinImportState,
        plan: Option<&PinImportPlan>,
    ) -> Element<'a, Message> {
        let i18n = self.ui_state.i18n.as_ref();
        let tokens = &self.document_view.panel_ctx.tokens;
        let r = tokens::resolve(tokens);
        let caption = |line: signex_i18n::Localized| text(line).size(TS.caption).color(r.ink3);
        let part = field_row(
            tokens,
            t!(i18n, ids::PIN_IMPORT_PART_LABEL),
            entry_field(
                EntryField {
                    glyph: None,
                    placeholder: t!(i18n, ids::PIN_IMPORT_PART_PLACEHOLDER),
                    value: &state.part_ref,
                    on_input: Box::new(|typed| pi(PinImportMsg::PartChanged(typed))),
                    on_submit: None,
                    id: None,
                    focused: false,
                },
                tokens,
            ),
            None,
        );
        let mut content: Column<Element<'a, Message>> =
            column![].spacing(SP.m).height(Length::Fill);
        content = content
            .push(part)
            .push(caption(t!(i18n, ids::PIN_IMPORT_PART_HINT)).boxed());
        let closed = self.pin_import_closed_sheets();
        if closed > 0 {
            content = content
                .push(caption(t!(i18n, ids::PIN_IMPORT_CLOSED_SHEETS, "count" => closed)).boxed());
        }
        let note = |line: signex_i18n::Localized| text(line).size(TS.body).boxed();
        let Some(plan) = plan else {
            let sheet = shown_name(&state.sheet);
            return content
                .push(note(t!(i18n, ids::PIN_IMPORT_SHEET_GONE, "sheet" => sheet)))
                .boxed();
        };
        match &plan.part {
            PartPlan::Blank => content
                .push(note(t!(i18n, ids::PIN_IMPORT_PART_BLANK)))
                .boxed(),
            PartPlan::Missing => content
                .push(note(
                    t!(i18n, ids::PIN_IMPORT_PART_MISSING, "part" => state.part_ref.trim().to_string()),
                ))
                .boxed(),
            PartPlan::Planned(planned) => {
                let counts = PinCounts::of(planned, &state.parsed);
                content = content
                    .push(
                        text(t!(
                            i18n,
                            ids::PIN_IMPORT_SUMMARY,
                            "matched" => counts.matched,
                            "new" => counts.new,
                            "same" => counts.same,
                            "conflicts" => counts.conflicts
                        ))
                        .size(TS.body)
                        .boxed(),
                    )
                    .push(
                        caption(t!(
                            i18n,
                            ids::PIN_IMPORT_FILE_COUNTS,
                            "unmatched" => counts.unmatched,
                            "skipped" => counts.skipped
                        ))
                        .boxed(),
                    )
                    .push(caption(t!(i18n, ids::PIN_IMPORT_UNDO)).boxed());
                if counts.unmatched > 0 {
                    content = content.push(self.pin_import_unmatched(state, planned));
                }
                if !planned.rows.is_empty() {
                    content = content.push(self.pin_import_table(state, plan, planned));
                }
                content.boxed()
            }
        }
    }

    /// The assignments no pin of the part takes, with their lines.
    fn pin_import_unmatched<'a>(
        &'a self,
        state: &PinImportState,
        planned: &PinPlan,
    ) -> Element<'a, Message> {
        let i18n = self.ui_state.i18n.as_ref();
        let r = tokens::resolve(&self.document_view.panel_ctx.tokens);
        let items: Vec<String> = (planned.unmatched.iter())
            .map(|assignment| {
                t!(
                    i18n,
                    ids::PIN_IMPORT_UNMATCHED_ITEM,
                    "pin" => assignment.key.text().to_string(),
                    "line" => assignment.line
                )
                .into_string()
            })
            .collect();
        text(t!(
            i18n,
            ids::PIN_IMPORT_UNMATCHED,
            "part" => state.part_ref.trim().to_string(),
            "list" => items.join(", ")
        ))
        .size(TS.caption)
        .color(r.ink3)
        .boxed()
    }

    /// One line per pin the file names: its tick, sheet, pin, net and what
    /// the pin carries now.
    fn pin_import_table<'a>(
        &'a self,
        state: &PinImportState,
        plan: &PinImportPlan,
        planned: &PinPlan,
    ) -> Element<'a, Message> {
        let i18n = self.ui_state.i18n.as_ref();
        let tokens = &self.document_view.panel_ctx.tokens;
        let columns = [
            TableColumn::blank(Length::Fixed(SIDE + SP.m)),
            TableColumn::new(
                t!(i18n, ids::PIN_IMPORT_COLUMN_SHEET),
                Length::FillPortion(2),
            ),
            TableColumn::new(t!(i18n, ids::PIN_IMPORT_COLUMN_PIN), Length::FillPortion(3)),
            TableColumn::new(t!(i18n, ids::PIN_IMPORT_COLUMN_NET), Length::FillPortion(3)),
            TableColumn::new(
                t!(i18n, ids::PIN_IMPORT_COLUMN_STATE),
                Length::FillPortion(3),
            ),
        ];
        let user =
            |value: String| TableCell::from(signex_widgets::Label::from(UserText::new(value)));
        let rows: Vec<TableRow<'a, Message>> = (planned.rows.iter())
            .map(|row| {
                let tick: Element<'a, Message> = match (&row.state, state.is_ticked(row)) {
                    (PinRowState::Same, _) => disabled_pip(tokens, false),
                    (_, true) => check_pip(tokens, PipMark::On),
                    (_, false) => check_pip(tokens, PipMark::Off),
                };
                let line = TableRow::new(vec![
                    TableCell::from(tick),
                    user(shown_name(&plan.paths[row.sheet])),
                    user(pin_text(row)),
                    user(row.net.clone()),
                    TableCell::from(state_text(i18n, row)),
                ]);
                match row.state {
                    PinRowState::Same => line,
                    _ => line.on_press(pi(PinImportMsg::RowToggled(PinRowKey::of(row)))),
                }
            })
            .collect();
        let none = text(t!(i18n, ids::PIN_IMPORT_PART_BLANK))
            .size(TS.body)
            .boxed();
        scrollable(crate::kit::table(tokens, &columns, rows, none))
            .direction(crate::styles::thin_vertical())
            .style(crate::styles::scrollbar_style(tokens))
            .height(Length::Fill)
            .boxed()
    }
}

/// The pin as the table names it: its name, then its number.
fn pin_text(row: &PinPlanRow) -> String {
    if row.pin_name.is_empty() || row.pin_name == row.pin_number {
        row.pin_number.clone()
    } else {
        format!("{} ({})", row.pin_name, row.pin_number)
    }
}

/// What the pin carries now, against the file's net, and for a conflict
/// whether Apply replaces the label on the tip or joins the net.
fn state_text<'a>(i18n: &signex_i18n::I18n, row: &PinPlanRow) -> signex_widgets::Label<'a> {
    match &row.state {
        PinRowState::New => t!(i18n, ids::PIN_IMPORT_STATE_NEW).into(),
        PinRowState::Same => t!(i18n, ids::PIN_IMPORT_STATE_SAME).into(),
        PinRowState::Conflict { existing } => {
            let id = if row.replaces.is_empty() {
                ids::PIN_IMPORT_STATE_JOINS
            } else {
                ids::PIN_IMPORT_STATE_REPLACES
            };
            t!(i18n, id, "existing" => existing.clone()).into()
        }
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use signex_output::pin_assign::{PinAssignment, PinFile, PinFormat, PinKey};
    use signex_types::schematic::{SchematicSheet, Symbol};

    use crate::app::Signex;
    use crate::app::handlers::editing_commands::net_color_driver::add_sheet_with;
    use crate::app::pin_import::PinImportState;

    /// The window builds for a closed sheet, a blank part, a part no symbol
    /// has and a part that is placed.
    #[test]
    fn the_preview_builds_in_each_state() {
        let (mut app, _task) = Signex::new();
        let sheet = Path::new("/w/mcu.snxsch");
        let open = |app: &mut Signex, part: &str| {
            app.ui_state.pin_import = Some(Box::new(PinImportState {
                sheet: sheet.to_path_buf(),
                file: "/w/pins.csv".into(),
                parsed: PinFile {
                    format: PinFormat::Csv,
                    assignments: vec![PinAssignment {
                        key: PinKey::Name("PA5".to_string()),
                        net: "LED".to_string(),
                        line: 2,
                    }],
                    skipped: Vec::new(),
                },
                part_ref: part.to_string(),
                flipped: Default::default(),
            }));
        };
        open(&mut app, "U1");
        let _ = app.view_pin_import_body();
        let doc = SchematicSheet {
            symbols: vec![Symbol {
                reference: "U1".to_string(),
                ..Default::default()
            }],
            ..Default::default()
        };
        add_sheet_with(&mut app, sheet, doc);
        for part in ["", "U9", "U1"] {
            open(&mut app, part);
            let _ = app.view_pin_import_body();
        }
    }
}
