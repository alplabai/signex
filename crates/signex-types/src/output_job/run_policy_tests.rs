//! The stop, ask or go on decision after Validate, for every policy and
//! every finding, with and without a person to ask.

use super::*;

const ERRORS: [OnErrors; 2] = [OnErrors::Stop, OnErrors::Ask];
const WARNINGS: [OnWarnings; 3] = [OnWarnings::Continue, OnWarnings::Ask, OnWarnings::Stop];

/// Clean checks go on whatever the policy and whoever is there.
#[test]
fn nothing_found_goes_on_under_every_policy() {
    for on_errors in ERRORS {
        for on_warnings in WARNINGS {
            for headless in [false, true] {
                assert_eq!(
                    validate_decision(on_errors, on_warnings, 0, 0, headless),
                    ValidateDecision::Continue,
                    "{on_errors:?} {on_warnings:?} headless={headless}"
                );
            }
        }
    }
}

/// An error is read by `on_errors` alone, for any count and any warnings;
/// a run with no person stops where it would ask.
#[test]
fn an_error_follows_on_errors() {
    for on_warnings in WARNINGS {
        for errors in [1, 7] {
            for warnings in [0, 3] {
                for headless in [false, true] {
                    let stop = |on_errors| {
                        validate_decision(on_errors, on_warnings, errors, warnings, headless)
                    };
                    assert_eq!(stop(OnErrors::Stop), ValidateDecision::Stop);
                    let asked = match headless {
                        true => ValidateDecision::Stop,
                        false => ValidateDecision::Ask,
                    };
                    assert_eq!(stop(OnErrors::Ask), asked);
                }
            }
        }
    }
}

/// Warnings alone are read by `on_warnings`, whatever `on_errors` says.
#[test]
fn a_warning_follows_on_warnings() {
    for on_errors in ERRORS {
        for headless in [false, true] {
            let decide = |on_warnings| validate_decision(on_errors, on_warnings, 0, 2, headless);
            assert_eq!(decide(OnWarnings::Continue), ValidateDecision::Continue);
            assert_eq!(decide(OnWarnings::Stop), ValidateDecision::Stop);
            let asked = match headless {
                true => ValidateDecision::Stop,
                false => ValidateDecision::Ask,
            };
            assert_eq!(decide(OnWarnings::Ask), asked);
        }
    }
}

#[test]
fn the_words_of_a_stopped_run() {
    assert_eq!(AT_VALIDATE, "validate");
    assert_eq!(AT_STOP, "stop");
    assert_eq!(AT_PACKAGE, "package");
    assert_eq!(
        stopped_text(AT_VALIDATE, "ERC found 1 error(s) and 0 warning(s)"),
        "stopped at validate: ERC found 1 error(s) and 0 warning(s)"
    );
    assert_eq!(
        stopped_text(AT_STOP, STOPPED_BY_REQUEST),
        "stopped at stop: stopped by request"
    );
    assert_eq!(
        policy_stop_reason("S"),
        "S; this profile stops, so nothing was generated"
    );
    assert_eq!(question_stop_reason("S"), "S; stopped at the question");
}
