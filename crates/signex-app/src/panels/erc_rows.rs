//! The ERC panel's rule groups and finding rows, and the Waived group at
//! the end (#85). Row actions ("Show", "Add No-Connect", "Waive net",
//! "Waive") show on hover or selection only; "Show" is the one label for
//! selecting and framing a finding in ERC and DRC (AV-13).

use signex_i18n::{ids, t};

use super::erc_panel::{ErcGroup, ErcPanelMsg, erc_row_text};
use super::erc_waivers::{ErcWaiverStatus, violation_waiver_row, waive_action, waive_editor};
use super::validation_kit::{
    FindingRow, GroupHeader, GroupPart, finding_table_row, group_header, group_table, row_action,
    severity_badge, show_action, small_action, status_pill,
};
use super::*;
use crate::kit::TableRow;
use crate::styles::{PillTone, Spacing, TypeScale};

const TS: TypeScale = TypeScale::DEFAULT;
const SP: Spacing = Spacing::DEFAULT;

fn erc_msg(msg: ErcPanelMsg) -> PanelMsg {
    PanelMsg::ErcView(msg)
}

/// A rule group: its heading, then its rows while open.
pub(super) fn group<'a>(ctx: &'a PanelContext, group: ErcGroup<'a>) -> Element<'a, PanelMsg> {
    let i18n = &*ctx.i18n;
    let tokens = &ctx.tokens;
    let open = !ctx.validation.erc.collapsed.contains(group.rule);
    let mut parts = vec![GroupPart::Flat(group_header(
        GroupHeader {
            open,
            badge: Some(severity_badge(
                t!(i18n, group.severity.letter()),
                group.severity.pill(),
                false,
                tokens,
            )),
            // raw: the rule name is worded by signex-erc (#2062).
            title: raw(group.rule),
            title_ink: theme_ext::text_primary(tokens),
            count: Some(group.rows.len()),
            trailing: None,
            on_toggle: erc_msg(ErcPanelMsg::GroupToggled(group.rule.to_string())),
        },
        i18n,
        tokens,
    ))];
    if open {
        for entry in group.rows {
            parts.push(GroupPart::Finding(Box::new(finding(ctx, entry))));
            if let Some(editor) = waive_editor(entry, ctx) {
                parts.push(GroupPart::Flat(editor));
            }
        }
    }
    group_table(parts, tokens)
}

/// A layout policy finding's way to its rule (#3666, mockup row m235): Edit
/// Drawing Policy… on the net's row, or Edit Sheet Rules… on the sheet's.
pub(super) fn layout_edit(
    v: &ErcDiagnosticEntry,
) -> Option<(
    signex_i18n::MessageId,
    crate::app::schematic_layout::LayoutRulesMsg,
)> {
    use crate::app::schematic_layout::{LayoutFocus, LayoutRulesMsg, LayoutSection};
    use signex_erc::RuleKind as K;
    let (label, section, focus) = match v.rule_kind? {
        K::NetPolicyDirect | K::NetPolicyLabel | K::NetPolicyPower | K::NetPolicyPort => {
            let net = (v.net.as_ref())
                .map(|net| net.name.clone())
                .filter(|name| !name.is_empty());
            (
                ids::PANELS_ERC_EDIT_DRAWING_POLICY,
                LayoutSection::NetPolicies,
                net.map(LayoutFocus::Net),
            )
        }
        K::SheetMinSpacing | K::SheetKeepout => (
            ids::PANELS_ERC_EDIT_SHEET_RULES,
            LayoutSection::SheetRules,
            Some(LayoutFocus::Sheet(v.sheet_path.clone())),
        ),
        _ => return None,
    };
    Some((label, LayoutRulesMsg::PageOpened { section, focus }))
}

/// The sheet's name as the mockup writes it, without the extension.
fn sheet_label(v: &ErcDiagnosticEntry) -> String {
    v.sheet_path.file_stem().map_or_else(
        || v.sheet_name.clone(),
        |s| s.to_string_lossy().into_owned(),
    )
}

/// Where a finding is, on one line: the sheet's name and the point.
fn place_text(i18n: &signex_i18n::I18n, v: &ErcDiagnosticEntry) -> signex_i18n::Localized {
    t!(
        i18n, ids::PANELS_ERC_FINDING_PLACE,
        "sheet" => sheet_label(v),
        "x" => format!("{:.2}", v.world_x),
        "y" => format!("{:.2}", v.shown_y)
    )
}

