use uuid::Uuid;

use super::BlanketPourLink;
use crate::schematic::InstancePath;

#[test]
fn a_link_reads_back_its_text_on_a_root_and_a_child_sheet() {
    let root = BlanketPourLink::new(InstancePath::root(), Uuid::from_u128(7));
    assert_eq!(root.to_string(), format!("/#{}", Uuid::from_u128(7)));
    assert_eq!(BlanketPourLink::parse(&root.to_string()), Some(root));

    let child = BlanketPourLink::new(
        InstancePath::from_chain(vec![Uuid::from_u128(1), Uuid::from_u128(2)]),
        Uuid::from_u128(9),
    );
    assert_eq!(BlanketPourLink::parse(&child.to_string()), Some(child));
}

#[test]
fn a_malformed_link_is_not_read() {
    for text in [
        "",
        "#",
        "/",
        "no-slash#00000000-0000-0000-0000-000000000001",
        "/#x",
    ] {
        assert_eq!(BlanketPourLink::parse(text), None, "{text}");
    }
    assert!(BlanketPourLink::try_from("/#nope".to_string()).is_err());
}
