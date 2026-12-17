//! `SheetTemplates::resolve` (#3510): a user template first, then a
//! built-in, else missing; and the default a sheet naming none draws.

use std::path::PathBuf;

use signex_output::template::{Frame, standard_title_block};

use super::listing_tests::template;
use super::{FrameListing, ResolvedTemplate, SheetTemplates, TemplateOrigin, UserTemplate};

fn with_user(id: &str, name: &str) -> SheetTemplates {
    let mut templates = SheetTemplates::default();
    let listing = FrameListing {
        templates: vec![UserTemplate {
            origin: TemplateOrigin::Project,
            file: PathBuf::from(format!("/p/templates/frames/{id}.snxsht")),
            template: template(id, name),
        }],
        problems: Vec::new(),
    };
    let generation = templates.begin_listing(Vec::new());
    templates.take_listing(generation, &listing);
    templates
}

#[test]
fn a_built_in_id_resolves_to_the_built_in() {
    let templates = SheetTemplates::default();
    let ResolvedTemplate::Builtin(found) = templates.resolve("ansi_b_landscape") else {
        panic!("a built-in id resolves to the built-in");
    };
    assert_eq!(found.id.0, "ansi_b_landscape");
}

#[test]
fn a_user_id_resolves_to_the_user_template_ahead_of_a_built_in() {
    let templates = with_user("acme_a3", "Acme A3");
    let ResolvedTemplate::User(found) = templates.resolve("acme_a3") else {
        panic!("a listed id resolves to its template");
    };
    assert_eq!(found.display_name, "Acme A3");

    let shadowing = with_user("iso_a4_landscape", "House A4");
    let ResolvedTemplate::User(found) = shadowing.resolve("iso_a4_landscape") else {
        panic!("a user template hides the built-in of its id");
    };
    assert_eq!(found.display_name, "House A4");
}

#[test]
fn an_id_nothing_has_is_missing() {
    let templates = with_user("acme_a3", "Acme A3");
    assert_eq!(templates.resolve("gone"), ResolvedTemplate::Missing);
    assert_eq!(templates.resolve(""), ResolvedTemplate::Missing);
}

/// The default is the frame and title block every sheet drew before.
#[test]
fn the_default_template_is_the_standard_frame_and_title_block() {
    let default = SheetTemplates::default_template();
    assert_eq!(default.frame, Frame::default());
    assert_eq!(default.title_block, standard_title_block());
}
