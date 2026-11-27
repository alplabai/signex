//! What a linked block shows of its sheet (#3180, mockup row 171): the
//! Hierarchy section at the top of the side pane, one row per block linked
//! to a sheet that picks it; the parts line drawn on the block; and the
//! Parts rows in its Properties. The parts come from the last hierarchy
//! read and are never stored in the `.snxblk`.

use iced::widget::row;
use iced::{Element, Length, Widget as _};
use signex_i18n::{UserText, ids};
use signex_types::block_diagram::{Block, DerivedPart, LinkState};
use signex_widgets::{Label, button, text};

use super::properties::Items;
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

/// A note in the secondary ink.
fn secondary<'a>(look: Look<'a>, line: impl Into<Label<'a>>) -> Element<'a, TabEvent> {
    text(line)
        .size(TS.dense)
        .color(ti(look.tokens.text_secondary))
        .boxed()
}

/// The Hierarchy section: one row per block linked to a sheet, its
/// name and its sheet's file, in diagram order; a click picks the block.
pub(super) fn section<'a>(look: Look<'a>, editor: OpenDiagram<'a>, list: Items<'a>) -> Items<'a> {
    let mut list = list.push(caption(look, ids::BLOCK_DIAGRAM_HIERARCHY));
    let linked: Vec<&Block> = (editor.doc.diagram.blocks.iter())
        .filter(|b| {
            b.sheet
                .as_ref()
                .is_some_and(|l| l.state == LinkState::Linked)
        })
        .collect();
    if linked.is_empty() {
        return list.push(secondary(look, look.t(ids::BLOCK_DIAGRAM_HIERARCHY_EMPTY)));
    }
    for block in linked {
        let Some(link) = &block.sheet else {
            continue;
        };
        let picked = editor.tab.selection.contains(&DiagramItem::Block(block.id));
        let ink = if picked {
            ti(look.tokens.accent)
        } else {
            ti(look.tokens.text)
        };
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
    list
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
        return list.push(secondary(
            look,
            look.t(ids::BLOCK_DIAGRAM_PROP_PARTS_UNREAD),
        ));
    };
    if parts.is_empty() {
        return list.push(secondary(look, look.t(ids::BLOCK_DIAGRAM_PROP_NO_PARTS)));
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
