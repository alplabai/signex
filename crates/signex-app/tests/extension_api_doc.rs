//! #3513: `docs/EXTENSION_API.md`, "Versioning", says which enums of the API
//! are `#[non_exhaustive]` and which are not; each one named there is checked
//! against its source.

const DOC: &str = include_str!("../../../docs/EXTENSION_API.md");

/// Each enum the paragraphs name, with the source that defines it.
const ENUMS: &[(&str, &str)] = &[
    ("InstallError", include_str!("../src/extension/host.rs")),
    (
        "MenuRoot",
        include_str!("../src/extension/points/menu_rows.rs"),
    ),
    ("PcbBarGroup", include_str!("../src/app/pcb_bar_groups.rs")),
    (
        "StartScreenSlot",
        include_str!("../src/extension/points/start_screen.rs"),
    ),
    (
        "RegisterError",
        include_str!("../src/extension/points/error.rs"),
    ),
    (
        "QueryInput",
        include_str!("../src/extension/points/queries.rs"),
    ),
    (
        "OperandValue",
        include_str!("../src/app/core/operand_value.rs"),
    ),
    (
        "OperandKind",
        include_str!("../../signex-commands/src/catalog/operands.rs"),
    ),
    ("EditKind", include_str!("../src/extension/lease.rs")),
    (
        "SelectedObject",
        include_str!("../src/extension/context.rs"),
    ),
    (
        "NewProjectClosed",
        include_str!("../src/extension/points/new_project.rs"),
    ),
    (
        "TitleBarItemPart",
        include_str!("../src/extension/title_bar_press.rs"),
    ),
    (
        "SurfaceChrome",
        include_str!("../src/extension/points/full_window.rs"),
    ),
    (
        "PanelChrome",
        include_str!("../src/extension/points/panels.rs"),
    ),
    (
        "LegendIcon",
        include_str!("../src/extension/points/canvas_legend.rs"),
    ),
    ("Closing", include_str!("../src/extension/close_check.rs")),
    (
        "DocumentContent",
        include_str!("../src/app/document_ids/content.rs"),
    ),
    ("Message", include_str!("../src/app/contracts/mod.rs")),
    ("PanelPosition", include_str!("../src/dock/types.rs")),
    (
        "SelectedKind",
        include_str!("../../signex-types/src/schematic/sheet.rs"),
    ),
    ("ItemRef", include_str!("../../pcb-geom/src/index.rs")),
    (
        "ViewedDocument",
        include_str!("../src/document_viewer/mod.rs"),
    ),
    ("PrefNav", include_str!("../src/preferences/mod.rs")),
    ("PanelGroup", include_str!("../src/panels/panel_groups.rs")),
    ("MenuMessage", include_str!("../src/menu_bar/mod.rs")),
    // The Graphite kit pieces (#3903).
    ("DialogIcon", include_str!("../src/styles/dialog_shell.rs")),
    (
        "PillTone",
        include_str!("../src/kit/chrome_faces/graphite.rs"),
    ),
    ("PipMark", include_str!("../src/kit/check_pip.rs")),
    (
        "PanelTabStrip",
        include_str!("../src/extension/points/panels.rs"),
    ),
];

/// Whether `pub enum <name>` in `source` carries `#[non_exhaustive]` among
/// the attribute and doc lines right above it.
fn is_non_exhaustive(source: &str, name: &str) -> bool {
    let lines: Vec<&str> = source.lines().collect();
    let declared = format!("pub enum {name}");
    let at = lines
        .iter()
        .position(|line| {
            line.trim_start()
                .strip_prefix(&declared)
                .is_some_and(|rest| rest.starts_with([' ', '<', '{']))
        })
        .unwrap_or_else(|| panic!("`pub enum {name}` is not in its source"));
    lines[..at]
        .iter()
        .rev()
        .map(|line| line.trim())
        // Doc lines and attributes, a derive split over lines included; the
        // item before ends with `}` or `;`, or a blank line comes first.
        .take_while(|line| {
            line.starts_with("//")
                || !(line.is_empty() || line.ends_with('}') || line.ends_with(';'))
        })
        .any(|line| line == "#[non_exhaustive]")
}

/// The paragraph of the doc that contains `marker`.
fn paragraph(marker: &str) -> &'static str {
    DOC.split("\n\n")
        .find(|block| block.contains(marker))
        .unwrap_or_else(|| panic!("no paragraph says {marker:?}"))
}

#[test]
fn the_versioning_section_says_which_enums_are_exhaustive() {
    let open = paragraph("are `#[non_exhaustive]`");
    let closed = paragraph("re-exports or names");
    for (name, source) in ENUMS {
        let named = format!("`{name}`");
        let (said, not_said) = if is_non_exhaustive(source, name) {
            (open, closed)
        } else {
            (closed, open)
        };
        assert!(
            said.contains(&named) && !not_said.contains(&named),
            "{name}: the doc puts it in the wrong paragraph"
        );
    }
}
