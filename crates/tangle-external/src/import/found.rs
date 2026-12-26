//! A setting on its way from a config to the report: what a reader found, and what became of it.

use std::path::PathBuf;

/// What became of one setting, with what to show beside it.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub enum Outcome {
    /// Written to `[external.<tool>]`: where, and the value.
    Imported(String),
    /// A rule turned off for some paths, written as cited `[[exemptions]]`.
    Exempted(String),
    /// The same, without a reason to cite: what would be written.
    NeedsReason(String),
    /// tangle does it anyway.
    AlreadySo(String),
    /// Another value stands.
    Kept(String),
    /// tangle has no place for it: why, and what to do instead.
    NotCarried(String),
}

/// One row of the report: a setting of a config, and its outcome.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Row {
    /// The config, root-relative.
    pub source: PathBuf,
    /// The setting's keys, outermost first; empty for the file itself.
    pub key: Vec<String>,
    /// The entry of a rule list this row is about.
    pub item: Option<String>,
    pub outcome: Outcome,
}

/// One `[[exemptions]]` entry to write, less its reason.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct Exempt {
    pub rule: String,
    pub path: String,
}

/// What a reader makes of one setting, before configs are weighed against each other.
#[derive(Debug, Clone, PartialEq)]
pub enum What {
    /// A fact on the tool's allowlist, for `[external.<tool>]` at `at`.
    Fact {
        tool: &'static str,
        at: Vec<String>,
        value: serde_json::Value,
    },
    /// A rule turned off for the files `globs` match (tangle globs, root-relative); `left` holds
    /// the patterns that could not be carried.
    Off {
        rule: String,
        globs: Vec<String>,
        left: Vec<String>,
    },
    AlreadySo(String),
    Kept(String),
    NotCarried(String),
}

/// One setting as a reader found it.
#[derive(Debug, Clone, PartialEq)]
pub struct Found {
    pub key: Vec<String>,
    pub item: Option<String>,
    pub what: What,
    /// Weighs two settings of one config for the same fact: the higher wins (Biome's
    /// `javascript.formatter` over `formatter`).
    pub rank: u8,
}

impl Found {
    pub fn new(key: &[String], what: What) -> Found {
        Found {
            key: key.to_vec(),
            item: None,
            what,
            rank: 0,
        }
    }

    pub fn item(key: &[String], item: &str, what: What) -> Found {
        Found {
            item: Some(item.to_string()),
            ..Found::new(key, what)
        }
    }
}

pub fn already(why: &str) -> What {
    What::AlreadySo(why.to_string())
}

pub fn not_carried(why: &str) -> What {
    What::NotCarried(why.to_string())
}

/// Why a rule turned off everywhere is not carried.
pub const EVERYWHERE: &str =
    "tangle turns no rule off everywhere: fix its findings or accept them with `tangle baseline`";
/// Why a tool-wide exclude is not carried.
pub const EXCLUDE: &str =
    "tangle's `exclude` applies to every rule, not one tool: add the paths there if nothing should read them";
/// Why a level is not carried.
pub const LEVEL: &str = "every rule tangle runs is an error";
