//! `tangle.toml` configuration.

use crate::model::Severity;
use anyhow::{Context, Result};
use serde::Deserialize;
use std::collections::BTreeMap;
use std::path::Path;

#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Config {
    /// Glob patterns (relative to the project root) excluded from analysis.
    #[serde(default)]
    pub exclude: Vec<String>,
    /// Per-rule settings keyed by rule id.
    #[serde(default)]
    pub rules: BTreeMap<String, RuleConfig>,
    /// Per-language settings (`[languages.python]`), interpreted by that language plugin.
    #[serde(default)]
    pub languages: BTreeMap<String, toml::Table>,
}

#[derive(Debug, Default, Deserialize, Clone)]
pub struct RuleConfig {
    /// Overrides the rule's default severity; `off` disables it.
    pub severity: Option<SeveritySetting>,
    /// Rule-specific settings, validated by the rule (`RuleContext::options`).
    #[serde(flatten)]
    pub options: toml::Table,
}

#[derive(Debug, Deserialize, Clone, Copy, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum SeveritySetting {
    Error,
    Warning,
    Note,
    Off,
}

impl Config {
    pub fn load(path: &Path) -> Result<Self> {
        let text = std::fs::read_to_string(path).with_context(|| format!("cannot read config {}", path.display()))?;
        toml::from_str(&text).with_context(|| format!("invalid config {}", path.display()))
    }

    /// The `[languages.<name>]` table deserialized into a plugin's settings type.
    pub fn language<T: serde::de::DeserializeOwned + Default>(&self, name: &str) -> Result<T> {
        match self.languages.get(name) {
            Some(table) => table
                .clone()
                .try_into()
                .with_context(|| format!("invalid [languages.{name}] config")),
            None => Ok(T::default()),
        }
    }

    /// Reject `[rules.<id>]` sections that name no known rule (typos would otherwise do nothing).
    pub fn validate(&self, known: &[&str]) -> Result<()> {
        let unknown: Vec<&str> = self
            .rules
            .keys()
            .map(String::as_str)
            .filter(|id| !known.contains(id))
            .collect();
        if unknown.is_empty() {
            Ok(())
        } else {
            anyhow::bail!(
                "unknown rule id(s) in config: {} (known: {})",
                unknown.join(", "),
                known.join(", ")
            )
        }
    }

    /// The effective severity for a rule, or `None` when it is turned off.
    pub fn severity(&self, rule_id: &str, default: Severity) -> Option<Severity> {
        match self.rules.get(rule_id).and_then(|r| r.severity) {
            None => Some(default),
            Some(SeveritySetting::Error) => Some(Severity::Error),
            Some(SeveritySetting::Warning) => Some(Severity::Warning),
            Some(SeveritySetting::Note) => Some(Severity::Note),
            Some(SeveritySetting::Off) => None,
        }
    }
}
