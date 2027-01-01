//! Seeing through re-exports: which modules define a name that an import takes from another.

use crate::model::ModuleId;
use std::collections::{BTreeSet, HashMap, HashSet};

/// A module and the name taken from it (`None` for the whole module).
type Target = (ModuleId, Option<String>);

/// Names a module makes available to its importers. One import can land on several modules, the
/// platform variants of one (`x.ios.ts`, `x.android.ts`), so each binding lists all of them.
#[derive(Default)]
pub struct Exports<'a> {
    pub defined: Option<&'a BTreeSet<String>>,
    /// Re-exported name -> the modules it comes from and its name there.
    pub named: HashMap<String, Vec<Target>>,
    /// Glob re-exports, each with its targets.
    pub globs: Vec<Vec<ModuleId>>,
}

impl Exports<'_> {
    fn defines(&self, symbol: &str) -> bool {
        self.defined.is_some_and(|d| d.contains(symbol))
    }
}

/// The exports imports reach: by name, or every export of a module taken whole.
#[derive(Default)]
pub struct Reached {
    pub names: HashSet<(ModuleId, String)>,
    pub whole: HashSet<ModuleId>,
    /// Taken whole through `export *`, which never passes `default` on.
    pub star: HashSet<ModuleId>,
}

impl Reached {
    /// An import landed on `module` (after re-exports) naming `symbol`, or the whole module.
    /// `star`: the whole module is taken through `export *`, so without its `default`.
    pub fn mark(&mut self, exports: &[Exports<'_>], module: ModuleId, symbol: Option<String>, star: bool) {
        let mut todo = vec![(module, symbol, star)];
        while let Some((m, sym, star)) = todo.pop() {
            if let Some(s) = sym {
                self.names.insert((m, s));
                continue;
            }
            // A whole module (`import * as ns`, `require`, `import()`) takes every name it
            // offers, including the ones it only passes on.
            let new = if star {
                !self.whole.contains(&m) && self.star.insert(m)
            } else {
                self.whole.insert(m)
            };
            if !new {
                continue;
            }
            todo.extend(passed_on(exports, m, star));
        }
    }

    /// Whether the export `name` of `module` is taken.
    pub fn takes(&self, module: ModuleId, name: &str) -> bool {
        self.whole.contains(&module)
            || (name != "default" && self.star.contains(&module))
            || self.names.contains(&(module, name.to_string()))
    }
}

/// What `module`, taken whole, passes on from others: a place, the name there, and whether it is
/// taken through `export *`. `star`: `module` itself is, so without its `default`.
fn passed_on(exports: &[Exports<'_>], module: ModuleId, star: bool) -> Vec<(ModuleId, Option<String>, bool)> {
    let ex = &exports[module];
    let named = ex.named.iter().filter(|(name, _)| !star || *name != "default");
    let targets = named.flat_map(|(_, targets)| targets);
    let ends = targets.flat_map(|(to, symbol)| follow(exports, *to, symbol.clone()).ends);
    ends.map(|(to, symbol)| (to, symbol, false))
        .chain(ex.globs.iter().flatten().map(|g| (*g, None, true)))
        .collect()
}

/// Where re-exports lead.
#[derive(Default)]
pub struct Followed {
    /// The modules that define the symbol, with its name there.
    pub ends: Vec<Target>,
    /// The modules seen through on the way.
    pub via: Vec<ModuleId>,
}

/// Follow re-exports from `module` until reaching the modules that define `symbol`: one, unless
/// a re-export on the way names a module with platform variants.
pub fn follow(exports: &[Exports<'_>], module: ModuleId, symbol: Option<String>) -> Followed {
    let mut out = Followed::default();
    let mut todo = vec![(module, symbol)];
    let mut seen = HashSet::new();
    let mut looped = None;
    while let Some(at) = todo.pop() {
        if !seen.insert(at.clone()) {
            looped = Some(at);
            continue;
        }
        let next = at.1.as_deref().map(|s| next(exports, at.0, s)).unwrap_or_default();
        if next.is_empty() {
            out.ends.push(at);
        } else {
            out.via.push(at.0);
            todo.extend(next);
        }
    }
    // Re-exports that only lead back to themselves: the import lands where the loop closes.
    if out.ends.is_empty() {
        out.ends.extend(looped);
    }
    out
}

/// Where `module` takes `symbol` from; empty when it defines the symbol or does not have it.
fn next(exports: &[Exports<'_>], module: ModuleId, symbol: &str) -> Vec<Target> {
    let ex = &exports[module];
    if ex.defines(symbol) {
        return Vec::new();
    }
    if let Some(targets) = ex.named.get(symbol) {
        return targets.clone();
    }
    // `export *` / glob re-exports never carry a module's default export.
    if symbol == "default" {
        return Vec::new();
    }
    let mut out = Vec::new();
    // Modules already searched in vain: a wide barrel's `export *`s share much of what is below.
    let mut missed = HashSet::new();
    for group in &ex.globs {
        let found = providers(exports, group, symbol, &mut missed);
        let all = found.len() == group.len();
        out.extend(found.into_iter().map(|g| (g, Some(symbol.to_string()))));
        // The first `export *` that has the name provides it. Where only some platforms'
        // variants have it, the others take it from a later one.
        if all {
            break;
        }
    }
    out
}

/// The modules of `group` that make `symbol` available. `missed` holds modules already searched
/// in vain, and gains those searched in vain here.
fn providers(
    exports: &[Exports<'_>],
    group: &[ModuleId],
    symbol: &str,
    missed: &mut HashSet<ModuleId>,
) -> Vec<ModuleId> {
    if let [only] = group {
        return Vec::from_iter(provides(exports, *only, symbol, missed).then_some(*only));
    }
    let mut out = Vec::new();
    for g in group {
        // Variants can find the name in the same place, so what a hit searched is not a miss.
        let mut visited = missed.clone();
        if provides(exports, *g, symbol, &mut visited) {
            out.push(*g);
        } else {
            *missed = visited;
        }
    }
    out
}

/// Whether `module` makes `symbol` available, directly or through glob re-exports.
fn provides(exports: &[Exports<'_>], module: ModuleId, symbol: &str, visited: &mut HashSet<ModuleId>) -> bool {
    if !visited.insert(module) {
        return false;
    }
    let ex = &exports[module];
    ex.defines(symbol)
        || ex.named.contains_key(symbol)
        || ex
            .globs
            .iter()
            .flatten()
            .any(|g| provides(exports, *g, symbol, visited))
}
