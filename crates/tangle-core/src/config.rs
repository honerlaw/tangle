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
    /// Path prefixes a permanent exemption must cite (an existing file or directory under
    /// one of them). Defaults to [`DEFAULT_RECORDS`].
    #[serde(default)]
    pub records: Option<Vec<String>>,
    /// Permanent exemptions: findings a cited reason accepts for good.
    #[serde(default)]
    pub exemptions: Vec<Exemption>,
    #[serde(default)]
    pub baseline: BaselineConfig,
    /// Declarative checks (`[[checks]]`), each read by the kind it names.
    #[serde(default)]
    pub checks: Vec<toml::Table>,
    /// Outside and native tools (`[external.<tool>]`), read by the external runner.
    #[serde(default)]
    pub external: BTreeMap<String, toml::Table>,
}

/// Where permanent exemptions cite their records by default.
pub const DEFAULT_RECORDS: &[&str] = &[".minerva/"];

/// One `[[exemptions]]` entry: every finding of `rule` in a file `path` matches is accepted.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Exemption {
    pub rule: String,
    /// A file path or glob, relative to the project root.
    pub path: String,
    /// Why, in at least three words, citing a record: `... (.minerva/knowledge/x.md)`.
    pub reason: String,
}

/// `[baseline]`: how pending findings are held.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BaselineConfig {
    #[serde(default)]
    pub ratchet: Ratchet,
    /// Per rule id, the total its baseline entries must add up to, so raising an entry also
    /// takes an edit here.
    #[serde(default)]
    pub ceiling: BTreeMap<String, u64>,
}

/// How strictly the baseline holds pending findings.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Ratchet {
    /// Every entry must equal what is measured: new and worsened fail, and so does an entry
    /// above what is measured (stale), so headroom never accumulates.
    #[default]
    Exact,
    /// New and worsened fail; an entry above what is measured is only reported as fixed.
    Lenient,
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
    /// The configured record prefixes, or the defaults.
    pub fn record_prefixes(&self) -> Vec<String> {
        match &self.records {
            Some(r) => r.clone(),
            None => DEFAULT_RECORDS.iter().map(|s| s.to_string()).collect(),
        }
    }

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
    /// Why the severity is below error: required then, citing a record. An uncited one is
    /// dropped when the project opens ([`Config::hold_switches`]).
    pub reason: Option<String>,
    /// Rule-specific settings, validated by the rule (`RuleContext::options`).
    #[serde(flatten)]
    pub options: toml::Table,
}

/// A `[rules.<id>]` severity below error whose reason cites no record: it does not apply.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UncitedSwitch {
    pub rule: String,
    pub severity: &'static str,
    /// What is wrong with the reason.
    pub why: String,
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
        Self::parse(&text).with_context(|| format!("invalid config {}", path.display()))
    }

    /// The config `text` says.
    ///
    /// # Errors
    ///
    /// When it is not TOML, or has a key no config takes.
    pub fn parse(text: &str) -> Result<Self> {
        Ok(toml::from_str(text)?)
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
                let accepted: Vec<&str> = ["severity", "reason"]
                    .into_iter()
                    .chain(options.iter().copied())
                    .collect();
                anyhow::bail!(
                    "unknown key(s) in [rules.{id}]: {} (accepted: {})",
                    bad.join(", "),
                    accepted.join(", ")
                )
            }
        }
        Ok(())
    }

    /// Hold every severity below error to the citation rule: one whose `reason` cites no record
    /// is dropped, so the rule runs at its default. Returns each with why it does not qualify.
    ///
    /// # Errors
    ///
    /// When a `reason` comes without a lowered severity.
    pub fn hold_switches(&mut self, root: &Path) -> Result<Vec<UncitedSwitch>> {
        let records = self.record_prefixes();
        let mut uncited = Vec::new();
        for (id, rule) in &mut self.rules {
            let lowered = match rule.severity {
                Some(SeveritySetting::Off) => "off",
                Some(SeveritySetting::Note) => "note",
                Some(SeveritySetting::Warning) => "warning",
                Some(SeveritySetting::Error) | None if rule.reason.is_some() => {
                    anyhow::bail!("[rules.{id}] `reason` goes with a `severity` of \"off\", \"note\" or \"warning\"")
                }
                Some(SeveritySetting::Error) | None => continue,
            };
            if let Some(why) = crate::reason::problem(rule.reason.as_deref(), root, &records) {
                rule.severity = None;
                uncited.push(UncitedSwitch {
                    rule: id.clone(),
                    severity: lowered,
                    why,
                });
            }
        }
        Ok(uncited)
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
