//! Reads a config file as a JSON value, whatever it is written in.

use anyhow::{Context, Result, anyhow, bail};
use serde_json::Value;
use std::path::Path;

pub fn toml(text: &str) -> Result<Value> {
    let table: toml::Table = toml::from_str(text)?;
    Ok(serde_json::to_value(table)?)
}

/// JSON, with the comments and trailing commas Biome and Prettier allow.
pub fn json(text: &str) -> Result<Value> {
    let mut text = text.to_string();
    json_strip_comments::strip(&mut text)?;
    Ok(serde_json::from_str(&text)?)
}

/// The first YAML document; an empty file is an empty table.
pub fn yaml(text: &str) -> Result<Value> {
    let first = crate::kustomize::load_all(text)?.into_iter().next();
    Ok(first.unwrap_or_else(|| Value::Object(serde_json::Map::new())))
}

/// The config at `rel`, by its name: TOML, JSON or YAML; a bare `.prettierrc` is JSON or YAML.
pub fn file(root: &Path, rel: &Path) -> Result<Value> {
    let text = read(root, rel)?;
    let extension = rel.extension().and_then(|e| e.to_str());
    let value = match extension {
        Some("toml") => toml(&text),
        Some("json" | "jsonc") => json(&text),
        Some("yaml" | "yml") => yaml(&text),
        _ => json(&text).or_else(|_| yaml(&text)),
    }
    .with_context(|| format!("cannot read {}", rel.display()))?;
    // Prettier takes the name of a shared config in place of settings.
    let shared = value.is_string() && rel.to_string_lossy().contains(".prettierrc");
    if !value.is_object() && !shared {
        bail!("cannot read {}: it is not a table of settings", rel.display());
    }
    Ok(value)
}

pub fn read(root: &Path, rel: &Path) -> Result<String> {
    let text = std::fs::read_to_string(root.join(rel)).map_err(|e| anyhow!("cannot read {}: {e}", rel.display()))?;
    // Some editors put a byte order mark first, which the tools skip.
    Ok(text
        .strip_prefix('\u{feff}')
        .map_or_else(|| text.clone(), str::to_string))
}

/// The table at `path` inside a manifest (`tool`, `ruff`), or `None` without one.
pub fn section(root: &Path, rel: &Path, path: &[&str]) -> Result<Option<Value>> {
    let doc = file(root, rel)?;
    Ok(path.iter().try_fold(&doc, |v, k| v.get(k)).cloned())
}
