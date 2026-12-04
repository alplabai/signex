//! The timing templates (`templates/*.json5`): each one reads, draws in the
//! light and dark themes against its goldens, and the table matches the
//! files. See `common` for how to regenerate the goldens.

mod common;

use std::collections::BTreeSet;

use common::{check_golden, crate_dir, goldens, updating_goldens};
use signex_wavedrom::{RenderOptions, Template, TemplateGroup, Theme, parse, render, templates};

fn template(id: &str) -> &'static Template {
    templates()
        .iter()
        .find(|template| template.id == id)
        .unwrap_or_else(|| panic!("no template {id:?}"))
}

fn draw(id: &str, theme: &Theme) -> String {
    match render(template(id).source, theme, &RenderOptions::default()) {
        Ok(rendered) => rendered.svg,
        Err(error) => panic!("template {id}: {error}"),
    }
}

macro_rules! template_goldens {
    ($($id:ident),+ $(,)?) => {
        $(
            mod $id {
                use super::*;

                #[test]
                fn light() {
                    let id = stringify!($id);
                    check_golden("templates", &format!("{id}_light"), &draw(id, &Theme::light()));
                }

                #[test]
                fn dark() {
                    let id = stringify!($id);
                    check_golden("templates", &format!("{id}_dark"), &draw(id, &Theme::dark()));
                }
            }
        )+

        /// The golden tests above, the table and the goldens on disk name
        /// the same templates.
        #[test]
        fn every_template_has_a_test_and_two_goldens() {
            let mut tested = vec![$(stringify!($id)),+];
            tested.sort_unstable();
            let mut listed: Vec<&str> = templates().iter().map(|template| template.id).collect();
            listed.sort_unstable();
            assert_eq!(tested, listed, "the golden test list and templates() differ");
            if !updating_goldens() {
                let mut expected: Vec<String> = listed
                    .iter()
                    .flat_map(|id| [format!("{id}_dark"), format!("{id}_light")])
                    .collect();
                expected.sort();
                assert_eq!(goldens("templates"), expected, "tests/golden/templates and templates() differ");
            }
        }
    };
}

template_goldens!(
    spi_transaction,
    i2c_start_stop,
    uart_byte,
    handshake,
    axi4_read,
    axi4_write,
    can_frame,
    i2s_audio,
    sdio_cmd,
    ddr_read,
    ddr4_write,
    jtag_tap,
    pwm_output,
    arrows,
    sharp_lines,
    grouped_signals,
    head_foot_ticks,
    threshold_levels,
);

#[test]
fn there_are_eighteen_templates() {
    assert_eq!(templates().len(), 18);
}

#[test]
fn every_template_parses_without_warnings() {
    for template in templates() {
        let document = match parse(template.source) {
            Ok(document) => document,
            Err(error) => panic!("template {}: {error}", template.id),
        };
        if let Some(warning) = document.warnings().first() {
            panic!(
                "template {}: {} at line {}",
                template.id, warning.kind, warning.span.start.line
            );
        }
    }
}

#[test]
fn template_ids_are_unique_and_match_the_files() {
    let ids: BTreeSet<&str> = templates().iter().map(|template| template.id).collect();
    assert_eq!(ids.len(), templates().len(), "a template id is repeated");

    let dir = crate_dir().join("templates");
    let on_disk: BTreeSet<String> = std::fs::read_dir(&dir)
        .unwrap_or_else(|e| panic!("{}: {e}", dir.display()))
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|path| path.extension().is_some_and(|ext| ext == "json5"))
        .filter_map(|path| Some(path.file_stem()?.to_str()?.to_string()))
        .collect();
    let listed: BTreeSet<String> = ids.iter().map(|id| id.to_string()).collect();
    assert_eq!(listed, on_disk, "templates() and templates/*.json5 differ");

    for template in templates() {
        let path = dir.join(format!("{}.json5", template.id));
        let text =
            std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
        assert_eq!(
            template.source, text,
            "template {} is not its file",
            template.id
        );
    }
}

#[test]
fn ids_are_snake_case_and_titles_are_set() {
    for template in templates() {
        let snake = !template.id.is_empty()
            && template
                .id
                .chars()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_');
        assert!(snake, "template id {:?} is not snake_case", template.id);
        assert!(
            !template.title.trim().is_empty(),
            "template {} has no title",
            template.id
        );
    }
}

#[test]
fn groups_come_in_menu_order_and_none_is_empty() {
    let groups: Vec<TemplateGroup> = templates().iter().map(|template| template.group).collect();
    assert!(
        groups.windows(2).all(|pair| pair[0] <= pair[1]),
        "templates() is not grouped in menu order"
    );
    let used: BTreeSet<TemplateGroup> = groups.into_iter().collect();
    let all: BTreeSet<TemplateGroup> = [
        TemplateGroup::Basic,
        TemplateGroup::BusProtocols,
        TemplateGroup::Memory,
        TemplateGroup::DebugAndTest,
        TemplateGroup::Annotations,
    ]
    .into_iter()
    .collect();
    assert_eq!(used, all, "a template group is empty");
}

#[test]
fn threshold_template_carries_90_and_10() {
    let source = template("threshold_levels").source;
    assert_eq!(source.matches("\"thresholdHigh\": 90").count(), 2);
    assert_eq!(source.matches("\"thresholdLow\": 10").count(), 2);
}

#[test]
fn templates_draw_the_same_twice() {
    for template in templates() {
        let theme = Theme::light();
        assert_eq!(
            draw(template.id, &theme),
            draw(template.id, &theme),
            "template {}",
            template.id
        );
    }
}
