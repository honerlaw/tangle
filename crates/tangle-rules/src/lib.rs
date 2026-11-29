//! Built-in tangle rules.

pub mod cycles;
pub mod layers;
pub mod metrics;
pub mod structure;
pub mod unresolved;

#[cfg(test)]
mod testutil;

pub use cycles::Cycles;
pub use layers::Architecture;
pub use structure::Structure;
pub use unresolved::UnresolvedImports;

use tangle_core::Rule;

/// The default rule set (everything except opt-in rules such as `unresolved-import`).
pub fn default_rules() -> Vec<Box<dyn Rule>> {
    vec![Box::new(Cycles), Box::new(Structure), Box::new(Architecture)]
}
