//! Walks a config so that every setting in it gets exactly one [`Found`], or one per entry of a
//! rule list: a reader answers for a key and everything under it, or passes and is asked again
//! about each key below; what nobody answers for is not carried.

use super::found::{Found, What, already, not_carried};
use serde_json::Value;

/// A reader's answer for the setting at a key: `None` to be asked about the keys below it.
pub type Answer = Option<Vec<Found>>;

const UNKNOWN: &str = "tangle has no setting for it";

pub fn walk(doc: &Value, reader: &dyn Fn(&[String], &Value) -> Answer) -> Vec<Found> {
    let mut out = Vec::new();
    if let Value::Object(map) = doc {
        for (k, v) in map {
            visit(&mut vec![k.clone()], v, reader, &mut out);
        }
    }
    out
}

fn visit(key: &mut Vec<String>, value: &Value, reader: &dyn Fn(&[String], &Value) -> Answer, out: &mut Vec<Found>) {
    if value.is_null() {
        out.push(Found::new(key, already("it is unset")));
        return;
    }
    if let Some(found) = reader(key, value) {
        out.extend(found);
        return;
    }
    let below: Vec<(String, &Value)> = match value {
        Value::Object(map) => map.iter().map(|(k, v)| (k.clone(), v)).collect(),
        Value::Array(items) if items.iter().all(Value::is_object) => {
            items.iter().enumerate().map(|(n, v)| (n.to_string(), v)).collect()
        }
        _ => Vec::new(),
    };
    if below.is_empty() {
        out.push(Found::new(key, not_carried(UNKNOWN)));
    }
    for (k, v) in below {
        key.push(k);
        visit(key, v, reader, out);
        key.pop();
    }
}

/// A key as string slices, to match on.
pub fn parts(key: &[String]) -> Vec<&str> {
    key.iter().map(String::as_str).collect()
}

/// The strings of a list, or of a single string.
pub fn strings(value: &Value) -> Vec<String> {
    match value {
        Value::String(s) => vec![s.clone()],
        Value::Array(items) => items.iter().filter_map(|v| v.as_str().map(str::to_string)).collect(),
        _ => Vec::new(),
    }
}

/// One [`Found`] per entry of a list of names, and one for a list without any.
pub fn entries(key: &[String], value: &Value, what: &dyn Fn(&str) -> What) -> Vec<Found> {
    let items = match value {
        Value::Array(items) if items.is_empty() => return vec![Found::new(key, already("it is empty"))],
        Value::Array(items) => items.as_slice(),
        single => std::slice::from_ref(single),
    };
    let one = |item: &Value| match item.as_str() {
        Some(name) => Found::item(key, name, what(name)),
        None => Found::item(key, &item.to_string(), not_carried("it is not a name")),
    };
    items.iter().map(one).collect()
}
