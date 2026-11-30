//! `tangle.toml` configuration.

use crate::model::Severity;
use anyhow::{Context, Result};
use serde::Deserialize;
use std::collections::BTreeMap;
use std::path::Path;

#[derive(Debug, Clone, Default, Deserialize)]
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
    /// Globs of test files. They are still analyzed (a cycle through a test is a cycle), but
    /// importing a module from a test does not count toward its fan-in. Defaults to
    /// [`DEFAULT_TESTS`]; `[]` counts every importer.
    #[serde(default)]
    pub tests: Option<Vec<String>>,
}

/// Common test-file layouts across Rust, TypeScript/JavaScript and Python.
pub const DEFAULT_TESTS: &[&str] = &[
    "**/tests/**",
    "**/test/**",
    "**/__tests__/**",
    "**/*.test.*",
    "**/*.spec.*",
    "**/test_*.py",
    "**/*_test.py",
    "**/conftest.py",
];

impl Config {
    /// The configured test globs, or the defaults.
    pub fn test_patterns(&self) -> Vec<String> {
        match &self.tests {
            Some(t) => t.clone(),
            None => DEFAULT_TESTS.iter().map(|s| s.to_string()).collect(),
        }
    }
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

    /// Reject `[rules.<id>]` sections that name no known rule, and keys a rule does not accept
    /// (typos would otherwise do nothing), whether or not the rule is enabled.
    /// `known` lists each rule id with the option keys it accepts (`RuleInfo::options`).
    pub fn validate(&self, known: &[(&str, &[&str])]) -> Result<()> {
        let ids: Vec<&str> = known.iter().map(|(id, _)| *id).collect();
        let unknown: Vec<&str> = self
            .rules
            .keys()
            .map(String::as_str)
            .filter(|id| !ids.contains(id))
            .collect();
        if !unknown.is_empty() {
            anyhow::bail!(
                "unknown rule id(s) in config: {} (known: {})",
                unknown.join(", "),
                ids.join(", ")
            )
        }
        for (id, options) in known {
            let Some(rule) = self.rules.get(*id) else { continue };
            let bad: Vec<&str> = rule
                .options
                .keys()
                .map(String::as_str)
                .filter(|k| !options.contains(k))
                .collect();
            if !bad.is_empty() {
                let accepted: Vec<&str> = std::iter::once("severity").chain(options.iter().copied()).collect();
                anyhow::bail!(
                    "unknown key(s) in [rules.{id}]: {} (accepted: {})",
                    bad.join(", "),
                    accepted.join(", ")
                )
            }
        }
        Ok(())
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
