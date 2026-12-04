// Ported from WaveDrom (github.com/wavedrom/wavedrom @ bba370ba8d56: skins/default.js, the brick groups in defs).
// Copyright (c) 2011-2026 Aliaksei Chapyzhenka. MIT licence; see THIRD_PARTY_NOTICES.md, "WaveDrom and bit-field".

//! The shapes of the default skin's bricks: 20 × 20 units, y down, the
//! high level at y 0 and the low level at y 20. The data colours 2..9 share
//! one shape per brick; the fill slot says which colour it takes.

use super::{Piece, Role, Slot};

const fn line(d: &'static str) -> Piece {
    Piece {
        role: Role::Line,
        d,
    }
}

const fn hatch(d: &'static str) -> Piece {
    Piece {
        role: Role::Hatch,
        d,
    }
}

const fn dotted(d: &'static str) -> Piece {
    Piece {
        role: Role::Dotted,
        d,
    }
}

const fn fill(slot: Slot, d: &'static str) -> Piece {
    Piece {
        role: Role::Fill(slot),
        d,
    }
}

const fn arrow(d: &'static str) -> Piece {
    Piece {
        role: Role::ClockArrow,
        d,
    }
}

const fn mask(d: &'static str) -> Piece {
    Piece {
        role: Role::Mask,
        d,
    }
}

const LOW: &str = "m0,20 20,0";
const HIGH: &str = "M0,0 20,0";
const LOW_TO_HIGH: &str = "M0,20 3,20 9,0 20,0";
const HIGH_TO_LOW: &str = "m0,0 3,0 6,20 11,0";
/// The falling edge alone, without the high run before it.
const HIGH_FALL: &str = "m3,0 6,20 11,0";
const LOW_TO_UP: &str = "m0,20 3,0 C 7,10 10.107603,0 20,0";
const LOW_TO_Z: &str = "m0,20 3,0 C 10,10 15,10 20,10";
const HIGH_TO_DOWN: &str = "m0,0 3,0 c 4,10 7,20 17,20";
const HIGH_TO_Z: &str = "m0,0 3,0 c 7,10 12,10 17,10";
const RISE: &str = "M0,20 0,0 20,0";
const FALL: &str = "m0,0 0,20 20,0";

const LOW_LINE: &[Piece] = &[line(LOW)];
const HIGH_LINE: &[Piece] = &[line(HIGH)];
const DOTTED_LOW: &[Piece] = &[dotted(LOW)];
const DOTTED_HIGH: &[Piece] = &[dotted(HIGH)];
const Z_LINE: &[Piece] = &[line("m0,10 20,0")];
const LOW_HIGH: &[Piece] = &[line(LOW_TO_HIGH)];
const HIGH_LOW: &[Piece] = &[line(HIGH_TO_LOW)];
const LOW_UP: &[Piece] = &[line(LOW_TO_UP)];
const LOW_Z: &[Piece] = &[line(LOW_TO_Z)];
const HIGH_DOWN: &[Piece] = &[line(HIGH_TO_DOWN)];
const HIGH_Z: &[Piece] = &[line(HIGH_TO_Z)];

const XXX: &[Piece] = &[
    line(LOW),
    line(HIGH),
    hatch("M0,5 5,0"),
    hatch("M0,10 10,0"),
    hatch("M0,15 15,0"),
    hatch("M0,20 20,0"),
    hatch("M5,20 20,5"),
    hatch("M10,20 20,10"),
    hatch("m15,20 5,-5"),
];

const LOW_X: &[Piece] = &[
    line("M3,20 9,0 20,0"),
    hatch("m20,15 -5,5"),
    hatch("M20,10 10,20"),
    hatch("M20,5 5,20"),
    hatch("M20,0 4,16"),
    hatch("M15,0 6,9"),
    hatch("M10,0 9,1"),
    line(LOW),
];

const HIGH_X: &[Piece] = &[
    line(HIGH_FALL),
    line(HIGH),
    hatch("m20,15 -5,5"),
    hatch("M20,10 10,20"),
    hatch("M20,5 8,17"),
    hatch("M20,0 7,13"),
    hatch("M15,0 6,9"),
    hatch("M10,0 5,5"),
    hatch("M3.5,1.5 5,0"),
];

const LOW_V: &[Piece] = &[
    fill(Slot::To, "M9,0 20,0 20,20 3,20 z"),
    line("M3,20 9,0 20,0"),
    line(LOW),
];

