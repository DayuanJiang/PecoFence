//! The part of JSON Schema a plugin describes its methods with (`docs/PLUGIN-METHODS.md`), and
//! the check of a call's arguments and of its result against it. The library for the whole of
//! JSON Schema made pecofence.exe 2.6 MB larger. A keyword that is not in [`CHECKED`] or
//! [`NOTES`] is refused with the manifest: the author hears that it would not be checked.

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

const CHECKED: [&str; 8] = [
    "type",
    "properties",
    "required",
    "additionalProperties",
    "items",
    "enum",
    "minimum",
    "maximum",
];
/// For the reader (`plugin describe`), not checked.
const NOTES: [&str; 4] = ["title", "description", "default", "examples"];
const TYPES: [&str; 7] = [
    "null", "boolean", "object", "array", "number", "integer", "string",
];

#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
#[serde(transparent)]
pub struct MethodSchema(Value);

/// Where a value does not fit (a JSON pointer, empty for the whole value) and what fits there.
#[derive(Debug, PartialEq, Eq)]
pub struct Mismatch {
    pub path: String,
    pub expected: String,
}

impl MethodSchema {
    /// Whether every part of the schema is one that is checked.
    pub fn check(&self) -> Result<(), String> {
        check(&self.0, "")
    }

    pub fn validate(&self, value: &Value) -> Result<(), Mismatch> {
        validate(&self.0, value, "")
    }

    /// A small value that fits (the plugin checker calls each method with one): what the author
    /// gives as `default` or the first of `examples`, else the least of its type.
    pub fn sample(&self) -> Value {
        sample(&self.0)
    }
}

fn sample(schema: &Value) -> Value {
    let first = |key: &str| schema.get(key).and_then(|list| list.get(0));
    let given = (schema.get("default")).or_else(|| first("examples").or_else(|| first("enum")));
    if let Some(given) = given {
        return given.clone();
    }
    let kinds = schema.as_object().and_then(types).unwrap_or_default();
    match kinds.first().copied().unwrap_or("object") {
        "boolean" => false.into(),
        "string" => "text".into(),
        "array" => Value::Array(Vec::new()),
        "number" | "integer" => {
            let least = schema.get("minimum").or(schema.get("maximum"));
            least.cloned().unwrap_or_else(|| 1.into())
        }
        "object" => {
            let names = schema.get("required").and_then(texts).unwrap_or_default();
            let field = |name| schema.get("properties").and_then(|p| p.get(name));
            let fields = names.into_iter().map(|name| {
                let value = field(name).map_or(Value::Null, sample);
                (name.to_string(), value)
            });
            Value::Object(fields.collect())
        }
        _ => Value::Null,
    }
}

/// `key` as a step of a JSON pointer.
fn step(path: &str, key: &str) -> String {
    format!("{path}/{}", key.replace('~', "~0").replace('/', "~1"))
}

fn texts(list: &Value) -> Option<Vec<&str>> {
    list.as_array()?.iter().map(Value::as_str).collect()
}

/// `type`: one name or a list of them.
fn types(schema: &Map<String, Value>) -> Option<Vec<&str>> {
    let kind = schema.get("type")?;
    kind.as_str().map(|one| vec![one]).or_else(|| texts(kind))
}

fn check(schema: &Value, path: &str) -> Result<(), String> {
    let at = |what: String| {
        Err(format!(
            "{}: {what}",
            if path.is_empty() { "/" } else { path }
        ))
    };
    let Some(s) = schema.as_object() else {
        return at("a schema is an object ({} takes any value)".into());
    };
    for (key, value) in s {
        let good = match key.as_str() {
            "type" => {
                let names = types(s).unwrap_or_default();
                !names.is_empty() && names.iter().all(|n| TYPES.contains(n))
            }
            "properties" => match value.as_object() {
                Some(fields) => {
                    for (name, field) in fields {
                        check(field, &step(&step(path, key), name))?;
                    }
                    true
                }
                None => false,
            },
            "items" => {
                check(value, &step(path, key))?;
                true
            }
            "required" => texts(value).is_some(),
            "additionalProperties" => value.is_boolean(),
            "enum" => value.as_array().is_some_and(|list| !list.is_empty()),
            "minimum" | "maximum" => value.is_number(),
            other if NOTES.contains(&other) => true,
            other => {
                return at(format!(
                    "{other:?} is not checked by PecoFence (it checks {})",
                    CHECKED.join(", ")
                ));
            }
        };
        if !good {
            return at(format!("{key:?} has no value of its kind"));
        }
    }
    Ok(())
}

