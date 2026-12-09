use super::{EXTENSION_NAME_MAX_LEN, ExtensionId, ExtensionIdError, ExtensionNamespace};

#[test]
fn parses_both_namespaces() {
    let registry: ExtensionId = "@registry/net-tools2".parse().unwrap();
    assert_eq!(registry.namespace(), ExtensionNamespace::Registry);
    assert_eq!(registry.name(), "net-tools2");
    let local: ExtensionId = "@local/a".parse().unwrap();
    assert_eq!(local.namespace(), ExtensionNamespace::Local);
    assert_eq!(local.to_string(), "@local/a");
}

#[test]
fn accepts_a_name_of_exactly_the_maximum_length() {
    let name = format!("a{}", "-".repeat(EXTENSION_NAME_MAX_LEN - 1));
    assert!(ExtensionId::new(ExtensionNamespace::Local, &name).is_ok());
}

#[test]
fn refuses_bad_names() {
    let too_long = "a".repeat(EXTENSION_NAME_MAX_LEN + 1);
    for name in [
        "",
        "1abc",
        "-abc",
        "Abc",
        "a_b",
        "a.b",
        "a/b",
        "a b",
        "ä",
        too_long.as_str(),
    ] {
        assert_eq!(
            format!("@registry/{name}").parse::<ExtensionId>(),
            Err(ExtensionIdError::InvalidName(name.to_owned())),
            "{name:?}"
        );
    }
}

#[test]
fn refuses_unknown_or_missing_namespaces() {
    for text in [
        "net-tools",
        "@other/net-tools",
        "registry/net-tools",
        "@Registry/a",
        "@registry",
    ] {
        assert_eq!(
            text.parse::<ExtensionId>(),
            Err(ExtensionIdError::UnknownNamespace(text.to_owned())),
            "{text:?}"
        );
    }
}

#[test]
fn serde_uses_the_text_form_and_validates() {
    let id: ExtensionId = "@registry/net-tools".parse().unwrap();
    let json = serde_json::to_string(&id).unwrap();
    assert_eq!(json, r#""@registry/net-tools""#);
    assert_eq!(serde_json::from_str::<ExtensionId>(&json).unwrap(), id);
    assert!(serde_json::from_str::<ExtensionId>(r#""@registry/Net""#).is_err());
    assert!(serde_json::from_str::<ExtensionId>(r#""@x/net""#).is_err());
}
