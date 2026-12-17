//! The outline of a notebook (mockup row 195, "Outline"): its numbered
//! sections, its figures and tables, its annotation blocks and its
//! attachments (mockup row 199), in reading
//! order across the notebook file and the chapters it includes, each with
//! the file and line it starts on. Read from the Typst source, so the
//! outline is there before (and while) the notebook compiles.

use typst::syntax::ast::{self, AstNode};

use crate::annotation::AnnotationKind;
use crate::id::BlockId;
use crate::sources::{NotebookSources, resolve};
use crate::syntax::{line_of, typst_source, walk};

/// The deepest include chain the outline follows; a deeper chain is a loop
/// or a mistake, and the compile reports it.
const MAX_INCLUDE_DEPTH: usize = 16;

/// Where an outline entry starts.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct SourceAt {
    /// The file, as a path inside the notebook folder.
    pub file: String,
    /// The 1-based line in that file.
    pub line: u32,
}

/// One heading.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct Section {
    /// `2.1`: one number per level, as the report numbers headings.
    pub number: String,
    /// 1 for `=`, 2 for `==`, ...
    pub depth: u8,
    pub title: String,
    /// The `<sec:power>` label after the title, without the brackets.
    pub label: Option<String>,
    pub at: SourceAt,
}

/// Whether a figure holds a table or a timing block's drawing.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub enum FigureKind {
    Figure,
    Table,
    /// A labelled `#wavedrom` block (signals or a register). Typst numbers
    /// its drawing with the figures.
    Timing,
}

/// One `#figure(..)` or labelled `#wavedrom`, numbered within its kind as
/// Typst numbers it. A Python cell's plots are not listed: how many there
/// are is known only once the cell has run.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct Figure {
    pub kind: FigureKind,
    pub number: u32,
    /// The `caption:` text; empty when there is none.
    pub caption: String,
    /// A timing block's `label:`; `None` for the other kinds.
    pub label: Option<String>,
    pub at: SourceAt,
}

/// One `#attachment(..)`: a figure of a file in `notebook/attachments/`,
/// numbered with the figures as Typst numbers it.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct AttachmentEntry {
    pub number: u32,
    /// The `caption:` text; empty when there is none.
    pub caption: String,
    /// The file it names, as written; empty when it names none.
    pub file: String,
    pub at: SourceAt,
}

/// One annotation block.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct BlockEntry {
    /// The kind's token: `note`, `calculation`, ...
    pub kind: &'static str,
    /// The typed id, when the block has one that reads.
    pub id: Option<BlockId>,
    /// The `title:` text; empty when there is none.
    pub title: String,
    pub at: SourceAt,
}

/// The outline of a notebook.
#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Serialize)]
pub struct Outline {
    pub sections: Vec<Section>,
    pub figures: Vec<Figure>,
    pub blocks: Vec<BlockEntry>,
    pub attachments: Vec<AttachmentEntry>,
}

impl Outline {
    /// True when the notebook has no section, figure, block or attachment.
    pub fn is_empty(&self) -> bool {
        self.sections.is_empty()
            && self.figures.is_empty()
            && self.blocks.is_empty()
            && self.attachments.is_empty()
    }

    /// The section `line` of `file` sits in: the last heading of that file
    /// at or before the line. Only the file's own headings count.
    pub fn section_at(&self, file: &str, line: u32) -> Option<&Section> {
        self.sections
            .iter()
            .rev()
            .find(|section| section.at.file == file && section.at.line <= line)
    }

    /// The section that holds a reference used on lines `uses` of `file`:
    /// the cursor's own when one of the uses sits in it, else the section
    /// of the first use. `None` when it has no use there.
    pub fn section_of_uses(&self, file: &str, cursor: u32, uses: &[u32]) -> Option<&Section> {
        let of = |line: u32| self.section_at(file, line);
        if let Some(here) = of(cursor)
            && uses.iter().any(|&line| of(line) == Some(here))
        {
            return Some(here);
        }
        uses.first().and_then(|&line| of(line))
    }

