use super::*;

fn bricks(wave: &str, extra: f64, period: f64, phase: f64) -> Vec<String> {
    parse_wave(wave, extra, period, phase)
        .map(|(bricks, _)| bricks)
        .unwrap_or_default()
}

#[test]
fn repeaters_extend_the_previous_character() {
    assert_eq!(bricks("0..", 0.0, 1.0, 0.0), vec!["000"; 6]);
    assert_eq!(
        bricks("01.", 0.0, 1.0, 0.0),
        vec!["000", "000", "0m1", "111", "111", "111"]
    );
}

#[test]
fn hscale_pads_each_half_cycle() {
    assert_eq!(bricks("0", 1.0, 1.0, 0.0), vec!["000"; 4]);
}

#[test]
fn a_clock_draws_four_bricks_per_cycle_at_hscale_two() {
    assert_eq!(
        bricks("p", 1.0, 1.0, 0.0),
        vec!["pclk", "111", "nclk", "000"]
    );
}

#[test]
fn a_sub_cycle_squeezes_its_characters() {
    // `0<1 0>`: one cycle of 0, then two half-cycle characters.
    assert_eq!(
        bricks("0<10>", 0.0, 1.0, 0.0),
        vec!["000", "000", "0m1", "1m0"]
    );
}

#[test]
fn phase_hides_the_first_bricks_and_their_labels() {
    let (visible, hidden) = parse_wave("=.=", 0.0, 1.0, 4.0).unwrap_or_default();
    assert_eq!(visible, vec!["vmv-2-2", "vvv-2"]);
    assert_eq!(hidden, 1);
}

#[test]
fn a_cut_data_run_keeps_its_label() {
    let (_, hidden) = parse_wave("=..", 0.0, 1.0, 2.0).unwrap_or_default();
    assert_eq!(hidden, 0);
}

#[test]
fn an_empty_wave_draws_one_unknown_cycle() {
    assert_eq!(bricks("", 0.0, 1.0, 0.0), vec!["xxx"; 2]);
}

#[test]
fn period_stretches_every_character() {
    // period 2, hscale 1: extra = 1.
    assert_eq!(bricks("1", 1.0, 2.0, 0.0), vec!["111"; 4]);
}

#[test]
fn a_fractional_phase_shifts_by_the_remainder() {
    let lane = crate::source::Lane {
        name: None,
        wave: Some(crate::source::Spanned {
            value: "01".to_string(),
            span: crate::error::Span::at(crate::error::Position::START),
        }),
        data: Vec::new(),
        node: None,
        phase: 0.25,
        period: 1.0,
        indent: 0.0,
        group_path: Vec::new(),
        span: crate::error::Span::at(crate::error::Position::START),
    };
    let result = lane_bricks(&lane, &Config::default(), &mut Vec::new());
    let result = result.unwrap_or_default();
    assert_eq!(result.x_offset, 0.5);
    assert_eq!(result.bricks, vec!["000", "0m1", "111"]);
}

#[test]
fn an_unknown_character_warns_once_per_lane() {
    let lane = crate::source::Lane {
        name: None,
        wave: Some(crate::source::Spanned {
            value: "0qq1".to_string(),
            span: crate::error::Span::at(crate::error::Position::START),
        }),
        data: Vec::new(),
        node: None,
        phase: 0.0,
        period: 1.0,
        indent: 0.0,
        group_path: Vec::new(),
        span: crate::error::Span::at(crate::error::Position::START),
    };
    let mut warnings = Vec::new();
    assert!(lane_bricks(&lane, &Config::default(), &mut warnings).is_ok());
    assert_eq!(
        warnings.iter().map(|w| w.kind.clone()).collect::<Vec<_>>(),
        vec![WarningKind::UnknownWaveChar('q')]
    );
}
