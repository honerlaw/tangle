//! Two values of one fact: whether one says all the other does, and both together.

use serde_json::Value;

/// Whether `held` already says everything `value` does.
pub fn covers(held: &Value, value: &Value) -> bool {
    match (held, value) {
        (Value::Array(h), Value::Array(v)) => v.iter().all(|i| h.contains(i)),
        (Value::Object(h), Value::Object(v)) => v.iter().all(|(k, i)| h.get(k).is_some_and(|x| covers(x, i))),
        _ => held == value,
    }
}

/// Add what `value` has to `held`; `false`, changing nothing, when they disagree.
pub fn union(held: &mut Value, value: &Value) -> bool {
    match (held, value) {
        (Value::Array(h), Value::Array(v)) => {
            let new: Vec<Value> = v.iter().filter(|i| !h.contains(i)).cloned().collect();
            h.extend(new);
            true
        }
        (Value::Object(h), Value::Object(v)) => {
            if v.iter().any(|(k, i)| h.get(k).is_some_and(|x| x != i)) {
                return false;
            }
            h.extend(v.clone());
            true
        }
        _ => false,
    }
}

/// A value short enough for a report line.
pub fn brief(value: &Value) -> String {
    const MOST: usize = 80;
    let text = value.to_string();
    if text.chars().count() <= MOST {
        return text;
    }
    format!("{}…", text.chars().take(MOST).collect::<String>())
}
