//! A change set grouped by document: each group is a header with the
//! document's name and, when asked, how many changes of each kind it holds
//! (`+8 ~1`), over the rows of [`super::change_set`].

use iced::alignment::Horizontal;
use iced::widget::{Column, Row};
use iced::{Alignment, Element, Length, Widget};
use signex_i18n::UserText;
use signex_types::theme::ThemeTokens;

use super::change_set::{ChangeKind, ChangeRow, ChangeSetOptions, divider, framed_list, push_rows};
use super::{ButtonFaces, CardMetrics, CardStyle, title};
use crate::{Label, text};

/// The kinds in the order a header counts them.
const KINDS: [ChangeKind; 3] = [ChangeKind::Added, ChangeKind::Changed, ChangeKind::Removed];

/// One document's changes, under its name.
pub struct ChangeGroup<'a, M> {
    pub title: Label<'a>,
    pub rows: Vec<ChangeRow<'a, M>>,
}

impl<'a, M> ChangeGroup<'a, M> {
    pub fn new(title: impl Into<Label<'a>>, rows: Vec<ChangeRow<'a, M>>) -> Self {
        Self {
            title: title.into(),
            rows,
        }
    }

    /// The counts the header draws, in order, one per kind that has a
    /// change: the kind and its sign with the number (`+8`). The view draws
    /// exactly these.
    pub fn count_labels(&self) -> Vec<(ChangeKind, String)> {
        count_labels(&self.rows)
    }

    /// [`Self::count_labels`] on one line: `+8 ~1`.
    pub fn counts_text(&self) -> String {
        let labels: Vec<String> = self.count_labels().into_iter().map(|(_, l)| l).collect();
        labels.join(" ")
    }
}

fn count_labels<M>(rows: &[ChangeRow<'_, M>]) -> Vec<(ChangeKind, String)> {
    KINDS
        .into_iter()
        .filter_map(|kind| {
            let n = rows.iter().filter(|r| r.kind == kind).count();
            (n > 0).then(|| (kind, format!("{}{n}", kind.sign())))
        })
        .collect()
}

/// The header of a group: its name, then the counts when `options` ask.
fn header<'a, M: 'a>(
    title_label: Label<'a>,
    counts: Vec<(ChangeKind, String)>,
    style: CardStyle,
    metrics: CardMetrics,
    options: ChangeSetOptions,
) -> Element<'a, M> {
    let mut line: Row<Element<'a, M>> = Row::new()
        .spacing(metrics.gap)
        .align_y(Alignment::Center)
        .width(Length::Fill)
        .push(title(title_label, style.ink, Horizontal::Left, metrics));
    if options.header_counts {
        for (kind, label) in counts {
            line = line.push(
                text(Label::from(UserText::new(label)))
                    .size(metrics.body_size)
                    .font(crate::ui_font::mono())
                    .color(style.kind_color(kind))
                    .boxed(),
            );
        }
    }
    iced::widget::container(line)
        .padding(iced::Padding::from([metrics.gap / 2.0, 0.0]))
        .boxed()
}

/// Change sets in one card: a header per group, a hairline under it, the
/// group's rows, and a hairline between two groups. Sizes derive from
/// `body`, the body text size.
pub fn change_groups<'a, M: Clone + 'a>(
    groups: Vec<ChangeGroup<'a, M>>,
    faces: &ButtonFaces,
    tokens: &ThemeTokens,
    body: f32,
    options: ChangeSetOptions,
) -> Element<'a, M> {
    let style = CardStyle::from_tokens(tokens);
    let metrics = CardMetrics::from_text_size(body);
    let mut list: Column<Element<'a, M>> = Column::new().width(Length::Fill);
    for (i, group) in groups.into_iter().enumerate() {
        if i > 0 {
            list = list.push(divider(style.edge));
        }
        let ChangeGroup { title, rows } = group;
        list = list
            .push(header(title, count_labels(&rows), style, metrics, options))
            .push(divider(style.edge));
        list = push_rows(list, rows, (faces, style, metrics), options);
    }
    framed_list(list, style, metrics)
}
