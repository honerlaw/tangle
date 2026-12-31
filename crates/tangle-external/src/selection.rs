//! `[external.ruff] only`: the Ruff rules a repository runs while it adopts the rest a group at
//! a time. Left out, every stable rule runs.
//!
//! ```toml
//! [external.ruff]
//! only = ["F", "B", "ASYNC"]
//! reason = "adopting Ruff a group at a time (.minerva/knowledge/2026-12-30-decision-ruff.md)"
//! ```
//!
//! An entry is a Ruff selector: a group (`F`), a prefix (`E5`) or a code (`F841`). It is judged
//! against the pinned release's stable codes (the catalog's `ruff-rules.json`), so a config
//! error needs no Ruff to report it. Findings, exemptions and baseline entries carry today's
//! codes, so an old name (`TCH001`) is an error that says the new one.

use crate::import::renamed::{successors, today};
use crate::ruff_rules::{available, refusal, selects};
use anyhow::{Result, bail};

/// The rules `only` selects.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Selection {
    only: Vec<String>,
}

impl Selection {
    /// The `only` of an `[external.ruff]` table, or `None` when it has none.
    ///
    /// # Errors
    ///
    /// When `only` is not a list of selectors that each name a rule tangle can run.
    pub fn read(table: &toml::Table) -> Result<Option<Self>> {
        let Some(value) = table.get("only") else {
            return Ok(None);
        };
        let entries: Option<Vec<String>> = value
            .as_array()
            .map(|a| a.iter().map(|v| v.as_str().map(str::to_string)).collect())
            .unwrap_or_default();
        let Some(only) = entries.filter(|e| !e.is_empty()) else {
            bail!(
                "[external.ruff] `only` must be a list of one or more Ruff rule groups or codes, such as [\"F\", \"B\"]"
            );
        };
        for entry in &only {
            if !available().any(|code| selects(entry, code)) {
                bail!("[external.ruff] `only`: {}", refusal(entry));
            }
        }
        Ok(Some(Self { only }))
    }

    /// The entries as written: Ruff reads them as tangle does.
    #[must_use]
    pub fn entries(&self) -> &[String] {
        &self.only
    }

    /// Whether `code`, by its current or an old name, is a rule that runs.
    #[must_use]
    pub fn runs(&self, code: &str) -> bool {
        let code = today(code);
        self.selected(code) && available().any(|c| c == code)
    }

    /// Whether `selector`, a code or a group by its current or an old name, has rules tangle would
    /// run and `only` leaves every one out.
    #[must_use]
    pub fn leaves_out(&self, selector: &str) -> bool {
        let mut rules: Vec<&str> = available().filter(|c| selects(selector, c)).collect();
        if rules.is_empty() {
            rules = successors(|old| selects(selector, old));
            rules.retain(|new| available().any(|c| c == *new));
        }
        !rules.is_empty() && !rules.iter().any(|c| self.selected(c))
    }

    /// How many rules run, and how many would without `only`.
    #[must_use]
    pub fn count(&self) -> (usize, usize) {
        (available().filter(|c| self.selected(c)).count(), available().count())
    }

    /// Ruff's `lint.external` for this selection: prefixes that cover each rule left out and none
    /// that runs. `RUF100` takes a `noqa` for a rule that is not enabled as unused, and its fix
    /// deletes the comment the rule will need once it is on. Empty when `RUF100` does not run.
    #[must_use]
    pub fn external(&self) -> Vec<String> {
        if !self.runs("RUF100") {
            return Vec::new();
        }
        let (on, out): (Vec<&str>, Vec<&str>) = available().partition(|c| self.selected(c));
        let mut prefixes: Vec<String> = out
            .iter()
            .filter_map(|code| {
                // Ruff compares plain string prefixes: `D` would also cover `DTZ001`.
                (1..=code.len())
                    .map(|n| &code[..n])
                    .find(|p| !on.iter().any(|c| c.starts_with(p)))
                    .map(str::to_string)
            })
            .collect();
        prefixes.sort();
        prefixes.dedup();
        prefixes
    }

