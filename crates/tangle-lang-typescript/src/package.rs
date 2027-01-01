//! Reading a workspace package's `package.json` entry points without `node_modules`.

use serde_json::Value;

/// The package a specifier names: `@scope/pkg` of `@scope/pkg/sub`.
pub fn package_name(spec: &str) -> &str {
    let mut parts = spec.splitn(3, '/');
    let first = parts.next().unwrap_or(spec);
    if first.starts_with('@')
        && let Some(second) = parts.next()
    {
        return &spec[..first.len() + 1 + second.len()];
    }
    first
}

/// Conditions tried, in order, when an `exports` target is a condition object.
const CONDITIONS: &[&str] = &["source", "import", "module", "require", "node", "default", "types"];

/// Candidate entry files (relative to the package directory) for `sub` (`""` for the
/// package itself, else the subpath after the package name), from `exports`, then
/// `module`/`main`/`types` for the package root.
pub fn entry_targets(manifest: &Value, sub: &str) -> Vec<String> {
    let key = if sub.is_empty() {
        ".".to_string()
    } else {
        format!("./{sub}")
    };
    let mut out = Vec::new();
    match manifest.get("exports") {
        Some(Value::Object(map)) if map.keys().any(|k| k.starts_with('.')) => {
            if let Some(v) = map.get(&key) {
                collect(v, None, &mut out);
            } else {
                // Subpath patterns: `"./feat/*": "./dist/feat/*.js"`.
                for (pattern, v) in map {
                    if let Some((prefix, suffix)) = pattern.split_once('*')
                        && let Some(rest) = key.strip_prefix(prefix).and_then(|r| r.strip_suffix(suffix))
                    {
                        collect(v, Some(rest), &mut out);
                    }
                }
            }
        }
        // Condition object or string for the root only.
        Some(v) if key == "." => collect(v, None, &mut out),
        _ => {}
    }
    if key == "." {
        for field in ["module", "main", "types", "typings"] {
            if let Some(s) = manifest.get(field).and_then(Value::as_str) {
                out.push(s.to_string());
            }
        }
    }
    out
}

/// Every file a package's manifest points at: each `exports` target (every subpath and
/// condition), `main`, `module`, `types`, `typings` and `bin`, then each path its `scripts` name.
pub fn all_targets(manifest: &Value) -> Vec<String> {
    let mut out = Vec::new();
    if let Some(exports) = manifest.get("exports") {
        leaves(exports, &mut out);
    }
    for field in ["main", "module", "types", "typings", "bin"] {
        if let Some(v) = manifest.get(field) {
            leaves(v, &mut out);
        }
    }
    if let Some(Value::Object(scripts)) = manifest.get("scripts") {
        for command in scripts.values().filter_map(Value::as_str) {
            out.extend(tangle_core::npm::script_paths(command));
        }
    }
    // A subpath pattern has one `*` (Node's rule); scripts' globs are not targets.
    out.retain(|t| t.matches('*').count() <= 1);
    out
}

/// Every string in a JSON value.
fn leaves(v: &Value, out: &mut Vec<String>) {
    match v {
        Value::String(s) => out.push(s.clone()),
        Value::Array(items) => items.iter().for_each(|i| leaves(i, out)),
        Value::Object(map) => map.values().for_each(|i| leaves(i, out)),
        _ => {}
    }
}

fn collect(v: &Value, star: Option<&str>, out: &mut Vec<String>) {
    match v {
        Value::String(s) => out.push(match star {
            Some(rest) => s.replace('*', rest),
            None => s.clone(),
        }),
        Value::Array(items) => items.iter().for_each(|i| collect(i, star, out)),
        Value::Object(map) => {
            for c in CONDITIONS {
                if let Some(inner) = map.get(*c) {
                    collect(inner, star, out);
                }
            }
            // Custom conditions (`browser`, `development`, ...) after the known ones.
            for (k, inner) in map {
                if !CONDITIONS.contains(&k.as_str()) {
                    collect(inner, star, out);
                }
            }
        }
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::entry_targets;

    #[test]
    fn exports_conditions_patterns_and_main() {
        let m: serde_json::Value = serde_json::from_str(
            r#"{"exports": {".": {"types": "./dist/types/index.d.ts", "import": "./dist/esm/index.js"},
                 "./feat/*": {"import": "./dist/esm/feat/*.js"}}, "main": "dist/index.js"}"#,
        )
        .unwrap();
        assert_eq!(
            entry_targets(&m, ""),
            ["./dist/esm/index.js", "./dist/types/index.d.ts", "dist/index.js"]
        );
        assert_eq!(entry_targets(&m, "feat/a"), ["./dist/esm/feat/a.js"]);
        let s: serde_json::Value = serde_json::from_str(r#"{"exports": "./src/index.ts"}"#).unwrap();
        assert_eq!(entry_targets(&s, ""), ["./src/index.ts"]);
    }
}
