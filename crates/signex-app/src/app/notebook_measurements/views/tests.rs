//! The margin lane's measurement views (mockup row 199), laid out with the
//! app's fonts: what they show, what their buttons publish, and the chart's
//! layout.

use iced::Size;
use signex_i18n::I18n;
use signex_notebook::attachment::DesignValues;
use signex_notebook::measurement::{Timeline, readings, timeline};
use signex_notebook::report::{AttachmentState, Summary, attachments_report, measurements_report};
use signex_notebook::{NotebookSources, Reference};
use signex_types::theme::{ThemeId, theme_tokens};

use super::chart::{
    ChartInk, LABEL_SIZE, Mark, Plot, TimelineChart, computed_label_box, dot_box, grid_rows,
    layout, point_labels, point_value, spaced_dates,
};
use super::stale::{StaleActions, stale_card};
use super::strip_counts;
use super::timeline::{
    CHART_HEIGHT, TimelineActions, TimelineView, date_text, timeline_chart, timeline_panel,
};
use crate::layout_probe::{lay_out_texts, messages_on_click};

const LANE: Size = Size::new(320.0, 2000.0);

const READINGS: &str = "#measurement(id: \"MEAS-002\", target: net(\"+3V3\"), quantity: \"ripple\", value: 41.0, unit: \"mV\", limit: (max: 30), timestamp: \"2026-10-02\", rev: \"A\")\n\
#measurement(id: \"MEAS-005\", target: net(\"+3V3\"), quantity: \"ripple\", value: 27.0, unit: \"mV\", limit: (max: 30), timestamp: \"2026-10-09\", rev: \"A rework\", taken-with: (\"L1\": \"3.3 µH\"))\n\
#measurement(id: \"MEAS-009\", target: net(\"+3V3\"), quantity: \"ripple\", value: 18.0, unit: \"mV\", limit: (max: 30), computed: 16.7, timestamp: \"2026-11-24T15:12\", rev: \"B\", board: \"SN 0007\", conditions: \"12.0 V · 2.0 A · 25 °C\", operator: \"j.berg\")\n";

#[derive(Debug, Clone, PartialEq)]
enum Probe {
    Target(Reference),
    Quantity(String),
    Reading(String, u32),
    Export,
    Remeasure,
    MarkValid,
    ShowChange,
}

fn values() -> DesignValues {
    [("L1", "4.7 µH")].into_iter().collect()
}

fn ripple() -> Timeline {
    let (found, _) = readings(READINGS);
    let net = Reference::Net("+3V3".into());
    timeline(&found, &net, Some("ripple"), &[], &values())
}

fn targets() -> Vec<Reference> {
    vec![
        Reference::Net("+3V3".into()),
        Reference::Component("C15".into()),
        Reference::Pin {
            component: "U3".into(),
            pin: "3".into(),
        },
    ]
}

fn actions() -> TimelineActions<Probe> {
    TimelineActions {
        target_picked: Probe::Target,
        quantity_picked: Probe::Quantity,
        reading_clicked: Probe::Reading,
        export_pressed: Probe::Export,
    }
}

fn texts(element: iced::Element<'_, Probe>) -> Vec<String> {
    lay_out_texts(element, LANE)
        .into_iter()
        .map(|t| t.text.replace(['\u{2068}', '\u{2069}'], ""))
        .collect()
}

