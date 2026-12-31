use serde_json::Value;

/// `openapi.json` is what clients know. If an endpoint changes on purpose, update the file as well.
#[test]
fn openapi_is_the_same_as_before() {
    let mut expected: Value = serde_json::from_str(include_str!("openapi.json")).unwrap();
    expected["info"]["version"] = env!("CARGO_PKG_VERSION").into();
    let mut differences = Vec::new();
    compare("", &expected, &api::openapi(), &mut differences);
    assert!(differences.is_empty(), "{} differences:\n{}", differences.len(), differences.join("\n"));
}

/// The order of fields doesn't matter.
fn compare(path: &str, expected: &Value, actual: &Value, differences: &mut Vec<String>) {
    match (expected, actual) {
        (Value::Object(old), Value::Object(new)) => {
            let names = old.keys().chain(new.keys().filter(|name| !old.contains_key(*name)));
            for name in names {
                let field = |fields: &serde_json::Map<String, Value>| fields.get(name).cloned().unwrap_or_default();
                compare(&format!("{path}/{name}"), &field(old), &field(new), differences);
            }
        }
        (Value::Array(old), Value::Array(new)) if old.len() == new.len() && !path.ends_with("/required") => {
            old.iter().zip(new).enumerate().for_each(|(i, (a, b))| compare(&format!("{path}/{i}"), a, b, differences));
        }
        (Value::Array(old), Value::Array(new)) if old.len() == new.len() && old.iter().all(|x| new.contains(x)) => {}
        _ if expected == actual => {}
        _ => {
            let short = |value: &Value| value.to_string().chars().take(150).collect::<String>();
            differences.push(format!("{path}: was {}, now {}", short(expected), short(actual)));
        }
    }
}
