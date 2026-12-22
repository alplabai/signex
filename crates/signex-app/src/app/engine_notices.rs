//! The engine's typed notices (`signex_engine::EngineNotice`) worded through
//! the catalog for the Messages panel (ADR-0006: the core says what
//! happened, the view words it).

use signex_engine::{BarePin, EngineNotice, RefusedPinDot};
use signex_i18n::{Arg, I18n, MessageId, ids};

/// How many names a line lists before "and N more".
const NAMED: usize = 3;

/// The Messages line of `notice`.
pub(crate) fn notice_line(i18n: &I18n, notice: &EngineNotice) -> String {
    match notice {
        EngineNotice::DraggedWireLeft { held } => names_line(
            i18n,
            held,
            ids::PANELS_MESSAGES_DRAGGED_WIRE_LEFT_ONE,
            ids::PANELS_MESSAGES_DRAGGED_WIRE_LEFT_MANY,
        ),
        EngineNotice::GripEndLeft { at } => i18n.message_plain(
            ids::PANELS_MESSAGES_GRIP_END_LEFT,
            // Lengths go as text from our own formatter, never a locale number.
            &[
                ("x", Arg::from(at.x.to_string())),
                ("y", Arg::from(at.y.to_string())),
            ],
        ),
        EngineNotice::HeldPinsNotJoined { pins } => names_line(
            i18n,
            pins,
            ids::PANELS_MESSAGES_HELD_PINS_ONE,
            ids::PANELS_MESSAGES_HELD_PINS_MANY,
        ),
        EngineNotice::MoveRefused { pin, net } => i18n.message_plain(
            ids::PANELS_MESSAGES_MOVE_REFUSED,
            &[
                ("pin", Arg::from(pin.as_str())),
                (
                    "net",
                    Arg::from(net.clone().unwrap_or_else(|| {
                        i18n.message_plain(ids::PANELS_MESSAGES_UNNAMED_NET, &[])
                    })),
                ),
            ],
        ),
        EngineNotice::PinDotRefused { pins } => refused_line(i18n, pins),
        EngineNotice::PinsLeftBare { pins } => left_bare_line(i18n, pins),
        EngineNotice::PinsNotKept { pins } => pins_not_kept_line(i18n, pins),
        EngineNotice::NetParameterDropped {
            net,
            name,
            value,
            repeated,
        } => i18n.message_plain(
            if *repeated {
                ids::PANELS_MESSAGES_NET_PARAMETER_REPEATED
            } else {
                ids::PANELS_MESSAGES_NET_PARAMETER_INVALID
            },
            &[
                ("net", Arg::from(net.as_str())),
                ("name", Arg::from(format!("{name:?}"))),
                ("value", Arg::from(format!("{value:?}"))),
            ],
        ),
        EngineNotice::TypedDrawingEditDropped => {
            i18n.message_plain(ids::PANELS_MESSAGES_TYPED_DRAWING_EDIT_DROPPED, &[])
        }
        EngineNotice::TypedDrawingEditRefused => {
            i18n.message_plain(ids::PANELS_MESSAGES_TYPED_DRAWING_EDIT_REFUSED, &[])
        }
        EngineNotice::NetParameterUnnamed { net, name } => i18n.message_plain(
            ids::PANELS_MESSAGES_NET_PARAMETER_UNNAMED,
            &[
                ("net", Arg::from(net.as_str())),
                ("name", Arg::from(name.as_str())),
            ],
        ),
    }
}

/// The line for pins left as a plain move. Its counts go as text, so the
/// line stays byte-identical with the engine's English before #2644.
fn pins_not_kept_line(i18n: &I18n, pins: &[String]) -> String {
    if let [pin] = pins {
        return i18n.message_plain(
            ids::PANELS_MESSAGES_PINS_NOT_KEPT_ONE,
            &[("name", Arg::from(pin.as_str()))],
        );
    }
    let first = first_names(pins);
    let names = if pins.len() <= NAMED {
        first
    } else {
        i18n.message_plain(
            ids::PANELS_MESSAGES_LIST_MORE,
            &[
                ("names", Arg::from(first)),
                ("count", Arg::from((pins.len() - NAMED).to_string())),
            ],
        )
    };
    i18n.message_plain(
        ids::PANELS_MESSAGES_PINS_NOT_KEPT_MANY,
        &[
            ("count", Arg::from(pins.len().to_string())),
            ("names", Arg::from(names)),
        ],
    )
}

/// `one` naming the single entry of `names`, else `many` with the count and
/// the first few.
fn names_line(i18n: &I18n, names: &[String], one: MessageId, many: MessageId) -> String {
    if let [name] = names {
        return i18n.message_plain(one, &[("name", Arg::from(name.as_str()))]);
    }
    i18n.message_plain(
        many,
        &[
            ("count", Arg::from(names.len())),
            ("names", Arg::from(shown(i18n, names))),
        ],
    )
}

/// The first few of `names`, then "and N more" when there are others.
fn shown(i18n: &I18n, names: &[String]) -> String {
    let first = first_names(names);
    if names.len() <= NAMED {
        return first;
    }
    i18n.message_plain(
        ids::PANELS_MESSAGES_LIST_MORE,
        &[
            ("names", Arg::from(first)),
            ("count", Arg::from(names.len() - NAMED)),
        ],
    )
}

/// The first [`NAMED`] of `names`, comma-separated.
fn first_names(names: &[String]) -> String {
    names
        .iter()
        .take(NAMED)
        .cloned()
        .collect::<Vec<_>>()
        .join(", ")
}