#[test]
fn the_timeline_lists_its_readings_newest_first_with_fail_and_stale() {
    let line = ripple();
    let targets = targets();
    let tokens = theme_tokens(ThemeId::GraphiteDark);
    let i18n = I18n::en_us();
    let view = TimelineView {
        timeline: &line,
        targets: &targets,
        quantities: &[],
        tokens: &tokens,
        i18n: &i18n,
    };
    let shown = texts(timeline_panel(view, actions()));
    for wanted in [
        "Timeline",
        "+3V3 · ripple",
        "Net +3V3",
        "Part C15",
        "Pin U3.3",
        "MEAS-009 · rev B · board SN 0007",
        "12.0 V · 2.0 A · 25 °C · j.berg",
        "fail, limit 30\u{2009}mV",
        "stale: taken with L1 3.3 µH",
        "3 readings · 1 fail · 1 stale",
        "export CSV",
        "limit 30\u{2009}mV",
    ] {
        assert!(shown.iter().any(|t| t == wanted), "{wanted}: {shown:#?}");
    }
    let newest = shown.iter().position(|t| t.starts_with("MEAS-009"));
    let oldest = shown.iter().position(|t| t.starts_with("MEAS-002"));
    assert!(newest < oldest, "newest first: {shown:#?}");
    // Caner 2026-12-17: the computed value is labelled on its line inside
    // the chart, no longer in a caption above it.
    assert!(
        !shown.iter().any(|t| t.starts_with("computed")),
        "no computed caption: {shown:#?}"
    );
    let chart = timeline_chart(&line, &tokens, &i18n).expect("a chart");
    let label = chart
        .computed_label
        .map(|l| l.replace(['\u{2068}', '\u{2069}'], ""));
    assert_eq!(label.as_deref(), Some("computed 16.7"));
}

/// Caner 2026-12-17 (mockup row 199): the computed line's label sits at
/// the line's right end inside the plot, clear of the dots (left of the
/// newest one when that is in the way), and the point values keep clear
/// of it.
#[test]
fn the_computed_label_sits_at_the_right_end_of_its_line() {
    let laid = layout(&ripple()).expect("a chart");
    let plot = Plot::in_chart(CHART);
    let area = plot.area();
    let line_y = plot.at(0.0, laid.computed.expect("the computed line")).y;
    let dots: Vec<iced::Rectangle> = laid
        .points
        .iter()
        .map(|(x, y, _)| dot_box(plot.at(*x, *y)))
        .collect();
    let label = computed_label_box(line_y, "computed 16.7", area, LABEL_SIZE, &dots);
    assert!(
        label.x >= area.x
            && label.y >= area.y
            && label.x + label.width <= area.x + area.width
            && label.y + label.height <= area.y + area.height,
        "{label:?} leaves {area:?}"
    );
    for dot in &dots {
        assert!(
            label.intersection(dot).is_none(),
            "{label:?} covers {dot:?}"
        );
    }
    let newest = dots.last().expect("a newest dot");
    assert!(
        label.x + label.width > newest.x - LABEL_SIZE,
        "at the right end, by the newest dot: {label:?} {newest:?}"
    );
    assert!(
        (label.y - line_y).abs() <= LABEL_SIZE + LABEL_SIZE / 2.0,
        "on its line: {label:?} {line_y}"
    );
    let points: Vec<(iced::Point, &str)> = laid
        .points
        .iter()
        .zip(&laid.readings)
        .map(|((x, y, _), text)| (plot.at(*x, *y), text.as_str()))
        .collect();
    for (i, spot) in point_labels(&points, area, LABEL_SIZE, &[label]) {
        assert!(
            spot.intersection(&label).is_none(),
            "{i} covers the computed label: {spot:?} {label:?}"
        );
    }
}

/// The newest value just under the computed line at its right end: the
/// label does not cover the newest dot.
#[test]
fn the_computed_label_clears_the_newest_dot_just_under_its_line() {
    let area = iced::Rectangle::new(iced::Point::ORIGIN, Size::new(280.0, 100.0));
    let line_y = 50.0;
    let newest = iced::Point::new(area.width - 6.0, line_y + 3.0);
    let dots = [dot_box(iced::Point::new(60.0, 20.0)), dot_box(newest)];
    let label = computed_label_box(line_y, "computed 16.7", area, LABEL_SIZE, &dots);
    assert!(
        label.intersection(&dots[1]).is_none(),
        "{label:?} covers the newest dot"
    );
    assert!(label.intersection(&dots[0]).is_none(), "{label:?}");
    assert!(
        label.x >= area.x && label.x + label.width <= area.x + area.width,
        "{label:?} leaves {area:?}"
    );
}