fn validate(schema: &Value, value: &Value, path: &str) -> Result<(), Mismatch> {
    let wrong = |path: &str, expected: String| {
        let path = path.to_string();
        Err(Mismatch { path, expected })
    };
    let Some(s) = schema.as_object() else {
        return Ok(());
    };
    if let Some(names) = types(s)
        && !names.iter().any(|name| is_a(name, value))
    {
        return wrong(path, names.join(" or "));
    }
    if let Some(list) = s.get("enum").and_then(Value::as_array)
        && !list.iter().any(|one| same(one, value))
    {
        let list: Vec<String> = list.iter().map(Value::to_string).collect();
        return wrong(path, format!("one of {}", list.join(", ")));
    }
    if let Some(n) = value.as_f64() {
        let bound = |key: &str| s.get(key).and_then(Value::as_f64);
        if let Some(least) = bound("minimum").filter(|least| n < *least) {
            return wrong(path, format!("{least} or more"));
        }
        if let Some(most) = bound("maximum").filter(|most| n > *most) {
            return wrong(path, format!("{most} or less"));
        }
    }
    if let (Some(items), Some(list)) = (s.get("items"), value.as_array()) {
        for (i, item) in list.iter().enumerate() {
            validate(items, item, &step(path, &i.to_string()))?;
        }
    }
    if let Some(fields) = value.as_object() {
        for name in s.get("required").and_then(texts).unwrap_or_default() {
            if !fields.contains_key(name) {
                return wrong(&step(path, name), "a value: it is required".into());
            }
        }
        let known = s.get("properties").and_then(Value::as_object);
        for (name, field) in fields {
            match known.and_then(|k| k.get(name)) {
                Some(schema) => validate(schema, field, &step(path, name))?,
                None if s.get("additionalProperties") == Some(&Value::Bool(false)) => {
                    let known: Vec<&str> = known
                        .into_iter()
                        .flatten()
                        .map(|(k, _)| k.as_str())
                        .collect();
                    let expected = format!("only these properties: {}", known.join(", "));
                    return wrong(&step(path, name), expected);
                }
                None => {}
            }
        }
    }
    Ok(())
}

fn is_a(kind: &str, value: &Value) -> bool {
    match kind {
        "null" => value.is_null(),
        "boolean" => value.is_boolean(),
        "object" => value.is_object(),
        "array" => value.is_array(),
        "number" => value.is_number(),
        // 2.0 is an integer in JSON Schema.
        "integer" => {
            value.is_i64() || value.is_u64() || value.as_f64().is_some_and(|n| n.fract() == 0.0)
        }
        "string" => value.is_string(),
        _ => false,
    }
}

/// Equal, with 1 and 1.0 the same number.
fn same(a: &Value, b: &Value) -> bool {
    a == b || matches!((a.as_f64(), b.as_f64()), (Some(a), Some(b)) if a == b)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn schema(v: Value) -> MethodSchema {
        serde_json::from_value(v).unwrap()
    }

    #[test]
    fn a_call_is_checked_and_told_where_it_is_wrong() {
        let s = schema(json!({
            "type": "object",
            "properties": {
                "text": { "type": "string", "description": "The task" },
                "days": { "type": "array", "items": { "type": "integer", "minimum": 1, "maximum": 7 } },
                "at": { "type": ["string", "null"] },
                "how/when": { "enum": ["once", 2] },
            },
            "required": ["text"],
            "additionalProperties": false,
        }));
        s.check().unwrap();
        let wrong = |v: Value| {
            let m = s.validate(&v).unwrap_err();
            (m.path, m.expected)
        };
        for good in [
            json!({ "text": "a" }),
            json!({ "text": "a", "days": [1, 7.0], "at": null, "how/when": 2.0 }),
        ] {
            assert_eq!(s.validate(&good), Ok(()), "{good}");
        }
        assert_eq!(wrong(json!("a")), ("".into(), "object".into()));
        assert_eq!(
            wrong(json!({})),
            ("/text".into(), "a value: it is required".into())
        );
        assert_eq!(
            wrong(json!({ "text": 1 })),
            ("/text".into(), "string".into())
        );
        assert_eq!(wrong(json!({ "text": "a", "at": 1 })).1, "string or null");
        assert_eq!(
            wrong(json!({ "text": "a", "days": [1, 8] })),
            ("/days/1".into(), "7 or less".into())
        );
        assert_eq!(wrong(json!({ "text": "a", "days": [0] })).1, "1 or more");
        assert_eq!(wrong(json!({ "text": "a", "days": [1.5] })).1, "integer");
        assert_eq!(
            wrong(json!({ "text": "a", "how/when": "never" })),
            ("/how~1when".into(), "one of \"once\", 2".into())
        );
        assert_eq!(wrong(json!({ "text": "a", "more": 1 })).0, "/more");
        assert_eq!(s.sample(), json!({ "text": "text" }));
        // Without additionalProperties and without a type, more is allowed.
        assert_eq!(schema(json!({})).validate(&json!({ "any": [1] })), Ok(()));
    }

    #[test]
    fn a_schema_that_would_not_be_checked_is_refused() {
        for (bad, says) in [
            (json!(true), "a schema is an object"),
            (json!({ "type": "text" }), "\"type\" has no value"),
            (json!({ "type": [] }), "\"type\" has no value"),
            (json!({ "$ref": "#/$defs/id" }), "\"$ref\" is not checked"),
            (
                json!({ "properties": { "a": { "pattern": "^x" } } }),
                "/properties/a: \"pattern\"",
            ),
            (
                json!({ "items": { "minimum": "1" } }),
                "/items: \"minimum\"",
            ),
            (json!({ "required": "a" }), "\"required\" has no value"),
            (
                json!({ "additionalProperties": {} }),
                "\"additionalProperties\"",
            ),
            (json!({ "enum": [] }), "\"enum\""),
        ] {
            let said = schema(bad.clone()).check().unwrap_err();
            assert!(said.contains(says), "{bad}: {said}");
        }
    }
}
