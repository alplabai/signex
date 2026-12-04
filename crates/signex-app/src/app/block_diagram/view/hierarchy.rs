//! What a linked block shows of its sheet (#3180, mockup row 171): the
//! Hierarchy section at the top of the side pane, one row per block linked
//! to a sheet that picks it; the parts line drawn on the block; and the
//! Parts rows in its Properties. The parts come from the last hierarchy
//! read and are never stored in the `.snxblk`.

use iced::widget::{column, container, row};
use iced::{Element, Length, Widget as _};
use signex_i18n::{MessageId, UserText, ids};
use signex_types::block_diagram::{Block, DerivedPart, LinkState};
use signex_widgets::{button, text};

use super::properties::Items;
use super::review::note;
use super::{Look, SP, TS, caption};
use crate::app::block_diagram::OpenDiagram;
use crate::app::block_diagram::TabEvent;
use crate::app::block_diagram::canvas::BlockCaptions;
use crate::app::block_diagram::state::DiagramItem;
use crate::styles::ti;
use crate::styles::tokens::resolve;

/// How many parts the line on a block names before it counts them all.
const PARTS_NAMED: usize = 2;

/// One part as a line names it: its designator, then its value when it
/// has one.
fn part_text(look: Look<'_>, part: &DerivedPart) -> String {
    if part.value.is_empty() {
        return part.designator.clone();
    }
    look.i18n.message_plain(
        ids::BLOCK_DIAGRAM_PART,
        &[
            ("designator", part.designator.as_str().into()),
            ("value", part.value.as_str().into()),
        ],
    )
}

/// The parts line of a block (mockup row 171): the first two parts
/// with their values, then the count of all of them when there are more
/// (`U1 TPS54331 · L1 10uH … 8 parts`). `None` for a sheet with no parts.
pub(super) fn parts_line(look: Look<'_>, parts: &[DerivedPart]) -> Option<String> {
    let named: Vec<String> = parts
        .iter()
        .take(PARTS_NAMED)
        .map(|part| part_text(look, part))
        .collect();
    let shown = match named.as_slice() {
        [] => return None,
        [one] => one.clone(),
        [first, second, ..] => look.i18n.message_plain(
            ids::BLOCK_DIAGRAM_PARTS_TWO,
            &[
                ("first", first.as_str().into()),
                ("second", second.as_str().into()),
            ],
        ),
    };
    if parts.len() <= PARTS_NAMED {
        return Some(shown);
    }
    Some(look.i18n.message_plain(
        ids::BLOCK_DIAGRAM_PARTS_MORE,
        &[
            ("shown", shown.as_str().into()),
            ("count", parts.len().into()),
        ],
    ))
}

/// The parts line of every block the canvas draws one on.
pub(super) fn block_captions(look: Look<'_>, editor: OpenDiagram<'_>) -> BlockCaptions {
    editor
        .doc
        .diagram
        .blocks
        .iter()
        .filter_map(|block| {
            let line = parts_line(look, editor.parts_of(block)?)?;
            Some((block.id, line))
        })
        .collect()
}

/// The ink of a Hierarchy row's block name: the accent while the block is
/// picked, the body ink otherwise.
pub(in crate::app::block_diagram) fn row_ink(look: Look<'_>, picked: bool) -> iced::Color {
    if picked {
        ti(look.tokens.accent)
    } else {
        ti(look.tokens.text)
    }
}

/// The Hierarchy section: one row per block linked to a sheet, its
/// name and its sheet's file, in diagram order; a click picks the block.
pub(super) fn section<'a>(look: Look<'a>, editor: OpenDiagram<'a>, list: Items<'a>) -> Items<'a> {
    let divider = || crate::kit::divider::horizontal(look.tokens);
    let mut list = list.push(title_bar(look, ids::BLOCK_DIAGRAM_HIERARCHY));
    let linked: Vec<&Block> = (editor.doc.diagram.blocks.iter())
        .filter(|b| {
            b.sheet
                .as_ref()
                .is_some_and(|l| l.state == LinkState::Linked)
        })
        .collect();
    if linked.is_empty() {
        return list
            .push(note(look, look.t(ids::BLOCK_DIAGRAM_HIERARCHY_EMPTY)))
            .push(divider());
    }
    for block in linked {
        let Some(link) = &block.sheet else {
            continue;
        };
        let picked = editor.tab.selection.contains(&DiagramItem::Block(block.id));
        let ink = row_ink(look, picked);
        let face = row![
            text(UserText::new(block.name.clone()))
                .size(TS.dense)
                .color(ink)
                .width(Length::Fill),
            text(UserText::new(link.path.clone()))
                .size(TS.dense)
                .color(resolve(look.tokens).ink3),
        ]
        .spacing(SP.s);
        list = list.push(
            button(face)
                .padding([SP.xs, SP.s])
                .width(Length::Fill)
                .style(crate::styles::ghost_button(look.tokens))
                .on_press(TabEvent::ItemPicked {
                    item: Some(DiagramItem::Block(block.id)),
                    add: false,
                })
                .boxed(),
        );
    }
    list.push(divider())
}

/// A section's title bar (mockup row 171): the kit's dock-title height and
/// text size, the title in the text ink, with a hairline under it.
fn title_bar<'a>(look: Look<'a>, id: MessageId) -> Element<'a, TabEvent> {
    let title = container(
        text(look.t(id))
            .size(crate::kit::metrics::PANEL_TITLE_TEXT)
            .color(ti(look.tokens.text)),
    )
    .height(Length::Fixed(crate::kit::metrics::PANEL_TITLE_HEIGHT))
    .center_y(Length::Fixed(crate::kit::metrics::PANEL_TITLE_HEIGHT))
    .padding(crate::kit::inset::horizontal(SP.xs));
    column![title, crate::kit::divider::horizontal(look.tokens)].boxed()
}

/// The Parts rows of a linked block's Properties: one line per part,
/// a note when its sheet has none, or that no read has listed them yet.
pub(super) fn part_rows<'a>(
    look: Look<'a>,
    editor: OpenDiagram<'a>,
    block: &Block,
    list: Items<'a>,
) -> Items<'a> {
    let linked = block
        .sheet
        .as_ref()
        .is_some_and(|l| l.state == LinkState::Linked);
    if !linked {
        return list;
    }
    let list = list.push(caption(look, ids::BLOCK_DIAGRAM_PROP_PARTS));
    let Some(parts) = editor.parts_of(block) else {
        return list.push(note(look, look.t(ids::BLOCK_DIAGRAM_PROP_PARTS_UNREAD)));
    };
    if parts.is_empty() {
        return list.push(note(look, look.t(ids::BLOCK_DIAGRAM_PROP_NO_PARTS)));
    }
    parts.iter().fold(list, |list, part| {
        list.push(
            text(UserText::new(part_text(look, part)))
                .size(TS.dense)
                .color(ti(look.tokens.text))
                .boxed(),
        )
    })
}