/// #3390: with several quantities on the target the header names the
/// target and offers the quantities in a pick list on the one shown.
#[test]
fn several_quantities_are_offered_in_the_header() {
    let line = ripple();
    let targets = targets();
    let quantities = vec!["DC".to_string(), "ripple".to_string()];
    let tokens = theme_tokens(ThemeId::GraphiteDark);
    let i18n = I18n::en_us();
    let view = TimelineView {
        timeline: &line,
        targets: &targets,
        quantities: &quantities,
        tokens: &tokens,
        i18n: &i18n,
    };
    let shown = texts(timeline_panel(view, actions()));
    assert!(shown.iter().any(|t| t == "+3V3"), "{shown:#?}");
    assert!(
        !shown.iter().any(|t| t == "+3V3 · ripple"),
        "the quantity is in the pick list: {shown:#?}"
    );
    assert!(shown.iter().any(|t| t == "ripple"), "{shown:#?}");
}

#[test]
fn the_timeline_publishes_its_tab_reading_and_export() {
    let line = ripple();
    let targets = targets();
    let tokens = theme_tokens(ThemeId::GraphiteLight);
    let i18n = I18n::en_us();
    let view = || TimelineView {
        timeline: &line,
        targets: &targets,
        quantities: &[],
        tokens: &tokens,
        i18n: &i18n,
    };
    // A label as drawn: the catalog isolates each argument (U+2068/U+2069).
    let click = |label: &str| {
        let texts = lay_out_texts(timeline_panel(view(), actions()), LANE);
        let drawn = texts
            .iter()
            .find(|t| t.text.replace(['\u{2068}', '\u{2069}'], "") == label)
            .map(|t| t.text.clone())
            .unwrap_or_else(|| panic!("no text {label:?}"));
        messages_on_click(timeline_panel(view(), actions()), LANE, &drawn)
    };
    assert_eq!(click("export CSV"), [Probe::Export]);
    assert_eq!(
        click("Part C15"),
        [Probe::Target(Reference::Component("C15".into()))]
    );
    let reading = click("MEAS-005 · rev A rework");
    assert_eq!(reading, [Probe::Reading(String::new(), 2)]);
}

#[test]
fn a_target_with_no_readings_says_so() {
    let (found, _) = readings(READINGS);
    let empty = timeline(&found, &Reference::Net("VIN".into()), None, &[], &values());
    let tokens = theme_tokens(ThemeId::GraphiteDark);
    let i18n = I18n::en_us();
    let view = TimelineView {
        timeline: &empty,
        targets: &[],
        quantities: &[],
        tokens: &tokens,
        i18n: &i18n,
    };
    let shown = texts(timeline_panel(view, actions()));
    assert!(
        shown.iter().any(|t| t == "No readings of VIN yet."),
        "{shown:#?}"
    );
    assert!(layout(&empty).is_none(), "no chart");
}

#[test]
fn the_chart_runs_oldest_to_newest_against_the_limit() {
    let laid = layout(&ripple()).expect("a chart");
    let xs: Vec<f32> = laid.points.iter().map(|p| p.0).collect();
    assert_eq!(xs.first(), Some(&0.0));
    assert_eq!(xs.last(), Some(&1.0));
    assert!(xs.windows(2).all(|w| w[0] <= w[1]), "{xs:?}");
    let marks: Vec<Mark> = laid.points.iter().map(|p| p.2).collect();
    assert_eq!(marks, [Mark::Fail, Mark::Stale, Mark::Normal]);
    let limit = laid.limit.expect("the limit line");
    // 41 mV is above the 30 mV line, 18 mV below it (y grows downwards).
    assert!(laid.points[0].1 < limit && laid.points[2].1 > limit);
    let computed = laid.computed.expect("the computed line");
    assert!(computed > limit, "16.7 mV is below 30 mV");
}

