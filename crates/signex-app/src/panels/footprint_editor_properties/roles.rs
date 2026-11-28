//! The Roles section of a footprint sketch (mockup row 190): one row per
//! closed profile with its role and what bakes without an entity. Rules:
//! `docs/FOOTPRINT_SKETCH.md`, "Roles". The mode bar carries Bake preview
//! and Bake, so the section has no second pair (#3244). A board sketch's
//! Bake panel reuses the rows as Bake as (mockup row 179). With the preview
//! open, the footprint's Bake panel shows the section and puts Back to
//! sketch and Bake last (`bake_panel::view_footprint_bake_panel`).

use iced::widget::{Column, container, row};
use iced::{Element, Length, Widget as _};
use signex_bake::BakesAs;
use signex_i18n::{MessageId, UserText, ids, t};
use signex_types::sketch::SketchHost;
use signex_widgets::{text, text_input, theme_ext};

use super::super::{FootprintModeKind, PanelMsg, SketchFixMsg};
use super::body::{Ctx, caption, ghost, is_open, section};
use crate::library::editor::footprint::sketch_mode::roles::{ProfileRoleRow, role_labels};
use crate::library::messages::RoleTag;
use crate::styles::{Spacing, TypeScale};

const SP: Spacing = Spacing::DEFAULT;
const TS: TypeScale = TypeScale::DEFAULT;

const SECTION: &str = "fp_sketch_roles";
const LIST_SECTION: &str = "fp_sketch_bake_as_list";
const BOARD_SECTION: &str = "board_sketch_bake_as";

pub(super) fn view_roles<'a>(
    mut col: Column<Element<'a, PanelMsg>>,
    cx: Ctx<'a, '_>,
) -> Column<Element<'a, PanelMsg>> {
    let Ctx {
        fp, tokens, i18n, ..
    } = cx;
    if fp.mode_kind != FootprintModeKind::Sketch || fp.sketch_host != SketchHost::Footprint {
        return col;
    }
    let title = t!(i18n, ids::SKETCH_BAKE_ROLES);
    col = col.push(section(SECTION, &title, None, cx.collapsed, tokens, i18n));
    if !is_open(SECTION, cx.collapsed) {
        return col;
    }
    bake_as_list(profile_rows(col, cx), cx)
        .push(caption(t!(i18n, ids::SKETCH_BAKE_ROLES_MASK), tokens))
        .push(caption(
            t!(i18n, ids::SKETCH_BAKE_ROLES_CENTERLINES, "count" => fp.centerline_count),
            tokens,
        ))
}

/// The Bake as list (mockup row 219): each profile set to Bake as: Pad with
/// its number, its name (typed here) and what it bakes as. Nothing when no
/// profile is a pad.
fn bake_as_list<'a>(
    mut col: Column<Element<'a, PanelMsg>>,
    cx: Ctx<'a, '_>,
) -> Column<Element<'a, PanelMsg>> {
    let (fp, tokens, i18n) = (cx.fp, cx.tokens, cx.i18n);
    if fp.profile_roles.iter().all(|p| p.pad_number.is_none()) {
        return col;
    }
    let title = t!(i18n, ids::EDITORS_SKETCH_BAKE_LIST_TITLE);
    col = col.push(section(
        LIST_SECTION,
        &title,
        None,
        cx.collapsed,
        tokens,
        i18n,
    ));
    if !is_open(LIST_SECTION, cx.collapsed) {
        return col;
    }
    let muted = cx.palette.muted;
    let head = |label: MessageId, portion: u16| -> Element<'a, PanelMsg> {
        text(t!(i18n, label))
            .size(TS.caption)
            .color(muted)
            .width(Length::FillPortion(portion))
            .boxed()
    };
    col = col.push(
        container(
            row![
                head(ids::EDITORS_SKETCH_BAKE_LIST_PROFILE, 5),
                head(ids::EDITORS_SKETCH_BAKE_LIST_NUMBER, 2),
                head(ids::EDITORS_SKETCH_BAKE_LIST_NAME, 4),
                head(ids::EDITORS_SKETCH_BAKE_LIST_BAKES_AS, 3),
            ]
            .spacing(SP.s),
        )
        .padding([SP.xs, SP.m])
        .width(Length::Fill),
    );
    let ink = theme_ext::text_primary(tokens);
    for (index, profile) in fp.profile_roles.iter().enumerate() {
        let (Some(number), Some(name)) = (&profile.pad_number, &profile.pad_name) else {
            continue;
        };
        let seed = profile.seed;
        let bakes_as = match profile.bakes_as {
            Some(BakesAs::Rect) => t!(i18n, ids::EDITORS_SKETCH_BAKE_LIST_RECT).into_string(),
            Some(BakesAs::Oval) => t!(i18n, ids::EDITORS_SKETCH_BAKE_LIST_OVAL).into_string(),
            Some(BakesAs::Custom) => t!(i18n, ids::EDITORS_SKETCH_BAKE_LIST_CUSTOM).into_string(),
            None => String::from("–"),
        };
        let cell = |label: String, portion: u16| -> Element<'a, PanelMsg> {
            text(UserText::new(label))
                .size(TS.caption)
                .color(ink)
                .width(Length::FillPortion(portion))
                .boxed()
        };
        let name_input = text_input(t!(i18n, ids::EDITORS_SKETCH_BAKE_LIST_NAME), name.clone())
            .size(TS.caption)
            .width(Length::FillPortion(4))
            .padding(SP.xs)
            .style(crate::panels::form_look::text_input_style)
            .on_input(move |value| {
                PanelMsg::SketchFix(SketchFixMsg::ProfilePadNameEdited { seed, value })
            })
            .boxed();
        col = col.push(
            container(
                row![
                    cell(
                        profile_name_plain(cx, index + 1, profile),
                        5
                    ),
                    cell(number.clone(), 2),
                    name_input,
                    cell(bakes_as, 3),
                ]
                .spacing(SP.s)
                .align_y(iced::Alignment::Center),
            )
            .padding([SP.xs, SP.m])
            .width(Length::Fill),
        );
    }
    col.push(caption(t!(i18n, ids::EDITORS_SKETCH_BAKE_LIST_CAPTION), tokens))
}

