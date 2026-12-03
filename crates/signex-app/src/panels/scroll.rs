//! The vertical scroller every dock panel shares.
//!
//! iced draws a default scrollbar over the right edge of the content, so a
//! row laid out at the full width ran under it: controls hidden, hints cut.
//! Setting a spacing makes the bar embedded: the content is laid out in the
//! width that is left, and long labels wrap or shrink inside it. The bar is
//! the shared thin Graphite scrollbar (#2563).

use iced::advanced::widget::operation::scrollable::{AbsoluteOffset, RelativeOffset};
use iced::advanced::widget::operation::{self, Animation, Outcome};
use iced::advanced::widget::{Id, Operation};
use iced::widget::scrollable::Direction;
use iced::widget::{Scrollable, scrollable};
use iced::{Element, Length, Rectangle};

/// Space kept between the content and the embedded scrollbar, in pixels.
pub(in crate::panels) const SCROLLBAR_GAP: f32 = 2.0;

/// The Properties panel's scroller, so a task can scroll it.
pub(crate) const PROPERTIES_SCROLL_ID: &str = "signex.properties.scroll";

/// The Panel section of a board's Properties, so a task can scroll to it.
pub(crate) const PANEL_SECTION_ID: &str = "signex.properties.panel";

/// Scrolls the Properties panel so the section laid out in the container
/// `section` starts at its top, or as near as the content allows. Without
/// that section on screen it scrolls to the end.
pub(crate) fn reveal_properties_section<M: Send + 'static>(section: &'static str) -> iced::Task<M> {
    iced::advanced::widget::operate(SectionTop::new(PROPERTIES_SCROLL_ID, section)).discard()
}

/// Finds where a section sits in a scroller's content, then scrolls there.
pub(crate) struct SectionTop {
    scroller: Id,
    section: Id,
    /// The scroller's content, as its scrollable reports it.
    pub(super) content: Option<Rectangle>,
    /// The section's container.
    pub(super) found: Option<Rectangle>,
}

impl SectionTop {
    pub(crate) fn new(scroller: &'static str, section: &'static str) -> Self {
        Self {
            scroller: Id::new(scroller),
            section: Id::new(section),
            content: None,
            found: None,
        }
    }

    /// The scroll offset that puts the section's top at the scroller's top;
    /// `None` unless both were laid out.
    pub(crate) fn offset(&self) -> Option<f32> {
        Some(self.found?.y - self.content?.y)
    }
}

impl Operation for SectionTop {
    fn traverse(&mut self, operate: &mut dyn FnMut(&mut dyn Operation)) {
        operate(self);
    }

    fn container(&mut self, id: Option<&Id>, bounds: Rectangle, _viewport: &Rectangle) {
        // A scrollable reports its content as a container under its own id.
        if id == Some(&self.scroller) && self.content.is_none() {
            self.content = Some(bounds);
        } else if id == Some(&self.section) && self.found.is_none() {
            self.found = Some(bounds);
        }
    }

    fn finish(&self) -> Outcome<()> {
        let scroller = self.scroller.clone();
        let next: Box<dyn Operation> = match self.offset() {
            Some(y) => Box::new(operation::scrollable::scroll_to(
                scroller,
                AbsoluteOffset {
                    x: None,
                    y: Some(y),
                },
                Animation::Instant,
            )),
            None => Box::new(operation::scrollable::snap_to(
                scroller,
                RelativeOffset {
                    x: None,
                    y: Some(1.0),
                },
                Animation::Instant,
            )),
        };
        Outcome::Chain(next)
    }
}

