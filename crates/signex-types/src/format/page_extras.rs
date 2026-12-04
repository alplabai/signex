//! `[extras.sheet.page]` (#2034): the sheet's paper colour, coordinate
//! origin, Format mode (#3482) and frame template id (#3510), plus every key
//! this build cannot read, kept raw so a save writes it back unchanged: a key
//! a newer build added, or a `color` / `origin` / `format` / `template` value
//! it wrote in a form this build does not know. Such a value shows as the
//! default until the user picks a new one, which replaces it.

use std::collections::BTreeMap;

use serde::{Deserialize, Deserializer, Serialize};

use super::unknown::UnknownFields;
use crate::schematic::{PageFormatMode, PageOrigin, SheetPageSettings};
use crate::theme::Color;

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub(in crate::format) struct PageExtras {
    #[serde(flatten)]
    pub(in crate::format) settings: SheetPageSettings,
    /// The sheet's frame template id (`template`, #3510): written only when
    /// set, and never checked against the templates that exist.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(in crate::format) template: Option<String>,
    #[serde(flatten)]
    pub(in crate::format) unknown: UnknownFields,
    /// A `page` value that is not a table (`page = 5`): the sheet still
    /// opens, and the reader moves the value into `[extras.sheet]`'s
    /// unknown keys so a save writes it back.
    #[serde(skip)]
    pub(in crate::format) not_a_table: Option<toml::Value>,
}

impl PageExtras {
    pub(in crate::format) fn is_default(&self) -> bool {
        self.settings.is_default() && self.template.is_none() && self.unknown.is_empty()
    }

    /// The table for `settings`, the template id and the raw keys kept from
    /// the file. A key the settings or the id write now is never written
    /// twice.
    pub(in crate::format) fn of(
        settings: SheetPageSettings,
        template: Option<String>,
        kept: &UnknownFields,
    ) -> Self {
        let mut unknown = kept.clone();
        if template.is_some() {
            unknown.remove("template");
        }
        if settings.color.is_some() {
            unknown.remove("color");
        }
        if settings.origin != PageOrigin::default() {
            unknown.remove("origin");
        }
        if settings.format != PageFormatMode::default() {
            unknown.remove("format");
        }
        Self {
            settings,
            template,
            unknown,
            not_a_table: None,
        }
    }
}

impl<'de> Deserialize<'de> for PageExtras {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let mut out = Self::default();
        let table: BTreeMap<String, toml::Value> = match toml::Value::deserialize(d)? {
            toml::Value::Table(table) => table.into_iter().collect(),
            other => {
                out.not_a_table = Some(other);
                return Ok(out);
            }
        };
        for (key, value) in table {
            let read = match key.as_str() {
                "color" => value
                    .as_str()
                    .and_then(Color::parse_hex)
                    .map(|color| out.settings.color = Some(color))
                    .is_some(),
                "origin" => value
                    .clone()
                    .try_into::<PageOrigin>()
                    .map(|origin| out.settings.origin = origin)
                    .is_ok(),
                "format" => value
                    .clone()
                    .try_into::<PageFormatMode>()
                    .map(|format| out.settings.format = format)
                    .is_ok(),
                // Not a string, or empty: no id, and the value is kept raw.
                "template" => value
                    .as_str()
                    .filter(|id| !id.is_empty())
                    .map(|id| out.template = Some(id.to_owned()))
                    .is_some(),
                _ => false,
            };
            if !read {
                out.unknown.insert_value(&key, value);
            }
        }
        Ok(out)
    }
}