/// Every brick by id (without its data colour suffix).
static BRICKS: &[(&str, &[Piece])] = &[
    ("pclk", &[line(RISE)]),
    ("nclk", &[line(FALL)]),
    (
        "Pclk",
        &[arrow("M-3,12 0,3 3,12 C 1,11 -1,11 -3,12 z"), line(RISE)],
    ),
    (
        "Nclk",
        &[arrow("M-3,8 0,17 3,8 C 1,9 -1,9 -3,8 z"), line(FALL)],
    ),
    (
        "gap",
        &[
            mask("m7,-2 -4,0 c -5,0 -5,24 -10,24 l 4,0 C 2,22 2,-2 7,-2 z"),
            line("M-7,22 C -2,22 -2,-2 3,-2"),
            line("M-3,22 C 2,22 2,-2 7,-2"),
        ],
    ),
    ("000", LOW_LINE),
    ("0m0", &[line("m0,20 3,0 3,-10 3,10 11,0")]),
    ("0m1", LOW_HIGH),
    ("0mx", LOW_X),
    ("0md", &[dotted("m8,20 10,0"), line("m0,20 5,0")]),
    ("0mu", LOW_UP),
    ("0mz", LOW_Z),
    ("111", HIGH_LINE),
    ("1m0", HIGH_LOW),
    ("1m1", &[line("M0,0 3,0 6,10 9,0 20,0")]),
    ("1mx", HIGH_X),
    ("1md", HIGH_DOWN),
    ("1mu", &[line("M0,0 5,0"), dotted("M8,0 18,0")]),
    ("1mz", HIGH_Z),
    ("xxx", XXX),
    (
        "xm0",
        &[
            line("M0,0 4,0 9,20"),
            line(LOW),
            hatch("M0,5 4,1"),
            hatch("M0,10 5,5"),
            hatch("M0,15 6,9"),
            hatch("M0,20 7,13"),
            hatch("M5,20 8,17"),
        ],
    ),
    (
        "xm1",
        &[
            line(HIGH),
            line("M0,20 4,20 9,0"),
            hatch("M0,5 5,0"),
            hatch("M0,10 9,1"),
            hatch("M0,15 7,8"),
            hatch("M0,20 5,15"),
        ],
    ),
    ("xmx", XXX),
    (
        "xmd",
        &[
            line("m0,0 4,0 c 3,10 6,20 16,20"),
            line(LOW),
            hatch("M0,5 4,1"),
            hatch("M0,10 5.5,4.5"),
            hatch("M0,15 6.5,8.5"),
            hatch("M0,20 8,12"),
            hatch("m5,20 5,-5"),
            hatch("m10,20 2.5,-2.5"),
        ],
    ),
    (
        "xmu",
        &[
            line(HIGH),
            line("m0,20 4,0 C 7,10 10,0 20,0"),
            hatch("M0,5 5,0"),
            hatch("M0,10 10,0"),
            hatch("M0,15 10,5"),
            hatch("M0,20 6,14"),
        ],
    ),
    (
        "xmz",
        &[
            line("m0,0 4,0 c 6,10 11,10 16,10"),
            line("m0,20 4,0 C 10,10 15,10 20,10"),
            hatch("M0,5 4.5,0.5"),
            hatch("M0,10 6.5,3.5"),
            hatch("M0,15 8.5,6.5"),
            hatch("M0,20 11.5,8.5"),
        ],
    ),
    ("ddd", DOTTED_LOW),
    ("dm0", &[dotted("m0,20 10,0"), line("m12,20 8,0")]),
    ("dm1", LOW_HIGH),
    ("dmx", LOW_X),
    ("dmd", DOTTED_LOW),
    ("dmu", LOW_UP),
    ("dmz", LOW_Z),
    ("uuu", DOTTED_HIGH),
    ("um0", HIGH_LOW),
    ("um1", &[dotted("M0,0 10,0"), line("m12,0 8,0")]),
    ("umx", HIGH_X),
    ("umd", HIGH_DOWN),
    ("umu", DOTTED_HIGH),
    ("umz", HIGH_Z),
    ("zzz", Z_LINE),
    ("zm0", &[line("m0,10 6,0 3,10 11,0")]),
    ("zm1", &[line("M0,10 6,10 9,0 20,0")]),
    (
        "zmx",
        &[
            line("m6,10 3,10 11,0"),
            line("M0,10 6,10 9,0 20,0"),
            hatch("m20,15 -5,5"),
            hatch("M20,10 10,20"),
            hatch("M20,5 8,17"),
            hatch("M20,0 7,13"),
            hatch("M15,0 6.5,8.5"),
            hatch("M10,0 9,1"),
        ],
    ),
    ("zmd", &[line("m0,10 7,0 c 3,5 8,10 13,10")]),
    ("zmu", &[line("m0,10 7,0 C 10,5 15,0 20,0")]),
    ("zmz", Z_LINE),
    ("0mv", LOW_V),
    (
        "1mv",
        &[
            fill(Slot::To, "M2.875,0 20,0 20,20 9,20 z"),
            line(HIGH_FALL),
            line(HIGH),
        ],
    ),
    (
        "xmv",
        &[
            fill(Slot::To, "M9,0 20,0 20,20 9,20 6,10 z"),
            line(LOW_TO_HIGH),
            line(HIGH_TO_LOW),
            hatch("M0,5 3.5,1.5"),
            hatch("M0,10 4.5,5.5"),
            hatch("M0,15 6,9"),
            hatch("M0,20 4,16"),
        ],
    ),
    ("dmv", LOW_V),
    (
        "umv",
        &[
            fill(Slot::To, "M3,0 20,0 20,20 9,20 z"),
            line(HIGH_FALL),
            line(HIGH),
        ],
    ),
    (
        "zmv",
        &[
            fill(Slot::To, "M9,0 20,0 20,20 9,20 6,10 z"),
            line("m6,10 3,10 11,0"),
            line("M0,10 6,10 9,0 20,0"),
        ],
    ),
    (
        "vvv",
        &[
            fill(Slot::From, "M20,20 0,20 0,0 20,0"),
            line(LOW),
            line(HIGH),
        ],
    ),
    (
        "vm0",
        &[
            fill(Slot::From, "M0,20 0,0 3,0 9,20"),
            line("M0,0 3,0 9,20"),
            line(LOW),
        ],
    ),
    (
        "vm1",
        &[
            fill(Slot::From, "M0,0 0,20 3,20 9,0"),
            line(HIGH),
            line("M0,20 3,20 9,0"),
        ],
    ),
    (
        "vmx",
        &[
            fill(Slot::From, "M0,0 0,20 3,20 6,10 3,0"),
            line(HIGH_TO_LOW),
            line(LOW_TO_HIGH),
            hatch("m20,15 -5,5"),
            hatch("M20,10 10,20"),
            hatch("M20,5 8,17"),
            hatch("M20,0 7,13"),
            hatch("M15,0 7,8"),
            hatch("M10,0 9,1"),
        ],
    ),
    (
        "vmd",
        &[
            fill(Slot::From, "m0,0 0,20 20,0 C 10,20 7,10 3,0"),
            line(HIGH_TO_DOWN),
            line(LOW),
        ],
    ),
    (
        "vmu",
        &[
            fill(Slot::From, "m0,0 0,20 3,0 C 7,10 10,0 20,0"),
            line("m0,20 3,0 C 7,10 10,0 20,0"),
            line(HIGH),
        ],
    ),
    (
        "vmz",
        &[
            fill(
                Slot::From,
                "M0,0 3,0 C 10,10 15,10 20,10 15,10 10,10 3,20 L 0,20",
            ),
            line(HIGH_TO_Z),
            line(LOW_TO_Z),
        ],
    ),
    (
        "vmv",
        &[
            fill(Slot::To, "M9,0 20,0 20,20 9,20 6,10 z"),
            fill(Slot::From, "M3,0 0,0 0,20 3,20 6,10 z"),
            line(HIGH_TO_LOW),
            line(LOW_TO_HIGH),
        ],
    ),
];

/// The shape of brick `base` (the id without its data colour suffix).
pub(super) fn shape(base: &str) -> Option<&'static [Piece]> {
    BRICKS
        .iter()
        .find(|(id, _)| *id == base)
        .map(|(_, pieces)| *pieces)
}

/// Every brick id, for the contact-sheet test.
#[cfg(test)]
pub(super) fn ids() -> impl Iterator<Item = &'static str> {
    BRICKS.iter().map(|(id, _)| *id)
}