    /// Every block id the notebook already uses, for the next free one.
    pub fn block_ids(&self) -> impl Iterator<Item = &BlockId> {
        self.blocks.iter().filter_map(|block| block.id.as_ref())
    }

    /// Every timing block label the notebook already uses, for a new
    /// block's free one.
    pub fn timing_labels(&self) -> impl Iterator<Item = &str> {
        self.figures
            .iter()
            .filter(|figure| figure.kind == FigureKind::Timing)
            .filter_map(|figure| figure.label.as_deref())
    }
}

/// What one file says, in source order, before numbering.
enum Item {
    Heading {
        depth: u8,
        title: String,
        label: Option<String>,
        line: u32,
    },
    Figure {
        kind: FigureKind,
        caption: String,
        label: Option<String>,
        line: u32,
    },
    Block {
        kind: AnnotationKind,
        id: Option<BlockId>,
        title: String,
        line: u32,
    },
    Attachment {
        caption: String,
        file: String,
        line: u32,
    },
    Include {
        path: String,
    },
}

/// The outline of the notebook in `sources`, its chapters spliced in where
/// they are included. A chapter the sources do not hold is left out.
pub fn outline(sources: &NotebookSources) -> Outline {
    let mut numbering = Numbering::default();
    let mut out = Outline::default();
    let mut chain = Vec::new();
    add_file(
        sources,
        sources.main(),
        &mut chain,
        &mut numbering,
        &mut out,
    );
    out
}

/// The outline of one file text alone, includes not followed.
pub fn outline_of_text(file: &str, text: &str) -> Outline {
    outline(&NotebookSources::new(file, text))
}

fn add_file(
    sources: &NotebookSources,
    file: &str,
    chain: &mut Vec<String>,
    numbering: &mut Numbering,
    out: &mut Outline,
) {
    if chain.len() >= MAX_INCLUDE_DEPTH || chain.iter().any(|held| held == file) {
        return;
    }
    let Some(bytes) = sources.get(file) else {
        return;
    };
    chain.push(file.to_string());
    let text = String::from_utf8_lossy(bytes);
    for item in items(&text) {
        let at = |line| SourceAt {
            file: file.to_string(),
            line,
        };
        match item {
            Item::Heading {
                depth,
                title,
                label,
                line,
            } => out.sections.push(Section {
                number: numbering.heading(depth),
                depth,
                title,
                label,
                at: at(line),
            }),
            Item::Figure {
                kind,
                caption,
                label,
                line,
            } => out.figures.push(Figure {
                kind,
                number: numbering.figure(kind),
                caption,
                label,
                at: at(line),
            }),
            Item::Block {
                kind,
                id,
                title,
                line,
            } => out.blocks.push(BlockEntry {
                kind: kind.token(),
                id,
                title,
                at: at(line),
            }),
            Item::Attachment {
                caption,
                file,
                line,
            } => out.attachments.push(AttachmentEntry {
                number: numbering.figure(FigureKind::Figure),
                caption,
                file,
                at: at(line),
            }),
            Item::Include { path } => {
                if let Some(target) = resolve(file, &path) {
                    add_file(sources, &target, chain, numbering, out);
                }
            }
        }
    }
    chain.pop();
}

/// The heading and figure counters, carried across files.
#[derive(Default)]
struct Numbering {
    levels: Vec<u32>,
    figures: u32,
    tables: u32,
}

impl Numbering {
    fn heading(&mut self, depth: u8) -> String {
        let depth = usize::from(depth.max(1));
        self.levels.resize(depth, 0);
        if let Some(last) = self.levels.last_mut() {
            *last += 1;
        }
        let parts: Vec<String> = self.levels.iter().map(u32::to_string).collect();
        parts.join(".")
    }