/// #3469 (mockup row 199): the value axis carries round values and the
/// time axis the date of each reading, oldest first.
#[test]
fn the_chart_axes_carry_round_values_and_the_reading_dates() {
    let laid = layout(&ripple()).expect("a chart");
    let values: Vec<&str> = laid.values.iter().map(|(_, v)| v.as_str()).collect();
    assert_eq!(values, ["20", "30", "40"]);
    let ys: Vec<f32> = laid.values.iter().map(|(y, _)| *y).collect();
    assert!(ys.windows(2).all(|w| w[0] > w[1]), "higher is up: {ys:?}");
    assert!(ys.iter().all(|y| (0.0..=1.0).contains(y)), "{ys:?}");
    // The 30 mV value sits on the 30 mV limit line.
    let limit = laid.limit.expect("the limit line");
    assert!((ys[1] - limit).abs() < 1e-4, "{ys:?} {limit}");
    let i18n = I18n::en_us();
    let dates: Vec<(f32, String)> = laid
        .dates
        .iter()
        .map(|(x, date)| {
            (
                *x,
                date_text(&i18n, *date).replace(['\u{2068}', '\u{2069}'], ""),
            )
        })
        .collect();
    let xs: Vec<f32> = dates.iter().map(|(x, _)| *x).collect();
    let texts: Vec<&str> = dates.iter().map(|(_, t)| t.as_str()).collect();
    assert_eq!(texts, ["Oct 2", "Oct 9", "Nov 24"]);
    assert_eq!((xs[0], xs[2]), (0.0, 1.0));
}

/// A chart at its drawn height; the width is about what the 22 em lane
/// leaves it (it fills the lane, less the panel's padding).
const CHART: Size = Size::new(280.0, CHART_HEIGHT);

/// #3469 (mockup row 199): a faint dotted grid line runs across the plot
/// at each value of the value axis. Drawn with the grid alone in magenta,
/// each value's row has magenta in it.
#[test]
fn the_chart_draws_a_grid_line_at_each_value() {
    let laid = layout(&ripple()).expect("a chart");
    let plot = Plot::in_chart(CHART);
    let rows = grid_rows(&laid, &plot);
    let at_values: Vec<f32> = laid
        .values
        .iter()
        .map(|(y, _)| plot.at(0.0, *y).y)
        .collect();
    assert_eq!(rows, at_values);
    assert_eq!(rows.len(), 3, "20, 30 and 40: {rows:?}");
    let grey = iced::Color::from_rgb(0.5, 0.5, 0.5);
    let none = iced::Color::TRANSPARENT;
    let ink = ChartInk {
        line: grey,
        point: grey,
        fail: grey,
        stale: grey,
        limit: none,
        computed: none,
        axis: grey,
        grid: iced::Color::from_rgb(1.0, 0.0, 1.0),
        label: grey,
    };
    let chart = TimelineChart {
        layout: laid,
        ink,
        dates: Vec::new(),
        computed_label: None,
    };
    use iced::Widget as _;
    let element: iced::Element<'_, Probe> = iced::widget::canvas(chart)
        .width(iced::Length::Fixed(CHART.width))
        .height(iced::Length::Fixed(CHART.height))
        .boxed();
    let pixels = crate::layout_probe::draw_pixels(element, CHART);
    let width = CHART.width as usize;
    let magenta = |x: usize, y: usize| {
        let i = (y * width + x) * 4;
        let [r, g, b] = [pixels[i], pixels[i + 1], pixels[i + 2]].map(i32::from);
        r - g > 60 && b - g > 60
    };
    let columns = plot.left.ceil() as usize..plot.right.floor() as usize;
    for row in rows {
        let mut near = (row - 1.0).floor() as usize..=(row + 1.0).ceil() as usize;
        assert!(
            near.any(|y| columns.clone().any(|x| magenta(x, y))),
            "no grid line at y {row}"
        );
    }
}

/// A point's value reads as the mockup writes it: trailing fractional
/// zeros go, a value with no `.` (or an exponent) stays as written.
#[test]
fn a_point_value_drops_its_trailing_fractional_zeros() {
    for (written, shown) in [
        ("41.0", "41"),
        ("16.70", "16.7"),
        ("3.310", "3.31"),
        ("0.0", "0"),
        ("100", "100"),
        ("2.50e3", "2.50e3"),
    ] {
        assert_eq!(point_value(written), shown, "{written}");
    }
}

