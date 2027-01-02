//! The Sheet rules preview (#3666, mockup row m233): the paper and inner
//! border of an open sheet the picked rule applies to, with the rule's
//! keepouts dashed, measured from the inner border's top-left corner as
//! ERC measures them.

use iced::widget::canvas::{self, Canvas, Frame, Path, Stroke};
use iced::{Color, Element, Length, Point, Rectangle, Size, Theme, Widget};
use signex_types::project::SheetRuleScope;
use signex_types::schematic::Aabb;
use signex_types::theme::ThemeTokens;

use super::{SP, TS, caption};
use crate::app::schematic_layout::LayoutPage;
use crate::app::{Message, Signex};

/// Height of the preview: 180 px at the 12 px body.
const PREVIEW_H: f32 = TS.body * 180.0 / 12.0;
/// Dash and gap of a keepout, in px.
const DASH: [f32; 2] = [4.0, 3.0];

/// What the preview draws, in paper mm.
struct FramePreview {
    paper: (f64, f64),
    border: Aabb,
    keepouts: Vec<Aabb>,
    paper_ink: Color,
    border_ink: Color,
    keepout_ink: Color,
}

impl<M> canvas::Program<M> for FramePreview {
    type State = ();

    fn draw(
        &self,
        _state: &(),
        renderer: &iced::Renderer,
        _theme: &Theme,
        bounds: Rectangle,
        _cursor: iced::mouse::Cursor,
    ) -> Vec<canvas::Geometry> {
        let mut frame = Frame::new(renderer, bounds.size());
        let (w, h) = self.paper;
        if w <= 0.0 || h <= 0.0 {
            return vec![frame.into_geometry()];
        }
        let scale = (f64::from(bounds.width) / w).min(f64::from(bounds.height) / h) * 0.95;
        let origin = (
            (f64::from(bounds.width) - w * scale) / 2.0,
            (f64::from(bounds.height) - h * scale) / 2.0,
        );
        let rect = |b: &Aabb| {
            Path::rectangle(
                Point::new(
                    (origin.0 + b.min_x * scale) as f32,
                    (origin.1 + b.min_y * scale) as f32,
                ),
                Size::new(
                    ((b.max_x - b.min_x) * scale) as f32,
                    ((b.max_y - b.min_y) * scale) as f32,
                ),
            )
        };
        let line = |ink: Color| Stroke::default().with_color(ink).with_width(1.0);
        let paper = Aabb::new(0.0, 0.0, w, h);
        frame.stroke(&rect(&paper), line(self.paper_ink));
        frame.stroke(&rect(&self.border), line(self.border_ink));
        for keepout in &self.keepouts {
            let dashed = Stroke {
                line_dash: canvas::LineDash {
                    segments: &DASH,
                    offset: 0,
                },
                ..line(self.keepout_ink)
            };
            frame.stroke(&rect(keepout), dashed);
        }
        vec![frame.into_geometry()]
    }
}

impl Signex {
    /// An open sheet of the page's project that the picked rule applies to:
    /// the template's or size's, else the sheet in view.
    fn preview_sheet(&self, page: &LayoutPage) -> Option<std::path::PathBuf> {
        preview_sheet(self, page)
    }

    pub(super) fn view_layout_preview<'a>(
        &'a self,
        page: &LayoutPage,
        tokens: &ThemeTokens,
    ) -> Element<'a, Message> {
        view_layout_preview(self, page, tokens)
    }
}

fn preview_sheet(app: &Signex, page: &LayoutPage) -> Option<std::path::PathBuf> {
    let docs = &app.document_state;
    let fits = |sheet: &signex_types::schematic::SchematicSheet| match &page.scope {
        SheetRuleScope::Template(id) => sheet.page_template.as_deref() == Some(id.as_str()),
        SheetRuleScope::Size(size) => SheetRuleScope::size_token(&sheet.paper_size) == *size,
        SheetRuleScope::Other => false,
    };
    let mut paths: Vec<&std::path::PathBuf> = (docs.engines.iter())
        .filter(|(path, _)| docs.document_project(path).map(|p| p.id) == Some(page.project))
        .filter(|(_, engine)| fits(engine.document()))
        .map(|(path, _)| path)
        .collect();
    paths.sort();
    paths
        .first()
        .map(|path| (*path).clone())
        .or_else(|| app.sheet_in_view().map(std::path::Path::to_path_buf))
}

fn view_layout_preview<'a>(
    app: &'a Signex,
    page: &LayoutPage,
    tokens: &ThemeTokens,
) -> Element<'a, Message> {
    let i18n = &app.ui_state.i18n;
    let sheet = app.preview_sheet(page);
    let drawn = sheet.as_ref().and_then(|path| {
        let border = app.sheet_inner_border(path)?;
        let paper = app.document_state.engines.get(path)?.document().paper_mm();
        Some((paper, border))
    });
    let Some((paper, border)) = drawn else {
        return caption(i18n, signex_i18n::ids::DIALOG_ERC_LAYOUT_NO_PREVIEW, tokens);
    };
    let keepouts = (page.draft.sheet.iter())
        .find(|rule| rule.applies == page.scope)
        .map(|rule| {
            (rule.keepouts.iter())
                .map(|k| {
                    let x = border.min_x + k.x;
                    let y = border.min_y + k.y;
                    Aabb::new(x, y, x + k.w, y + k.h)
                })
                .collect()
        })
        .unwrap_or_default();
    let r = crate::styles::tokens::resolve(tokens);
    let preview = FramePreview {
        paper,
        border,
        keepouts,
        paper_ink: crate::styles::ti(tokens.border),
        border_ink: r.ink3,
        keepout_ink: crate::styles::ti(tokens.warning),
    };
    let canvas: Canvas<FramePreview, Message> = Canvas::new(preview);
    iced::widget::column![
        canvas.width(Length::Fill).height(Length::Fixed(PREVIEW_H)),
        caption(
            i18n,
            signex_i18n::ids::DIALOG_ERC_LAYOUT_PREVIEW_NOTE,
            tokens
        ),
    ]
    .spacing(SP.xs)
    .boxed()
}
