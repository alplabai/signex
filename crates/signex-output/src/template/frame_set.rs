//! The user frame templates found in a project's `templates/frames` folder
//! and the rules every reader of that folder shares: which file names are
//! frame templates, how a template's bytes read, each id kept once, and the
//! template a sheet draws with. The GUI reads its folders through
//! `signex_types::reuse::list`; `signex-batch` lists and reads through its
//! port. Neither reads here.

use std::borrow::Cow;
use std::collections::HashMap;
use std::path::{Path, PathBuf};

use signex_types::reuse::{FRAME_EXTENSION, checked_name};
use signex_types::schematic::SchematicSheet;

use super::{Template, TemplateId, load_builtin, parse_template};
use crate::context::FrameTemplates;

/// The file stem of `path` when it is a frame template file name: the
/// `.snxsht` extension in any case, and a name the project may hold.
pub fn frame_file_stem(path: &Path) -> Option<&str> {
    let is_frame = path
        .extension()
        .and_then(|extension| extension.to_str())
        .is_some_and(|extension| extension.eq_ignore_ascii_case(FRAME_EXTENSION));
    let stem = path.file_stem()?.to_str()?;
    let named_ok = checked_name(stem).is_ok_and(|checked| checked == stem);
    (is_frame && named_ok).then_some(stem)
}

/// The template in the file bytes `bytes`, its id the file's own or else
/// `stem`. `Err` is the reason it cannot be used.
pub fn template_from_bytes(bytes: Vec<u8>, stem: &str) -> Result<Template, String> {
    let text = String::from_utf8(bytes).map_err(|_| "it is not UTF-8 text".to_string())?;
    parse_template(&text, stem).map_err(|error| error.to_string())
}

/// The template `sheet_template` (a sheet's `page_template`) names: `user`
/// when the caller found one with that id, else a built-in, else
/// [`Template::standard`], also for an id nothing has. A user template is
/// borrowed, not cloned.
pub fn sheet_frame<'a>(
    user: Option<&'a Template>,
    sheet_template: Option<&str>,
) -> Cow<'a, Template> {
    if let Some(user) = user {
        return Cow::Borrowed(user);
    }
    let builtin = sheet_template.and_then(|id| load_builtin(&TemplateId::from(id)));
    Cow::Owned(builtin.unwrap_or_else(Template::standard))
}

/// User frame templates, each id once, the first added wins.
#[derive(Debug, Default)]
pub struct FrameSet {
    user: Vec<Template>,
}

impl FrameSet {
    /// Keep `template`. A template whose id is already held is handed back
    /// in `Err` (boxed: a template is large) and not kept.
    pub fn add(&mut self, template: Template) -> Result<(), Box<Template>> {
        if self.user.iter().any(|held| held.id == template.id) {
            return Err(Box::new(template));
        }
        self.user.push(template);
        Ok(())
    }

    /// The template `sheet` draws with when this set and the built-ins know
    /// it: the standard one for a sheet that names none, else its user or
    /// built-in template. `None` for an id neither holds (an open library's
    /// in the app), whose frame a headless run cannot know (#3665).
    pub fn known_for_sheet(&self, sheet: &SchematicSheet) -> Option<Cow<'_, Template>> {
        let Some(id) = sheet.page_template.as_deref() else {
            return Some(Cow::Owned(Template::standard()));
        };
        if let Some(user) = self.user.iter().find(|template| template.id.0 == id) {
            return Some(Cow::Borrowed(user));
        }
        load_builtin(&TemplateId::from(id)).map(Cow::Owned)
    }

    /// The frame template of every sheet that names one, by sheet path: what
    /// the PDF options carry as `sheet_templates`.
    pub fn for_pages<'a>(
        &self,
        sheets: impl Iterator<Item = (&'a Path, &'a SchematicSheet)>,
    ) -> HashMap<PathBuf, Template> {
        sheets
            .filter(|(_, sheet)| sheet.page_template.is_some())
            .map(|(path, sheet)| (path.to_path_buf(), self.for_sheet(sheet).into_owned()))
            .collect()
    }
}

impl FrameTemplates for FrameSet {
    fn for_sheet(&self, sheet: &SchematicSheet) -> Cow<'_, Template> {
        let id = sheet.page_template.as_deref();
        let user = id.and_then(|id| self.user.iter().find(|template| template.id.0 == id));
        sheet_frame(user, id)
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use signex_types::schematic::SchematicSheet;