/// The line for pin ends left without a dot that would merge two nets.
fn refused_line(i18n: &I18n, pins: &[RefusedPinDot]) -> String {
    let net = |name: &Option<String>| {
        name.clone()
            .unwrap_or_else(|| i18n.message_plain(ids::PANELS_MESSAGES_UNNAMED_NET, &[]))
    };
    let args = |r: &RefusedPinDot| {
        [
            ("pin", Arg::from(r.pin.as_str())),
            ("through", Arg::from(net(&r.through))),
            ("other", Arg::from(net(&r.other))),
        ]
    };
    if let [only] = pins {
        return i18n.message_plain(ids::PANELS_MESSAGES_PIN_DOT_REFUSED_ONE, &args(only));
    }
    let entries: Vec<String> = (pins.iter())
        .map(|r| i18n.message_plain(ids::PANELS_MESSAGES_PIN_DOT_REFUSED_ENTRY, &args(r)))
        .collect();
    i18n.message_plain(
        ids::PANELS_MESSAGES_PIN_DOT_REFUSED_MANY,
        &[
            ("count", Arg::from(pins.len())),
            ("names", Arg::from(shown(i18n, &entries))),
        ],
    )
}

/// The line for pins "keep wires" left unconnected instead of on another
/// net (#2680, #3198).
fn left_bare_line(i18n: &I18n, pins: &[BarePin]) -> String {
    let net = |name: &Option<String>| {
        name.clone()
            .unwrap_or_else(|| i18n.message_plain(ids::PANELS_MESSAGES_UNNAMED_NET, &[]))
    };
    let args = |b: &BarePin| {
        [
            ("pin", Arg::from(b.pin.as_str())),
            ("other", Arg::from(net(&b.other_net))),
            ("net", Arg::from(net(&b.was_on))),
        ]
    };
    if let [only] = pins {
        return i18n.message_plain(ids::PANELS_MESSAGES_PIN_LEFT_BARE_ONE, &args(only));
    }
    let entries: Vec<String> = (pins.iter())
        .map(|b| i18n.message_plain(ids::PANELS_MESSAGES_PIN_LEFT_BARE_ENTRY, &args(b)))
        .collect();
    i18n.message_plain(
        ids::PANELS_MESSAGES_PIN_LEFT_BARE_MANY,
        &[
            ("count", Arg::from(pins.len())),
            ("names", Arg::from(shown(i18n, &entries))),
        ],
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use signex_types::schematic::Point;

    fn en() -> &'static I18n {
        I18n::en_us_ref()
    }

    #[test]
    fn each_notice_reads_as_its_catalog_line() {
        let one = EngineNotice::DraggedWireLeft {
            held: vec!["R7 pin 1".to_string()],
        };
        assert_eq!(
            notice_line(en(), &one),
            "could not keep R7 pin 1 on the dragged wire"
        );
        let five = EngineNotice::HeldPinsNotJoined {
            pins: (1..=5).map(|n| format!("R{n} pin 1")).collect(),
        };
        assert_eq!(
            notice_line(en(), &five),
            "5 pins kept their nets and were not joined to the wires they end on: \
             R1 pin 1, R2 pin 1, R3 pin 1 and 2 more"
        );
        let grip = EngineNotice::GripEndLeft {
            at: Point::new(10.0, 20.5),
        };
        assert_eq!(
            notice_line(en(), &grip),
            "could not keep the wires at (10, 20.5) on the dragged end"
        );
        let refused = EngineNotice::PinDotRefused {
            pins: vec![RefusedPinDot {
                pin: "TP1 pin 1".to_string(),
                through: Some("A".to_string()),
                other: None,
            }],
        };
        assert_eq!(
            notice_line(en(), &refused),
            "could not join TP1 pin 1 to the wires it ends on: they carry two nets, \
             A and an unnamed net"
        );
        let bare = |pin: &str| BarePin {
            pin: pin.to_string(),
            other_net: Some("GND".to_string()),
            was_on: Some("+5V".to_string()),
        };
        let one = EngineNotice::PinsLeftBare {
            pins: vec![bare("C1 pin 1")],
        };
        assert_eq!(
            notice_line(en(), &one),
            "left C1 pin 1 unconnected instead of joining GND; it was on +5V"
        );
        let two = EngineNotice::PinsLeftBare {
            pins: vec![bare("C1 pin 1"), bare("C2 pin 1")],
        };
        assert_eq!(
            notice_line(en(), &two),
            "left 2 pins unconnected instead of joining other nets: \
             C1 pin 1 (GND, was +5V), C2 pin 1 (GND, was +5V)"
        );
        let refused = EngineNotice::MoveRefused {
            pin: "J1 pin 1".to_string(),
            net: Some("GND".to_string()),
        };
        assert_eq!(
            notice_line(en(), &refused),
            "J1 pin 1 would join GND; move refused"
        );
        let repeated = EngineNotice::NetParameterDropped {
            net: "CLK".to_string(),
            name: "Z0".to_string(),
            value: "75".to_string(),
            repeated: true,
        };
        assert_eq!(
            notice_line(en(), &repeated),
            "net CLK gave parameter \"Z0\" again (value \"75\"); the first is kept, this one dropped"
        );
        let unnamed = EngineNotice::NetParameterUnnamed {
            net: "N$2".to_string(),
            name: "Voltage".to_string(),
        };
        assert_eq!(
            notice_line(en(), &unnamed),
            "parameter Voltage is kept under net N$2, which has no name of its own and \
             renumbers as the wiring changes; move it to a net a label or power port names"
        );
    }
}
