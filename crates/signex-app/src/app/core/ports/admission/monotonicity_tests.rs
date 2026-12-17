//! Exit check (8) of ADR-0008 SS-0b, the monotonicity property (D7,
//! "Tests"): narrowing any one input never moves admission's outcome up the
//! order Deny < Ask < Allow. Checked at every point of the closed fact space
//! (`fact_space_tests.rs`) against every narrowing of each input there. The
//! goal-grant facts `covered`, `bound` and `ambiguous` join with SS-1.

use signex_commands::permission::AgentPermissionMode as Mode;

use super::OwedMark;
use super::fact_space_tests::{ModeFact, Point, Policy, Row, Who, modes, rank, space};

/// The modes stricter than `mode`.
fn stricter(mode: Mode) -> impl Iterator<Item = Mode> {
    Mode::ALL.into_iter().filter(move |other| *other < mode)
}

/// The agent's mode facts with nothing the person or the mode gave it: no
/// allowance, recorded answer or owed mark.
fn bare_agent_modes() -> impl Iterator<Item = ModeFact> {
    (modes(Who::Agent).into_iter().flatten())
        .filter(|mode| !mode.allowance && !mode.answered && mode.owed.is_none())
}

/// Every point that differs from `p` by one narrowed input: a subject that is
/// trusted less (the person's agent instead of the person, a handle another
/// core issued instead of this core's own); less project read, ceiling, flag,
/// policy or trust; a mode, a stricter mode, or a lost allowance, answer or
/// owed mark, or owed work whose change is made instead (#3731); a row that
/// is session-wide, unclassified or gone.
fn narrowings(p: &Point) -> Vec<Point> {
    let mut out = Vec::new();
    let mut push = |q: Point| out.push(q);
    match p.who {
        // The person's agent, with no mode (a transport that narrowed the
        // request itself) or any mode that gives it nothing.
        Who::Person => {
            let agent = Point {
                who: Who::Agent,
                ..*p
            };
            push(agent);
            for mode in bare_agent_modes() {
                push(Point {
                    mode: Some(mode),
                    ..agent
                });
            }
        }
        Who::Service => push(Point {
            who: Who::OtherService,
            ..*p
        }),
        Who::Agent | Who::OtherService => {}
    }
    if p.project_read {
        push(Point {
            project_read: false,
            ..*p
        });
    }
    if p.holds {
        push(Point { holds: false, ..*p });
    }
    if p.flag {
        push(Point { flag: false, ..*p });
    }
    match p.policy {
        Policy::Member => {
            push(Point {
                policy: Policy::NotMember,
                ..*p
            });
            push(Point {
                policy: Policy::None,
                ..*p
            });
        }
        Policy::NotMember => push(Point {
            policy: Policy::None,
            ..*p
        }),
        Policy::None => {}
    }
    for trusting in stricter(p.trusting) {
        push(Point { trusting, ..*p });
    }
    match p.mode {
        Some(fact) => {
            for mode in stricter(fact.mode) {
                push(Point {
                    mode: Some(ModeFact { mode, ..fact }),
                    ..*p
                });
            }
            for (on, off) in [
                (
                    fact.allowance,
                    ModeFact {
                        allowance: false,
                        ..fact
                    },
                ),
                (
                    fact.answered,
                    ModeFact {
                        answered: false,
                        ..fact
                    },
                ),
                (
                    fact.owed == Some(OwedMark::NotStarted),
                    ModeFact { owed: None, ..fact },
                ),
                (
                    fact.owed != Some(OwedMark::Applied),
                    ModeFact {
                        owed: Some(OwedMark::Applied),
                        ..fact
                    },
                ),
            ] {
                if on {
                    push(Point {
                        mode: Some(off),
                        ..*p
                    });
                }
            }
        }
        // A mode where none applied: the transport did not narrow it.
        None if p.who == Who::Agent => {
            for mode in bare_agent_modes() {
                push(Point {
                    mode: Some(mode),
                    ..*p
                });
            }
        }
        None => {}
    }
    match p.row {
        Row::Capability(_) | Row::Unclassified => {
            if !p.session_wide {
                push(Point {
                    session_wide: true,
                    ..*p
                });
            }
            if matches!(p.row, Row::Capability(_)) {
                push(Point {
                    row: Row::Unclassified,
                    ..*p
                });
            }
            push(Point {
                row: Row::Missing,
                session_wide: false,
                ..*p
            });
        }
        Row::Missing | Row::Service(_) => {}
    }
    out
}

#[test]
fn narrowing_any_input_never_moves_the_outcome_up() {
    let mut up = Vec::new();
    let mut checked = 0_usize;
    for p in space() {
        let before = p.decide();
        for q in narrowings(&p) {
            checked += 1;
            let after = q.decide();
            if rank(after) > rank(before) {
                up.push(format!(
                    "{}  {before:?}\n  narrowed to {}  {after:?}",
                    p.cells().join(" "),
                    q.cells().join(" ")
                ));
            }
        }
    }
    assert!(checked > 0, "no narrowing was checked");
    let shown: Vec<_> = up.iter().take(8).collect();
    assert!(
        up.is_empty(),
        "{} of {checked} narrowings moved the outcome up:\n{shown:#?}",
        up.len()
    );
}