    fn figure(&mut self, kind: FigureKind) -> u32 {
        let counter = match kind {
            FigureKind::Figure | FigureKind::Timing => &mut self.figures,
            FigureKind::Table => &mut self.tables,
        };
        *counter += 1;
        *counter
    }
}

/// The items of the file text `source`, in source order.
fn items(source: &str) -> Vec<Item> {
    let text = typst_source(source);
    let root = typst::syntax::parse(&text);
    let mut found = Vec::new();
    // The byte spans of the Measurement blocks seen so far: a reading
    // written inside one is a row of that block, not a block (Q28).
    let mut measurements: Vec<std::ops::Range<usize>> = Vec::new();
    walk(&root, 0, &mut |node, offset| {
        let line = line_of(&text, offset);
        if let Some(heading) = node.cast::<ast::Heading>() {
            let depth = u8::try_from(heading.depth().get()).unwrap_or(u8::MAX);
            let (title, in_body) = split_label(&node_text(heading.body().to_untyped()));
            // Typst parses a trailing `<label>` beside the heading, not in
            // its body: it is read from the heading's line.
            let label = in_body.or_else(|| {
                let line_text = text.lines().nth(line.saturating_sub(1) as usize)?;
                split_label(line_text).1
            });
            found.push(Item::Heading {
                depth,
                title,
                label,
                line,
            });
        } else if let Some(include) = node.cast::<ast::ModuleInclude>() {
            if let ast::Expr::Str(path) = include.source() {
                found.push(Item::Include {
                    path: path.get().to_string(),
                });
            }
        } else if let Some(call) = node.cast::<ast::FuncCall>()
            && let Some(item) = call_item(call, line)
        {
            if let Item::Block {
                kind: AnnotationKind::Measurement,
                ..
            } = item
            {
                if measurements.iter().any(|outer| outer.contains(&offset)) {
                    return;
                }
                measurements.push(offset..offset + node.len());
            }
            found.push(item);
        }
    });
    found
}

/// A figure or an annotation block, from its call.
fn call_item(call: ast::FuncCall<'_>, line: u32) -> Option<Item> {
    let ast::Expr::Ident(name) = call.callee() else {
        return None;
    };
    let name = name.as_str();
    if name == "figure" {
        return Some(Item::Figure {
            kind: figure_kind(call),
            caption: named_text(call, "caption").unwrap_or_default(),
            label: None,
            line,
        });
    }
    if name == crate::attachment::FUNCTION {
        // Printed as `figure(kind: image)`: it counts with the figures.
        return Some(Item::Attachment {
            caption: named_text(call, "caption").unwrap_or_default(),
            file: attachment_file(call).unwrap_or_default(),
            line,
        });
    }
    if name == crate::timing::TIMING_FUNCTION {
        // Only a block with a text label is drawn, so only it is a figure.
        return Some(Item::Figure {
            kind: FigureKind::Timing,
            caption: named_text(call, "caption").unwrap_or_default(),
            label: Some(text_label(call)?),
            line,
        });
    }
    // The earlier one-function form names its kind with `kind:`.
    let kind = match name {
        "annotation" => AnnotationKind::parse(&named_text(call, "kind")?)?,
        other => AnnotationKind::from_function(other)?,
    };
    Some(Item::Block {
        kind,
        id: named_text(call, "id").and_then(|id| BlockId::parse_for(kind, &id)),
        title: named_text(call, "title").unwrap_or_default(),
        line,
    })
}

/// The file an `#attachment` names: its first quoted positional argument,
/// else its `file:`, as the attachments reader takes it.
fn attachment_file(call: ast::FuncCall<'_>) -> Option<String> {
    let text = |expr: ast::Expr<'_>| match expr {
        ast::Expr::Str(text) => Some(text.get().trim().to_string()),
        _ => None,
    };
    let items = || call.args().items();
    items()
        .find_map(|arg| match arg {
            ast::Arg::Pos(expr) => text(expr),
            _ => None,
        })
        .or_else(|| {
            items().find_map(|arg| match arg {
                ast::Arg::Named(named) if named.name().as_str() == "file" => text(named.expr()),
                _ => None,
            })
        })
}