/// #3469 (mockup row 199): each point has its value beside it, as the
/// mockup writes it (`41`), inside the plot and clear of the others; the
/// newest, at the right edge, sits left of its point as the mockup draws
/// it.
#[test]
fn each_point_has_its_value_beside_it() {
    let laid = layout(&ripple()).expect("a chart");
    assert_eq!(laid.readings, ["41", "27", "18"]);
    let plot = Plot::in_chart(CHART);
    let points: Vec<(iced::Point, &str)> = laid
        .points
        .iter()
        .zip(&laid.readings)
        .map(|((x, y, _), text)| (plot.at(*x, *y), text.as_str()))
        .collect();
    let area = plot.area();
    let placed = point_labels(&points, area, LABEL_SIZE, &[]);
    let indices: Vec<usize> = placed.iter().map(|(i, _)| *i).collect();
    assert_eq!(indices, [0, 1, 2], "a value per point: {placed:?}");
    for (i, spot) in &placed {
        assert!(
            spot.x >= area.x
                && spot.y >= area.y
                && spot.x + spot.width <= area.x + area.width
                && spot.y + spot.height <= area.y + area.height,
            "{i} leaves the plot: {spot:?} {area:?}"
        );
    }
    for (a, (_, one)) in placed.iter().enumerate() {
        for (_, other) in &placed[a + 1..] {
            assert!(
                one.intersection(other).is_none(),
                "{one:?} covers {other:?}"
            );
        }
    }
    let (_, newest) = placed[2];
    assert!(newest.x + newest.width <= points[2].0.x, "{newest:?}");
}

/// Two points close together: the newest keeps the first spot, the older
/// value moves to a clear one; one with no clear spot left is left out.
#[test]
fn crowded_point_values_move_aside_or_drop_out() {
    let area = iced::Rectangle::new(iced::Point::ORIGIN, Size::new(200.0, 100.0));
    let close = [
        (iced::Point::new(100.0, 50.0), "27.0"),
        (iced::Point::new(102.0, 50.0), "18.0"),
    ];
    let placed = point_labels(&close, area, 10.0, &[]);
    assert_eq!(placed.len(), 2, "{placed:?}");
    assert!(
        placed[0].1.intersection(&placed[1].1).is_none(),
        "{placed:?}"
    );
    assert!(placed[1].1.x > close[1].0.x, "the newest keeps above-right");
    // Three values side by side in a plot too short for below: the newest
    // takes above-right, the oldest above-left, the middle one is left out.
    let flat = iced::Rectangle::new(iced::Point::ORIGIN, Size::new(200.0, 52.0));
    let three = [
        (iced::Point::new(100.0, 50.0), "41.0"),
        (iced::Point::new(101.0, 50.0), "27.0"),
        (iced::Point::new(102.0, 50.0), "18.0"),
    ];
    let indices: Vec<usize> = point_labels(&three, flat, 10.0, &[])
        .into_iter()
        .map(|(i, _)| i)
        .collect();
    assert_eq!(indices, [0, 2], "the middle one drops out");
}

/// A chart too small for any of the four spots still shows the newest
/// value, moved inside the plot.
#[test]
fn the_newest_value_stays_inside_a_tiny_plot() {
    let area = iced::Rectangle::new(iced::Point::ORIGIN, Size::new(40.0, LABEL_SIZE + 2.0));
    let point = iced::Point::new(20.0, area.height / 2.0);
    let placed = point_labels(&[(point, "18")], area, LABEL_SIZE, &[]);
    let [(0, spot)] = placed.as_slice() else {
        panic!("the newest shows: {placed:?}");
    };
    assert!(
        spot.x >= area.x
            && spot.y >= area.y
            && spot.x + spot.width <= area.x + area.width
            && spot.y + spot.height <= area.y + area.height,
        "{spot:?} leaves {area:?}"
    );
}

