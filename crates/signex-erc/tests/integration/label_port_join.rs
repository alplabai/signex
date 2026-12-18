//! #4046: ERC's context reads the shared fixture's nets as `build_netlist`
//! does: a local net label and a same-name power port on one sheet are one
//! net, and touching ports of two values keep their labels apart.

use signex_erc::ErcContext;
use signex_erc::context::ErcNet;
use signex_net::test_support::label_port_join::{self as fixture, GND, R1, R2, R3};
use uuid::Uuid;

fn holds(net: &ErcNet, symbol: Uuid, pin: &str) -> bool {
    net.pins
        .iter()
        .any(|p| p.symbol == symbol && p.number == pin)
}

fn net_of<'a>(ctx: &'a ErcContext, symbol: Uuid, pin: &str) -> &'a ErcNet {
    ctx.nets
        .iter()
        .find(|n| holds(n, symbol, pin))
        .unwrap_or_else(|| panic!("{symbol}.{pin} is on no ERC net"))
}

#[test]
fn erc_reads_a_local_label_and_its_sheets_same_name_port_as_one_net() {
    let ctx = ErcContext::from_snapshot(&fixture::one_sheet());
    let gnd = net_of(&ctx, R1, "2");
    assert_eq!(gnd.name, GND);
    for symbol in [R2, R3] {
        assert!(holds(gnd, symbol, "2"), "{symbol}.2 left GND");
    }
    let named_gnd = ctx
        .nets
        .iter()
        .filter(|n| n.names.iter().any(|name| name == GND))
        .count();
    assert_eq!(named_gnd, 1, "one GND net, not two");
}

#[test]
fn erc_keeps_the_labels_of_touching_ports_apart() {
    let ctx = ErcContext::from_snapshot(&fixture::touching_ports());
    assert!(
        !holds(net_of(&ctx, R1, "1"), R1, "2"),
        "the VCC and GND labels shorted through the touching ports"
    );
}
