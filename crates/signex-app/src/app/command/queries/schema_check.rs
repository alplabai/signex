//! Holds a value to a JSON schema `describe` serves. It knows the keywords
//! those schemas use and fails on any other, so none is passed over.

use serde_json::Value;

/// Why `value` does not match `schema`, or `Ok`. A key an object schema
/// lists `properties` but not that key is a mismatch too.
pub(in crate::app::command) fn matches(schema: &Value, value: &Value) -> Result<(), String> {
    check(schema, schema, value, "$")
}

fn check(root: &Value, schema: &Value, value: &Value, at: &str) -> Result<(), String> {
    let Value::Object(keywords) = schema else {
        return match schema {
            Value::Bool(true) => Ok(()),
            _ => Err(format!("{at}: {schema} allows nothing")),
        };
    };
    for (keyword, rule) in keywords {
        let holds = match keyword.as_str() {
            "$schema" | "$defs" | "title" | "description" | "format" | "default" => true,
            "$ref" => {
                check(root, referred(root, rule), value, at)?;
                true
            }
            "type" => has_type(rule, value),
            "const" => rule == value,
            "enum" => list(rule).contains(value),
            "minimum" => value.as_f64().is_none_or(|n| n >= number(rule)),
            "minItems" => value
                .as_array()
                .is_none_or(|v| v.len() as f64 >= number(rule)),
            "maxItems" => value
                .as_array()
                .is_none_or(|v| v.len() as f64 <= number(rule)),
            "anyOf" => list(rule)
                .iter()
                .any(|one| check(root, one, value, at).is_ok()),
            "oneOf" => {
                let fits = |one: &&Value| check(root, one, value, at).is_ok();
                list(rule).iter().filter(fits).count() == 1
            }
            "required" => value.as_object().is_none_or(|object| {
                let names = list(rule).iter().filter_map(Value::as_str);
                names.into_iter().all(|name| object.contains_key(name))
            }),
            "properties" => {
                check_properties(root, rule, value, at)?;
                true
            }
            "additionalProperties" => true,
            "items" => {
                for (index, item) in value.as_array().into_iter().flatten().enumerate() {
                    check(root, rule, item, &format!("{at}[{index}]"))?;
                }
                true
            }
            other => panic!("{at}: the schema uses `{other}`, which this check does not know"),
        };
        if !holds {
            return Err(format!("{at}: {value} breaks `{keyword}`: {rule}"));
        }
    }
    Ok(())
}

fn check_properties(root: &Value, rule: &Value, value: &Value, at: &str) -> Result<(), String> {
    for (key, held) in value.as_object().into_iter().flatten() {
        let Some(property) = rule.get(key) else {
            return Err(format!("{at}: the schema does not name `{key}`"));
        };
        check(root, property, held, &format!("{at}.{key}"))?;
    }
    Ok(())
}

fn referred<'a>(root: &'a Value, rule: &Value) -> &'a Value {
    let pointer = rule.as_str().and_then(|text| text.strip_prefix('#'));
    let pointer = pointer.expect("a reference into the schema");
    root.pointer(pointer).expect("the referred schema")
}

fn has_type(rule: &Value, value: &Value) -> bool {
    let is = |name: &Value| match name.as_str().expect("a type name") {
        "null" => value.is_null(),
        "boolean" => value.is_boolean(),
        "integer" => value.is_i64() || value.is_u64(),
        "number" => value.is_number(),
        "string" => value.is_string(),
        "array" => value.is_array(),
        "object" => value.is_object(),
        other => panic!("`{other}` is no JSON type"),
    };
    rule.as_array()
        .map_or_else(|| is(rule), |any| any.iter().any(is))
}

fn list(rule: &Value) -> &Vec<Value> {
    rule.as_array().expect("a list")
}

fn number(rule: &Value) -> f64 {
    rule.as_f64().expect("a number")
}

#[test]
fn a_value_off_its_schema_is_refused() {
    use serde_json::json;
    let schema = json!({
        "type": "object",
        "properties": {"n": {"type": "integer", "minimum": 0}, "k": {"$ref": "#/$defs/K"}},
        "required": ["n"],
        "$defs": {"K": {"type": ["string", "null"], "enum": ["a", null]}},
    });
    assert_eq!(matches(&schema, &json!({"n": 1, "k": null})), Ok(()));
    for off in [
        json!({"k": "a"}),
        json!({"n": -1}),
        json!({"n": "1"}),
        json!({"n": 1, "k": "b"}),
        json!({"n": 1, "more": 1}),
        json!([]),
    ] {
        assert!(matches(&schema, &off).is_err(), "{off}");
    }
}