/// A panel body in a full-width vertical scroller with a scrollbar gutter.
pub(crate) fn panel_scrollable<'a, M: 'a>(content: impl Into<Element<'a, M>>) -> Scrollable<'a, M> {
    scrollable(content.into())
        .direction(Direction::Vertical(
            crate::styles::thin_scrollbar().spacing(SCROLLBAR_GAP),
        ))
        .style(super::form_look::scrollbar_style)
        .width(Length::Fill)
        .height(Length::Fill)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::layout_probe::{find, lay_out_texts};
    use iced::Widget as _;
    use signex_widgets::{raw, text};

    /// The default scrollbar width; the gutter must be at least this.
    const BAR_WIDTH: f32 = 10.0;

    fn content_width(body: Element<'static, ()>) -> f32 {
        let texts = lay_out_texts(body, iced::Size::new(400.0, 300.0));
        find(&texts, "row").bounds.width
    }

    #[test]
    fn content_is_laid_out_beside_the_scrollbar_not_under_it() {
        // Taller than the 300 px window, so the scrollbar is showing. Laid
        // out twice inside: the gutter is decided after the first pass.
        let row = || {
            iced::widget::column![
                text(raw("row")).width(Length::Fill).boxed(),
                iced::widget::Space::new().height(900).boxed()
            ]
        };
        let plain = content_width(scrollable(row().boxed()).width(Length::Fill).boxed());
        let panel = content_width(panel_scrollable(row().boxed()).boxed());
        assert!(
            plain > 390.0,
            "control case: the default bar floats, {plain}"
        );
        assert!(
            panel <= 400.0 - BAR_WIDTH,
            "content still reaches under the bar: {panel}"
        );
    }

    /// What a scroll operation asked of the scroller.
    #[derive(Debug, Default, PartialEq)]
    struct Asked {
        scroll_to: Option<Option<f32>>,
        snap_to: Option<Option<f32>>,
    }

    impl operation::Scrollable for Asked {
        fn snap_to(
            &mut self,
            offset: RelativeOffset<Option<f32>>,
            _animation: Animation,
            _bounds: Rectangle,
            _content: iced::Size,
        ) {
            self.snap_to = Some(offset.y);
        }

        fn scroll_to(
            &mut self,
            offset: AbsoluteOffset<Option<f32>>,
            _animation: Animation,
            _bounds: Rectangle,
            _content: iced::Size,
        ) {
            self.scroll_to = Some(offset.y);
        }

        fn scroll_by(
            &mut self,
            _offset: AbsoluteOffset,
            _animation: Animation,
            _bounds: Rectangle,
            _content: iced::Size,
        ) {
        }
    }

    /// 600 px of sections, the 200 px target, then 900 px more, as Panel
    /// sits above Other; `with_target` false leaves the target out.
    fn sections(with_target: bool) -> Element<'static, ()> {
        let target: Element<'static, ()> = if with_target {
            iced::widget::container(iced::widget::Space::new().height(200))
                .id(PANEL_SECTION_ID)
                .height(200)
                .boxed()
        } else {
            iced::widget::Space::new().height(200).boxed()
        };
        panel_scrollable(
            iced::widget::column![
                iced::widget::Space::new().height(600).boxed(),
                target,
                iced::widget::Space::new().height(900).boxed()
            ]
            .boxed(),
        )
        .id(PROPERTIES_SCROLL_ID)
        .boxed()
    }

    /// What the operation that `find` chains asks of the scroller.
    fn chained(find: &SectionTop) -> Asked {
        let Outcome::Chain(mut next) = find.finish() else {
            panic!("finding a section always chains a scroll");
        };
        let mut asked = Asked::default();
        let bounds = Rectangle::new(iced::Point::ORIGIN, iced::Size::new(400.0, 300.0));
        next.scrollable(
            Some(&Id::new(PROPERTIES_SCROLL_ID)),
            bounds,
            iced::Size::new(400.0, 1700.0),
            iced::Vector::ZERO,
            &mut asked,
        );
        asked
    }

    #[test]
    fn a_section_is_scrolled_to_its_top_not_to_the_end() {
        let mut find = SectionTop::new(PROPERTIES_SCROLL_ID, PANEL_SECTION_ID);
        crate::layout_probe::operate_laid_out(
            sections(true),
            iced::Size::new(400.0, 300.0),
            &mut find,
        );
        assert_eq!(find.offset(), Some(600.0));
        let asked = chained(&find);
        assert_eq!(asked.scroll_to, Some(Some(600.0)), "{asked:?}");
        assert_eq!(asked.snap_to, None, "{asked:?}");
    }

    #[test]
    fn without_the_section_the_scroller_goes_to_its_end() {
        let mut find = SectionTop::new(PROPERTIES_SCROLL_ID, PANEL_SECTION_ID);
        crate::layout_probe::operate_laid_out(
            sections(false),
            iced::Size::new(400.0, 300.0),
            &mut find,
        );
        assert_eq!(find.offset(), None);
        let asked = chained(&find);
        assert_eq!(asked.snap_to, Some(Some(1.0)), "{asked:?}");
        assert_eq!(asked.scroll_to, None, "{asked:?}");
    }
}