/// One finding: its message, sheet and point (the full path in a tooltip),
/// and its actions while hovered or selected.
fn finding<'a>(ctx: &'a PanelContext, v: &'a ErcDiagnosticEntry) -> TableRow<'a, PanelMsg> {
    let i18n = &*ctx.i18n;
    let tokens = &ctx.tokens;
    let selected = ctx.erc_focus_index == Some(v.global_index);
    let hovered = ctx.validation.erc.hovered == Some(v.global_index);
    let (_, detail) = erc_row_text(tokens, selected);
    let place = signex_widgets::tooltip(
        text(place_text(i18n, v))
            .size(TS.caption)
            .color(detail)
            .wrapping(iced::widget::text::Wrapping::None),
        container(
            text(signex_i18n::UserText::new(
                v.sheet_path.display().to_string(),
            ))
            .size(TS.caption),
        )
        .padding([SP.xs, SP.s])
        .style(crate::styles::context_menu(tokens)),
        iced::widget::tooltip::Position::Top,
    )
    .gap(SP.xs)
    .boxed();
    let mut actions = Vec::new();
    if v.rule_kind == Some(signex_erc::RuleKind::UnusedPin) {
        actions.push(row_action(
            t!(i18n, ids::PANELS_ERC_ADD_NO_CONNECT),
            PanelMsg::ErcQuickFix(v.global_index),
            tokens,
        ));
    }
    actions.push(show_action(
        t!(i18n, ids::PANELS_ERC_SHOW),
        PanelMsg::FocusErcViolation(v.global_index),
        tokens,
    ));
    if let Some(net) = v.net.as_ref().filter(|n| !n.name.is_empty()) {
        actions.push(row_action(
            t!(i18n, ids::PANELS_ERC_WAIVE_NET),
            PanelMsg::ErcNetWaiverSet {
                rule_id: v.rule_id.clone(),
                net: net.name.clone(),
                waive: true,
            },
            tokens,
        ));
    }
    if let Some(waive) = waive_action(v, tokens, i18n) {
        actions.push(waive);
    }
    if let Some((label, msg)) = layout_edit(v) {
        let open = crate::app::schematic_layout::PanelLayoutMsg::RuleOpened(msg);
        actions.push(row_action(t!(i18n, label), PanelMsg::Layout(open), tokens));
    }
    finding_table_row(
        FindingRow {
            badge: severity_badge(
                t!(i18n, v.severity.letter()),
                v.severity.pill(),
                selected,
                tokens,
            ),
            // raw: the message is worded by signex-erc (#2062).
            message: raw(v.message.as_str()),
            place,
            extra: Vec::new(),
            actions,
            selected,
            hovered,
            on_press: Some(PanelMsg::FocusErcViolation(v.global_index)),
            on_enter: Some(erc_msg(ErcPanelMsg::RowEntered(v.global_index))),
            on_exit: Some(erc_msg(ErcPanelMsg::RowLeft(v.global_index))),
        },
        tokens,
    )
    // Right-click: the row's actions as a menu (`finding_menu`).
    .wrap_with(move |row| {
        let target = crate::app::schematic_layout::RowMenuTarget::ErcFinding(v.global_index);
        iced::widget::mouse_area(row)
            .on_right_press(super::modules::row_menu(target))
            .boxed()
    })
}

/// The right-click menu of a finding (#3666, mockup row m235): Show, then
/// the row's other actions it offers, then the way to its layout rule.
pub(crate) fn finding_menu(v: &ErcDiagnosticEntry) -> Vec<(signex_i18n::MessageId, PanelMsg)> {
    let mut rows = vec![(
        ids::PANELS_ERC_SHOW,
        PanelMsg::FocusErcViolation(v.global_index),
    )];
    if v.rule_kind == Some(signex_erc::RuleKind::UnusedPin) {
        rows.push((
            ids::PANELS_ERC_ADD_NO_CONNECT,
            PanelMsg::ErcQuickFix(v.global_index),
        ));
    }
    if let Some(net) = v.net.as_ref().filter(|n| !n.name.is_empty()) {
        let waive = PanelMsg::ErcNetWaiverSet {
            rule_id: v.rule_id.clone(),
            net: net.name.clone(),
            waive: true,
        };
        rows.push((ids::PANELS_ERC_WAIVE_NET, waive));
    }
    if let Some(key) = v.waiver_key.clone() {
        let waive = PanelMsg::ErcWaiver(super::ErcWaiverMsg::Started {
            key,
            message: v.message.clone(),
            sheet: v.sheet_path.clone(),
        });
        rows.push((ids::PANELS_ERC_WAIVE, waive));
    }
    if let Some((label, msg)) = layout_edit(v) {
        let open = crate::app::schematic_layout::PanelLayoutMsg::RuleOpened(msg);
        rows.push((label, PanelMsg::Layout(open)));
    }
    rows
}