/// Two readings of one day share one date.
#[test]
fn readings_of_one_day_share_one_date() {
    let same_day = "#measurement(id: \"MEAS-001\", target: net(\"+3V3\"), quantity: \"ripple\", value: 20.0, unit: \"mV\", timestamp: \"2026-10-02T09:00\")\n\
#measurement(id: \"MEAS-002\", target: net(\"+3V3\"), quantity: \"ripple\", value: 22.0, unit: \"mV\", timestamp: \"2026-10-02T17:00\")\n";
    let (found, _) = readings(same_day);
    let net = Reference::Net("+3V3".into());
    let line = timeline(&found, &net, Some("ripple"), &[], &values());
    let laid = layout(&line).expect("a chart");
    assert_eq!(laid.points.len(), 2);
    assert_eq!(laid.dates.len(), 1, "{:?}", laid.dates);
}

/// Dates too close to read apart drop out, but the newest stays.
#[test]
fn crowded_dates_leave_room_and_keep_the_newest() {
    let dates: Vec<(f32, String)> = [
        (0.0, "Oct 2"),
        (10.0, "Oct 3"),
        (200.0, "Nov 24"),
        (205.0, "Nov 25"),
    ]
    .into_iter()
    .map(|(x, t)| (x, t.to_string()))
    .collect();
    assert_eq!(spaced_dates(&dates, 10.0), [0, 3]);
    let apart: Vec<(f32, String)> = [(0.0, "Oct 2"), (100.0, "Oct 9"), (200.0, "Nov 24")]
        .into_iter()
        .map(|(x, t)| (x, t.to_string()))
        .collect();
    assert_eq!(spaced_dates(&apart, 10.0), [0, 1, 2]);
    // Two crowded dates: the newest one shows, not the first.
    let two: Vec<(f32, String)> = [(0.0, "Oct 2"), (10.0, "Oct 3")]
        .into_iter()
        .map(|(x, t)| (x, t.to_string()))
        .collect();
    assert_eq!(spaced_dates(&two, 10.0), [1]);
}

fn stale_state() -> AttachmentState {
    let text = "#attachment(\"thermal/u3.png\", taken: \"2026-10-09\", rev: \"A rework\", taken-with: (\"L1\": \"3.3 µH\"))\n\
                #measurement(id: \"MEAS-005\", value: 27, attach: \"thermal/u3.png\")\n";
    let mut sources = NotebookSources::new("design.snxnbk", text);
    sources.set_design_values(values());
    attachments_report(&sources).attachments.remove(0)
}

fn stale_actions() -> StaleActions<Probe> {
    StaleActions {
        remeasure: Probe::Remeasure,
        mark_valid: Probe::MarkValid,
        show_change: Probe::ShowChange,
    }
}

#[test]
fn the_stale_card_names_the_change_and_the_readings_taken_with_it() {
    let state = stale_state();
    let tokens = theme_tokens(ThemeId::GraphiteDark);
    let i18n = I18n::en_us();
    let card = stale_card(&state, &tokens, &i18n, stale_actions()).expect("stale");
    let shown = texts(card);
    for wanted in [
        "attachments/thermal/u3.png is stale",
        "a part it depends on changed after it was taken",
        "Taken 2026-10-09, rev A rework",
        "Changed L1 3.3 µH → 4.7 µH",
        "Also stale",
        "MEAS-005",
        "Re-measure…",
        "Mark still valid",
        "Show change",
    ] {
        assert!(shown.iter().any(|t| t == wanted), "{wanted}: {shown:#?}");
    }
}

#[test]
fn the_stale_card_publishes_its_actions_and_is_absent_when_current() {
    let state = stale_state();
    let tokens = theme_tokens(ThemeId::GraphiteLight);
    let i18n = I18n::en_us();
    let card = || stale_card(&state, &tokens, &i18n, stale_actions()).expect("stale");
    let click = |label: &str| messages_on_click(card(), LANE, label);
    assert_eq!(click("Re-measure…"), [Probe::Remeasure]);
    assert_eq!(click("Mark still valid"), [Probe::MarkValid]);
    assert_eq!(click("Show change"), [Probe::ShowChange]);
    let mut current = stale_state();
    current.changes.clear();
    assert!(stale_card(&current, &tokens, &i18n, stale_actions()).is_none());
}

