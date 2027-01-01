//! An override block (Biome's `overrides`, ty's `[[overrides]]`): which files it takes, and the
//! rules it turns off there.

use super::found::{EVERYWHERE, What, not_carried};
use super::scope::{Dialect, TY, carry, everywhere};

/// The files one override applies to, as tangle can say them.
pub struct Scope {
    globs: Vec<String>,
    left: Vec<String>,
    /// Why the first pattern left out was.
    why: Option<&'static str>,
}

const SUBTRACTS: &str = "its override leaves some files out, which an exemption cannot say";

impl Scope {
    /// An override of the config in `dir`; `subtracts` when it also leaves files out.
    pub fn new(patterns: &[String], subtracts: bool, dir: &str, dialect: Dialect) -> Scope {
        let mut scope = Scope {
            globs: Vec::new(),
            left: Vec::new(),
            why: patterns.is_empty().then_some(if dialect == TY {
                EVERYWHERE
            } else {
                "its override names no files"
            }),
        };
        if subtracts || patterns.iter().any(|p| p.starts_with('!')) {
            scope.why = Some(SUBTRACTS);
            return scope;
        }
        if everywhere(patterns, dialect) {
            scope.left = patterns.to_vec();
            scope.why = Some("it covers every file, and tangle turns no rule off everywhere");
            return scope;
        }
        for p in patterns {
            match carry(p, dir, dialect) {
                Ok(glob) => scope.globs.push(glob),
                Err(why) => {
                    scope.left.push(p.clone());
                    scope.why.get_or_insert(why);
                }
            }
        }
        scope
    }

    /// Whether these are only files `inside` holds for: the scope was carried whole, some file of
    /// `files` is in it, and every such file is `inside`.
    pub fn within(
        &self,
        files: &std::collections::BTreeSet<&std::path::Path>,
        inside: impl Fn(&std::path::Path) -> bool,
    ) -> bool {
        if self.globs.is_empty() || !self.left.is_empty() {
            return false;
        }
        let Ok(set) = tangle_core::project::build_globset(&self.globs) else {
            return false;
        };
        let mut named = files.iter().filter(|f| set.is_match(f)).peekable();
        named.peek().is_some() && named.all(|f| inside(f))
    }

    /// `rule` turned off in these files. `again` says a later override sets it to something else.
    pub fn off(&self, rule: String, again: bool) -> What {
        if again {
            return not_carried("a later override sets it again, which an exemption cannot say");
        }
        if self.globs.is_empty() {
            let named = if self.left.is_empty() {
                String::new()
            } else {
                format!("{}: ", self.left.join(", "))
            };
            return not_carried(&format!("{named}{}", self.why.unwrap_or(SUBTRACTS)));
        }
        What::Off {
            rule,
            globs: self.globs.clone(),
            left: self.left.clone(),
        }
    }
}
