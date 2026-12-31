//! One setting's outcome, weighed against `tangle.toml` and the configs before it.

use super::found::{Exempt, Found, Outcome, What};
use super::kinds::Chain;
use super::limits::refused;
use super::weigh::{brief, covers, union};
use crate::detect::Resolved;
use crate::ruff_rules::names_now;
use crate::selection::Selection;
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use tangle_core::Config;

pub struct Merge<'a> {
    pub config: &'a Config,
    pub resolved: &'a Resolved,
    pub files: &'a [PathBuf],
    pub nested: &'a [Chain],
    /// The tool and directory of each config that could not be read.
    pub blocked: &'a [(&'static str, String)],
    pub cited: bool,
    /// Each fact so far, and the config it came from first.
    pub facts: BTreeMap<(&'static str, Vec<String>), (Value, PathBuf)>,
    pub exemptions: BTreeSet<Exempt>,
}

impl Merge<'_> {
    pub fn outcome(&mut self, chain: &Chain, source: &Path, found: &Found, transaction: bool) -> Outcome {
        if let Some(outcome) = self.left_out(chain, found) {
            return outcome;
        }
        match &found.what {
            What::AlreadySo(why) => Outcome::AlreadySo(why.clone()),
            What::Kept(why) => Outcome::Kept(why.clone()),
            What::NotCarried(why) => Outcome::NotCarried(why.clone()),
            What::Fact { tool, .. } if !self.runs(tool) => Outcome::NotCarried(format!(
                "tangle does not run {tool} here: it has nothing to lint or is switched off"
            )),
            What::Fact { tool: "squawk", .. } if !transaction => Outcome::NotCarried(
                "[external.squawk] needs `assume-in-transaction`: say whether your migration runner wraps each file"
                    .into(),
            ),
            What::Fact { tool, at, value } => match refused(tool, at, value) {
                Some(why) => Outcome::NotCarried(why),
                None => self.fact(chain, source, tool, at, value),
            },
            What::Off { rule, globs, left } => self.off(chain, rule, globs, left),
        }
    }

    /// Whether `tool` has something to lint, so a section for it is valid.
    pub fn runs(&self, tool: &str) -> bool {
        self.resolved.config.external.contains_key(tool) || self.resolved.missing.iter().any(|(t, _)| *t == tool)
    }

    /// Whether squawk's required fact is known, from `tangle.toml` or a config.
    pub fn knows_transaction(&self) -> bool {
        let key = "assume-in-transaction";
        self.config.external.get("squawk").is_some_and(|t| t.contains_key(key))
            || self
                .nested
                .iter()
                .flat_map(|c| &c.layers)
                .flat_map(|l| &l.found)
                .any(|f| matches!(&f.what, What::Fact { at, .. } if at.len() == 1 && at[0] == key))
    }

    /// The value `tangle.toml` has for a fact.
    fn written(&self, tool: &str, at: &[String]) -> Option<Value> {
        let table = serde_json::to_value(self.config.external.get(tool)?).ok()?;
        at.iter().try_fold(&table, |v, k| v.get(k)).cloned()
    }

    fn fact(&mut self, chain: &Chain, source: &Path, tool: &'static str, at: &[String], value: &Value) -> Outcome {
        let shown = format!("[external.{tool}] {} = {}", at.join("."), brief(value));
        if let Some(held) = self.written(tool, at) {
            return if covers(&held, value) {
                Outcome::AlreadySo(format!("tangle.toml has {shown}"))
            } else {
                Outcome::Kept(format!("tangle.toml says {}, this says {}", brief(&held), brief(value)))
            };
        }
        let everywhere = if chain.dir.is_empty() {
            ""
        } else {
            " (for the whole repository: tangle has one setting for all of it)"
        };
        match self.facts.entry((tool, at.to_vec())) {
            std::collections::btree_map::Entry::Vacant(slot) => {
                slot.insert((value.clone(), source.to_path_buf()));
                Outcome::Imported(format!("{shown}{everywhere}"))
            }
            std::collections::btree_map::Entry::Occupied(mut slot) => {
                let (held, first) = slot.get_mut();
                if covers(held, value) && first == source {
                    // A config that extends this one took it first.
                    Outcome::Imported(format!("{shown}{everywhere}"))
                } else if covers(held, value) {
                    Outcome::AlreadySo(format!("{} says the same", first.display()))
                } else if union(held, value) {
                    Outcome::Imported(format!("{shown}, added to {}'s{everywhere}", first.display()))
                } else {
                    Outcome::Kept(format!(
                        "{} says {}, this says {}",
                        first.display(),
                        brief(held),
                        brief(value)
                    ))
                }
            }
        }
    }

    fn off(&mut self, chain: &Chain, rule: &str, globs: &[String], left: &[String]) -> Outcome {
        let tool = rule.split('/').next().unwrap_or(rule);
        if !self.runs(tool) {
            return Outcome::NotCarried(format!("tangle does not run {tool} here"));
        }
        if let Some(dir) = globs.iter().find_map(|g| self.reaches_nested(chain, g)) {
            return Outcome::NotCarried(format!(
                "it would also cover {dir}/, which has a {tool} config of its own that this one does not reach"
            ));
        }
        let (held, new): (Vec<&String>, Vec<&String>) = globs
            .iter()
            .partition(|g| self.config.exemptions.iter().any(|e| e.rule == rule && &e.path == *g));
        let mut shown = format!("{rule} in {}", names(if new.is_empty() { &held } else { &new }));
        if !left.is_empty() {
            shown = format!("{shown}, but not {}, which tangle's globs cannot say", left.join(", "));
        }
        if new.is_empty() {
            return Outcome::AlreadySo(format!("tangle.toml exempts {shown}"));
        }
        if !self.cited {
            return Outcome::NeedsReason(shown);
        }
        self.exemptions.extend(new.iter().map(|g| Exempt {
            rule: rule.to_string(),
            path: (*g).clone(),
        }));
        Outcome::Exempted(shown)
    }

    /// What becomes of a Ruff rule or group that `[external.ruff] only` leaves out: turning it off
    /// is done, and an exemption would be unused; turning it on is for `only` to say.
    fn left_out(&self, chain: &Chain, found: &Found) -> Option<Outcome> {
        let item = found.item.as_deref().filter(|_| chain.kind.name == "ruff")?;
        let only = Selection::read(self.resolved.config.external.get("ruff")?).ok()??;
        let has = |keys: &[&str]| found.key.iter().any(|k| keys.contains(&k.as_str()));
        if !only.leaves_out(item) {
            None
        } else if has(&["select", "extend-select"]) {
            let now = names_now(item);
            let add = if now.is_empty() {
                "it".into()
            } else {
                format!("`{now}`, its name now,")
            };
            let why = format!("`only` in [external.ruff] leaves it out: add {add} there to run it");
            Some(Outcome::NotCarried(why))
        } else if has(&["ignore", "extend-ignore", "per-file-ignores", "extend-per-file-ignores"]) {
            Some(Outcome::AlreadySo("`only` in [external.ruff] leaves it out".into()))
        } else {
            None
        }
    }

    /// The directory of a nested config of the same tool that `glob` has a file under.
    fn reaches_nested(&self, chain: &Chain, glob: &str) -> Option<String> {
        let glob = globset::Glob::new(glob).ok()?.compile_matcher();
        let prefix = if chain.dir.is_empty() {
            String::new()
        } else {
            format!("{}/", chain.dir)
        };
        let tool = chain.kind.name;
        let read = self.nested.iter().map(|c| (c.kind.name, c.dir.as_str()));
        read.chain(self.blocked.iter().map(|(name, dir)| (*name, dir.as_str())))
            .filter(|(name, dir)| *name == tool && *dir != chain.dir && dir.starts_with(&prefix))
            .find(|(_, dir)| self.files.iter().any(|f| f.starts_with(dir) && glob.is_match(f)))
            .map(|(_, dir)| dir.to_string())
    }
}

fn names(globs: &[&String]) -> String {
    globs.iter().map(|g| g.as_str()).collect::<Vec<_>>().join(", ")
}