/// #3094: in the 22 em margin lane (less its padding) the three buttons
/// wrap and each is inside the lane; Show change is not cut off.
#[test]
fn the_stale_card_buttons_wrap_inside_the_lane() {
    let (ts, sp) = (
        crate::styles::TypeScale::DEFAULT,
        crate::styles::Spacing::DEFAULT,
    );
    let lane = Size::new(ts.body * 22.0 - sp.s * 2.0, 2000.0);
    let state = stale_state();
    let i18n = I18n::en_us();
    for theme in [ThemeId::GraphiteLight, ThemeId::GraphiteDark] {
        let tokens = theme_tokens(theme);
        let card = stale_card(&state, &tokens, &i18n, stale_actions()).expect("stale");
        let laid = lay_out_texts(card, lane);
        let buttons: Vec<_> = ["Re-measure…", "Mark still valid", "Show change"]
            .iter()
            .map(|label| {
                laid.iter()
                    .find(|t| t.text == *label)
                    .unwrap_or_else(|| panic!("no {label:?}: {laid:#?}"))
            })
            .collect();
        for button in &buttons {
            let right = button.bounds.x + button.bounds.width;
            assert!(
                right <= lane.width + 0.5,
                "{:?} is cut: {right}",
                button.text
            );
        }
        let rows: std::collections::BTreeSet<i64> =
            buttons.iter().map(|b| b.bounds.y.round() as i64).collect();
        assert!(rows.len() > 1, "the buttons wrap: {buttons:?}");
    }
}

#[test]
fn the_status_strip_counts_measurements_and_stale_attachments() {
    let text = format!("{READINGS}#attachment(\"a.png\", taken-with: (\"L1\": \"3.3 µH\"))\n");
    let mut sources = NotebookSources::new("design.snxnbk", text);
    sources.set_design_values(values());
    let summary = measurements_report(&sources).summary;
    let i18n = I18n::en_us();
    let parts: Vec<String> = strip_counts(&i18n, &summary)
        .into_iter()
        .map(|p| p.into_string().replace(['\u{2068}', '\u{2069}'], ""))
        .collect();
    // Q27: the readings are not counted again beside the block counts.
    assert_eq!((summary.readings, summary.pass, summary.fail), (3, 2, 1));
    assert_eq!(parts, ["1 fail", "1 stale attachment"]);
}

#[test]
fn the_status_strip_adds_nothing_with_no_failing_reading_and_no_stale_attachment() {
    let summary = Summary {
        readings: 4,
        pass: 4,
        ..Summary::default()
    };
    assert!(strip_counts(&I18n::en_us(), &summary).is_empty());
}

/// #3096 (mockup row 199): a reading of a `rows:` block is named with its
/// row; a reading on its own is not.
#[test]
fn a_row_of_a_block_is_named_with_its_row() {
    let rows = "#measurement(id: \"MEAS-3.1\", rev: \"B\", rows: ((net(\"+5V\"), 5.00, 5%, 4.98), (net(\"+3V3\"), 3.300, 2%, 3.310)), unit: \"V\")\n";
    let (found, _) = readings(&format!("{READINGS}{rows}"));
    let net = Reference::Net("+3V3".into());
    let line = timeline(&found, &net, None, &[], &values());
    let targets = targets();
    let tokens = theme_tokens(ThemeId::GraphiteDark);
    let i18n = I18n::en_us();
    let view = TimelineView {
        timeline: &line,
        targets: &targets,
        quantities: &[],
        tokens: &tokens,
        i18n: &i18n,
    };
    let shown = texts(timeline_panel(view, actions()));
    assert!(
        shown.iter().any(|t| t == "MEAS-3.1 · row 2 · rev B"),
        "{shown:#?}"
    );
    assert!(
        shown.iter().any(|t| t == "MEAS-005 · rev A rework"),
        "{shown:#?}"
    );
}