/// The `label:` of a call, when it is a quoted string.
fn text_label(call: ast::FuncCall<'_>) -> Option<String> {
    call.args().items().find_map(|arg| match arg {
        ast::Arg::Named(named) if named.name().as_str() == "label" => match named.expr() {
            ast::Expr::Str(text) => Some(text.get().to_string()),
            _ => None,
        },
        _ => None,
    })
}

/// A figure whose body is a `table(..)` call, or that says `kind: table`.
fn figure_kind(call: ast::FuncCall<'_>) -> FigureKind {
    let is_table = call.args().items().any(|arg| match arg {
        ast::Arg::Pos(ast::Expr::FuncCall(inner)) => {
            matches!(inner.callee(), ast::Expr::Ident(name) if name.as_str() == "table")
        }
        ast::Arg::Named(named) => {
            named.name().as_str() == "kind"
                && matches!(named.expr(), ast::Expr::Ident(name) if name.as_str() == "table")
        }
        _ => false,
    });
    if is_table {
        FigureKind::Table
    } else {
        FigureKind::Figure
    }
}

/// The text of the named argument `name`: a string's value, or a content
/// block's source without its brackets, trimmed.
fn named_text(call: ast::FuncCall<'_>, name: &str) -> Option<String> {
    call.args().items().find_map(|arg| match arg {
        ast::Arg::Named(named) if named.name().as_str() == name => Some(match named.expr() {
            ast::Expr::Str(text) => text.get().to_string(),
            ast::Expr::ContentBlock(block) => node_text(block.body().to_untyped()),
            other => node_text(other.to_untyped()),
        }),
        _ => None,
    })
}