/// A stored net waiver in the Waived group: rule and net, its status pill
/// and Restore.
fn net_waiver_row<'a>(ctx: &'a PanelContext, w: &'a ErcWaiverEntry) -> TableRow<'a, PanelMsg> {
    let i18n = &*ctx.i18n;
    let tokens = &ctx.tokens;
    let (status, tone) = ErcWaiverStatus::of_net(w.hidden).pill(i18n);
    finding_table_row(
        FindingRow {
            badge: severity_badge(raw("–"), PillTone::Neutral, false, tokens),
            message: t!(
                i18n, ids::PANELS_ERC_NET_WAIVER_TITLE,
                "rule" => w.rule_id.as_str(), "net" => w.net.as_str()
            )
            .into(),
            place: status_pill(status, tone, tokens),
            extra: vec![small_action(
                t!(i18n, ids::PANELS_ERC_RESTORE),
                PanelMsg::ErcNetWaiverSet {
                    rule_id: w.rule_id.clone(),
                    net: w.net.clone(),
                    waive: false,
                },
                true,
                tokens,
            )],
            actions: Vec::new(),
            selected: false,
            // Not open: line 1 stays on one line with an ellipsis (#85).
            hovered: false,
            on_press: None,
            on_enter: None,
            on_exit: None,
        },
        tokens,
    )
}

/// The Waived group at the end: every stored waiver, net and per-finding,
/// kept even when every finding is waived or the run was clean, so a
/// waiver is never invisible.
pub(super) fn waived_group<'a>(ctx: &'a PanelContext, has_findings: bool) -> Element<'a, PanelMsg> {
    let count = ctx.erc_waivers.len() + ctx.erc_violation_waivers.len();
    if count == 0 {
        return Space::new().width(0).height(0).boxed();
    }
    let i18n = &*ctx.i18n;
    let tokens = &ctx.tokens;
    let open = ctx.validation.erc.is_waived_open(has_findings);
    let mut parts = vec![GroupPart::Flat(group_header(
        GroupHeader {
            open,
            badge: None,
            title: t!(i18n, ids::PANELS_ERC_WAIVED_GROUP).into(),
            title_ink: crate::styles::tokens::resolve(tokens).ink3,
            count: Some(count),
            trailing: None,
            on_toggle: erc_msg(ErcPanelMsg::WaivedToggled),
        },
        i18n,
        tokens,
    ))];
    if open {
        for w in &ctx.erc_waivers {
            parts.push(GroupPart::Finding(Box::new(net_waiver_row(ctx, w))));
        }
        for w in &ctx.erc_violation_waivers {
            parts.push(GroupPart::Finding(Box::new(violation_waiver_row(ctx, w))));
        }
    }
    container(group_table(parts, tokens))
        .padding(iced::Padding {
            top: SP.m,
            ..iced::Padding::ZERO
        })
        .width(Length::Fill)
        .boxed()
}

#[cfg(test)]
mod tests {
    use super::place_text;

    /// A finding's place is the sheet's file name and the point to two
    /// decimals, on one line: no folder, whatever folder the sheet is in.
    #[test]
    fn a_finding_location_is_the_file_name_and_the_point_on_one_line() {
        let (mut app, _boot) = crate::app::Signex::new();
        let path = std::path::PathBuf::from("w").join("sub").join("top.snxsch");
        let finding = signex_erc::Violation::new(
            signex_erc::RuleId::builtin(signex_erc::RuleKind::UnusedPin),
            signex_erc::RuleKind::UnusedPin,
            signex_erc::Severity::Warning,
            "finding",
            signex_types::schematic::Point::new(12.346, -6.0),
        );
        app.document_state
            .erc
            .violations_by_path
            .insert(path, vec![finding]);
        let entries = app.build_erc_diagnostic_entries();
        let i18n = signex_i18n::I18n::en_us();
        let label = place_text(&i18n, &entries[0])
            .to_string()
            .replace(['\u{2068}', '\u{2069}'], "");
        assert_eq!(label, "top · 12.35, -6.00");
        assert!(!label.contains('/') && !label.contains('\\') && !label.contains('\n'));
    }
}