/// The profile's own name for the list: "Pad 1 profile · 4 edges".
fn profile_name_plain(cx: Ctx<'_, '_>, index: usize, profile: &ProfileRoleRow) -> String {
    own_name(cx, index, profile)
}

/// The Bake as section of a board sketch, in its Bake panel and its
/// Properties body (mockup row 179):
/// the footprint's profile list with the board's roles, without its Bake
/// buttons, mask and centerline lines. Nothing on a footprint.
pub(super) fn view_board_bake_as<'a>(
    mut col: Column<Element<'a, PanelMsg>>,
    cx: Ctx<'a, '_>,
) -> Column<Element<'a, PanelMsg>> {
    let Ctx {
        fp, tokens, i18n, ..
    } = cx;
    if fp.mode_kind != FootprintModeKind::Sketch || fp.sketch_host != SketchHost::Board {
        return col;
    }
    let title = t!(i18n, ids::SKETCH_BAKE_BAKE_AS);
    col = col.push(section(
        BOARD_SECTION,
        &title,
        None,
        cx.collapsed,
        tokens,
        i18n,
    ));
    if !is_open(BOARD_SECTION, cx.collapsed) {
        return col;
    }
    profile_rows(col, cx)
}

/// One picker row per closed profile, or the empty line.
fn profile_rows<'a>(
    mut col: Column<Element<'a, PanelMsg>>,
    cx: Ctx<'a, '_>,
) -> Column<Element<'a, PanelMsg>> {
    let fp = cx.fp;
    if fp.profile_roles.is_empty() {
        col = col.push(caption(
            t!(cx.i18n, ids::SKETCH_BAKE_ROLES_EMPTY),
            cx.tokens,
        ));
    }
    for (index, profile) in fp.profile_roles.iter().enumerate() {
        col = col.push(role_row(cx, index + 1, profile));
    }
    col
}

/// "Profile 2 · 4 edges", or "Pad 1 profile · 4 edges" for a pad's profile,
/// with "· pattern of 4" when a pattern repeats it (mockup row 179e);
/// `index` counts the profiles from one.
pub(super) fn profile_name(cx: Ctx<'_, '_>, index: usize, profile: &ProfileRoleRow) -> String {
    let name = own_name(cx, index, profile);
    match profile.instances {
        Some(count) => t!(
            cx.i18n,
            ids::SKETCH_BAKE_ROLES_PATTERN,
            "profile" => name,
            "count" => count
        )
        .into_string(),
        None => name,
    }
}

fn own_name(cx: Ctx<'_, '_>, index: usize, profile: &ProfileRoleRow) -> String {
    let i18n = cx.i18n;
    match &profile.pad_number {
        Some(number) => t!(
            i18n,
            ids::SKETCH_BAKE_ROLES_PAD_PROFILE,
            "number" => number.as_str(),
            "edges" => profile.edges
        ),
        None => t!(
            i18n,
            ids::SKETCH_BAKE_ROLES_PROFILE,
            "index" => index,
            "edges" => profile.edges
        ),
    }
    .into_string()
}

fn role_row<'a>(
    cx: Ctx<'a, '_>,
    index: usize,
    profile: &'a ProfileRoleRow,
) -> Element<'a, PanelMsg> {
    let i18n = cx.i18n;
    let name = profile_name(cx, index, profile);
    let labels = role_labels(cx.fp.sketch_host, i18n);
    let label_of = move |r: &RoleTag| {
        labels
            .iter()
            .find(|(role, _)| role == r)
            .map(|(_, label)| label.clone())
            .unwrap_or_default()
    };
    let seed = profile.seed;
    super::rows::pick_row_labelled(
        &name,
        &profile.options,
        profile.role,
        label_of,
        move |role| PanelMsg::SketchFix(SketchFixMsg::ProfileRolePicked { seed, role }),
        cx.palette.muted,
    )
}

/// Back to sketch and Bake, last in the open preview's Bake panel. Bake
/// stays clickable with errors: a refused bake stays in sketch mode and
/// shows the open ends (mockup row 190, Changed 2026-11-22).
pub(super) fn bake_buttons<'a>(cx: Ctx<'a, '_>) -> Element<'a, PanelMsg> {
    let (tokens, i18n) = (cx.tokens, cx.i18n);
    let preview = if cx.fp.footprint_bake.is_some() {
        ids::EDITORS_SKETCH_BACK_TO_SKETCH
    } else {
        ids::EDITORS_SKETCH_BAKE_PREVIEW
    };
    container(
        row![
            ghost(
                t!(i18n, preview),
                Some(PanelMsg::SketchFix(SketchFixMsg::BakePreviewClicked)),
                tokens,
            ),
            ghost(
                t!(i18n, ids::EDITORS_SKETCH_BAKE),
                Some(PanelMsg::SketchFix(SketchFixMsg::BakeClicked)),
                tokens,
            ),
        ]
        .spacing(SP.s),
    )
    .padding([SP.xs, SP.m])
    .width(Length::Fill)
    .boxed()
}

#[cfg(test)]
#[path = "roles_tests.rs"]
mod tests;