/// The source text of `node`, trimmed, on one line.
fn node_text(node: &typst::syntax::SyntaxNode) -> String {
    let text = node.full_text();
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// `Power stage <sec:power>` -> (`Power stage`, `sec:power`).
fn split_label(title: &str) -> (String, Option<String>) {
    let trimmed = title.trim();
    if let Some(open) = trimmed.rfind('<')
        && trimmed.ends_with('>')
    {
        let label = &trimmed[open + 1..trimmed.len() - 1];
        let is_label = !label.is_empty()
            && label
                .chars()
                .all(|c| c.is_alphanumeric() || matches!(c, '_' | '-' | ':' | '.'));
        if is_label {
            return (
                trimmed[..open].trim_end().to_string(),
                Some(label.to_string()),
            );
        }
    }
    (trimmed.to_string(), None)
}

#[cfg(test)]
mod tests {
    use super::*;

    const REPORT: &str = "#import \"@signex/notebook:0.1.0\": *\n\
        = Introduction <sec:intro>\n\
        == Scope\n\
        #figure(image(\"img/path.png\"), caption: [Power path])\n\
        = Power stage\n\
        == Feedback network <sec:fb>\n\
        #calculation(id: \"CALC-2.1\", title: [Output voltage])[ $ x $ ]\n\
        #figure(table(columns: 2)[a][b], caption: [Inductor candidates])\n\
        #issue(id: \"ISS-004\", title: [Worst-case output], status: \"open\")[x]\n\
        #annotation(kind: \"decision\", title: \"Old form\")[y]\n";

    #[test]
    fn sections_are_numbered_by_level_with_their_labels_and_lines() {
        let outline = outline_of_text("design.snxnbk", REPORT);
        let rows: Vec<(&str, u8, &str, Option<&str>, u32)> = outline
            .sections
            .iter()
            .map(|s| {
                (
                    s.number.as_str(),
                    s.depth,
                    s.title.as_str(),
                    s.label.as_deref(),
                    s.at.line,
                )
            })
            .collect();
        assert_eq!(
            rows,
            [
                ("1", 1, "Introduction", Some("sec:intro"), 2),
                ("1.1", 2, "Scope", None, 3),
                ("2", 1, "Power stage", None, 5),
                ("2.1", 2, "Feedback network", Some("sec:fb"), 6),
            ]
        );
    }

    #[test]
    fn figures_and_tables_are_numbered_apart_with_their_captions() {
        let outline = outline_of_text("design.snxnbk", REPORT);
        let rows: Vec<(FigureKind, u32, &str)> = outline
            .figures
            .iter()
            .map(|f| (f.kind, f.number, f.caption.as_str()))
            .collect();
        assert_eq!(
            rows,
            [
                (FigureKind::Figure, 1, "Power path"),
                (FigureKind::Table, 1, "Inductor candidates"),
            ]
        );
    }

    #[test]
    fn blocks_of_both_forms_are_listed_with_their_ids_and_titles() {
        let outline = outline_of_text("design.snxnbk", REPORT);
        let rows: Vec<(&str, Option<String>, &str)> = outline
            .blocks
            .iter()
            .map(|b| {
                (
                    b.kind,
                    b.id.as_ref().map(ToString::to_string),
                    b.title.as_str(),
                )
            })
            .collect();
        assert_eq!(
            rows,
            [
                ("calculation", Some("CALC-2.1".into()), "Output voltage"),
                ("issue", Some("ISS-004".into()), "Worst-case output"),
                ("decision", None, "Old form"),
            ]
        );
        assert_eq!(outline.block_ids().count(), 2);
    }

    #[test]
    fn a_reading_inside_a_measurement_block_is_not_a_block_of_its_own() {
        let text = "= Bring-up\n\
            #measurement(id: \"MEAS-3.2\", title: [Rails])[\n\
            \x20 #measurement(quantity: \"+3V3 DC\", value: 3.31, unit: \"V\")\n\
            \x20 #measurement(quantity: \"ripple\", value: 18.0, unit: \"mV\")\n\
            ]\n\
            #measurement(id: \"MEAS-005\", quantity: \"ripple\", value: 27.0)\n";
        let outline = outline_of_text("design.snxnbk", text);
        let rows: Vec<(Option<String>, u32)> = outline
            .blocks
            .iter()
            .map(|b| (b.id.as_ref().map(ToString::to_string), b.at.line))
            .collect();
        assert_eq!(
            rows,
            [(Some("MEAS-3.2".into()), 2), (Some("MEAS-005".into()), 6)],
            "no unnamed row for the readings of MEAS-3.2"
        );
    }

    #[test]
    fn a_chapter_is_spliced_in_where_it_is_included_and_numbering_carries_on() {
        let mut sources = NotebookSources::new(
            "design.snxnbk",
            "= Introduction\n#include \"chapters/power.snxnbk\"\n= Change log\n",
        );
        assert!(sources.insert("chapters/power.snxnbk", "= Power stage\n== Ripple\n"));
        let outline = outline(&sources);
        let rows: Vec<(&str, &str, &str, u32)> = outline
            .sections
            .iter()
            .map(|s| {
                (
                    s.number.as_str(),
                    s.title.as_str(),
                    s.at.file.as_str(),
                    s.at.line,
                )
            })
            .collect();
        assert_eq!(
            rows,
            [
                ("1", "Introduction", "design.snxnbk", 1),
                ("2", "Power stage", "chapters/power.snxnbk", 1),
                ("2.1", "Ripple", "chapters/power.snxnbk", 2),
                ("3", "Change log", "design.snxnbk", 3),
            ]
        );
    }

    #[test]
    fn a_missing_or_looping_chapter_is_left_out() {
        let mut sources = NotebookSources::new(
            "design.snxnbk",
            "= A\n#include \"missing.snxnbk\"\n#include \"loop.snxnbk\"\n",
        );
        assert!(sources.insert("loop.snxnbk", "= B\n#include \"loop.snxnbk\"\n"));
        let titles: Vec<String> = outline(&sources)
            .sections
            .into_iter()
            .map(|s| s.title)
            .collect();
        assert_eq!(titles, ["A", "B"]);
    }

    #[test]
    fn header_lines_keep_their_numbers() {
        let text = "+++\nformat = \"snxnbk/1\"\n+++\n= Notes\n";
        let outline = outline_of_text("design.snxnbk", text);
        assert_eq!(outline.sections[0].at.line, 4);
    }

    #[test]
    fn the_section_of_a_line_is_the_last_heading_above_it_in_that_file() {
        let outline = outline_of_text("design.snxnbk", REPORT);
        let at = |line| {
            outline
                .section_at("design.snxnbk", line)
                .map(|s| s.number.as_str())
        };
        assert_eq!(at(1), None);
        assert_eq!(at(4), Some("1.1"));
        assert_eq!(at(7), Some("2.1"));
        assert_eq!(outline.section_at("other.snxnbk", 7), None);
    }

    /// #3470 (row 197): a cross-probe names the section of the reference,
    /// not the cursor's when the reference is not in it.
    #[test]
    fn the_section_of_a_reference_is_the_cursors_only_when_it_uses_it_there() {
        let outline = outline_of_text("design.snxnbk", REPORT);
        let of = |cursor, uses: &[u32]| {
            outline
                .section_of_uses("design.snxnbk", cursor, uses)
                .map(|s| s.number.as_str())
        };
        assert_eq!(of(4, &[7, 4]), Some("1.1"), "used where the cursor is");
        assert_eq!(of(4, &[7, 9]), Some("2.1"), "the first use's section");
        assert_eq!(of(1, &[3]), Some("1.1"), "a cursor above every heading");
        assert_eq!(of(7, &[]), None, "no use, no section");
        assert_eq!(
            outline.section_of_uses("other.snxnbk", 7, &[7]),
            None,
            "only the file's own headings"
        );
    }

    #[test]
    fn an_empty_notebook_has_an_empty_outline() {
        assert!(outline_of_text("design.snxnbk", "Some text.\n").is_empty());
        assert!(!outline_of_text("design.snxnbk", REPORT).is_empty());
    }

    #[test]
    fn a_trailing_label_is_split_from_the_title() {
        assert_eq!(
            split_label("Power stage <sec:power>"),
            ("Power stage".to_string(), Some("sec:power".to_string()))
        );
        assert_eq!(split_label("a < b"), ("a < b".to_string(), None));
        assert_eq!(split_label("x <>"), ("x <>".to_string(), None));
    }

    /// #3469 (mockup row 199): each `#attachment` is listed with its file
    /// and line, numbered with the figures as it prints; a measurement's
    /// `attach:` is not an attachment of its own.
    #[test]
    fn attachments_are_listed_numbered_with_the_figures() {
        let text = "= Bring-up\n\
            #figure(image(\"img/path.png\"), caption: [Power path])\n\
            #attachment(\"scope/start-up.csv\", caption: [Start-up capture])\n\
            #measurement(id: \"MEAS-009\", value: 18, attach: \"scope/ripple.csv\")\n\
            #attachment(file: \"thermal/u3.png\")\n";
        let outline = outline_of_text("design.snxnbk", text);
        let rows: Vec<(u32, &str, &str, u32)> = outline
            .attachments
            .iter()
            .map(|a| (a.number, a.caption.as_str(), a.file.as_str(), a.at.line))
            .collect();
        assert_eq!(
            rows,
            [
                (2, "Start-up capture", "scope/start-up.csv", 3),
                (3, "", "thermal/u3.png", 5),
            ]
        );
        assert_eq!(
            outline.figures.len(),
            1,
            "an attachment is not a figure row"
        );
        let only = outline_of_text("design.snxnbk", "#attachment(\"a.png\")\n");
        assert!(!only.is_empty());
    }
}
