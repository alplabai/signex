//! The fonts of sheet symbol and sheet entry texts on disk (#4400): maps of
//! `[extras.sheet]` keyed by uuid, beside the typed `child_sheets` array, so
//! a build that predates them keeps them as unknown keys of the table.

use std::collections::BTreeMap;

use crate::schematic::{ChildSheet, SheetTextFont};

type Fonts = BTreeMap<String, SheetTextFont>;

/// The sheet symbols as the typed array stores them: with no font.
pub(super) fn without_fonts(children: &[ChildSheet]) -> Vec<ChildSheet> {
    let mut out = children.to_vec();
    for child in &mut out {
        child.name_font = SheetTextFont::default();
        child.filename_font = SheetTextFont::default();
        for pin in &mut child.pins {
            pin.font = SheetTextFont::default();
        }
    }
    out
}

fn set_fonts<'a>(fonts: impl Iterator<Item = (uuid::Uuid, &'a SheetTextFont)>) -> Fonts {
    fonts
        .filter(|(_, font)| !font.is_default())
        .map(|(id, font)| (id.to_string(), font.clone()))
        .collect()
}

pub(super) fn name_fonts(children: &[ChildSheet]) -> Fonts {
    set_fonts(children.iter().map(|c| (c.uuid, &c.name_font)))
}

pub(super) fn file_fonts(children: &[ChildSheet]) -> Fonts {
    set_fonts(children.iter().map(|c| (c.uuid, &c.filename_font)))
}

pub(super) fn entry_fonts(children: &[ChildSheet]) -> Fonts {
    set_fonts(
        children
            .iter()
            .flat_map(|c| c.pins.iter().map(|p| (p.uuid, &p.font))),
    )
}

/// Put the stored fonts back on the sheet symbols as read. An entry naming a
/// symbol or pin that is gone matches nothing and is so gone after a save.
pub(super) fn apply(
    mut children: Vec<ChildSheet>,
    names: &Fonts,
    files: &Fonts,
    entries: &Fonts,
) -> Vec<ChildSheet> {
    let take = |map: &Fonts, id: uuid::Uuid, font: &mut SheetTextFont| {
        if let Some(stored) = map.get(&id.to_string()) {
            font.clone_from(stored);
        }
    };
    for child in &mut children {
        take(names, child.uuid, &mut child.name_font);
        take(files, child.uuid, &mut child.filename_font);
        for pin in &mut child.pins {
            take(entries, pin.uuid, &mut pin.font);
        }
    }
    children
}