    fn selected(&self, code: &str) -> bool {
        self.only.iter().any(|entry| selects(entry, code))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(only: &str) -> Result<Option<Selection>> {
        Selection::read(&toml::from_str(&format!("only = {only}")).unwrap())
    }

    fn selection(only: &str) -> Selection {
        read(only).unwrap().unwrap()
    }

    #[test]
    fn a_selector_is_a_group_a_prefix_or_a_code() {
        assert_eq!(Selection::read(&toml::Table::new()).unwrap(), None);
        let s = selection(r#"["F", "E5", "PL", "B006"]"#);
        for on in ["F401", "E501", "PLR0911", "PLW0120", "B006"] {
            assert!(s.runs(on) && !s.leaves_out(on), "{on}");
        }
        // `F` is Pyflakes alone; preview and unknown codes never run.
        for off in ["FA100", "FBT001", "E711", "B008"] {
            assert!(!s.runs(off) && s.leaves_out(off), "{off}");
        }
        assert!(!s.runs("WPS100") && !s.leaves_out("WPS100") && !s.leaves_out("format"));
        // A group is left out when all of it is.
        assert!(s.leaves_out("D") && s.leaves_out("E7") && !s.leaves_out("E") && !s.leaves_out("ZZZ"));
        // An old name is the rule it is now.
        assert!(selection(r#"["TC"]"#).runs("TCH001"));
        for old in ["TCH", "TCH001", "TRIO", "U", "R5"] {
            assert!(s.leaves_out(old), "{old}");
        }
        assert!(!selection(r#"["TC001"]"#).leaves_out("TCH"));
        // What tangle leaves off stays off in a group that has it.
        let (on, all) = selection(r#"["D"]"#).count();
        assert!(
            !selection(r#"["D"]"#).runs("D203") && on > 40 && all > 800,
            "{on} {all}"
        );
    }

    #[test]
    fn an_entry_that_selects_nothing_is_an_error_that_says_why() {
        for (only, says) in [
            ("[]", "must be a list"),
            ("\"F\"", "must be a list"),
            ("[1]", "must be a list"),
            (r#"["F", "ZZZ"]"#, "`ZZZ` names no stable rule"),
            (r#"[""]"#, "`` names no stable rule"),
            (r#"["f401"]"#, "`f401` names no stable rule"),
            // Preview, and removed.
            (r#"["E111"]"#, "`E111` names no stable rule"),
            (r#"["ANN101"]"#, "`ANN101` names no stable rule"),
            (r#"["ALL"]"#, "leave `only` out"),
            (r#"["COM812"]"#, "tangle leaves `COM812` off: `ruff format` decides"),
            (r#"["TCH006"]"#, "Ruff calls it `TC010` now"),
            (r#"["TCH"]"#, "Ruff calls it `TC` now"),
            (r#"["M"]"#, "Ruff calls it `RUF100` now"),
        ] {
            let e = read(only).unwrap_err().to_string();
            assert!(e.contains(says), "{only}: {e}");
        }
    }

    #[test]
    fn external_covers_every_rule_left_out_and_none_that_runs() {
        assert_eq!(selection(r#"["F"]"#).external(), Vec::<String>::new());
        for only in [
            r#"["RUF"]"#,
            r#"["F", "RUF100"]"#,
            r#"["RUF", "DTZ", "PLR09", "E501", "SIM1"]"#,
            r#"["RUF", "D", "C4", "T20", "F401"]"#,
        ] {
            let s = selection(only);
            let external = s.external();
            for code in available() {
                let covered = external.iter().any(|p| code.starts_with(p.as_str()));
                assert_eq!(covered, s.leaves_out(code), "{only}: {code}");
            }
        }
    }
}
