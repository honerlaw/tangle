//! Whether the formatter tangle runs takes a value: another tool's may be out of its range
//! (Prettier's `printWidth: 400`), and one mistyped would stop every later run.

use serde_json::Value;
use std::ops::RangeInclusive;

enum Takes {
    Number(RangeInclusive<u64>),
    Name(&'static [&'static str]),
    Switch,
}

use Takes::{Name, Number, Switch};

/// What the pinned Biome takes, measured.
const BIOME: &[(&str, Takes)] = &[
    ("line-width", Number(1..=320)),
    ("indent-width", Number(0..=24)),
    ("indent-style", Name(&["tab", "space"])),
    ("line-ending", Name(&["lf", "crlf", "cr", "auto"])),
    ("bracket-spacing", Switch),
    ("bracket-same-line", Switch),
    ("quote-style", Name(&["double", "single"])),
    ("jsx-quote-style", Name(&["double", "single"])),
    ("quote-properties", Name(&["asNeeded", "preserve"])),
    ("trailing-commas", Name(&["none", "es5", "all"])),
    ("semicolons", Name(&["always", "asNeeded"])),
    ("arrow-parentheses", Name(&["always", "asNeeded"])),
];

/// What the pinned Ruff takes, measured.
const RUFF: &[(&str, Takes)] = &[
    ("line-length", Number(1..=65535)),
    ("indent-width", Number(1..=255)),
    ("indent-style", Name(&["space", "tab"])),
    ("quote-style", Name(&["double", "single", "preserve"])),
    ("line-ending", Name(&["auto", "lf", "cr-lf", "native"])),
    ("skip-magic-trailing-comma", Switch),
    ("docstring-code-format", Switch),
];

/// Why `tool` would refuse `value` at `at`, if it would.
pub fn refused(tool: &str, at: &[String], value: &Value) -> Option<String> {
    if has_null(value) {
        return Some("it holds a null, which TOML has no word for".into());
    }
    let table = match tool {
        "biome" => BIOME,
        "ruff" => RUFF,
        _ => return None,
    };
    let [section, key] = at else { return None };
    let (_, takes) = table.iter().find(|(k, _)| section == "format" && k == key)?;
    let (fits, wants) = match takes {
        Number(range) => (
            value.as_u64().is_some_and(|n| range.contains(&n)),
            format!("a number from {} to {}", range.start(), range.end()),
        ),
        Name(names) => (value.as_str().is_some_and(|v| names.contains(&v)), names.join(", ")),
        Switch => (value.is_boolean(), "true or false".to_string()),
    };
    (!fits).then(|| format!("[external.{tool}] {section}.{key} takes {wants}, not {value}"))
}

fn has_null(value: &Value) -> bool {
    match value {
        Value::Null => true,
        Value::Array(items) => items.iter().any(has_null),
        Value::Object(map) => map.values().any(has_null),
        _ => false,
    }
}