    use super::{FrameSet, frame_file_stem, sheet_frame, template_from_bytes};
    use crate::context::FrameTemplates;
    use crate::template::{Template, TemplateId, all_builtin_ids, emit_template};

    fn user_template(id: &str, name: &str) -> Template {
        let mut template = Template::standard();
        template.id = TemplateId::from(id);
        template.display_name = name.to_string();
        template
    }

    fn sheet_naming(id: Option<&str>) -> SchematicSheet {
        SchematicSheet {
            page_template: id.map(str::to_string),
            ..SchematicSheet::default()
        }
    }

    #[test]
    fn a_frame_file_is_a_snxsht_with_a_name_the_project_may_hold() {
        assert_eq!(frame_file_stem(Path::new("t/a.snxsht")), Some("a"));
        assert_eq!(frame_file_stem(Path::new("t/B.SNXSHT")), Some("B"));
        assert_eq!(frame_file_stem(Path::new("t/a.txt")), None);
        assert_eq!(frame_file_stem(Path::new("t/noext")), None);
        assert_eq!(frame_file_stem(Path::new("t/CON.snxsht")), None);
        assert_eq!(frame_file_stem(Path::new("t/.snxsht")), None);
    }

    #[test]
    fn bytes_that_are_not_utf8_or_not_a_template_are_refused() {
        assert_eq!(
            template_from_bytes(vec![0xFF, 0xFE], "x"),
            Err("it is not UTF-8 text".to_string())
        );
        assert!(template_from_bytes(b"not a template".to_vec(), "x").is_err());
    }

    #[test]
    fn a_template_without_an_id_takes_the_file_stem() {
        let own_id = Template::standard();
        let text = emit_template(&own_id).expect("the standard template emits");
        let read = template_from_bytes(text.into_bytes(), "stem").expect("it reads");
        assert_eq!(read.id, own_id.id);

        let mut no_id = Template::standard();
        no_id.id = TemplateId(String::new());
        let text = emit_template(&no_id).expect("a template without an id emits");
        let read = template_from_bytes(text.into_bytes(), "stem").expect("it reads");
        assert_eq!(read.id, TemplateId::from("stem"));
    }

    #[test]
    fn the_first_template_of_an_id_is_kept() {
        let mut set = FrameSet::default();
        assert!(set.add(user_template("mine", "first")).is_ok());
        let back = set
            .add(user_template("mine", "second"))
            .expect_err("the id is held");
        assert_eq!(back.display_name, "second");
        let frame = set.for_sheet(&sheet_naming(Some("mine")));
        assert_eq!(frame.display_name, "first");
    }

    #[test]
    fn a_sheet_draws_with_a_user_template_then_a_built_in_then_the_standard() {
        let mut set = FrameSet::default();
        set.add(user_template("mine", "mine")).expect("added");
        assert_eq!(
            set.for_sheet(&sheet_naming(Some("mine"))).display_name,
            "mine"
        );

        let builtin = all_builtin_ids()
            .into_iter()
            .next()
            .expect("a built-in exists");
        assert_eq!(set.for_sheet(&sheet_naming(Some(&builtin.0))).id, builtin);

        assert_eq!(
            set.for_sheet(&sheet_naming(Some("nothing-has-this")))
                .into_owned(),
            Template::standard()
        );
        assert_eq!(
            set.for_sheet(&sheet_naming(None)).into_owned(),
            Template::standard()
        );
    }

    #[test]
    fn a_user_template_is_borrowed_not_cloned() {
        let user = user_template("mine", "mine");
        assert!(matches!(
            sheet_frame(Some(&user), Some("mine")),
            std::borrow::Cow::Borrowed(_)
        ));
    }

    #[test]
    fn only_sheets_that_name_a_template_get_one_by_path() {
        let mut set = FrameSet::default();
        set.add(user_template("mine", "mine")).expect("added");
        let named = sheet_naming(Some("mine"));
        let plain = sheet_naming(None);
        let pages = set.for_pages(
            [
                (Path::new("a.snxsch"), &named),
                (Path::new("b.snxsch"), &plain),
            ]
            .into_iter(),
        );
        assert_eq!(pages.len(), 1);
        assert_eq!(pages[Path::new("a.snxsch")].display_name, "mine");
    }
}
